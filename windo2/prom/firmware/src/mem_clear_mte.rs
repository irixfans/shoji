//! Clearing RAM with CRIME's memory transfer engine, 128 KB at a time: map the window into
//! the engine's page table, wait for queue room, program the range and start the fill.

use crate::mem_clear_mte_regs::*;

const WINDOW: u32 = 0x2_0000;
/// Engine page-table slots start this far into its table; slot n is at +8n.
#[cfg(target_arch = "mips")]
const SLOT_OFFSET: u32 = 0x700;
const MASK_ALL_ONES: u32 = u32::MAX;
const COMMAND_FILL: u32 = 0x11;
/// Command-queue depth, and how many slots the status word reports in use (bits 24:18).
const QUEUE_SLOTS: u32 = 64;
/// Slots a window's destination and fill registers take.
const REGISTER_WRITES: u32 = 5;

/// What the clear loop needs of the machine, so host tests can record its requests.
pub trait Engine {
    fn crime_revision(&mut self) -> u32;
    fn status(&mut self) -> u32;
    /// A doubleword page-table entry `hi:lo` in slot `slot`.
    fn page_entry(&mut self, slot: u32, hi: u32, lo: u32);
    fn write(&mut self, reg: u32, v: u32);
    fn delay_us(&mut self, us: u32);
}

/// Free command-queue slots; wraps when the status word reports more than the queue holds.
fn free_slots(status: u32) -> u32 {
    QUEUE_SLOTS.wrapping_sub((status >> 18) & 0x7f)
}

/// Poll the status word, 1 us apart, until `slots` command slots are free.
pub fn mte_wait_fifo_room<E: Engine>(e: &mut E, slots: u32) {
    while free_slots(e.status()) < slots {
        e.delay_us(1);
    }
}

/// Map up to `WINDOW` bytes at `addr` into the engine's page table, two pages to an entry from
/// an even page. `mapped` gets the bytes covered (4 KB less from an odd page); the result is the slot mask.
pub fn mte_window_split<E: Engine>(e: &mut E, addr: u32, len: u32, mapped: &mut u32) -> u32 {
    let end = addr.wrapping_add(len).wrapping_sub(1);
    let mut first = addr >> 12;
    let mut last = end >> 12;
    let mut slots = 0;
    *mapped = 0;
    if first & 1 != 0 {
        first -= 1;
        *mapped = 0u32.wrapping_sub(0x1000);
    }
    if end.wrapping_sub(first << 12) >= WINDOW {
        last = (first << 12).wrapping_add(0x1_ffff) >> 12;
    }
    mte_wait_fifo_room(e, last.wrapping_sub(first) >> 1);
    while first <= last {
        let slot = (first & 0x1f) >> 1;
        // The entry's upper word is all ones and its lower holds the odd page of the pair.
        e.page_entry(slot, u32::MAX, 1 << 31 | first.wrapping_add(1));
        *mapped = mapped.wrapping_add(0x2000);
        slots |= 1 << slot;
        first = first.wrapping_add(2);
    }
    slots
}

/// Clear `len` bytes from `start`, a full-window address, one window at a time.
/// Does nothing on CRIME revision 0.
pub fn clear_with<E: Engine>(e: &mut E, mut start: u32, mut len: u32) {
    if (e.crime_revision() as i32) <= 0 || len == 0 {
        return;
    }
    while len != 0 {
        let want = if len < WINDOW + 1 { len } else { WINDOW };
        let mut mapped = 0;
        mte_window_split(e, start, want, &mut mapped);
        let chunk = (want as i32).min(mapped as i32) as u32;
        mte_wait_fifo_room(e, REGISTER_WRITES);
        e.write(MTE_DST_START, start);
        let next = start.wrapping_add(chunk);
        e.write(MTE_DST_END, next.wrapping_sub(1));
        len = len.wrapping_sub(chunk);
        e.write(MTE_FILL_VALUE, 0);
        e.write(MTE_BYTE_MASK, MASK_ALL_ONES);
        e.write(MTE_COMMAND, COMMAND_FILL);
        mte_empty_stub_with(e);
        start = next;
    }
}

