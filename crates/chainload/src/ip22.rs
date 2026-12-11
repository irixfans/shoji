//! The Indy (IP24) and Indigo2 (IP22) board part: where the stub stages the layer, the hand-off block the PROM's
//! patched reset path reads, and the MC values that move a RAM bank to physical 0.
//! The hook (`chainload/ip22/src/hook.rs`) and the stub share these.

/// MC MEMCFG0 and MEMCFG1 for banks of 128, 128, 128 and 64 MiB: bank 1 at physical 0, bank 0
/// where the PROM left it, banks 2 and 3 above them. Bank 3 is 64 MiB so no bank reaches the
/// devices at 0x1f000000.
pub const MEMCFG0: u32 = 0x7f20_7f00;
pub const MEMCFG1: u32 = 0x7f40_2f60;

/// Where the PROM put bank 1 before the remap; the stub stages images at this plus their final
/// physical address.
pub const BANK1_OLD: u32 = 0x1000_0000;
pub const LAYER_PHYS: u32 = 0x0002_0000;
pub const RAMDISK_PHYS: u32 = 0x0400_0000;

/// Hand-off block, in a page the layer keeps (FirmwarePermanent): the hook finds the layer
/// through it, on the first start and after every WR_ST restart.
/// Words: magic, entry, a0, a1, a2, sp, Status, ra, scsihostid.
pub const HANDOFF_PHYS: u32 = 0x0006_0000;
pub const HANDOFF_MAGIC: u32 = 0x1e11_f00d;
pub const LAYER_ENTRY: u32 = 0xa002_0000;
pub const LAYER_STACK: u32 = 0xa006_0000;
/// CU1, interrupts off, BEV clear.
pub const LAYER_STATUS: u32 = 0x2000_0000;

/// The NT ARC stage's environment seed: a text file of NAME=VALUE lines from the volume-header
/// disk, zero-padded, in the page after the boot-variable block. A power cycle returns to it.
pub const SEED_PHYS: u32 = HANDOFF_PHYS + 0x2000;
pub const SEED_SIZE: u32 = 0x1c00;

/// The Express (GR2) board's console microcode and timing files, from the volume-header disk when it carries them. The stub
/// zeroes the area, stages each file in its own slot and writes the descriptor page's words (a magic, then each file's
/// length, 0 for an absent or oversized one). The slots hold the 3,762 and 10,286 byte console images of the PROM pair and the 2,176 byte
/// timing files with room to spare; the stage tells the HAL where they are.
pub const EXPRESS_PHYS: u32 = 0x64000;
pub const EXPRESS_PAGES: u32 = 7;
pub const EXPRESS_MAGIC: u32 = 0x4752_3246;
/// Volume-header name, physical address and slot size of each file: console HQ2, console GE7, 60 Hz timing, 72 Hz timing.
pub const EXPRESS_FILES: [(&[u8], u32, u32); 4] = [
    (b"gr2hq2", EXPRESS_PHYS + 0x1000, 0x1000),
    (b"gr2ge7", EXPRESS_PHYS + 0x2000, 0x3000),
    (b"gr2t60", EXPRESS_PHYS + 0x5000, 0x1000),
    (b"gr2t72", EXPRESS_PHYS + 0x6000, 0x1000),
];

/// The descriptor page's words for the files' lengths.
pub fn express_block(lens: [u32; 4]) -> [u32; 5] {
    [EXPRESS_MAGIC, lens[0], lens[1], lens[2], lens[3]]
}

/// Where each staged file is, as (physical address, length) in [`EXPRESS_FILES`] order: all zero when the descriptor page has no
/// magic (the stub staged nothing), and a length past its slot is read as absent rather than trusted.
pub fn express_files(block: [u32; 5]) -> [(u32, u32); 4] {
    let mut out = [(0, 0); 4];
    if block[0] == EXPRESS_MAGIC {
        for (i, &(_, phys, size)) in EXPRESS_FILES.iter().enumerate() {
            if block[1 + i] != 0 && block[1 + i] <= size {
                out[i] = (phys, block[1 + i]);
            }
        }
    }
    out
}

/// The stock PROM's flip routine and the reset-path word the hook returns to. The routine is at
/// another address in each image (IP24 5.3 Rev B10, IP22 5.3 Rev E); the call site is the same.
pub const PROM_FLIP_IP24: u32 = 0xbfc0_a810;
pub const PROM_FLIP_IP22: u32 = 0xbfc0_1f00;
pub const PROM_FLIP: u32 = if cfg!(feature = "indigo2") { PROM_FLIP_IP22 } else { PROM_FLIP_IP24 };
pub const PROM_CONTINUE: u32 = 0xbfc0_03fc;

/// The block the stub writes and the hook reads.
pub fn handoff_block(scsihostid: u32) -> [u32; 9] {
    [HANDOFF_MAGIC, LAYER_ENTRY, 0, 0, 0, LAYER_STACK, LAYER_STATUS, 0, scsihostid]
}

// ---- the little-endian PROM's hand-over (`ip22/prom`, feature `nt-handover`)

