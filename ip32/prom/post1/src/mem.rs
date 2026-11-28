//! Memory sizing: probe the eight banks through temporary TLB mappings and
//! program CRIME's bank-control registers. Runs on the cache-resident stack,
//! before RAM is known to exist.

use crate::hw::*;
use crate::logic::{Bank, PROBES, bank_control, classify, probe_pattern};
use crate::regs::*;

const BANKS: u32 = 8;
/// Banks are probed at 128 MB steps of a temporary mapping of 4 x 32 MB,
/// mapped uncached (EntryLo flags 0x17).
const MAP_PAGES: u32 = 4;
const MAP_STEP: u32 = PROBE_WRAP;
const LO_FLAGS: u32 = 0x17;
const LO_VALID: u32 = 0x2;
const MAP_LO_STEP: u32 = 0x4_0000;

/// Four TLB entries mapping the bank at `addr` uncached, 32 MB apart.
fn map_bank(addr: u32) {
    set_pagemask(PAGE_MASK_16M);
    let mut hi = addr;
    let mut phys = addr.wrapping_add(BANK_PHYS);
    for i in 0..MAP_PAGES {
        let lo0 = (phys >> 6) | LO_FLAGS;
        set_entryhi(hi & !0x1fff);
        set_entrylo0(lo0);
        set_entrylo1(lo0.wrapping_add(MAP_LO_STEP));
        set_index(i);
        tlb_write_indexed();
        hi = hi.wrapping_add(MAP_STEP);
        phys = phys.wrapping_add(MAP_STEP);
    }
}

/// Mark the four entries invalid again, leaving their other fields.
fn unmap_bank() {
    set_pagemask(0);
    for i in 0..MAP_PAGES {
        set_index(i);
        tlb_read();
        let lo0 = entrylo0();
        let lo1 = entrylo1();
        let hi = entryhi();
        set_entryhi(hi);
        set_entrylo0(lo0 & !LO_VALID);
        set_entrylo1(lo1 & !LO_VALID);
        set_index(i);
        tlb_write_indexed();
    }
}

/// Alternate the lamps forever at the rate the failed bank-zero probe and
/// the first-page test use.
#[inline(never)]
pub fn blink_lamps() -> ! {
    w64(MACE_ISA_MISC, r64(MACE_ISA_MISC) | u64::from(ISA_MISC_LAMPS));
    loop {
        wait_ust(500_000);
        w64(MACE_ISA_MISC, r64(MACE_ISA_MISC) ^ u64::from(ISA_MISC_LAMPS));
    }
}

/// Probe the eight banks and program CRIME's bank-control registers so the
/// memory is contiguous, 128 MB parts first; returns the total. No bank 0 blinks forever.
pub fn size() -> u32 {
    let mut found = [Bank::Empty; BANKS as usize];
    w64(CRIME_CONTROL, r64(CRIME_CONTROL) & !1);
    let mut addr = 0u32;
    for bank in 0..BANKS {
        map_bank(addr);
        // Until sized, this bank and every later one take this bank's base.
        for i in bank..BANKS {
            w64(CRIME_BANK_CONTROL + 8 * i, bank_control(addr, true));
        }
        for p in PROBES {
            w64(addr.wrapping_add(p), probe_pattern(p));
        }
        for tail in [16, 24, 32] {
            w64(addr.wrapping_add(tail), 0);
        }
        found[bank as usize] = classify(|i| r64(addr.wrapping_add(PROBES[i])));
        if found[bank as usize] == Bank::Empty && bank == 0 {
            blink_lamps();
        }
        // SGI's code reads the bank's control register for a message nothing
        // prints; the read still reaches CRIME.
        let _ = r64(CRIME_BANK_CONTROL + 8 * bank);
        unmap_bank();
        addr = addr.wrapping_add(BANK_STEP);
    }
    let mut total = 0u32;
    for i in 0..BANKS {
        if found[i as usize] == Bank::Mb128 {
            w64(CRIME_BANK_CONTROL + 8 * i, bank_control(total, true));
            total = total.wrapping_add(BANK_STEP);
        }
    }
    for i in 0..BANKS {
        if found[i as usize] == Bank::Mb32 {
            w64(CRIME_BANK_CONTROL + 8 * i, bank_control(total, false));
            total = total.wrapping_add(PROBE_WRAP);
        }
    }
    for i in 0..BANKS {
        if found[i as usize] == Bank::Empty {
            w64(CRIME_BANK_CONTROL + 8 * i, r64(CRIME_BANK_CONTROL));
            let _ = r64(CRIME_BANK_CONTROL);
        }
    }
    unmap_bank();
    total
}
