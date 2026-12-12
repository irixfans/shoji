//! What the pipe says back once its ARM runs: the ARM's text channel (which must be read or the ARM stops inside `printf`), the event
//! record the engines leave in the host page named by `PIPE_SETUP`, the return page, and the retrace tag. A polled driver does what
//! `kona_arm_intr` and `kona_ge_intr` do from interrupts (kona `devices/hip/README.md`; established as the 6.5.30m driver's reads, the pipe
//! side of the lane rule for host memory is not known, see [`HostPage`]).
use crate::lanes::Lanes;
use crate::xg::hip;
use cmd_core::{Stall, Wait};
use kona_defs::hip::{host_arm_mbox, host_intr_status, host_seqid};
use mmio::{Io, Lane};

/// Status bit 4: the ARM has put a word in its mailbox. The host's write of this bit clears it and lets the next word out.
pub const ARM: u32 = 1 << 4;
/// Status bit 5: a geometry-engine event record is waiting. The kernel's handler writes this bit back to clear it.
pub const GE: u32 = 1 << 5;
/// The most characters of one text message IRIX reads (`kona_arm_intr`).
pub const TEXT_MAX: usize = 511;
/// What the kernel overwrites the event code with once it has read it, so a stale record is never read twice.
pub const READ_MARK: u32 = 0xbad0_0000;

/// A 16 KiB host page the pipe writes: an unsafe view of memory the miniport pinned. Words are read as the register lane rule reads
/// them, which is a software expectation: the pipe's DMA into host memory follows `SYS_END` and the same byte lanes as its registers
/// (kona `devices/xg` lists no shipped answer, request K3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostPage {
    va: usize,
    lane: Lane,
}

impl HostPage {
    /// # Safety
    /// `va` is the start of at least `words` 32-bit words that stay valid and are written only by the pipe and this view.
    pub const unsafe fn new(va: usize, lane: Lane) -> Self {
        HostPage { va, lane }
    }

    pub const fn va(&self) -> usize {
        self.va
    }

    /// Word `i` as the lane rule gives it (a mirrored word index under `Xor4`).
    pub fn word(&self, i: usize) -> u32 {
        // SAFETY: `new`'s contract
        self.lane.wire32(unsafe { ((self.va as *const u32).add(self.slot(i))).read_volatile() })
    }

    pub fn set(&self, i: usize, v: u32) {
        // SAFETY: `new`'s contract
        unsafe { ((self.va as *mut u32).add(self.slot(i))).write_volatile(self.lane.wire32(v)) }
    }

    const fn slot(&self, i: usize) -> usize {
        match self.lane {
            Lane::Xor4 => i ^ 1,
            _ => i,
        }
    }

    /// Zeroes the first `n` words: a reply page is cleared before the request that fills it.
    pub fn clear(&self, n: usize) {
        (0..n).for_each(|i| self.set(i, 0));
    }
}

fn status<B: Io>(b: &mut B, base: u64, lanes: &Lanes) -> u32 {
    lanes.rd(b, base + hip(host_intr_status::OFFSET))
}

fn ack<B: Io>(b: &mut B, base: u64, lanes: &Lanes, bit: u32) {
    lanes.wr(b, base + hip(host_intr_status::OFFSET), bit);
    b.sync();
}

/// Reads and acknowledges the ARM's text until its mailbox is quiet, returning the characters of the last message kept in `out` (the low
/// byte of each word after the leading 0, up to a 0 or 511) and how many messages came. Words that are not a text message (0x100 input
/// DMA done, 0x102 swap in, 0x103 context activate) are acknowledged and dropped. `wait` bounds each word (IRIX: 5000 polls, 20 us).
pub fn drain_text<B: Io + Stall>(b: &mut B, base: u64, lanes: &Lanes, wait: Wait, out: &mut [u8]) -> (usize, u32) {
    let (mut kept, mut messages) = (0, 0);
    // a bound on messages: the banner is a few lines, and a mailbox that never goes quiet is not read forever
    for _ in 0..64 {
        if status(b, base, lanes) & ARM == 0 {
            break;
        }
        let first = lanes.rd(b, base + hip(host_arm_mbox::OFFSET));
        ack(b, base, lanes, ARM);
        if first != 0 {
            continue;
        }
        messages += 1;
        kept = 0;
        for _ in 0..TEXT_MAX {
            let Ok(w) = wait.run(b, |b| (status(b, base, lanes) & ARM != 0).then(|| lanes.rd(b, base + hip(host_arm_mbox::OFFSET)))) else { break };
            ack(b, base, lanes, ARM);
            if w == 0 {
                break;
            }
            if let Some(o) = out.get_mut(kept) {
                *o = w as u8;
                kept += 1;
            }
        }
    }
    (kept, messages)
}

