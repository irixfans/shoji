//! The O2 processor state the HAL expects at entry and what ARC FlushAllCaches does, for the two CPU
//! modules the O2 takes: Config.K0, the TLB and the primary and secondary caches. The sequences are the
//! stock PROM's first-stage initialiser (chips `platforms/ip32/prom-sloader.md` "Cache and TLB
//! initialisation", `prom-r5000.md`, established for PROM 4.8 and 4.18) and its R10000 FlushAllCaches
//! (`prom-firmware-start.md`). The stage runs the operations the functions here list.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cpu {
    /// The R5000 and RM52xx (PRId implementation 0x23, 0x28).
    R5000,
    /// The R10000 and R12000 (0x09, 0x0e), the HAL's `is_r10000_family`.
    R10000,
}

/// The PROM refuses any other implementation ("Not supported CPU type"); so does the stage.
pub fn cpu(prid: u32) -> Option<Cpu> {
    match prid >> 8 & 0xff {
        0x23 | 0x28 => Some(Cpu::R5000),
        0x09 | 0x0e => Some(Cpu::R10000),
        _ => None,
    }
}

/// The ARC system parameter block and the entry of its private vector that returns the CPU clock in MHz (twice the Count
/// rate, whole MHz): the stock PROM's measured and rounded rate (chips `platforms/ip32/prom-firmware-env.md`, "Clock-rate
/// vector", and `prom-firmware-memory.md`, established for PROM 4.18). The vector table is 13 words.
const SPB: u32 = 0xa000_1000;
const SPB_SIGNATURE: u32 = 0x5343_5241;
const SPB_PRIVATE_LENGTH: u32 = SPB + 0x24;
const SPB_PRIVATE_VECTOR: u32 = SPB + 0x28;
const CPU_MHZ_ENTRY: u32 = 12;

/// What the CPU-clock vector returns for a Count rate: the rate doubled, in whole MHz, as the PROM computes it.
pub fn cpu_mhz(count_hz: u32) -> u32 {
    (u64::from(count_hz) * 2 / 1_000_000) as u32
}

/// The Count rate a CPU clock of `mhz` MHz means: half of it. `None` for a vector that reports no clock.
pub fn count_hz_from_cpu_mhz(mhz: i32) -> Option<u32> {
    u32::try_from(mhz).ok().filter(|&m| m != 0)?.checked_mul(500_000)
}

/// The Count rate the firmware reports through its private vector 12, or `None` when there is no ARC system parameter
/// block, its private vector is too short or the vector reports no clock. `read` loads the word at an address and
/// `call` calls the function there. The block may be in either byte order, which its signature shows.
pub fn firmware_count_hz(read: impl Fn(u32) -> u32, call: impl Fn(u32) -> i32) -> Option<u32> {
    // SGI's PROM and ip32/prom keep the block and its vectors big-endian
    let swapped = match read(SPB) {
        SPB_SIGNATURE => false,
        s if s == SPB_SIGNATURE.swap_bytes() => true,
        _ => return None,
    };
    let word = |a| if swapped { read(a).swap_bytes() } else { read(a) };
    if word(SPB_PRIVATE_LENGTH) < 4 * (CPU_MHZ_ENTRY + 1) {
        return None;
    }
    let entry = word(word(SPB_PRIVATE_VECTOR) + 4 * CPU_MHZ_ENTRY);
    if entry == 0 {
        return None;
    }
    count_hz_from_cpu_mhz(call(entry))
}

/// `firmware_count_hz` over the live SPB, the PROM's or the one the layer publishes.
///
/// # Safety
/// The ARC system parameter block is mapped at its fixed KSEG1 address and, if it has the vector, the function it names
/// may be called: true from the loader's hand-over until the kernel reuses the firmware's pages.
pub unsafe fn firmware_count_hz_now() -> Option<u32> {
    firmware_count_hz(
        |a| unsafe { core::ptr::read_volatile(a as *const u32) },
        |f| unsafe { core::mem::transmute::<usize, extern "C" fn() -> i32>(f as usize)() },
    )
}

