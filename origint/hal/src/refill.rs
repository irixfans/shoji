//! Device pages (design 4.3(c)): `HalTranslateBusAddress` marks a PCI memory page with physical address bit 35, PTE bit 29, and
//! each kernel path that loads a PTE into EntryLo clears the mark and sets UC = 1 (bit 62) and cache algorithm 2.
use crate::cache::Geometry;
use ip27hw::backend::cacheop::{HIT_INVALIDATE_I, HIT_WRITEBACK_INVALIDATE_D};
use ip27hw::Backend;

/// The kernel copies its refill here before `HalInitSystem`.
pub const VECTOR: u32 = 0x8000_0000;
pub const SLOT_WORDS: usize = 32;
/// The extended-TLB vector, 0x80 above the first.
pub const XVECTOR: u32 = VECTOR + 0x80;
/// Physical address bit 35 marks a device page, and is bit 29 of the 32-bit PTE.
pub const DEVICE_MARK: u64 = 1 << 35;

/// The R10000 refill of NTOSKRNL.EXE build 1381 (`KiTbMissStartAddress9.x`); anything else is left alone.
pub const STOCK: [u32; 14] = [
    0x401a2000, 0x401b4000, 0x001ad043, 0x409ae000, 0x9f5b0000, 0x9f5a0004, 0x409b1000, 0x409a1800,
    0x00000000, 0x42000006, 0x00000000, 0x00000000, 0x4080e000, 0x42000018,
];

/// `KiXTbMiss` for implementation 9: words 0 to 8 check for a sign-extended address, 9 to 19 are the refill; its `j` is relocated.
pub const STOCK_X: [u32; 20] = [
    0x401a2000, 0x403ba000, 0x001ad043, 0x001bddba, 0x337b07ff, 0x101b0002, 0x3b7b07ff, 0x141b000c,
    0x401b4000, 0x409ae000, 0x9f5b0000, 0x9f5a0004, 0x409b1000, 0x409a1800, 0x00000000, 0x42000006,
    0x00000000, 0x00000000, 0x4080e000, 0x42000018,
];
/// Words 9 and 10 of the extended-TLB vector become `j VECTOR` and its delay slot.
const X_JUMP: u32 = 0x0800_0000 | (VECTOR & 0x0fff_ffff) >> 2;

/// The refill with the mark test. `mfc0 k1, BadVAddr` stays (a nested miss leaves k1 for the kernel) and the odd PTE
/// waits in EntryLo1 (a nested miss rewrites Context, so it cannot be reloaded).
pub const EXTENDED: [u32; SLOT_WORDS] = [
    0x401a2000, // mfc0   k0, Context
    0x401b4000, // mfc0   k1, BadVAddr     the nested-miss path takes the address from k1
    0x001ad043, // sra    k0, k0, 1
    0x409ae000, // mtc0   k0, TagLo
    0x9f5b0000, // lwu    k1, 0(k0)
    0x9f5a0004, // lwu    k0, 4(k0)
    0x409a1800, // mtc0   k0, EntryLo1
    0x001bd080, // sll    k0, k1, 2        bit 29 to the sign
    0x07410006, // bgez   k0, +6           not a device page
    0x3c1a2000, // lui    k0, 0x2000       (delay slot)
    0x037ad826, // xor    k1, k1, k0       clear the mark
    0x001ad07c, // dsll32 k0, k0, 1        1 << 62: UC = 1
    0x037ad825, // or     k1, k1, k0
    0x377b0038, // ori    k1, k1, 0x38
    0x3b7b0028, // xori   k1, k1, 0x28     cache algorithm 2
    0x40bb1000, // dmtc0  k1, EntryLo0
    0x401b1800, // mfc0   k1, EntryLo1
    0x001bd080, // sll    k0, k1, 2
    0x07410007, // bgez   k0, +7
    0x3c1a2000, // lui    k0, 0x2000
    0x037ad826, // xor    k1, k1, k0
    0x001ad07c, // dsll32 k0, k0, 1
    0x037ad825, // or     k1, k1, k0
    0x377b0038, // ori    k1, k1, 0x38
    0x3b7b0028, // xori   k1, k1, 0x28
    0x40bb1800, // dmtc0  k1, EntryLo1
    0x00000000, // nop
    0x42000006, // tlbwr
    0x00000000, // nop
    0x00000000, // nop
    0x4080e000, // mtc0   zero, TagLo
    0x42000018, // eret
];