/// SGI's routine behind the stock name `mte_empty_stub`: it reads the status word once. Its
/// idle-wait loop is dead, the loop test cannot fail.
fn mte_empty_stub_with<E: Engine>(e: &mut E) {
    e.status();
}

/// The bytes the engine still has queued: 0 while it reports a transfer in flight (status
/// bit 25), else 768 plus 256 for each queue slot in use.
pub fn pending_bytes<E: Engine>(e: &mut E, busy: bool) -> u32 {
    if busy {
        return (1 << 24) - 1;
    }
    let status = e.status();
    if status & (1 << 25) != 0 {
        0
    } else {
        (((status >> 18) & 0x7f) << 8) + 768
    }
}

#[cfg(target_arch = "mips")]
struct Crime;

#[cfg(target_arch = "mips")]
impl Engine for Crime {
    fn crime_revision(&mut self) -> u32 {
        crate::hw_primitives::crime_revision()
    }
    fn status(&mut self) -> u32 {
        crate::hw::r32(MTE_STATUS)
    }
    fn page_entry(&mut self, slot: u32, hi: u32, lo: u32) {
        crate::hw_primitives::write64_join(hi, lo, MTE_TLB + SLOT_OFFSET + slot * 8);
    }
    fn write(&mut self, reg: u32, v: u32) {
        crate::hw::w32(reg, v);
    }
    fn delay_us(&mut self, us: u32) {
        crate::hw_primitives::delay_us(us);
    }
}

/// Clear `len` bytes of RAM from the full-window address `start`.
#[cfg(target_arch = "mips")]
pub fn clear_memory_mte(start: u32, len: u32) {
    clear_with(&mut Crime, start, len);
}

#[cfg(target_arch = "mips")]
pub fn mte_pending_bytes() -> u32 {
    pending_bytes(&mut Crime, mte_not_busy_stub(MTE_BASE) != 0)
}

/// Read the status word once; SGI's wait for an idle engine is unreachable.
#[cfg(target_arch = "mips")]
pub fn mte_empty_stub() {
    mte_empty_stub_with(&mut Crime);
}