const K0_MASK: u32 = 7;
/// Cacheable, noncoherent: the attribute the HAL maps its pages with and the PROM leaves on every CPU.
const K0_CACHED: u32 = 3;
/// R5000 Config.SE, the secondary cache's software enable; the PROM clears it before touching the caches.
const R5K_SE: u32 = 1 << 12;

/// Config as the HAL expects to find it: K0 = 3 on both modules and, on the R5000, SE clear.
pub fn entry_config(cpu: Cpu, config: u32) -> u32 {
    let c = config & !K0_MASK | K0_CACHED;
    match cpu {
        Cpu::R5000 => c & !R5K_SE,
        Cpu::R10000 => c,
    }
}

/// Cache sizes and lines. `s_size` is 0 when there is no secondary cache in use: always on the R5000,
/// whose SE is clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub cpu: Cpu,
    pub i_size: u32,
    pub i_line: u32,
    pub d_size: u32,
    pub d_line: u32,
    pub s_size: u32,
    pub s_line: u32,
}

/// The caches Config describes, or `None` for a secondary size code the R10000 manual leaves reserved
/// (the PROM spins there; so does nothing else, because the sweep would be guessing).
pub fn geometry(cpu: Cpu, config: u32) -> Option<Geometry> {
    match cpu {
        // IC 11:9 and DC 8:6, 4 KiB << code; the PROM sweeps in 32-byte steps
        Cpu::R5000 => Some(Geometry {
            cpu,
            i_size: 0x1000 << (config >> 9 & 7),
            i_line: 32,
            d_size: 0x1000 << (config >> 6 & 7),
            d_line: 32,
            s_size: 0,
            s_line: 0,
        }),
        // 32 KiB two-way primaries (R10000 manual p. 46); SS 18:16 is 512 KiB << code, SB 13 a 128-byte line
        Cpu::R10000 => {
            let ss = config >> 16 & 7;
            (ss < 6).then(|| Geometry {
                cpu,
                i_size: 32 << 10,
                i_line: 64,
                d_size: 32 << 10,
                d_line: 32,
                s_size: 0x80000 << ss,
                s_line: if config & (1 << 13) != 0 { 128 } else { 64 },
            })
        }
    }
}

/// CACHE operation codes this module issues.
pub mod op {
    pub const INDEX_INVALIDATE_I: u8 = 0x00;
    pub const INDEX_WRITEBACK_INVALIDATE_D: u8 = 0x01;
    pub const INDEX_WRITEBACK_INVALIDATE_S: u8 = 0x03;
    pub const INDEX_STORE_TAG_I: u8 = 0x08;
    pub const INDEX_STORE_TAG_D: u8 = 0x09;
    pub const INDEX_STORE_TAG_S: u8 = 0x0b;
    /// R10000 only: write data (zero here) and its check bits.
    pub const INDEX_STORE_DATA_I: u8 = 0x1c;
    pub const INDEX_STORE_DATA_D: u8 = 0x1d;
    pub const INDEX_STORE_DATA_S: u8 = 0x1f;
}

pub const KSEG0: u32 = 0x8000_0000;

/// One CACHE instruction: the operation, the KSEG0 address and the TagLo to load first. TagHi and the
/// ECC register are zero throughout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cache {
    pub op: u8,
    pub addr: u32,
    pub tag_lo: u32,
}

/// Both ways of one R10000 index: the way is address bit 0.
fn both_ways(f: &mut impl FnMut(Cache), code: u8, addr: u32) {
    f(Cache { op: code, addr, tag_lo: 0 });
    f(Cache { op: code, addr: addr + 1, tag_lo: 0 });
}

/// One way's worth of an R10000 cache, `size / 2` bytes, from the top index down, `step` bytes apart.
fn r10000_sweep(f: &mut impl FnMut(Cache), code: u8, size: u32, step: u32) {
    let mut off = size / 2;
    while off > 0 {
        off -= step;
        both_ways(f, code, KSEG0 + off);
    }
}