pub use crate::ip27::{LAYER_MAX, LAYER_PHYS as STAGED_LAYER_PHYS, MEMORY_FREE, RECORD_MAX, RECORD_PHYS, STAGING_PAGES};

/// The slot table (`tools/pack/layerslot.py`) follows the reset path in the PROM's flash (the 512 KiB part of the IP24 image; the
/// little-endian image holds no SGI code). It names the flash that holds the record page and then the layer, which the packer puts
/// after the table. The layer is the same `devarc` build, linked at the staging address.
pub const SLOT_TABLE: u32 = 0x1_0000;
pub const BLOB_FLASH: u32 = 0x1_0100;
pub const SLOT_PAGE: u32 = 0x200;
pub const FLASH_BYTES: u32 = 0x8_0000;
pub const LAYER_ENTRY_STAGED: u32 = 0xa000_0000 | STAGED_LAYER_PHYS;

/// The MC's memory configuration registers as a little-endian CPU reads them: the doubleword's even word (`MEMCFG0` is the big-endian
/// view's `0xbfa000c4`, `MEMCFG1` `0xbfa000cc`; the CPU control register is the same rule, `0xbfa00004` to `0xbfa00000`).
pub const MEMCFG0_LE: u32 = 0xbfa0_00c0;
pub const MEMCFG1_LE: u32 = 0xbfa0_00c8;

/// A bank's 16-bit word: bits 7:0 the base in 4 MiB units, 12:8 the size code (`code + 1` units), 13 valid, 14 sub-bank. Bank 0 is the
/// high half of MEMCFG0, bank 1 its low half, banks 2 and 3 the halves of MEMCFG1 (MC specification 5.12; established).
pub const BANK_VALID: u16 = 1 << 13;
const BASE_MASK: u16 = 0xff;
const UNIT: u64 = 4 << 20;
/// The devices start here; no RAM window may cross it (the stock PROM places later RAM at `0x20000000`).
pub const DEVICES_PHYS: u64 = 0x1f00_0000;
pub const SECOND_RUN_PHYS: u64 = 0x2000_0000;

pub const fn halves(memcfg0: u32, memcfg1: u32) -> [u16; 4] {
    [(memcfg0 >> 16) as u16, memcfg0 as u16, (memcfg1 >> 16) as u16, memcfg1 as u16]
}

pub const fn words(h: [u16; 4]) -> (u32, u32) {
    ((h[0] as u32) << 16 | h[1] as u32, (h[2] as u32) << 16 | h[3] as u32)
}

/// The bank's window in bytes, 0 when its valid bit is clear.
pub const fn bank_bytes(h: u16) -> u64 {
    if h & BANK_VALID == 0 { 0 } else { (((h >> 8) & 0x1f) as u64 + 1) * UNIT }
}

/// The `(first page, pages)` of each valid bank where its base puts it.
pub fn banks(h: [u16; 4]) -> impl Iterator<Item = (u32, u32)> {
    h.into_iter().filter(|w| w & BANK_VALID != 0).map(|w| ((((w & BASE_MASK) as u64 * UNIT) >> 12) as u32, (bank_bytes(w) >> 12) as u32))
}

