//! INT3 (Indy) interrupt controller: sources, vectors, IRQLs and the demultiplexers behind CPU
//! lines IP2 and IP3 (design 4.2). Registers are 8 bits: every access is a byte access.
//!
//! Vectors: `0x20 + bit` for local 0, `0x28 + bit` for local 1, `0x30 + bit` for mappable
//! status. The ARC (level, vector) pair of a device node selects them: level 0, 1, 2.

use crate::hw::Hw;
use crate::ioc::Board;

const L0_STAT: u32 = 0x00;
const L0_MASK: u32 = 0x04;
const L1_STAT: u32 = 0x08;
const L1_MASK: u32 = 0x0c;
const MAP_STAT: u32 = 0x10;
const MAP_MASK0: u32 = 0x14;
const MAP_MASK1: u32 = 0x18;
const MAP_POL: u32 = 0x1c;
const TIMER_CLEAR: u32 = 0x20;

pub const VEC_LOCAL0: u8 = 0x20;
pub const VEC_LOCAL1: u8 = 0x28;
pub const VEC_MAP: u8 = 0x30;

/// Local 0 bit 7 summarises the mappable inputs (MAP_INT0).
const L0_MAP: u8 = 0x80;

pub const IRQL_LOCAL0: u8 = 3;
pub const IRQL_LOCAL1: u8 = 4;
pub const IRQL_MAP: u8 = 3;

/// The sources a driver may enable, as (vector, IRQL). Everything else stays masked.
pub const ENABLED: [(u8, u8); 7] = [
    (VEC_LOCAL0 + 1, IRQL_LOCAL0), // WD33C93A channel 0
    (VEC_LOCAL0 + 2, IRQL_LOCAL0), // WD33C93A channel 1 (Indigo2)
    (VEC_LOCAL0 + 3, IRQL_LOCAL0), // Seeq Ethernet
    (VEC_LOCAL1 + 1, IRQL_LOCAL1), // panel
    (VEC_LOCAL1 + 5, IRQL_LOCAL1), // AC fail
    (VEC_MAP + 4, IRQL_MAP),       // keyboard and mouse
    (VEC_MAP + 5, IRQL_MAP),       // serial
];

pub fn irql_of_vector(v: u8) -> Option<u8> {
    ENABLED.iter().find(|&&(x, _)| x == v).map(|&(_, i)| i)
}

/// `HalGetInterruptVector` for `Internal`: ARC level 0, 1 or 2 and the device's bit.
pub fn from_arc(level: u32, bit: u32) -> Option<(u8, u8)> {
    if bit > 7 {
        return None;
    }
    let base = match level {
        0 => VEC_LOCAL0,
        1 => VEC_LOCAL1,
        2 => VEC_MAP,
        _ => return None,
    };
    let v = base + bit as u8;
    irql_of_vector(v).map(|i| (v, i))
}

/// What the HAL has enabled, mirrored so the demultiplexer never serves a masked bit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enables {
    pub local0: u8,
    pub local1: u8,
    pub map0: u8,
}

impl Enables {
    /// Whether `vector` is one the HAL has enabled.
    pub fn is_enabled(&self, vector: u8) -> bool {
        match vector {
            v if v >= VEC_MAP => self.map0 >> (v - VEC_MAP) & 1 != 0,
            v if v >= VEC_LOCAL1 => self.local1 >> (v - VEC_LOCAL1) & 1 != 0,
            v => self.local0 >> (v - VEC_LOCAL0) & 1 != 0,
        }
    }
}

pub struct Int3 {
    base: u32,
}

impl Int3 {
    pub fn new(board: Board) -> Int3 {
        Int3 { base: board.int_base() }
    }

    fn r<H: Hw>(&self, h: &mut H, off: u32) -> u8 {
        h.read8(self.base + off)
    }

    fn w<H: Hw>(&self, h: &mut H, off: u32, v: u8) {
        h.write8(self.base + off, v);
    }

    /// Everything masked, mappable inputs active low (the reset polarity), timer interrupts cleared.
    pub fn quiesce<H: Hw>(&self, h: &mut H) -> Enables {
        self.w(h, L0_MASK, 0);
        self.w(h, L1_MASK, 0);
        self.w(h, MAP_MASK0, 0);
        self.w(h, MAP_MASK1, 0);
        self.w(h, MAP_POL, 0);
        self.w(h, TIMER_CLEAR, 3);
        // a write that must land is followed by a read of the same device (HPC3 2.3.1.1)
        let _ = self.r(h, L0_MASK);
        Enables::default()
    }