/// Every operation that makes the caches empty and valid, in the PROM's order. R5000: index invalidate
/// of the instruction cache, and index store tag, with an invalid state, of the data cache. R10000: the
/// tags of both primaries and the secondary cleared, then the data arrays of all three written with
/// zero so their check bits are right (the PROM's two-step loop, line stepping aside: it steps the
/// secondary 64 bytes even for 128-byte lines, which stores each tag twice).
pub fn init_ops(g: &Geometry, mut f: impl FnMut(Cache)) {
    match g.cpu {
        Cpu::R5000 => {
            for off in (0..g.i_size).step_by(g.i_line as usize).rev() {
                f(Cache { op: op::INDEX_INVALIDATE_I, addr: KSEG0 + off, tag_lo: 0 });
            }
            for off in (0..g.d_size).step_by(g.d_line as usize).rev() {
                // physical tag from a made-up page, state field 0: invalid
                f(Cache { op: op::INDEX_STORE_TAG_D, addr: KSEG0 + off, tag_lo: (0x1000_0000 + off) >> 12 << 8 });
            }
        }
        Cpu::R10000 => {
            r10000_sweep(&mut f, op::INDEX_STORE_TAG_I, g.i_size, g.i_line);
            r10000_sweep(&mut f, op::INDEX_STORE_TAG_D, g.d_size, g.d_line);
            r10000_sweep(&mut f, op::INDEX_STORE_TAG_S, g.s_size, g.s_line);
            // data words, VA[13:2] with the way in bit 0: the first 16 KiB of each primary
            for code in [op::INDEX_STORE_DATA_D, op::INDEX_STORE_DATA_I] {
                for off in (0..g.d_size / 2).step_by(4) {
                    both_ways(&mut f, code, KSEG0 + off);
                }
            }
            // quadwords of the secondary, one way's worth
            for off in (0..g.s_size / 2).step_by(16) {
                both_ways(&mut f, op::INDEX_STORE_DATA_S, KSEG0 + off);
            }
        }
    }
}

/// ARC FlushAllCaches: write the data cache back, invalidate the instruction cache, then write the
/// secondary back, each by index from the top down. The R5000's way is address bit 14, so one pass
/// over the whole cache reaches both ways; the R10000 visits both ways of each index.
pub fn flush_ops(g: &Geometry, mut f: impl FnMut(Cache)) {
    match g.cpu {
        Cpu::R5000 => {
            for off in (0..g.i_size).step_by(g.i_line as usize).rev() {
                f(Cache { op: op::INDEX_INVALIDATE_I, addr: KSEG0 + off, tag_lo: 0 });
            }
            for off in (0..g.d_size).step_by(g.d_line as usize).rev() {
                f(Cache { op: op::INDEX_WRITEBACK_INVALIDATE_D, addr: KSEG0 + off, tag_lo: 0 });
            }
        }
        Cpu::R10000 => {
            r10000_sweep(&mut f, op::INDEX_WRITEBACK_INVALIDATE_D, g.d_size, g.d_line);
            r10000_sweep(&mut f, op::INDEX_INVALIDATE_I, g.i_size, g.i_line);
            r10000_sweep(&mut f, op::INDEX_WRITEBACK_INVALIDATE_S, g.s_size, g.s_line);
        }
    }
}

/// TLB entries the initialiser fills: 48 on the R5000, 64 on the R10000 family.
pub fn tlb_entries(cpu: Cpu) -> u32 {
    match cpu {
        Cpu::R5000 => 48,
        Cpu::R10000 => 64,
    }
}