/// Where the banks go so RAM answers at physical 0, as NT's loaders need: packed from 0 in bank order, a window that would cross the
/// devices moved to `0x20000000` (where the stock PROM starts a second run). Inferred: the base field is writable (the stub writes it).
pub fn place(mut h: [u16; 4]) -> [u16; 4] {
    let mut at = 0u64;
    for w in h.iter_mut() {
        let size = bank_bytes(*w);
        if size == 0 {
            continue;
        }
        if at < DEVICES_PHYS && at + size > DEVICES_PHYS {
            at = SECOND_RUN_PHYS;
        }
        *w = (*w & !BASE_MASK) | (at / UNIT) as u16;
        at += size;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_has_the_nine_words_the_hook_loads() {
        let b = handoff_block(5);
        // the hook loads a0..a2 from words 2 to 4, ra from 7, sp from 5, Status from 6, the entry from 1
        assert_eq!((b[0], b[1], b[5], b[6], b[8]), (HANDOFF_MAGIC, LAYER_ENTRY, LAYER_STACK, LAYER_STATUS, 5));
        assert_eq!((b[2], b[3], b[4], b[7]), (0, 0, 0, 0));
    }

    #[test]
    fn the_seed_page_follows_the_boot_variable_page() {
        assert_eq!(SEED_PHYS, 0x62000);
        // the layer's stack grows down from the hand-off block, under the layer's pages
        assert_eq!(LAYER_STACK & 0x1fff_ffff, HANDOFF_PHYS);
        assert!(LAYER_ENTRY & 0x1fff_ffff == LAYER_PHYS);
    }

    #[test]
    fn the_express_slots_hold_the_files_and_stay_inside_their_pages() {
        let end = EXPRESS_PHYS + EXPRESS_PAGES * 0x1000;
        let mut at = EXPRESS_PHYS + 0x1000;
        for (i, &(_, phys, size)) in EXPRESS_FILES.iter().enumerate() {
            assert_eq!(phys, at, "slot {i} follows the one before it");
            at += size;
        }
        assert_eq!(at, end);
        // the console images (3,762 and 10,286 bytes) and the timing files (2,176 bytes) fit, with the descriptor page ahead of them
        assert!(EXPRESS_FILES[0].2 >= 3762 && EXPRESS_FILES[1].2 >= 10286 && EXPRESS_FILES[2].2 >= 2176 && EXPRESS_FILES[3].2 >= 2176);
        assert!(EXPRESS_PHYS >= SEED_PHYS + SEED_SIZE, "the area follows the environment seed");
        assert_eq!(express_block([1, 2, 3, 4]), [EXPRESS_MAGIC, 1, 2, 3, 4]);
    }

    #[test]
    fn the_stage_reads_the_staged_lengths_and_trusts_neither_a_missing_magic_nor_a_length_past_its_slot() {
        let b = express_block([3762, 10286, 2176, 0]);
        let f = express_files(b);
        assert_eq!(f[0], (EXPRESS_FILES[0].1, 3762));
        assert_eq!(f[1], (EXPRESS_FILES[1].1, 10286));
        assert_eq!(f[2], (EXPRESS_FILES[2].1, 2176));
        assert_eq!(f[3], (0, 0), "a zero length is an absent file");
        assert_eq!(express_files([0; 5]), [(0, 0); 4], "no magic, nothing staged");
        let mut big = express_block([0x1001, 0, 0, 0]);
        assert_eq!(express_files(big)[0], (0, 0));
        big[0] = 0;
        assert_eq!(express_files(big), [(0, 0); 4]);
    }

    #[test]
    fn the_remap_gives_bank_one_to_physical_zero() {
        // MEMCFG0 low half is bank 0, high half bank 1: bank 1's base field is 0
        assert_eq!(MEMCFG0 >> 16 & 0xff, 0x20);
        assert_eq!(MEMCFG0 & 0xff, 0);
    }
    #[test]
    fn a_bank_word_decodes_as_the_mc_page_says() {
        // chips devices/mc: 0x3f20 is valid, one sub-bank, size code 31 (128 MiB), base 0x20 (0x08000000)
        assert_eq!(bank_bytes(0x3f20), 128 << 20);
        assert_eq!(banks([0x3f20, 0, 0, 0]).collect::<std::vec::Vec<_>>(), [(0x8000, 0x8000)]);
        assert_eq!(bank_bytes(0x1f20), 0, "valid clear");
        assert_eq!(bank_bytes(0x2f60), 64 << 20);
        assert_eq!(halves(0x7f20_7f40, 0x7f80_7fa0), [0x7f20, 0x7f40, 0x7f80, 0x7fa0]);
        assert_eq!(words([0x7f20, 0x7f40, 0x7f80, 0x7fa0]), (0x7f20_7f40, 0x7f80_7fa0));
    }

    #[test]
    fn four_128_mib_banks_pack_from_zero_and_the_last_skips_the_devices() {
        // 0, 0x08000000 and 0x10000000 fit; the fourth would run 0x18000000 to 0x20000000 across 0x1f000000, so it starts at 0x20000000
        assert_eq!(place([0x7f20, 0x7f40, 0x7f80, 0x7fa0]), [0x7f00, 0x7f20, 0x7f40, 0x7f80]);
    }

    #[test]
    fn the_stubs_layout_is_a_packing_of_the_same_banks() {
        // the stub's MEMCFG0/1 (bank 1 at 0, bank 0 at 0x08000000, bank 2 at 0x10000000, a 64 MiB bank 3 at 0x18000000) holds the
        // same banks in another order; packing 128, 128, 128 and 64 MiB from 0 in bank order gives the same windows
        let stub = halves(MEMCFG0, MEMCFG1);
        let h = place(stub);
        let mut got: std::vec::Vec<_> = banks(h).collect();
        let mut want: std::vec::Vec<_> = banks(stub).collect();
        got.sort();
        want.sort();
        assert_eq!(got, want);
    }

    #[test]
    fn the_largest_machine_stays_inside_the_base_field() {
        let h = place([0x7f20; 4]);
        assert!(h.iter().all(|w| bank_bytes(*w) == 128 << 20));
        assert_eq!(h[3] & 0xff, 0x80, "the fourth window starts at 0x20000000, base 0x80");
    }

    #[test]
    fn an_invalid_bank_is_left_alone() {
        assert_eq!(place([0, 0x5fff, 0, 0]), [0, 0x5fff, 0, 0]);
        assert_eq!(banks([0, 0x5fff, 0, 0]).count(), 0);
    }

    #[test]
    fn the_slot_fits_the_flash_with_the_reset_path_before_it() {
        assert!(SLOT_TABLE + 72 <= BLOB_FLASH && BLOB_FLASH + SLOT_PAGE + LAYER_MAX <= FLASH_BYTES);
        assert_eq!(LAYER_ENTRY_STAGED, crate::ip35::LAYER_ENTRY);
    }
}
