//! The take-back: the accounting in the STOP block's tail, what a bug check at any store leaves, and what the miniport sends.
use crate::attach::Pipe;
use crate::gdi::Chip;
use crate::lanes::Lanes;
use crate::stop::{self, take_back, Lost, Recovery, ACCT_WORDS};
use crate::tokens::{self as tk, Mode};
use crate::wire::{owed_fits, XFramer};
use crate::xg::{self, hip};
use cmd_core::{Accounting, Error, Framer, Stall};
use gdi_core::stopblock::{self as sb, StopBlock};
use gdi_core::{Chip as _, Mirror, Rect};
use kona_defs::hip::host_gfifo_level;
use mmio::rec::Recorder;
use mmio::{Io, Lane};
use std::boxed::Box;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::vec::Vec;

const BASE: u64 = 0x2000_b000_000;
const CMD: u64 = BASE + xg::CMD_PAGE;
const LEVEL: u64 = BASE + hip(host_gfifo_level::OFFSET);

/// The block as the miniport keeps it: 8-aligned, so the accounting can sit in its tail.
#[derive(Clone, Copy)]
#[repr(align(8))]
struct Block(StopBlock);

fn pipe(lane: Lane) -> Pipe {
    Pipe { base: BASE, lanes: Lanes { lane, sys_end: true }, revision: 0, map_entries: 0 }
}

/// A bus that stops dead at the nth command-page store, as a bug check does: that store never lands.
struct Bus {
    rec: Recorder,
    stores_left: Option<u32>,
}

struct Frozen;

impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.rec.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if pa == CMD {
            if let Some(n) = &mut self.stores_left {
                if *n == 0 {
                    resume_unwind(Box::new(Frozen));
                }
                *n -= 1;
            }
        }
        self.rec.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {}
}

impl Stall for Bus {
    fn stall_us(&mut self, _us: u32) {}
}

fn bus(stores_left: Option<u32>) -> Bus {
    Bus { rec: Recorder::new(), stores_left }
}

fn cmd_words(b: &Bus) -> Vec<u32> {
    b.rec.io_writes().into_iter().filter(|w| w.0 == CMD).map(|w| w.2 as u32).collect()
}

/// Whether the stream ends on a command boundary under the wire table.
fn whole(stream: &[u32], pixels: u32) -> bool {
    let mut i = 0;
    while i < stream.len() {
        let n = XFramer { pixels }.len(stream[i]) as usize;
        if n == 0 || i + n > stream.len() {
            return false;
        }
        i += n;
    }
    true
}

fn mirror(buf: &[u8], w: i32, h: i32) -> Mirror {
    // SAFETY: `buf` holds `h` rows of `w` 32-bit pixels and outlives the mirror
    unsafe { Mirror::new(buf.as_ptr(), w as isize * 4, w, h, 4) }
}

fn attached(c: &mut Block, stores_left: Option<u32>) -> Chip<Bus> {
    c.0 = StopBlock::new(1);
    // SAFETY: the block outlives the chip in every test
    unsafe { Chip::new(bus(stores_left), &pipe(Lane::Through), Mode::Rgb24, 1280, 1024).with_stop(&mut c.0) }
}

/// A block whose display driver published `a` and is drawing.
fn published(a: Accounting) -> Block {
    let mut b = Block(StopBlock::new(1));
    b.0.state = sb::STATE_ALIVE;
    b.0.tail_len = ACCT_WORDS as u32;
    b.0.tail[..ACCT_WORDS].copy_from_slice(&stop::pack(&a));
    b
}

#[test]
fn the_tail_words_are_the_accountings_memory() {
    let a = Accounting { sent: 0x1_2345_6789, first: 0x139, owed: 77, burst_open: 1, dead: 0 };
    assert_eq!(stop::unpack(&stop::pack(&a)), a);
    // SAFETY: Accounting is repr(C) words and a u64
    let mem: [u32; ACCT_WORDS] = unsafe { core::mem::transmute(a) };
    assert_eq!(mem, stop::pack(&a));
}