/// EntryHi and EntryLo (both halves) of TLB entry `i`: a distinct 8 KiB pair in an unmapped segment, so
/// no entry can match or duplicate another, and EntryLo global, not valid and uncached (0x11). The R5000
/// takes the cached segment and the R10000 the uncached one, as the PROM does.
pub fn tlb_entry(cpu: Cpu, i: u32) -> (u32, u32) {
    let base = match cpu {
        Cpu::R5000 => KSEG0,
        Cpu::R10000 => 0xa000_0000,
    };
    let hi = base | (0x1000_0000 - 0x2000 * (tlb_entries(cpu) - 1 - i));
    (hi, (hi >> 12) << 6 | 0x11)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R5000 module of the O2: 32 KiB primaries (IC = DC = 3), 1 MiB secondary the stage leaves unused.
    const R5000_CONFIG: u32 = 1 << 20 | 1 << 12 | 3 << 9 | 3 << 6 | 3;
    /// R10000 module: IC = DC = 3, SS = 1 (1 MiB), SB clear (64-byte lines).
    const R10000_CONFIG: u32 = 3 << 29 | 3 << 26 | 1 << 16;

    fn ops(f: impl Fn(&mut dyn FnMut(Cache))) -> std::vec::Vec<Cache> {
        let mut v = std::vec::Vec::new();
        f(&mut |c| v.push(c));
        v
    }

    fn r5000() -> Geometry {
        geometry(Cpu::R5000, R5000_CONFIG).unwrap()
    }

    fn r10000() -> Geometry {
        geometry(Cpu::R10000, R10000_CONFIG).unwrap()
    }

    #[test]
    fn the_cpu_clock_vector_is_twice_the_count_rate_in_whole_mhz() {
        assert_eq!(cpu_mhz(100_000_000), 200);
        assert_eq!(cpu_mhz(97_500_000), 195);
        assert_eq!(cpu_mhz(87_370_000), 174, "truncated, as the PROM's vector is");
        assert_eq!(count_hz_from_cpu_mhz(195), Some(97_500_000));
        assert_eq!(count_hz_from_cpu_mhz(200), Some(100_000_000));
    }

    #[test]
    fn a_vector_that_reports_no_clock_gives_no_rate() {
        assert_eq!(count_hz_from_cpu_mhz(0), None);
        assert_eq!(count_hz_from_cpu_mhz(-1), None);
        assert_eq!(count_hz_from_cpu_mhz(i32::MAX), None, "past what a u32 Count rate holds");
    }

    /// An SPB at `SPB` whose private vector is a table of `entries` words at 0xa0001c00 with `entry` at index 12.
    fn spb(signature: u32, length: u32, entry: u32) -> impl Fn(u32) -> u32 {
        move |a| match a {
            SPB => signature,
            SPB_PRIVATE_LENGTH => length,
            SPB_PRIVATE_VECTOR => 0xa000_1c00,
            0xa000_1c30 => entry,
            _ => panic!("read of {a:#x}"),
        }
    }

    #[test]
    fn the_rate_comes_from_private_vector_12_through_the_spb() {
        let read = spb(SPB_SIGNATURE, 0x34, 0x8101_7e1c);
        assert_eq!(firmware_count_hz(&read, |f| if f == 0x8101_7e1c { 195 } else { 0 }), Some(97_500_000));
    }

    #[test]
    fn a_big_endian_block_is_read_swapped() {
        let native = spb(SPB_SIGNATURE, 0x34, 0x8101_7e1c);
        let read = |a| native(a).swap_bytes();
        // the vector pointer must be swapped back before the entry is read through it
        assert_eq!(firmware_count_hz(read, |f| if f == 0x8101_7e1c { 195 } else { 0 }), Some(97_500_000));
    }

    #[test]
    fn no_spb_a_short_private_vector_or_an_empty_slot_gives_no_rate() {
        let call = |_| 200;
        assert_eq!(firmware_count_hz(spb(0, 0x34, 1), call), None, "no ARCS signature");
        assert_eq!(firmware_count_hz(spb(SPB_SIGNATURE, 0x30, 1), call), None, "twelve entries");
        assert_eq!(firmware_count_hz(spb(SPB_SIGNATURE, 0x34, 0), call), None, "no function");
        assert_eq!(firmware_count_hz(spb(SPB_SIGNATURE, 0x34, 1), |_| 0), None, "the vector reports 0");
    }

    #[test]
    fn the_implementations_are_the_proms_and_the_hals() {
        assert_eq!([0x2321, 0x2821].map(cpu), [Some(Cpu::R5000); 2]);
        assert_eq!([0x0927, 0x0e23].map(cpu), [Some(Cpu::R10000); 2]);
        assert_eq!([0x2721, 0x0421, 0x0000].map(cpu), [None; 3], "RM7000, R4400 and nothing are refused");
    }

    #[test]
    fn k0_is_3_whatever_reset_left_and_the_rest_of_config_is_kept() {
        for k0 in 0..8 {
            assert_eq!(entry_config(Cpu::R10000, 0xe0ff_0000 | k0) & 7, 3);
        }
        assert_eq!(entry_config(Cpu::R10000, 0xe0ff_0000), 0xe0ff_0003);
    }

    #[test]
    fn the_r5000_loses_its_secondary_enable_and_nothing_else() {
        assert_eq!(entry_config(Cpu::R5000, R5000_CONFIG), R5000_CONFIG & !(1 << 12) & !7 | 3);
        assert_eq!(entry_config(Cpu::R10000, 1 << 12), 1 << 12 | 3, "bit 12 is not SE on the R10000");
    }

    #[test]
    fn geometry_comes_from_config() {
        assert_eq!((r5000().i_size, r5000().d_size, r5000().s_size), (32 << 10, 32 << 10, 0));
        let g = r10000();
        assert_eq!((g.i_size, g.i_line, g.d_size, g.d_line, g.s_size, g.s_line), (32 << 10, 64, 32 << 10, 32, 1 << 20, 64));
        assert_eq!(geometry(Cpu::R10000, R10000_CONFIG | 1 << 13).unwrap().s_line, 128);
        assert_eq!(geometry(Cpu::R10000, 3 << 16 | 1 << 29).unwrap().s_size, 4 << 20);
    }

    #[test]
    fn a_reserved_r10000_secondary_size_is_refused() {
        assert_eq!(geometry(Cpu::R10000, 6 << 16), None);
        assert_eq!(geometry(Cpu::R10000, 7 << 16), None);
    }

    #[test]
    fn the_r10000_sequence_is_the_proms_count() {
        // 17,920 + 5 S / 64 CACHE instructions (chips prom-sloader.md)
        let n = ops(|f| init_ops(&r10000(), f)).len();
        assert_eq!(n, 17_920 + 5 * (1 << 20) / 64);
    }

    #[test]
    fn the_r10000_clears_the_tags_then_zeroes_the_data_arrays() {
        let v = ops(|f| init_ops(&r10000(), f));
        let first = |code: u8| v.iter().position(|c| c.op == code).unwrap();
        assert!(first(op::INDEX_STORE_TAG_I) < first(op::INDEX_STORE_TAG_S));
        assert!(first(op::INDEX_STORE_TAG_S) < first(op::INDEX_STORE_DATA_D));
        assert!(v.iter().all(|c| c.tag_lo == 0), "every tag and data word is zero");
        let count = |code: u8| v.iter().filter(|c| c.op == code).count();
        assert_eq!((count(op::INDEX_STORE_TAG_I), count(op::INDEX_STORE_TAG_D)), (512, 1024));
        assert_eq!(count(op::INDEX_STORE_TAG_S), (1 << 20) / 64);
        assert_eq!((count(op::INDEX_STORE_DATA_I), count(op::INDEX_STORE_DATA_D)), (8192, 8192));
        assert_eq!(count(op::INDEX_STORE_DATA_S), (1 << 20) / 16);
    }

    #[test]
    fn every_r10000_index_is_visited_in_both_ways_once() {
        let v = ops(|f| init_ops(&r10000(), f));
        let mut tags_d: std::vec::Vec<u32> = v.iter().filter(|c| c.op == op::INDEX_STORE_TAG_D).map(|c| c.addr - KSEG0).collect();
        tags_d.sort();
        let want: std::vec::Vec<u32> = (0..512).flat_map(|i| [i * 32, i * 32 + 1]).collect();
        assert_eq!(tags_d, want);
    }

    #[test]
    fn a_128_byte_secondary_line_halves_the_secondary_tag_stores() {
        let g = geometry(Cpu::R10000, R10000_CONFIG | 1 << 13).unwrap();
        let n = ops(|f| init_ops(&g, f)).iter().filter(|c| c.op == op::INDEX_STORE_TAG_S).count();
        assert_eq!(n, (1 << 20) / 128);
    }

    #[test]
    fn the_r5000_invalidates_the_icache_and_stores_invalid_dcache_tags() {
        let v = ops(|f| init_ops(&r5000(), f));
        let i: std::vec::Vec<_> = v.iter().filter(|c| c.op == op::INDEX_INVALIDATE_I).collect();
        let d: std::vec::Vec<_> = v.iter().filter(|c| c.op == op::INDEX_STORE_TAG_D).collect();
        assert_eq!((i.len(), d.len(), v.len()), (1024, 1024, 2048), "32 KiB in 32-byte lines each");
        assert_eq!(i[0].addr, KSEG0 + 0x7fe0, "from the top down");
        assert!(d.iter().all(|c| c.tag_lo & 0xc0 == 0), "state field clear: invalid");
        assert_eq!(d[0].tag_lo, (0x1000_0000 + 0x7fe0) >> 12 << 8);
    }

    #[test]
    fn flush_writes_the_data_cache_back_before_the_secondary() {
        let v = ops(|f| flush_ops(&r10000(), f));
        let pos = |code: u8| v.iter().position(|c| c.op == code).unwrap();
        assert!(pos(op::INDEX_WRITEBACK_INVALIDATE_D) < pos(op::INDEX_WRITEBACK_INVALIDATE_S));
        assert!(v.iter().filter(|c| c.op == op::INDEX_WRITEBACK_INVALIDATE_S).count() == (1 << 20) / 64);
        let v = ops(|f| flush_ops(&r5000(), f));
        assert_eq!(v.iter().filter(|c| c.op == op::INDEX_WRITEBACK_INVALIDATE_D).count(), 1024);
        assert!(v.iter().all(|c| c.op != op::INDEX_WRITEBACK_INVALIDATE_S), "SE is clear: no secondary to flush");
    }

    #[test]
    fn tlb_entries_never_match_and_never_repeat() {
        for cpu in [Cpu::R5000, Cpu::R10000] {
            let mut seen = std::collections::BTreeSet::new();
            for i in 0..tlb_entries(cpu) {
                let (hi, lo) = tlb_entry(cpu, i);
                assert!(hi >= 0x8000_0000 && hi < 0xc000_0000, "{hi:#x} is in KSEG0 or KSEG1, which the TLB never translates");
                assert_eq!(hi & 0x1fff, 0, "an 8 KiB pair");
                assert_eq!(lo & 0x3f, 0x11, "global, invalid, uncached");
                assert!(seen.insert(hi), "{hi:#x} repeats");
            }
        }
    }

    #[test]
    fn the_r10000_entries_are_the_proms() {
        // entry 63 is 0xa0000000 | 0x10000000, and each lower entry is 0x2000 lower
        assert_eq!(tlb_entry(Cpu::R10000, 63).0, 0xb000_0000);
        assert_eq!(tlb_entry(Cpu::R10000, 62).0, 0xb000_0000 - 0x2000);
        assert_eq!(tlb_entry(Cpu::R10000, 63).1, 0xb000_0000 >> 12 << 6 | 0x11);
        assert_eq!(tlb_entry(Cpu::R5000, 47).0, 0x9000_0000);
    }
}