    /// IP4 and IP5: which of the two 8254 timers' interrupts are latched (bit 0, bit 1).
    pub fn timers_pending<H: Hw>(&self, h: &mut H) -> u8 {
        self.r(h, MAP_STAT) & 3
    }

    /// Clears the latched 8254 interrupts in `bits`; the write must land before the line is re-read.
    pub fn clear_timers<H: Hw>(&self, h: &mut H, bits: u8) {
        self.w(h, TIMER_CLEAR, bits & 3);
        let _ = self.r(h, MAP_STAT);
    }

    /// Enables `vector`; false if it is not one the HAL permits.
    pub fn enable<H: Hw>(&self, h: &mut H, e: &mut Enables, vector: u8) -> bool {
        if irql_of_vector(vector).is_none() {
            return false;
        }
        if vector >= VEC_MAP {
            e.map0 |= 1 << (vector - VEC_MAP);
            e.local0 |= L0_MAP;
            self.w(h, MAP_MASK0, e.map0);
            self.w(h, L0_MASK, e.local0);
        } else if vector >= VEC_LOCAL1 {
            e.local1 |= 1 << (vector - VEC_LOCAL1);
            self.w(h, L1_MASK, e.local1);
        } else {
            e.local0 |= 1 << (vector - VEC_LOCAL0);
            self.w(h, L0_MASK, e.local0);
        }
        true
    }

    pub fn disable<H: Hw>(&self, h: &mut H, e: &mut Enables, vector: u8) {
        if irql_of_vector(vector).is_none() {
            return;
        }
        if vector >= VEC_MAP {
            e.map0 &= !(1 << (vector - VEC_MAP));
            if e.map0 == 0 {
                e.local0 &= !L0_MAP;
            }
            self.w(h, MAP_MASK0, e.map0);
            self.w(h, L0_MASK, e.local0);
        } else if vector >= VEC_LOCAL1 {
            e.local1 &= !(1 << (vector - VEC_LOCAL1));
            self.w(h, L1_MASK, e.local1);
        } else {
            e.local0 &= !(1 << (vector - VEC_LOCAL0));
            self.w(h, L0_MASK, e.local0);
        }
    }

    /// IP2: the vector to serve. `None` is a mappable summary with nothing behind it.
    pub fn local0_vector<H: Hw>(&self, h: &mut H, e: &Enables) -> Option<u8> {
        let st = self.r(h, L0_STAT) & e.local0;
        // The INT2 FIFO-full interrupt can fire without latching its status bit, so an empty
        // local 0 dispatch counts as bit 0 (software expectation: Linux). It is never enabled.
        let bit = highest(st).unwrap_or(0);
        if bit == 7 {
            let m = self.r(h, MAP_STAT) & e.map0;
            return highest(m).map(|b| VEC_MAP + b);
        }
        Some(VEC_LOCAL0 + bit)
    }

    /// IP3.
    pub fn local1_vector<H: Hw>(&self, h: &mut H, e: &Enables) -> Option<u8> {
        highest(self.r(h, L1_STAT) & e.local1).map(|b| VEC_LOCAL1 + b)
    }
}