#[test]
fn only_a_command_the_table_knows_can_owe() {
    assert!(owed_fits(tk::LOADPOS, 4) && !owed_fits(tk::LOADPOS, 5));
    assert!(owed_fits(tk::PIX_WRITE, 1_000_000), "a pixel write owes what its pixels left");
    assert!(!owed_fits(0x1ff, 1) && !owed_fits(0, 1));
    assert!(owed_fits(0x1ff, 0), "nothing owed fits any word");
}

/// Cuts the call at each chosen store with a block attached, then takes the pipe back from the block alone: the stream
/// ends on a command boundary, with the words sent and then exactly the owed zeros.
fn cut_and_take_back(pixels: u32, cuts: &[u32], call: &dyn Fn(&mut Chip<Bus>)) {
    let mut whole_block = Block(StopBlock::new(1));
    let mut full = attached(&mut whole_block, None);
    call(&mut full);
    let want = cmd_words(&full.io);
    assert!(whole(&want, pixels));
    for &n in cuts.iter().filter(|&&n| (n as usize) < want.len()) {
        let mut blk = Block(StopBlock::new(1));
        let mut c = attached(&mut blk, Some(n));
        let r = catch_unwind(AssertUnwindSafe(|| call(&mut c)));
        assert!(r.is_err() && r.unwrap_err().is::<Frozen>(), "cut {n}");
        let owed = c.accounting().owed;
        let mut b = bus(None);
        let got = take_back(&mut b, &pipe(Lane::Through), &mut blk.0, 1000).unwrap();
        assert_eq!(got, if owed == 0 { Recovery::Closed } else { Recovery::Padded(owed) }, "cut {n}");
        let sent = cmd_words(&c.io);
        assert_eq!(sent, want[..n as usize], "cut {n}");
        assert_eq!(cmd_words(&b).len() as u32, owed, "cut {n}");
        assert!(cmd_words(&b).iter().all(|&w| w == 0), "cut {n}");
        let all: Vec<u32> = sent.into_iter().chain(cmd_words(&b)).collect();
        assert!(whole(&all, pixels), "cut {n} leaves a partial command");
        assert_eq!((blk.0.state, blk.0.takeovers), (sb::STATE_TAKEN_BACK, 1), "cut {n}");
        assert_eq!(stop::published(&blk.0).map(|a| (a.owed, a.burst_open, a.dead)), Some((0, 0, 1)), "cut {n}");
    }
}

#[test]
fn a_bug_check_inside_a_fill_is_padded_from_the_block() {
    let all: Vec<u32> = (1..25).collect();
    cut_and_take_back(0, &all, &|c| {
        c.fill(Rect::new(3, 4, 9, 9), 0x12_3456);
    });
}

#[test]
fn a_bug_check_inside_an_image_write_is_padded_across_its_bursts() {
    let buf = std::vec![0x55u8; 64 * 64 * 4];
    let cuts = [1, 3, 14, 22, 33, 34, 35, 36, 37, 1000, 1055, 1056, 1057, 2079, 2080, 2081, 4000, 4130, 4131, 4132];
    cut_and_take_back(4096, &cuts, &|c| c.push(&mirror(&buf, 64, 64), Rect::new(0, 0, 64, 64)));
}

/// With a STOP block the words are counted in its tail, not in the chip's own copy, so a reset must start from the tail's count.
#[test]
fn the_store_counter_restarts_from_the_count_in_the_stop_block() {
    let mut blk = Block(StopBlock::new(1));
    let mut c = attached(&mut blk, None);
    assert!(c.fill(Rect::new(0, 0, 9, 9), 1));
    let first = c.bus().0;
    assert!(first > 0);
    c.bus_reset();
    assert_eq!(c.bus().0, 0);
    assert!(c.fill(Rect::new(0, 0, 9, 9), 1));
    let second = c.bus().0;
    assert!(second > 0 && second <= first, "{second} words after the reset, {first} for the first fill alone");
}