/// Where the engines leave their event record and how to read it.
#[derive(Clone, Copy, Debug)]
pub struct EventPage {
    pub page: HostPage,
    pub base: u64,
    pub lanes: Lanes,
    pub wait: Wait,
}

impl EventPage {
    /// Waits for the event `code` (0x101 for a context deactivate): the geometry-engine bit rises, word 0 of the page holds the code,
    /// and the bit and the word are cleared. Other events are read and dropped. That the record starts the page is inferred (the kernel
    /// reads the area `PIPE_SETUP` names). False: the wait ran out.
    pub fn wait_event<B: Io + Stall>(&self, b: &mut B, code: u32) -> bool {
        self.wait
            .run(b, |b| {
                if status(b, self.base, &self.lanes) & GE == 0 {
                    return None;
                }
                let w = self.page.word(0);
                self.page.set(0, 0);
                ack(b, self.base, &self.lanes, GE);
                (w == code).then_some(())
            })
            .is_ok()
    }
}

impl EventPage {
    /// [`wait_seqid`] under this page's bound.
    pub fn wait_tag<B: Io + Stall>(&self, b: &mut B, tag: u32) -> bool {
        wait_seqid(b, self.base, &self.lanes, tag, self.wait)
    }
}

/// `HH_SEQID`, the tag of the last retrace marker the pipe has consumed.
pub fn seqid<B: Io>(b: &mut B, base: u64, lanes: &Lanes) -> u32 {
    lanes.rd(b, base + hip(host_seqid::OFFSET))
}

/// Waits until the register has reached `tag` (the kernel's unsigned test). False: the wait ran out, which IRIX takes as a lost marker
/// (it prints and carries on after 60 s).
pub fn wait_seqid<B: Io + Stall>(b: &mut B, base: u64, lanes: &Lanes, tag: u32, wait: Wait) -> bool {
    wait.run(b, |b| crate::window::reached(seqid(b, base, lanes), tag).then_some(())).is_ok()
}

