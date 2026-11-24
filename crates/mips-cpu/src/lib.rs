//! What a HAL asks of the CPU besides device registers: coprocessor 0 ([`Cp0`]), the CACHE
//! instruction ([`Cache`]), and the loops every HAL builds on them. [`r4000`] knows the R4000
//! class (R4400, R4600, R4700, R5000: Indy, Indigo2, O2); the Origins' R10000 family has no
//! decoding to do. [`wired`] owns the TLB entries a HAL keeps for itself.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod r4000;
pub mod wired;

/// CACHE operation codes (R4000 and R10000 manuals): the primary caches, and the secondary cache,
/// which on an R4000SC or R4400SC is the combined instruction and data cache (`_S`, named SD in
/// the R4000 manual). The R5000 has no secondary-cache operations; the R10000's secondary
/// cache has no instruction-side variants, so 0x02 and 0x12 are never issued.
pub mod cacheop {
    pub const INDEX_INVALIDATE_I: u8 = 0x00;
    pub const INDEX_WRITEBACK_INVALIDATE_D: u8 = 0x01;
    pub const INDEX_WRITEBACK_INVALIDATE_S: u8 = 0x03;
    /// R4600 family and R5000 only.
    pub const CREATE_DIRTY_EXCLUSIVE_D: u8 = 0x0d;
    pub const HIT_INVALIDATE_I: u8 = 0x10;
    pub const HIT_INVALIDATE_D: u8 = 0x11;
    pub const HIT_INVALIDATE_S: u8 = 0x13;
    pub const HIT_WRITEBACK_INVALIDATE_D: u8 = 0x15;
    pub const HIT_WRITEBACK_INVALIDATE_S: u8 = 0x17;
}

/// Status the HAL runs cache and TLB loops under: CU1 only, interrupts off.
pub const STATUS_QUIET: u32 = 0x2000_0000;

/// The coprocessor 0 registers every HAL reads or writes.
pub trait Cp0 {
    fn status(&mut self) -> u32;
    fn set_status(&mut self, v: u32);
    fn prid(&mut self) -> u32;
    fn wired(&mut self) -> u32;
    /// Writes Wired: entries below it are never chosen by `tlbwr`.
    fn set_wired(&mut self, v: u32);
    fn entry_hi(&mut self) -> u32;
    fn count(&mut self) -> u32;
    /// Writing Compare also clears a pending IP7.
    fn set_compare(&mut self, v: u32);
}

/// The CACHE instruction, by operation code ([`cacheop`]) and address.
pub trait Cache {
    fn cache(&mut self, op: u8, addr: u32);
}

/// A plain cached 32-bit store to RAM through a mapped or KSEG0 address, not a device register.
pub trait RamStore32 {
    fn ram_store32(&mut self, addr: u32, v: u32);
}

/// TLB writes with 64-bit EntryLo values and a PageMask, as the R10000 family has them: the I/O
/// attribute sits in bits 63:62, out of reach of `KeFillFixedEntryTb`'s 32-bit PTE.
pub trait Tlb64 {
    /// Writes one TLB entry (4 KiB pages, PageMask 0).
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u64, lo1: u64) {
        self.tlb_write_sized(index, hi, 0, lo0, lo1)
    }
    /// The same with a PageMask, for the R10000's larger pages.
    fn tlb_write_sized(&mut self, index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64);
}

/// Runs `f` with Status at [`STATUS_QUIET`] and puts the old value back.
pub fn quiet<C: Cp0, R>(c: &mut C, f: impl FnOnce(&mut C) -> R) -> R {
    let saved = c.status();
    c.set_status(STATUS_QUIET);
    let r = f(c);
    c.set_status(saved);
    r
}

/// One CACHE operation per `line` bytes of `len` bytes from `start`.
pub fn sweep<C: Cache>(c: &mut C, op: u8, start: u32, len: u32, line: u32) {
    let mut a = start;
    let end = start + len;
    while a < end {
        c.cache(op, a);
        a += line;
    }
}

/// A hit operation over the lines that hold `len` bytes at `va`.
pub fn hit_range<C: Cache>(c: &mut C, op: u8, va: u32, len: u32, line: u32) {
    let start = va & !(line - 1);
    let end = (va + len + line - 1) & !(line - 1);
    sweep(c, op, start, end - start, line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[derive(Default)]
    struct Fake {
        status: u32,
        wired: u32,
        ops: Vec<(u8, u32)>,
        sets: Vec<u32>,
        wireds: Vec<u32>,
    }
    impl Cp0 for Fake {
        fn status(&mut self) -> u32 {
            self.status
        }
        fn set_status(&mut self, v: u32) {
            self.status = v;
            self.sets.push(v);
        }
        fn prid(&mut self) -> u32 {
            0
        }
        fn wired(&mut self) -> u32 {
            self.wired
        }
        fn set_wired(&mut self, v: u32) {
            self.wired = v;
            self.wireds.push(v);
        }
        fn entry_hi(&mut self) -> u32 {
            0
        }
        fn count(&mut self) -> u32 {
            0
        }
        fn set_compare(&mut self, _: u32) {}
    }
    impl Cache for Fake {
        fn cache(&mut self, op: u8, addr: u32) {
            self.ops.push((op, addr));
        }
    }

    #[test]
    fn quiet_restores_status_after_the_closure() {
        let mut f = Fake { status: 0x1000_ff01, ..Default::default() };
        quiet(&mut f, |f| assert_eq!(f.status, STATUS_QUIET));
        assert_eq!(f.sets, [STATUS_QUIET, 0x1000_ff01]);
    }

    #[test]
    fn a_temporary_entry_sits_at_wired_and_wired_is_raised_only_while_it_is_used() {
        let mut f = Fake { wired: 5, ..Default::default() };
        let seen = wired::with_temp_entry(&mut f, |f, index| {
            assert_eq!(f.wired, 6);
            index
        });
        assert_eq!((seen, f.wired), (5, 5));
        assert_eq!(f.wireds, [6, 5]);
    }

    #[test]
    fn a_hit_range_covers_every_line_the_bytes_touch() {
        let mut f = Fake::default();
        hit_range(&mut f, cacheop::HIT_INVALIDATE_D, 0x1010, 0x30, 0x20);
        assert_eq!(f.ops, [(0x11, 0x1000), (0x11, 0x1020)]);
    }
}