/// A hard error leaves win32k running, so its caret blink or a repaint reaches the display driver after the HAL drew the STOP screen.
#[test]
fn a_display_driver_taken_back_draws_nothing_over_the_stop_screen() {
    let mut blk = Block(StopBlock::new(1));
    let mut c = attached(&mut blk, None);
    assert!(c.fill(Rect::new(94, 122, 102, 125), 0));
    take_back(&mut bus(None), &pipe(Lane::Through), &mut blk.0, 1000).unwrap();
    let sent = cmd_words(&c.io).len();
    assert!(!c.fill(Rect::new(94, 122, 102, 125), 0));
    assert!(!c.privileged(0x1f8, &[0x103]));
    assert_eq!(cmd_words(&c.io).len(), sent);
}

#[test]
fn the_take_back_keeps_what_was_open_for_the_log() {
    let mut blk = Block(StopBlock::new(1));
    let mut c = attached(&mut blk, Some(30));
    let buf = std::vec![0u8; 16 * 16 * 4];
    let _ = catch_unwind(AssertUnwindSafe(|| c.push(&mirror(&buf, 16, 16), Rect::new(0, 0, 16, 16))));
    let a = c.accounting();
    take_back(&mut bus(None), &pipe(Lane::Through), &mut blk.0, 1000).unwrap();
    assert_eq!((blk.0.open_first, blk.0.open_owed, blk.0.open_burst, blk.0.open_sent), (a.first, a.owed, 1, a.sent as u32));
    assert_ne!(a.owed, 0);
}

#[test]
fn a_pipe_no_driver_drew_on_or_one_already_taken_back_is_left_alone() {
    let mut blk = Block(StopBlock::new(1));
    let mut b = bus(None);
    assert_eq!(take_back(&mut b, &pipe(Lane::Through), &mut blk.0, 1000), Ok(Recovery::NotStarted));
    assert!(b.rec.io_writes().is_empty());
    assert_eq!(blk.0.state, sb::STATE_UNSET);

    let mut blk = published(Accounting { sent: 9, first: tk::LOADPOS, owed: 2, burst_open: 1, dead: 0 });
    assert_eq!(take_back(&mut b, &pipe(Lane::Through), &mut blk.0, 1000), Ok(Recovery::Padded(2)));
    let writes = b.rec.io_writes().len();
    assert_eq!(take_back(&mut b, &pipe(Lane::Through), &mut blk.0, 1000), Ok(Recovery::Done));
    assert_eq!((b.rec.io_writes().len(), blk.0.takeovers), (writes, 1));
}

/// The mop-up packet in the order IRIX's kernel sends it: kick 0x30000, the token, kick 0x10000, the event, kick 0.
#[test]
fn a_lost_accounting_sends_the_mop_up_packet_under_each_lane_rule() {
    let lost = [
        (Block(StopBlock::new(1)), Lost::Unpublished),
        (published(Accounting { sent: 5, first: tk::LOADGC, owed: 3, burst_open: 1, dead: 1 }), Lost::Dead),
        (published(Accounting { sent: 5, first: tk::LOADPOS, owed: 9, burst_open: 1, dead: 0 }), Lost::Inconsistent),
        (published(Accounting { sent: 5, first: 0x1ff, owed: 1, burst_open: 1, dead: 0 }), Lost::Inconsistent),
    ];
    for lane in [Lane::Through, Lane::Reversed, Lane::Xor4] {
        for (mut blk, why) in lost {
            blk.0.state = sb::STATE_ALIVE;
            let mut b = bus(None);
            assert_eq!(take_back(&mut b, &pipe(lane), &mut blk.0, 1000), Ok(Recovery::MoppedUp(why)));
            let at = |off: u64, v: u32| (BASE + lane.addr(off, 4), 4u8, lane.wire32(v) as u64);
            let want = [at(xg::KICK, 0x30000), at(xg::CMD_PAGE, 0x1f8), at(xg::KICK, 0x10000), at(xg::CMD_PAGE, 0x103), at(xg::KICK, 0)];
            assert_eq!(b.rec.io_writes(), want, "{lane:?} {why:?}");
            assert_eq!((blk.0.state, blk.0.takeovers), (sb::STATE_TAKEN_BACK, 1));
            assert_eq!(stop::published(&blk.0).map(|a| (a.owed, a.dead)), Some((0, 1)));
        }
    }
    assert_eq!([xg::KICK_PRIV | xg::KICK_FORCE, xg::KICK_PRIV], [0x30000, 0x10000]);
}