/// Waits for the first word of a reply page the pipe writes last to become non-zero: `config` and `X_INIT`'s read-back. Returns it.
pub fn wait_reply<B: Stall>(b: &mut B, page: &HostPage, wait: Wait) -> Option<u32> {
    wait.run(b, |_| Some(page.word(0)).filter(|&w| w != 0)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::vec::Vec;

    const BASE: u64 = 0x2000_b000_000;

    /// A pipe's status register and mailbox: a status read answers from a script, a mailbox read pops the next word, and the writes the host makes are logged.
    struct Dev {
        status: VecDeque<u32>,
        last: u32,
        mbox: VecDeque<u32>,
        acks: Vec<u32>,
        seqid: u32,
        /// What a read of the status does to a page word, to model the pipe writing the record while the host polls.
        on_read: Option<(usize, usize, u32)>,
        page: *mut u32,
    }

    impl Dev {
        fn new() -> Dev {
            Dev { status: VecDeque::new(), last: 0, mbox: VecDeque::new(), acks: Vec::new(), seqid: 0, on_read: None, page: core::ptr::null_mut() }
        }
    }

    impl Io for Dev {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            let off = pa - BASE;
            if off == hip(host_intr_status::OFFSET) {
                if let Some((n, i, v)) = self.on_read {
                    if self.status.len() == n {
                        unsafe { self.page.add(i).write(v) };
                    }
                }
                self.last = self.status.pop_front().unwrap_or(self.last);
                self.last as u64
            } else if off == hip(host_arm_mbox::OFFSET) {
                self.mbox.pop_front().unwrap_or(0) as u64
            } else if off == hip(host_seqid::OFFSET) {
                self.seqid as u64
            } else {
                0
            }
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            if pa - BASE == hip(host_intr_status::OFFSET) {
                self.acks.push(v as u32);
                // writing the bit clears it
                self.last &= !(v as u32);
            }
        }
        fn sync(&mut self) {}
    }

    impl Stall for Dev {
        fn stall_us(&mut self, _us: u32) {}
    }

    const WAIT: Wait = Wait { polls: 8, stall_us: 1 };

    #[test]
    fn a_text_message_is_read_word_by_word_and_each_word_is_acknowledged() {
        let mut d = Dev::new();
        // the ARM's banner: a leading 0, the characters, a trailing 0; the status bit stays up while words are waiting
        d.mbox.extend([0, b'h' as u32, b'i' as u32, 0]);
        d.status.extend([ARM, ARM, ARM, ARM, 0]);
        let mut out = [0u8; 16];
        let (n, msgs) = drain_text(&mut d, BASE, &Lanes::STRAIGHT, WAIT, &mut out);
        assert_eq!((&out[..n], msgs), (&b"hi"[..], 1));
        assert_eq!(d.acks, [ARM; 4], "the first 0 and each of the three words");
    }

    #[test]
    fn a_word_that_is_not_text_is_acknowledged_and_dropped() {
        let mut d = Dev::new();
        d.mbox.extend([0x102]);
        d.status.extend([ARM, 0]);
        let mut out = [0u8; 4];
        assert_eq!(drain_text(&mut d, BASE, &Lanes::STRAIGHT, WAIT, &mut out), (0, 0));
        assert_eq!(d.acks, [ARM]);
    }

    #[test]
    fn a_quiet_mailbox_reads_nothing() {
        let mut d = Dev::new();
        let mut out = [0u8; 4];
        assert_eq!(drain_text(&mut d, BASE, &Lanes::STRAIGHT, WAIT, &mut out), (0, 0));
        assert!(d.acks.is_empty());
    }

    #[test]
    fn a_message_whose_next_word_never_comes_ends_at_the_poll_bound() {
        let mut d = Dev::new();
        d.mbox.extend([0, b'x' as u32]);
        // the leading 0 and one character, then the status stays quiet
        d.status.extend([ARM, ARM]);
        let mut out = [0u8; 4];
        let (n, msgs) = drain_text(&mut d, BASE, &Lanes::STRAIGHT, WAIT, &mut out);
        assert_eq!((n, msgs), (1, 1));
        assert_eq!(d.acks, [ARM, ARM]);
    }

    fn page(words: &mut [u32; 8], lane: Lane) -> HostPage {
        unsafe { HostPage::new(words.as_mut_ptr() as usize, lane) }
    }

    fn event(words: &mut [u32; 8], d: &mut Dev) -> EventPage {
        d.page = words.as_mut_ptr();
        EventPage { page: page(words, Lane::Through), base: BASE, lanes: Lanes::STRAIGHT, wait: WAIT }
    }

    #[test]
    fn the_deactivate_event_is_the_bit_and_the_code_and_both_are_cleared() {
        let mut words = [0u32; 8];
        let mut d = Dev::new();
        let e = event(&mut words, &mut d);
        // two polls see nothing; on the third the pipe has stored the record and raised the bit
        d.status.extend([0, 0, GE]);
        d.on_read = Some((1, 0, 0x101));
        assert!(e.wait_event(&mut d, 0x101));
        assert_eq!(words[0], 0, "the record is cleared so it is not read twice");
        assert_eq!(d.acks, [GE]);
    }

    #[test]
    fn another_event_is_consumed_and_the_wait_goes_on() {
        let mut words = [0u32; 8];
        let mut d = Dev::new();
        words[0] = 0x100;
        let e = event(&mut words, &mut d);
        d.status.extend([GE, GE]);
        d.on_read = Some((1, 0, 0x101));
        assert!(e.wait_event(&mut d, 0x101));
        assert_eq!(d.acks, [GE, GE], "the select-feedback event was acknowledged too");
    }

    #[test]
    fn an_event_that_never_comes_runs_the_wait_out() {
        let mut words = [0u32; 8];
        let mut d = Dev::new();
        let e = event(&mut words, &mut d);
        assert!(!e.wait_event(&mut d, 0x101));
        assert!(d.acks.is_empty());
    }

    #[test]
    fn the_retrace_tag_wait_ends_when_the_register_reaches_it() {
        let mut d = Dev::new();
        d.seqid = 3;
        assert!(!wait_seqid(&mut d, BASE, &Lanes::STRAIGHT, 4, WAIT));
        d.seqid = 4;
        assert!(wait_seqid(&mut d, BASE, &Lanes::STRAIGHT, 4, WAIT));
        assert!(wait_seqid(&mut d, BASE, &Lanes::STRAIGHT, 0, WAIT));
    }

    #[test]
    fn the_reply_wait_returns_the_first_word_once_it_is_non_zero() {
        let mut words = [0u32; 8];
        let mut d = Dev::new();
        assert_eq!(wait_reply(&mut d, &page(&mut words, Lane::Through), WAIT), None);
        words[0] = 0x1de;
        assert_eq!(wait_reply(&mut d, &page(&mut words, Lane::Through), WAIT), Some(0x1de));
    }

    #[test]
    fn a_reversed_lane_reads_and_writes_words_byte_swapped_and_xor4_mirrors_the_index() {
        let mut words = [0u32; 8];
        let p = page(&mut words, Lane::Reversed);
        p.set(1, 0x1122_3344);
        assert_eq!(words[1], 0x4433_2211);
        assert_eq!(p.word(1), 0x1122_3344);
        let q = page(&mut words, Lane::Xor4);
        q.set(2, 7);
        assert_eq!(words[3], 7);
        assert_eq!(q.word(2), 7);
        p.clear(8);
        assert_eq!(words, [0; 8]);
    }
}