/// The engine-ready check; the base address is not used.
#[cfg(target_arch = "mips")]
pub fn mte_not_busy_stub(_base: u32) -> u32 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Clone, Copy)]
    enum Op {
        Rev,
        Status,
        Entry(u32, u32, u32),
        Write(u32, u32),
        Delay(u32),
    }

    /// Records every request; `statuses` are returned in turn, then `idle`.
    struct Rec {
        ops: Vec<Op>,
        statuses: Vec<u32>,
        idle: u32,
        revision: u32,
    }

    impl Rec {
        fn new() -> Self {
            Rec { ops: vec![], statuses: vec![], idle: 0, revision: 0xa }
        }
    }

    impl Engine for Rec {
        fn crime_revision(&mut self) -> u32 {
            self.ops.push(Op::Rev);
            self.revision
        }
        fn status(&mut self) -> u32 {
            self.ops.push(Op::Status);
            if self.statuses.is_empty() { self.idle } else { self.statuses.remove(0) }
        }
        fn page_entry(&mut self, slot: u32, hi: u32, lo: u32) {
            self.ops.push(Op::Entry(slot, hi, lo));
        }
        fn write(&mut self, reg: u32, v: u32) {
            self.ops.push(Op::Write(reg, v));
        }
        fn delay_us(&mut self, us: u32) {
            self.ops.push(Op::Delay(us));
        }
    }

    /// The stock trace's first two windows from 0x41400000 (the capture's first status read
    /// shows a free queue; ours returns 0 for the same).
    #[test]
    fn first_windows_match_the_stock_trace() {
        let mut e = Rec::new();
        clear_with(&mut e, 0x4140_0000, 0x4_0000);
        let mut want = vec![Op::Rev];
        for w in 0..2u32 {
            let base = 0x4140_0000 + w * 0x2_0000;
            want.push(Op::Status);
            for slot in 0..16 {
                want.push(Op::Entry(slot, 0xffff_ffff, 0x8000_0000 | ((base >> 12) + 2 * slot + 1)));
            }
            want.extend([
                Op::Status,
                Op::Write(MTE_DST_START, base),
                Op::Write(MTE_DST_END, base + 0x1_ffff),
                Op::Write(MTE_FILL_VALUE, 0),
                Op::Write(MTE_BYTE_MASK, 0xffff_ffff),
                Op::Write(MTE_COMMAND, 0x11),
                Op::Status,
            ]);
        }
        assert_eq!(e.ops, want);
    }

    #[test]
    fn revision_zero_and_empty_length_do_nothing_but_read_the_id() {
        let mut e = Rec::new();
        e.revision = 0;
        clear_with(&mut e, 0x4140_0000, 0x1000);
        assert_eq!(e.ops, [Op::Rev]);
        let mut e = Rec::new();
        clear_with(&mut e, 0x4140_0000, 0);
        assert_eq!(e.ops, [Op::Rev]);
    }

    #[test]
    fn a_short_tail_is_cleared_in_one_window() {
        let mut e = Rec::new();
        clear_with(&mut e, 0x4140_0000, 0x3000);
        let ends: Vec<_> = e.ops.iter().filter_map(|o| match o {
            Op::Write(r, v) if *r == MTE_DST_END => Some(*v),
            _ => None,
        }).collect();
        assert_eq!(ends, [0x4140_2fff]);
        // Two pages map as one entry; the third page needs a second.
        assert_eq!(e.ops.iter().filter(|o| matches!(o, Op::Entry(..))).count(), 2);
    }

    #[test]
    fn an_odd_start_page_is_mapped_from_the_even_page_before() {
        let mut e = Rec::new();
        let mut mapped = 0;
        let slots = mte_window_split(&mut e, 0x4140_1000, 0x2000, &mut mapped);
        // Pages 0x41401..0x41402 take entries for pairs starting 0x41400 and 0x41402.
        assert_eq!(slots, 0b11);
        assert_eq!(mapped, 0x3000);
    }

    #[test]
    fn full_queue_is_waited_out_one_microsecond_at_a_time() {
        let mut e = Rec::new();
        // 60 slots in use leaves 4: short of the 5 the registers need, then free.
        e.statuses = vec![0, 60 << 18];
        mte_wait_fifo_room(&mut e, 0);
        e.ops.clear();
        e.statuses = vec![60 << 18, 0];
        mte_wait_fifo_room(&mut e, 5);
        assert_eq!(e.ops, [Op::Status, Op::Delay(1), Op::Status]);
    }

    #[test]
    fn pending_bytes_counts_queue_slots_or_zero_when_busy() {
        let mut e = Rec::new();
        e.idle = 3 << 18;
        assert_eq!(pending_bytes(&mut e, false), 3 * 256 + 768);
        e.idle = (3 << 18) | (1 << 25);
        assert_eq!(pending_bytes(&mut e, false), 0);
        assert_eq!(pending_bytes(&mut e, true), 0x00ff_ffff);
    }

    fn token(op: &Op) -> String {
        match *op {
            Op::Rev => "rev".into(),
            Op::Status => "st".into(),
            Op::Entry(slot, hi, lo) => format!("e{slot}:{hi:x}:{lo:x}"),
            Op::Write(reg, v) => format!("w{:x}={v:x}", reg & 0xffff),
            Op::Delay(_) => "d".into(),
        }
    }

    /// Replay cases recorded from SGI's routine under an emulator with a logging bus: each case
    /// line is the start, length, scripted status words and CRIME ID, then its requests.
    #[test]
    fn replays_the_stock_routine() {
        let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
        let mut lines = include_str!("../tests/mte_stock.txt").lines();
        let mut cases = 0;
        while let Some(head) = lines.next() {
            let w: Vec<&str> = head.split_whitespace().collect();
            assert_eq!(w[0], "case");
            let mut e = Rec::new();
            e.statuses = if w[3] == "-" { vec![] } else { w[3].split(',').map(hex).collect() };
            e.revision = hex(w[4]) & 0xf;
            clear_with(&mut e, hex(w[1]), hex(w[2]));
            let got: Vec<String> = e.ops.iter().map(token).collect();
            assert_eq!(got.join(" "), lines.next().unwrap(), "{head}");
            cases += 1;
        }
        assert!(cases >= 10);
    }
}