#[test]
fn a_full_fifo_that_never_drains_fails_the_mop_up_and_sends_nothing() {
    // the level register holds at most 1023 words, so the command page has one word of room and the two words of the packet
    // never fit; a pad needs one word at a time and always finds it
    for a in [
        Accounting { sent: 5, first: tk::LOADGC, owed: 3, burst_open: 1, dead: 1 },
        Accounting { sent: 5, first: 0x1ff, owed: 3, burst_open: 1, dead: 0 },
    ] {
        let mut blk = published(a);
        let mut b = bus(None);
        b.rec.regs.insert(LEVEL, 1023 << 1);
        assert_eq!(take_back(&mut b, &pipe(Lane::Through), &mut blk.0, 100), Err(Error::Timeout));
        assert!(b.rec.io_writes().is_empty());
        assert_eq!((blk.0.state, blk.0.takeovers), (sb::STATE_DEAD, 0));
    }
}

#[test]
fn the_chip_keeps_its_count_in_the_block_and_the_next_chip_carries_on() {
    let mut blk = Block(StopBlock::new(1));
    let mut first = attached(&mut blk, None);
    assert_eq!((blk.0.state, blk.0.tail_len), (sb::STATE_ALIVE, ACCT_WORDS as u32));
    assert!(first.fill(Rect::new(0, 0, 10, 10), 1));
    let sent = stop::published(&blk.0).unwrap().sent;
    assert_eq!(sent, cmd_words(&first.io).len() as u64);

    // SAFETY: the block outlives the chip
    let mut next = unsafe { Chip::new(bus(None), &pipe(Lane::Through), Mode::Rgb24, 1280, 1024).with_stop(&mut blk.0) };
    assert_eq!((next.accounting().sent, gdi_core::Chip::bus(&next).0), (sent, 0));
    assert!(next.fill(Rect::new(0, 0, 10, 10), 1));
    assert_eq!(stop::published(&blk.0).unwrap().sent, next.accounting().sent);
    assert!(gdi_core::Chip::bus(&next).0 > 0);
}

#[test]
fn a_block_the_chip_cannot_use_is_left_alone() {
    let mk = || Chip::new(bus(None), &pipe(Lane::Through), Mode::Rgb24, 1280, 1024);
    // SAFETY: null and the other blocks are refused before any access
    unsafe {
        assert!(mk().with_stop(core::ptr::null_mut()).fill(Rect::new(0, 0, 2, 2), 0));
        let mut other = Block(StopBlock::new(1));
        other.0.version += 1;
        mk().with_stop(&mut other.0);
        assert_eq!((other.0.tail_len, other.0.state), (0, sb::STATE_UNSET));
        let mut words = [Block(StopBlock::new(1)), Block(StopBlock::new(1))];
        let odd = (words.as_mut_ptr() as *mut u8).add(4) as *mut StopBlock;
        mk().with_stop(odd);
        assert_eq!((words[0].0.tail_len, words[0].0.state), (0, sb::STATE_UNSET));
    }
}
