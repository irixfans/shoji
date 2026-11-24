//! INT3 (Indy) interrupt controller: sources, vectors, IRQLs and the demultiplexers behind CPU
//! lines IP2 and IP3 (design 4.2). Registers are 8 bits: every access is a byte access.
//!
//! Vectors: `0x20 + bit` for local 0, `0x28 + bit` for local 1, `0x30 + bit` for mappable
//! status. The ARC (level, vector) pair of a device node selects them: level 0, 1, 2.

use crate::ioc::Board;
use mmio::Io;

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

    fn r<H: Io>(&self, h: &mut H, off: u32) -> u8 {
        h.read8(self.base + off)
    }

    fn w<H: Io>(&self, h: &mut H, off: u32, v: u8) {
        h.write8(self.base + off, v);
    }

    /// Everything masked, mappable inputs active low (the reset polarity), timer interrupts cleared.
    pub fn quiesce<H: Io>(&self, h: &mut H) -> Enables {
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
    pub fn timers_pending<H: Io>(&self, h: &mut H) -> u8 {
        self.r(h, MAP_STAT) & 3
    }

    /// Clears the latched 8254 interrupts in `bits`; the write must land before the line is re-read.
    pub fn clear_timers<H: Io>(&self, h: &mut H, bits: u8) {
        self.w(h, TIMER_CLEAR, bits & 3);
        let _ = self.r(h, MAP_STAT);
    }

    /// Enables `vector`; false if it is not one the HAL permits.
    pub fn enable<H: Io>(&self, h: &mut H, e: &mut Enables, vector: u8) -> bool {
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

    pub fn disable<H: Io>(&self, h: &mut H, e: &mut Enables, vector: u8) {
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
    pub fn local0_vector<H: Io>(&self, h: &mut H, e: &Enables) -> Option<u8> {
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
    pub fn local1_vector<H: Io>(&self, h: &mut H, e: &Enables) -> Option<u8> {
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