fn highest(v: u8) -> Option<u8> {
    if v == 0 {
        None
    } else {
        Some(7 - v.leading_zeros() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::INT3;
    use crate::rec::{Op, Recorder};

    const L0_STAT: u32 = INT3;
    const L0_MASK: u32 = INT3 + 4;
    const L1_STAT: u32 = INT3 + 8;
    const MAP_STAT: u32 = INT3 + 0x10;
    const MAP_MASK0: u32 = INT3 + 0x14;

    fn indy() -> Int3 {
        Int3::new(Board::Indy)
    }

    #[test]
    fn quiesce_masks_everything_by_byte_and_clears_both_timer_interrupts() {
        let mut r = Recorder::new();
        let e = indy().quiesce(&mut r);
        assert_eq!(e, Enables::default());
        let w = r.writes8();
        assert!(w.contains(&(L0_MASK, 0)) && w.contains(&(INT3 + 0x0c, 0)) && w.contains(&(MAP_MASK0, 0)));
        assert!(w.contains(&(INT3 + 0x20, 3)));
        // the last write is followed by a read of the same device
        assert!(matches!(r.ops.last(), Some(Op::Read8(a, _)) if *a == L0_MASK));
    }

    #[test]
    fn local0_serves_the_highest_enabled_bit_and_ignores_masked_ones() {
        let mut r = Recorder::new();
        let e = Enables { local0: 0b0000_0110, ..Default::default() };
        r.set(8, L0_STAT, 0b0001_1110);
        assert_eq!(indy().local0_vector(&mut r, &e), Some(0x22));
        // the status is read by byte: the word at that address is never touched
        assert!(r.ops.iter().all(|o| !matches!(o, Op::Read32(..))));
    }

    #[test]
    fn an_empty_local0_dispatch_counts_as_bit_0() {
        let mut r = Recorder::new();
        assert_eq!(indy().local0_vector(&mut r, &Enables::default()), Some(0x20));
    }

    #[test]
    fn local0_bit_7_leads_to_the_mappable_status() {
        let mut r = Recorder::new();
        let e = Enables { local0: 0x80, map0: 0x30, ..Default::default() };
        r.set(8, L0_STAT, 0x80);
        r.set(8, MAP_STAT, 0x10);
        assert_eq!(indy().local0_vector(&mut r, &e), Some(0x34));
        r.set(8, MAP_STAT, 0x30);
        assert_eq!(indy().local0_vector(&mut r, &e), Some(0x35));
        // a mappable summary with nothing enabled behind it serves nothing
        r.set(8, MAP_STAT, 0x40);
        assert_eq!(indy().local0_vector(&mut r, &e), None);
    }

    #[test]
    fn a_vector_is_enabled_only_in_its_own_group() {
        let e = Enables { local0: 0b10, local1: 0b0010_0000, map0: 0x10 };
        assert!([0x21, 0x2d, 0x34].iter().all(|&v| e.is_enabled(v)));
        assert!([0x20, 0x22, 0x29, 0x2c, 0x35, 0x31].iter().all(|&v| !e.is_enabled(v)));
    }

    #[test]
    fn timer_interrupts_are_read_and_cleared_by_byte() {
        let mut r = Recorder::new();
        r.set(8, MAP_STAT, 0b0011_0010);
        assert_eq!(indy().timers_pending(&mut r), 0b10);
        indy().clear_timers(&mut r, 0b10);
        assert!(r.writes8().contains(&(INT3 + 0x20, 0b10)));
        assert!(r.ops.iter().all(|o| !matches!(o, Op::Read32(..) | Op::Write32(..))));
    }

    #[test]
    fn local1_serves_panel_and_ac_fail_only_when_enabled() {
        let mut r = Recorder::new();
        r.set(8, L1_STAT, 0b0010_0010);
        let e = Enables { local1: 0b0000_0010, ..Default::default() };
        assert_eq!(indy().local1_vector(&mut r, &e), Some(0x29));
        let e = Enables { local1: 0b0010_0010, ..Default::default() };
        assert_eq!(indy().local1_vector(&mut r, &e), Some(0x2d));
        assert_eq!(indy().local1_vector(&mut r, &Enables::default()), None);
    }

    #[test]
    fn enabling_a_mappable_source_also_enables_the_local0_summary_until_the_last_is_gone() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        let i = indy();
        assert!(i.enable(&mut r, &mut e, 0x34));
        assert!(i.enable(&mut r, &mut e, 0x35));
        assert_eq!((e.map0, e.local0), (0x30, 0x80));
        i.disable(&mut r, &mut e, 0x34);
        assert_eq!((e.map0, e.local0), (0x20, 0x80));
        i.disable(&mut r, &mut e, 0x35);
        assert_eq!((e.map0, e.local0), (0, 0));
        assert_eq!(r.writes8().last(), Some(&(L0_MASK, 0)));
    }

    #[test]
    fn sources_the_hal_does_not_permit_stay_masked() {
        let mut r = Recorder::new();
        let mut e = Enables::default();
        for v in [0x20u8, 0x24, 0x27, 0x2c, 0x2f, 0x33, 0x36, 0x37, 0x40] {
            assert!(!indy().enable(&mut r, &mut e, v), "{v:#x}");
        }
        assert!(r.ops.is_empty());
    }

    #[test]
    fn arc_level_and_vector_select_the_hal_vector_and_irql() {
        assert_eq!(from_arc(0, 1), Some((0x21, 3)));
        assert_eq!(from_arc(0, 2), Some((0x22, 3)));
        assert_eq!(from_arc(1, 1), Some((0x29, 4)));
        assert_eq!(from_arc(2, 4), Some((0x34, 3)));
        assert_eq!(from_arc(2, 5), Some((0x35, 3)));
        assert_eq!(from_arc(3, 1), None);
        assert_eq!(from_arc(0, 6), None);
    }

    #[test]
    fn irqls_never_decrease_with_the_cpu_line() {
        // IP2 serves local 0 and the mappable group at 3; IP3 serves local 1 at 4
        for &(v, irql) in ENABLED.iter() {
            let line_irql = if (0x28..0x30).contains(&v) { 4 } else { 3 };
            assert_eq!(irql, line_irql, "{v:#x}");
        }
    }
}