/// `KeFillLargeEntryTb` of build 1381: the CP0 writes up to its `tlbwi`, the two EntryLo moves among them.
/// It sits at one address in NTOSKRNL.EXE and at another in NTKRNLMP.EXE (both loaded at 0x80060000).
pub const LARGE_SITE: u32 = 0x8010_4078;
pub const LARGE_SITE_MP: u32 = 0x8012_0480;
const LARGE_STOCK: [u32; 7] = [0x40855000, 0x40862800, 0x40870000, 0x40881000, 0x40891800, 0, 0x42000002];
/// The `nop` before the `tlbwi`, where the stub returns.
#[cfg(test)]
const LARGE_RESUME: u32 = LARGE_SITE + 4 * 5;

/// The stub for the routine at `site`.
pub const LARGE_FILL: [u32; 20] = large_fill(LARGE_SITE);
pub const LARGE_FILL_MP: [u32; 20] = large_fill(LARGE_SITE_MP);

/// Replaces the two EntryLo moves: the rule for t0 and t1, with t3 and t4 as scratch (only t2 and ra are live).
const fn large_fill(site: u32) -> [u32; 20] {
    let resume = site + 4 * 5;
    [
    0x00085880, // sll    t3, t0, 2
    0x05610006, // bgez   t3, +6
    0x3c0c2000, // lui    t4, 0x2000
    0x010c4026, // xor    t0, t0, t4
    0x000c607c, // dsll32 t4, t4, 1
    0x010c4025, // or     t0, t0, t4
    0x35080038, // ori    t0, t0, 0x38
    0x39080028, // xori   t0, t0, 0x28
    0x40a81000, // dmtc0  t0, EntryLo0
    0x00095880, // sll    t3, t1, 2
    0x05610006, // bgez   t3, +6
    0x3c0c2000, // lui    t4, 0x2000
    0x012c4826, // xor    t1, t1, t4
    0x000c607c, // dsll32 t4, t4, 1
    0x012c4825, // or     t1, t1, t4
    0x35290038, // ori    t1, t1, 0x38
    0x39290028, // xori   t1, t1, 0x28
    0x40a91800, // dmtc0  t1, EntryLo1
    0x08000000 | (resume & 0x0fff_ffff) >> 2, // j resume
    0x00000000, // nop
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Installed,
    /// The word at this index is not the one build 1381 has: the stock refill stays.
    Unknown(usize),
}

/// Replaces the kernel's refills and makes the processor see it: the data cache is written back
/// and the instruction cache invalidated over both vectors.
pub fn install<B: Backend>(b: &mut B, g: &Geometry) -> Outcome {
    for (i, w) in STOCK.iter().enumerate() {
        if b.ram_load32(VECTOR + 4 * i as u32) != *w {
            return Outcome::Unknown(i);
        }
    }
    for (i, w) in STOCK_X.iter().enumerate() {
        if b.ram_load32(XVECTOR + 4 * i as u32) != *w {
            return Outcome::Unknown(STOCK.len() + i);
        }
    }
    for pair in 0..SLOT_WORDS / 2 {
        let v = EXTENDED[2 * pair] as u64 | (EXTENDED[2 * pair + 1] as u64) << 32;
        b.ram_store64(VECTOR + 8 * pair as u32, v);
    }
    // doubleword stores: words 8 and 9 (word 8 is the check's delay slot, kept), then 10 and 11
    b.ram_store64(XVECTOR + 4 * 8, STOCK_X[8] as u64 | (X_JUMP as u64) << 32);
    b.ram_store64(XVECTOR + 4 * 10, (STOCK_X[11] as u64) << 32);
    flush(b, g, VECTOR, XVECTOR + 4 * 12);
    Outcome::Installed
}

/// Points `KeFillLargeEntryTb` at `stub`, a copy of [`LARGE_FILL`] in the HAL's image.
pub fn install_large<B: Backend>(b: &mut B, g: &Geometry, stub: u32) -> Outcome {
    install_large_at(b, g, LARGE_SITE, stub)
}

/// The same for the routine at `site`, with a copy of the stub made for it.
pub fn install_large_at<B: Backend>(b: &mut B, g: &Geometry, site: u32, stub: u32) -> Outcome {
    for (i, w) in LARGE_STOCK.iter().enumerate() {
        if b.ram_load32(site + 4 * i as u32) != *w {
            return Outcome::Unknown(i);
        }
    }
    if (stub ^ site) >> 28 != 0 || stub % 4 != 0 {
        return Outcome::Unknown(LARGE_STOCK.len());
    }
    let jump = 0x0800_0000 | (stub & 0x0fff_ffff) >> 2;
    // doubleword stores: the `a3` move (kept) and the jump, then the nop that fills its delay slot
    // and the one after it (kept)
    b.ram_store64(site + 4 * 2, LARGE_STOCK[2] as u64 | (jump as u64) << 32);
    b.ram_store64(site + 4 * 4, 0);
    flush(b, g, site + 4 * 2, site + 4 * 6);
    flush(b, g, stub, stub + 4 * LARGE_FILL.len() as u32);
    Outcome::Installed
}

fn flush<B: Backend>(b: &mut B, g: &Geometry, start: u32, end: u32) {
    for (op, line) in [(HIT_WRITEBACK_INVALIDATE_D, g.d_line), (HIT_INVALIDATE_I, g.i_line)] {
        let mut a = start & !(line - 1);
        while a < end {
            b.cache(op, a);
            a += line;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip27hw::rec::Recorder;
    use std::vec::Vec;

    const K0: usize = 26;
    const K1: usize = 27;
    const UC_IO: u64 = 1 << 62;
    const PAIR: u64 = 0x4000;

    /// What a run leaves: EntryLo0 and EntryLo1, whether `tlbwr` ran, TagLo, and where it ended
    /// (`eret`, or the target of a `j`).
    #[derive(Debug, Default)]
    struct Done {
        lo: [u64; 2],
        wrote: bool,
        taglo: u64,
        exit: Option<u32>,
    }

    /// Interprets these words, decoded from the words themselves. `r` is the register file at entry; with
    /// `nested` the first PTE load misses and the kernel's nested-miss path rewrites Context before the retry.
    fn run(code: &[u32], mut r: [u64; 32], pte: [u32; 2], nested: bool) -> Done {
        let mut d = Done::default();
        let mut context = PAIR;
        let (mut pc, mut delay) = (0usize, None);
        let mut first_load = true;
        for _ in 0..200 {
            let w = code[pc];
            let (op, rs, rt, rd, sa, f) = (w >> 26, ((w >> 21) & 31) as usize, ((w >> 16) & 31) as usize, ((w >> 11) & 31) as usize, (w >> 6) & 31, w & 63);
            let imm = (w & 0xffff) as u64;
            let (a, b) = (r[rs], r[rt]);
            let mut jump = None;
            macro_rules! r_set {
                ($n:expr, $v:expr) => {{
                    let v = $v;
                    r[$n] = v;
                }};
            }
            match (op, rs as u32, f) {
                (0x10, 0, _) if w & 0x7ff == 0 => {
                    // mfc0 returns the low word sign-extended
                    let v = match rd {
                        4 => context << 1,
                        8 => 0xdead_0000,
                        3 => d.lo[1] as u32 as i32 as i64 as u64,
                        _ => panic!("mfc0 {rd}"),
                    };
                    r_set!(rt, v)
                }
                (0x10, 4, _) => match rd {
                    28 => d.taglo = b & 0xffff_ffff_ffff,
                    3 => d.lo[1] = b,
                    _ => panic!("mtc0 {rd}"),
                },
                (0x10, 5, _) => d.lo[rd - 2] = b,
                (0x10, 0x10, 6) => d.wrote = true,
                (0x10, 0x10, 0x18) => {
                    d.exit = Some(0);
                    return d;
                }
                (0, _, 0x03) => r_set!(rd, ((b as i64) >> sa) as u64),
                (0, _, 0x00) if w != 0 => r_set!(rd, ((b << sa) as u32 as i32) as i64 as u64),
                (0, _, 0x3c) => r_set!(rd, b << (32 + sa)),
                (0, _, 0x25) => r_set!(rd, a | b),
                (0, _, 0x26) => r_set!(rd, a ^ b),
                (0, _, 0) => {}
                (0x0f, _, _) => r_set!(rt, ((imm << 16) as u32 as i32) as i64 as u64),
                (0x0d, _, _) => r_set!(rt, a | imm),
                (0x0e, _, _) => r_set!(rt, a ^ imm),
                (0x27, _, _) => {
                    // lwu: the PTE pair sits at the address Context named, even word first
                    if nested && first_load {
                        assert_eq!(r[K1], 0xdead_0000, "a miss here leaves the faulting address in k1 for the kernel");
                        context = 0x9_0000;
                    }
                    first_load = false;
                    assert!(a + imm >= PAIR && a + imm <= PAIR + 4 && imm % 4 == 0, "lwu outside the pair");
                    r_set!(rt, pte[((a + imm - PAIR) / 4) as usize] as u64)
                }
                (0x01, _, _) if rt == 1 => {
                    if (a as i64) >= 0 {
                        jump = Some((pc as i64 + 1 + (imm as u16 as i16 as i64)) as usize);
                    }
                }
                (2, _, _) => {
                    d.exit = Some(0x8000_0000 | (w & 0x03ff_ffff) << 2);
                    jump = Some(usize::MAX);
                }
                _ => panic!("unhandled word {w:#010x} at {pc}"),
            }
            let next = match delay.take() {
                Some(t) => t,
                None => {
                    if jump.is_some() {
                        delay = jump;
                    }
                    pc + 1
                }
            };
            if next == usize::MAX {
                return d;
            }
            pc = next;
        }
        panic!("the code did not finish");
    }

    fn refill(pte: [u32; 2], nested: bool) -> Done {
        let mut r = [0u64; 32];
        r[K0] = PAIR;
        run(&EXTENDED, r, pte, nested)
    }

    /// The stub runs with the two PTEs `lw` loaded: sign-extended, in t0 and t1.
    fn large(pte: [u32; 2]) -> Done {
        let mut r = [0u64; 32];
        r[8] = pte[0] as i32 as i64 as u64;
        r[9] = pte[1] as i32 as i64 as u64;
        run(&LARGE_FILL, r, pte, false)
    }

    const PLAIN: [[u32; 2]; 5] = [
        [0x0000_0000, 0x0000_0000],
        [0x0021_c017, 0x0021_c417],
        [0x1fff_ffc7, 0x0001_0007],
        [0x8000_0007, 0xc000_0027],
        [0x1fff_ffff, 0x1fff_ffff],
    ];

    #[test]
    fn a_page_without_the_mark_is_loaded_as_the_stock_refill_does() {
        for pte in PLAIN {
            let d = refill(pte, false);
            assert_eq!(d.lo, [pte[0] as u64, pte[1] as u64], "{pte:x?}");
            assert!(d.wrote);
        }
    }

    #[test]
    fn a_marked_page_loses_the_mark_and_gains_the_io_attribute_and_uncached() {
        let io = |pa: u64| ((pa >> 12) << 6 & 0x1fff_ffff & !(1 << 29)) | 7 | 2 << 3;
        let pa = 0x0_0899_0000u64;
        for cache in [2u32, 5, 3, 0] {
            let pte = (((pa | DEVICE_MARK) >> 12) << 6) as u32 | 7 | cache << 3;
            let d = refill([pte, pte | 0x40], false);
            assert_eq!(d.lo[0], io(pa) | UC_IO, "cache algorithm {cache}");
            assert_eq!(d.lo[1], (io(pa) | 0x40) | UC_IO);
        }
    }

    #[test]
    fn a_nested_miss_on_the_pte_load_does_not_change_the_result() {
        let marked = 0x2021_c017u32;
        let d = refill([marked, marked | 0x40], true);
        assert_eq!(d.lo, [0x0021_c017 | UC_IO, 0x0021_c057 | UC_IO]);
    }

    #[test]
    fn each_half_of_the_pair_is_decided_on_its_own() {
        let (marked, plain) = (0x2021_c017u32, 0x0000_8017u32);
        assert_eq!(refill([marked, plain], false).lo, [0x0021_c017 | UC_IO, 0x0000_8017]);
        assert_eq!(refill([plain, marked], false).lo, [0x0000_8017, 0x0021_c017 | UC_IO]);
    }

    #[test]
    fn taglo_is_written_for_the_nested_miss_path_and_cleared_at_the_end() {
        assert_eq!(refill([0x2021_c017, 0], false).taglo, 0);
        assert_eq!(STOCK[STOCK.len() - 2..], EXTENDED[SLOT_WORDS - 2..], "same exit");
        assert_eq!(EXTENDED[3], STOCK[3], "same TagLo write");
    }

    #[test]
    fn the_replacement_fills_the_slot_and_no_more() {
        assert_eq!(EXTENDED.len() * 4, 0x80, "the next vector is at +0x80");
    }

    #[test]
    fn the_large_entry_stub_applies_the_same_rule_and_returns_to_the_tlbwi() {
        for pte in PLAIN {
            let d = large(pte);
            assert_eq!(d.lo, [pte[0] as i32 as i64 as u64, pte[1] as i32 as i64 as u64], "{pte:x?}");
        }
        let d = large([0x2022_4017, 0x2022_4417]);
        assert_eq!(d.lo, [0x0022_4017 | UC_IO, 0x0022_4417 | UC_IO]);
        assert_eq!(d.exit, Some(LARGE_RESUME));
        assert_eq!(large([0x2022_4017, 0x1]).lo, [0x0022_4017 | UC_IO, 1], "the invalid odd page stays as it is");
    }

    fn ram_of(words: &[u32], x: &[u32]) -> Recorder {
        let mut r = Recorder::new();
        for (i, w) in words.iter().enumerate() {
            r.ram.insert(VECTOR + 4 * i as u32, *w);
        }
        for (i, w) in x.iter().enumerate() {
            r.ram.insert(XVECTOR + 4 * i as u32, *w);
        }
        r
    }

    fn large_ram(words: &[u32]) -> Recorder {
        let mut r = Recorder::new();
        for (i, w) in words.iter().enumerate() {
            r.ram.insert(LARGE_SITE + 4 * i as u32, *w);
        }
        r
    }

    #[test]
    fn both_refills_are_replaced_and_both_caches_are_told() {
        let mut r = ram_of(&STOCK, &STOCK_X);
        assert_eq!(install(&mut r, &Geometry::r10000(0)), Outcome::Installed);
        let at = |a: u32| r.ram[&a];
        let first: Vec<u32> = (0..SLOT_WORDS as u32).map(|i| at(VECTOR + 4 * i)).collect();
        assert_eq!(first, EXTENDED);
        let x: Vec<u32> = (0..STOCK_X.len() as u32).map(|i| at(XVECTOR + 4 * i)).collect();
        let changed: Vec<usize> = (0..x.len()).filter(|&i| x[i] != STOCK_X[i]).collect();
        assert_eq!(changed, [9, 10], "only the body's first two words, after the address check");
        assert_eq!(x[9], 0x0800_0000, "j 0x80000000");
        assert_eq!(x[10], 0, "its delay slot; the next word is the old lwu");
        assert_eq!(x[11], STOCK_X[11]);
        let ops = r.cache_ops();
        assert_eq!(ops.iter().filter(|o| o.0 == HIT_WRITEBACK_INVALIDATE_D).count(), 6, "six 32-byte data lines");
        assert_eq!(ops.iter().filter(|o| o.0 == HIT_INVALIDATE_I).count(), 3, "three 64-byte instruction lines");
        assert!(ops.iter().all(|o| (VECTOR..XVECTOR + 0x30).contains(&o.1)));
    }

    #[test]
    fn the_large_entry_routine_jumps_to_the_stub_in_place_of_the_two_moves() {
        let mut r = large_ram(&LARGE_STOCK);
        let stub = 0x8019_1230;
        assert_eq!(install_large(&mut r, &Geometry::r10000(0), stub), Outcome::Installed);
        let at = |i: u32| r.ram[&(LARGE_SITE + 4 * i)];
        assert_eq!([at(0), at(1), at(2)], LARGE_STOCK[..3], "the CP0 writes before are untouched");
        assert_eq!(at(3), 0x0800_0000 | (stub & 0x0fff_ffff) >> 2, "j stub");
        assert_eq!([at(4), at(5), at(6)], [0, 0, 0x42000002], "a nop for the delay slot, then the tlbwr");
        let ops = r.cache_ops();
        assert!(ops.iter().any(|o| o.0 == HIT_INVALIDATE_I && o.1 == 0x8010_4080), "the patched line");
        assert!(ops.iter().any(|o| o.0 == HIT_INVALIDATE_I && (stub & !63) == o.1), "the stub's line");
    }

    #[test]
    fn the_multiprocessor_kernels_routine_is_patched_where_it_is_and_resumes_there() {
        let mut r = Recorder::new();
        for (i, w) in LARGE_STOCK.iter().enumerate() {
            r.ram.insert(LARGE_SITE_MP + 4 * i as u32, *w);
        }
        let stub = 0x8019_1230;
        assert_eq!(install_large_at(&mut r, &Geometry::r10000(0), LARGE_SITE_MP, stub), Outcome::Installed);
        assert_eq!(r.ram[&(LARGE_SITE_MP + 12)], 0x0800_0000 | (stub & 0x0fff_ffff) >> 2);
        assert_eq!(LARGE_FILL_MP[18], 0x0800_0000 | ((LARGE_SITE_MP + 20) & 0x0fff_ffff) >> 2, "back to the nop before its tlbwi");
        assert_eq!(&LARGE_FILL_MP[..18], &LARGE_FILL[..18], "the same rule");
        // the uniprocessor kernel's address holds nothing of the routine here
        let mut r = Recorder::new();
        assert_eq!(install_large(&mut r, &Geometry::r10000(0), stub), Outcome::Unknown(0));
    }

    #[test]
    fn a_different_refill_or_kernel_is_left_alone() {
        for i in [0, 6, 13] {
            let mut words = STOCK;
            words[i] ^= 4;
            let mut r = ram_of(&words, &STOCK_X);
            assert_eq!(install(&mut r, &Geometry::r10000(0)), Outcome::Unknown(i));
            assert!(r.ops.is_empty());
        }
        let mut x = STOCK_X;
        x[19] ^= 8;
        let mut r = ram_of(&STOCK, &x);
        assert_eq!(install(&mut r, &Geometry::r10000(0)), Outcome::Unknown(STOCK.len() + 19));
        assert!(r.ops.is_empty());
        let mut words = LARGE_STOCK;
        words[3] ^= 1;
        let mut r = large_ram(&words);
        assert_eq!(install_large(&mut r, &Geometry::r10000(0), 0x8019_1230), Outcome::Unknown(3));
        assert!(r.ops.is_empty());
        let mut r = large_ram(&LARGE_STOCK);
        assert_eq!(install_large(&mut r, &Geometry::r10000(0), 0xa019_1230), Outcome::Unknown(LARGE_STOCK.len()), "a jump cannot leave the segment");
        assert!(r.ops.is_empty());
    }
}
