//! CPU identification and the cache set-up's connection to the machine: the cache variables, the table of
//! cache operations, and the R10000 family's routines.
//!
//! The initialisers (`cache_select` and the family modules) are written against `cache_select::Hw`; `Real`
//! is the machine. The R10000's routines are Rust around single `cache` and CP0 instructions, issued in the
//! order SGI's are, because that sequence is what the machine sees. `icache_fill_tags` and `scache_probe`
//! are still SGI's instructions.

use core::arch::{asm, global_asm};

use crate::cache_select::{Hw, Routine, Word};
use crate::hw::*;
use crate::r10k_tags::*;
use crate::regs::*;
use crate::rt::Global;

/// Cache geometry: sizes, line sizes, index masks and the halves the flush loops start from. The assembly
/// reads these by name.
macro_rules! cache_words {
    ($($name:ident),*) => {$(
        #[unsafe(no_mangle)]
        pub static $name: Global<u32> = Global::new(0);
    )*};
}
cache_words!(
    ICACHE_SIZE, DCACHE_SIZE, SCACHE_SIZE, SCACHE_SIZE_COPY, TCACHE_SIZE, ICACHE_LINE, DCACHE_LINE, SCACHE_LINE,
    TCACHE_LINE, ICACHE_MASK, DCACHE_MASK, SCACHE_MASK, DCACHE_HALF, ICACHE_HALF, SCACHE_HALF, WAY_STRIDE
);

/// Set once the CPU is initialised.
#[unsafe(no_mangle)]
pub static CPU_READY: Global<u32> = Global::new(0);
/// 0 for the R4600/R4700/R5000/RM7000 cache operations, 1 for the R4000/R4400's, 2 for the R10000 family's;
/// the range operations visit the secondary cache only when it is not 0.
#[unsafe(no_mangle)]
pub static CACHE_KIND: Global<u32> = Global::new(0);

/// One routine of the table: takes an address, or ignores it.
pub type CacheOp = unsafe extern "C" fn(u32);

/// The cache-operation table: addresses of routines, the flush-all and the probe in the last two slots.
#[unsafe(no_mangle)]
pub static CACHE_TABLE: Global<[u32; 32]> = Global::new([0; 32]);

/// The slots the range operation calls.
const SLOT_ICACHE_INDEX_INV: usize = 0;
const SLOT_DCACHE_INDEX_INV: usize = 10;
const SLOT_SCACHE_INDEX_INV: usize = 20;

unsafe extern "C" {
    fn icache_fill_tags(a: u32);
    fn scache_probe(a: u32);
}

/// The address of a table routine.
fn address(r: Routine) -> u32 {
    use crate::{cache_op_stubs as s, cache_r4x00 as r4, cache_r5000 as r5, cache_rm7000 as rm};
    (match r {
        Routine::Nop => s::cache_op_nop as *const () as usize,
        Routine::IndexInvalidateI => s::cache_op_index_invalidate_i as *const () as usize,
        Routine::IndexLoadTagI => s::cache_op_index_load_tag_i as *const () as usize,
        Routine::IndexStoreTagI => s::cache_op_index_store_tag_i as *const () as usize,
        Routine::HitInvalidateI => s::cache_op_hit_invalidate_i as *const () as usize,
        Routine::FillI => s::cache_op_fill_i as *const () as usize,
        Routine::FillISecond => s::cache_op_fill_i_second as *const () as usize,
        Routine::IndexWbInvalD => s::cache_op_index_wb_inval_d as *const () as usize,
        Routine::IndexLoadTagD => s::cache_op_index_load_tag_d as *const () as usize,
        Routine::IndexStoreTagD => s::cache_op_index_store_tag_d as *const () as usize,
        Routine::CreateDirtyExclusiveD => s::cache_op_create_dirty_exclusive_d as *const () as usize,
        Routine::HitInvalidateD => s::cache_op_hit_invalidate_d as *const () as usize,
        Routine::HitWbInvalD => s::cache_op_hit_wb_inval_d as *const () as usize,
        Routine::HitWbInvalDSecond => s::cache_op_hit_wb_inval_d_second as *const () as usize,
        Routine::IndexWbInvalS => s::cache_op_index_wb_inval_s as *const () as usize,
        Routine::IndexLoadTagS => s::cache_op_index_load_tag_s as *const () as usize,
        Routine::IndexStoreTagS => s::cache_op_index_store_tag_s as *const () as usize,
        Routine::CreateDirtyExclusiveS => s::cache_op_create_dirty_exclusive_s as *const () as usize,
        Routine::HitInvalidateS => s::cache_op_hit_invalidate_s as *const () as usize,
        Routine::HitWbInvalS => s::cache_op_hit_wb_inval_s as *const () as usize,
        Routine::HitWbInvalSSecond => s::cache_op_hit_wb_inval_s_second as *const () as usize,
        Routine::HitSetVirtualSd => s::cache_op_hit_set_virtual_sd as *const () as usize,
        Routine::R10kFlushAll => cache_flush_all as *const () as usize,
        Routine::R10kIcacheIndexInv => icache_index_inv as *const () as usize,
        Routine::R10kIcacheFillTags => icache_fill_tags as *const () as usize,
        Routine::R10kIcacheFill => icache_fill as *const () as usize,
        Routine::R10kIcacheHitInv18 => icache_hit_inv_18 as *const () as usize,
        Routine::R10kIcacheHitInv1c => icache_hit_inv_1c as *const () as usize,
        Routine::R10kNothing => cache_nothing as *const () as usize,
        Routine::R10kDcacheIndexInv => dcache_index_inv as *const () as usize,
        Routine::R10kDcacheSetTags => dcache_set_tags as *const () as usize,
        Routine::R10kDcacheProbe => dcache_probe as *const () as usize,
        Routine::R10kDcacheOp19 => dcache_op_19 as *const () as usize,
        Routine::R10kDcacheOp1d => dcache_op_1d as *const () as usize,
        Routine::R10kScacheIndexInv => scache_index_inv as *const () as usize,
        Routine::R10kScacheSetTags => scache_set_tags as *const () as usize,
        Routine::R10kDcacheOp17 => dcache_op_17 as *const () as usize,
        Routine::R10kDcacheOp1b => dcache_op_1b as *const () as usize,
        Routine::R10kDcacheOp1f => dcache_op_1f as *const () as usize,
        Routine::R10kScacheProbe => scache_probe as *const () as usize,
        Routine::R5000FlushAll => r5::r5000_flush_all as *const () as usize,
        Routine::R5000Probe => r5::r5000_probe as *const () as usize,
        Routine::R4x00FlushAll => r4::r4x00_flush_all as *const () as usize,
        Routine::R4x00Probe => r4::r4x00_probe as *const () as usize,
        Routine::Rm7000FlushAll => rm::rm7000_flush_all as *const () as usize,
        Routine::Rm7000Probe => rm::rm7000_probe as *const () as usize,
        Routine::Rm7000IcacheIndexInv => rm::rm7000_icache_index_inv as *const () as usize,
        Routine::Rm7000DcacheIndexInv => rm::rm7000_dcache_index_inv as *const () as usize,
    }) as u32
}

/// The machine under the cache initialisers: the real variables, table and CP0.
struct Real;

impl Real {
    fn word(w: Word) -> &'static Global<u32> {
        match w {
            Word::ISize => &ICACHE_SIZE,
            Word::DSize => &DCACHE_SIZE,
            Word::SSize => &SCACHE_SIZE,
            Word::SSizeCopy => &SCACHE_SIZE_COPY,
            Word::TSize => &TCACHE_SIZE,
            Word::ILine => &ICACHE_LINE,
            Word::DLine => &DCACHE_LINE,
            Word::SLine => &SCACHE_LINE,
            Word::TLine => &TCACHE_LINE,
            Word::IMask => &ICACHE_MASK,
            Word::DMask => &DCACHE_MASK,
            Word::SMask => &SCACHE_MASK,
            Word::DHalf => &DCACHE_HALF,
            Word::IHalf => &ICACHE_HALF,
            Word::SHalf => &SCACHE_HALF,
            Word::WayStride => &WAY_STRIDE,
            Word::Kind => &CACHE_KIND,
            Word::Ready => &CPU_READY,
            Word::DmaMask => unreachable!(),
        }
    }
}

impl Hw for Real {
    fn read_prid(&mut self) -> u32 {
        prid_normalised()
    }

    fn read_config(&mut self) -> u32 {
        config()
    }

    fn get(&self, w: Word) -> u32 {
        *Self::word(w).get()
    }

    fn set(&mut self, w: Word, v: u32) {
        if w == Word::DmaMask {
            crate::malloc_heap::set_dma_align_mask(v);
        } else {
            *Self::word(w).get() = v;
        }
    }

    fn slot(&mut self, i: usize, r: Routine) {
        CACHE_TABLE.get()[i] = address(r);
    }

    fn unsupported_cpu(&mut self, family: u32) {
        unsafe { crate::libc_stdio::printf_console(crate::cache_select::UNSUPPORTED_FORMAT.as_ptr(), family) };
        crate::assert_panic::assert_fail(
            crate::cache_select::ASSERT_EXPR.as_ptr(),
            crate::cache_select::ASSERT_FILE.as_ptr(),
            crate::cache_select::ASSERT_LINE,
        );
    }

    fn r4x00_scache_size(&mut self) -> u32 {
        unsafe { crate::cache_r4x00::r4x00_scache_size() }
    }

    fn rm7000_reset_tags(&mut self) -> u32 {
        unsafe { crate::cache_rm7000::rm7000_reset_tags() }
    }
}

/// The routine in table slot `i`.
fn op(i: usize) -> CacheOp {
    unsafe { core::mem::transmute::<usize, CacheOp>(CACHE_TABLE.get()[i] as usize) }
}

/// The CPU family byte: PRId bits 15:8, with the R5000's second part number (0x28) folded onto the first
/// (0x23).
pub fn family() -> u32 {
    (prid_normalised() >> 8) & 0xff
}

/// PRId with the second R5000 part number rewritten to the first.
pub fn prid_normalised() -> u32 {
    let id = prid();
    crate::cache_select::normalise_prid(id, prid())
}

/// Read the cache geometry from Config and select the cache routines.
#[inline(never)]
pub fn init() {
    crate::cache_select::init(&mut Real);
}

/// SGI's FlushAllCaches.
pub fn flush_all() {
    unsafe { op(crate::cache_select::SLOT_FLUSH_ALL)(0) }
}

/// Write back and invalidate the lines of every cache that hold `len` bytes
/// from `addr`, which is a cached address or its uncached alias.
pub fn cache_wb_inval(addr: u32, len: u32) {
    let start = (addr & CACHE_ADDR_MASK) | KSEG0;
    let end = start.wrapping_add(len);
    let line_loop = |line: u32, mask: u32, slot: usize| {
        let last = end & !mask;
        let mut p = start & !mask;
        sync();
        loop {
            unsafe { op(slot)(p) };
            p = p.wrapping_add(line);
            if last < p {
                break;
            }
        }
    };
    line_loop(*ICACHE_LINE.get(), *ICACHE_MASK.get(), SLOT_ICACHE_INDEX_INV);
    line_loop(*DCACHE_LINE.get(), *DCACHE_MASK.get(), SLOT_DCACHE_INDEX_INV);
    if *SCACHE_SIZE.get() != 0 && *CACHE_KIND.get() != 0 {
        line_loop(*SCACHE_LINE.get(), *SCACHE_MASK.get(), SLOT_SCACHE_INDEX_INV);
    }
}

/// The table slots the range operation below calls: hit write-back and invalidate of the primary data
/// cache (the slot's line size is `DCACHE_LINE`) and of the secondary cache.
const SLOT_DCACHE_HIT_WB_INV: usize = 14;
const SLOT_SCACHE_HIT_WB_INV: usize = 24;

/// The probe the table's last slot holds, called with the range's bounds.
fn cache_probe(a: u32, b: u32, c: u32, d: u32) -> u32 {
    let f = unsafe { core::mem::transmute::<usize, unsafe extern "C" fn(u32, u32, u32, u32) -> u32>(CACHE_TABLE.get()[crate::cache_select::SLOT_PROBE] as usize) };
    unsafe { f(a, b, c, d) }
}

/// Copy `[from, to)` through the uncached alias: the partial lines at the ends of a range that will be
/// invalidated are written back to memory first.
fn copy_through_uncached(mut from: u32, to: u32) {
    while from < to {
        let byte = r8(from);
        w8(from | KSEG1, byte);
        from = from.wrapping_add(1);
    }
}

/// SGI's range operation for a buffer the device writes: make memory current at the edges (when the probe
/// says those lines are dirty), then walk the data and secondary caches by hit operations.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn cache_range_op_a(addr: u32, len: u32) {
    let start = (addr & 0x5fff_ffff) | KSEG0;
    let end = start.wrapping_add(len);
    let secondary = *SCACHE_SIZE.get() != 0 && *CACHE_KIND.get() != 0;
    let (mask, line) = if secondary { (*SCACHE_MASK.get(), *SCACHE_LINE.get()) } else { (*DCACHE_MASK.get(), *DCACHE_LINE.get()) };
    let end_line = end & !mask;
    let first_line = start & !mask;
    let limit = end_line.wrapping_add(line);
    if cache_probe(start, limit, start, end) != 0 && first_line < start {
        copy_through_uncached(first_line, start);
    }
    if cache_probe(end_line, limit, start, end) != 0 && end < limit {
        copy_through_uncached(end, limit);
    }
    let mask = !*DCACHE_MASK.get();
    let (last, mut p) = (end & mask, start & mask);
    sync();
    loop {
        unsafe { op(SLOT_DCACHE_HIT_WB_INV)(p) };
        p = p.wrapping_add(*DCACHE_LINE.get());
        if last < p {
            break;
        }
    }
    if secondary {
        let mask = !*SCACHE_MASK.get();
        let (last, mut p) = (end & mask, start & mask);
        sync();
        loop {
            unsafe { op(SLOT_SCACHE_HIT_WB_INV)(p) };
            p = p.wrapping_add(*SCACHE_LINE.get());
            if last < p {
                break;
            }
        }
    }
}

/// A one-`cache`-instruction routine of the table: the operation on the address in `a0`.
macro_rules! cache_stub {
    ($name:ident, $op:literal) => {
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".text.cacheops")]
        #[inline(never)]
        pub unsafe extern "C" fn $name(a: u32) {
            unsafe { asm!(".set push", ".set noat", concat!("cache ", $op, ", 0({a})"), ".set pop", a = in(reg) a, options(nostack)) }
        }
    };
}

/// Index-invalidate both ways of a set: way 1 first, two spacer instructions, then way 0.
macro_rules! index_inv {
    ($name:ident, $op:literal) => {
        #[unsafe(no_mangle)]
        #[unsafe(link_section = ".text.cacheops")]
        #[inline(never)]
        pub unsafe extern "C" fn $name(a: u32) {
            unsafe {
                asm!(".set push", ".set noat", concat!("cache ", $op, ", 1({a})"), "nop", "nop", concat!("cache ", $op, ", 0({a})"),
                    ".set pop", a = in(reg) a, options(nostack))
            }
        }
    };
}

cache_stub!(icache_fill, "0x14");
cache_stub!(icache_hit_inv_18, "0x18");
cache_stub!(icache_hit_inv_1c, "0x1c");
cache_stub!(dcache_op_19, "0x19");
cache_stub!(dcache_op_1d, "0x1d");
cache_stub!(dcache_op_1b, "0x1b");
cache_stub!(dcache_op_1f, "0x1f");
index_inv!(icache_index_inv, "0x0");
index_inv!(dcache_index_inv, "0x1");
index_inv!(scache_index_inv, "0x3");

/// A table slot that does nothing.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
pub unsafe extern "C" fn cache_nothing(_a: u32) {}

fn word(w: &Global<u32>) -> u32 {
    unsafe { core::ptr::read_volatile(w.get()) }
}

/// Writes back and invalidates the whole of each cache, one set at a time from the top: the instruction
/// cache by way, then the data cache, then the secondary cache when it has a size. Each loop issues the
/// index operation on both ways and a fill after, as SGI's does.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
pub unsafe extern "C" fn cache_flush_all(_a: u32) {
    // The loops run from their uncached alias; the fill operation first brings that line in.
    let alias = (flush_loops as *const () as usize as u32) | 0xa000_0000;
    unsafe {
        asm!(".set push", ".set noat", "cache 0x14, 0({a})", ".set pop", a = in(reg) alias, options(nostack));
        core::mem::transmute::<u32, unsafe extern "C" fn()>(alias)();
    }
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
unsafe extern "C" fn flush_loops() {
    let (ihalf, iline) = (word(&ICACHE_HALF), word(&ICACHE_LINE));
    flush_set_loop::<0x0>(ihalf, iline);
    let (dhalf, dline) = (word(&DCACHE_HALF), word(&DCACHE_LINE));
    let (shalf, sline) = (word(&SCACHE_HALF), word(&SCACHE_LINE));
    flush_set_loop::<0x1>(dhalf, dline);
    if shalf != 0 {
        flush_set_loop::<0x3>(shalf, sline);
    }
}

/// Index operation `OP` on both ways of every set below `half`, from the top, then the fill.
#[inline(always)]
fn flush_set_loop<const OP: u32>(half: u32, line: u32) {
    let mut i = half.wrapping_sub(line) as i32;
    loop {
        let p = 0x8000_0000 | i as u32;
        i = i.wrapping_sub(line as i32);
        unsafe {
            match OP {
                0 => asm!(".set push", ".set noat", "cache 0x0, 0({p})", "nop", "cache 0x0, 1({p})", "nop", "cache 0x14, 0({p})", ".set pop", p = in(reg) p, options(nostack)),
                1 => asm!(".set push", ".set noat", "cache 0x1, 0({p})", "nop", "cache 0x1, 1({p})", "nop", "cache 0x14, 0({p})", ".set pop", p = in(reg) p, options(nostack)),
                _ => asm!(".set push", ".set noat", "cache 0x3, 0({p})", "nop", "cache 0x3, 1({p})", "nop", "cache 0x14, 0({p})", ".set pop", p = in(reg) p, options(nostack)),
            }
        }
        if i < 0 {
            break;
        }
    }
}

/// Primary data cache: index-invalidate both ways, then store the tag for `a` with the cleared-state word.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
pub unsafe extern "C" fn dcache_set_tags(a: u32) {
    unsafe {
        asm!(".set push", ".set noat", "cache 0x1, 1({a})", "cache 0x1, 0({a})", "mtc0 {hi}, $29", "mtc0 {lo}, $28", "nop", "nop", "cache 0x9, 0({a})",
            ".set pop", a = in(reg) a, hi = in(reg) DCACHE_TAG_HI, lo = in(reg) dcache_tag_lo(a), options(nostack))
    }
}

/// Secondary cache: the primary tag first, then the secondary's.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
pub unsafe extern "C" fn scache_set_tags(a: u32) {
    unsafe {
        dcache_set_tags(a);
        asm!(".set push", ".set noat", "cache 0x3, 1({a})", "cache 0x3, 0({a})", "mtc0 {hi}, $29", "mtc0 {lo}, $28", "nop", "nop", "cache 0xb, 0({a})",
            ".set pop", a = in(reg) a, hi = in(reg) SCACHE_TAG_HI, lo = in(reg) scache_tag_lo(a), options(nostack))
    }
}

/// The tag of way `W` after a index-load-tag, with two spacer instructions as SGI's has.
#[inline(always)]
fn dcache_tag<const W: u32>(a: u32) -> u32 {
    let tag: u32;
    unsafe {
        match W {
            0 => asm!(".set push", ".set noat", "cache 0x5, 0({a})", "nop", "nop", "mfc0 {t}, $28", ".set pop", a = in(reg) a, t = out(reg) tag, options(nostack)),
            _ => asm!(".set push", ".set noat", "cache 0x5, 1({a})", "nop", "nop", "mfc0 {t}, $28", ".set pop", a = in(reg) a, t = out(reg) tag, options(nostack)),
        }
    }
    tag
}

/// Looks `a` up in both ways of the primary data cache; on a hit writes the line back and touches it.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
pub unsafe extern "C" fn dcache_probe(a: u32) {
    if dcache_tag_hits(a, dcache_tag::<0>(a)) || dcache_tag_hits(a, dcache_tag::<1>(a)) {
        unsafe {
            asm!(".set push", ".set noat", "cache 0x15, 0({a})", "nop", "nop", ".set pop", a = in(reg) a, options(nostack));
            let _ = core::ptr::read_volatile(a as usize as *const u32);
        }
    }
}

/// Write-back-invalidate by address, then, when Status bit 18 is set, a load of the line.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.cacheops")]
#[inline(never)]
pub unsafe extern "C" fn dcache_op_17(a: u32) {
    let status: u32;
    unsafe {
        asm!(".set push", ".set noat", "cache 0x17, 0({a})", "nop", "mfc0 {s}, $12", ".set pop", a = in(reg) a, s = out(reg) status, options(nostack));
        if status & 0x4_0000 != 0 {
            let _ = core::ptr::read_volatile(a as usize as *const u32);
        }
    }
}

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3

    .section .text.cacheops, "ax"
    .globl icache_fill_tags
icache_fill_tags:
            addiu $29,$29,-176             # 81006640
            sd $8,128($29)                 # 81006644
            lui $8,%hi(ICACHE_LINE)        # 81006648
            lw $8,%lo(ICACHE_LINE)($8)     # 8100664c
            sd $10,112($29)                # 81006650
            sd $9,120($29)                 # 81006654
            addi $10,$8,-1                 # 81006658
            nor $10,$10,$0                 # 8100665c
            and $9,$9,$4                   # 81006660
            sw $9,168($29)                 # 81006664
            lui $10,0xa000                 # 81006668
            or $9,$9,$10                   # 8100666c
            sw $9,164($29)                 # 81006670
            lui $9,%hi(icache_fill_tags_uncached)          # 81006674
            addiu $9,$9,%lo(icache_fill_tags_uncached)     # 81006678
            or $10,$10,$9                  # 8100667c
            sd $31,136($29)                # 81006680
            jr $10                         # 81006684
            sd $11,104($29)                # 81006688
icache_fill_tags_uncached:
            mtc0 $0,$29                    # 8100668c
            lw $9,168($29)                 # 81006690
            lw $11,164($29)                # 81006694
            cache 0x0,0($9)                # 81006698
icache_fill_tags_loop:
            lw $10,0($11)                  # 8100669c
            mtc0 $10,$28                   # 810066a0
            addi $8,$8,-4                  # 810066a4
            addi $11,$11,4                 # 810066a8
            cache 0x1c,0($9)               # 810066ac
            bgtz $8,icache_fill_tags_loop              # 810066b0
            addi $9,$9,4                   # 810066b4
            sll $8,$4,0x3                  # 810066b8
            srl $8,$8,0xf                  # 810066bc
            sll $8,$8,0x8                  # 810066c0
            ori $8,$8,0x48                 # 810066c4
            mtc0 $8,$28                    # 810066c8
            lw $9,168($29)                 # 810066cc
            cache 0x8,0($9)                # 810066d0
            ld $31,136($29)                # 810066d4
            ld $8,128($29)                 # 810066d8
            ld $9,120($29)                 # 810066dc
            ld $10,112($29)                # 810066e0
            ld $11,104($29)                # 810066e4
            jr $31                         # 810066e8
            addiu $29,$29,176              # 810066ec
    .globl scache_probe
scache_probe:
            addiu $29,$29,-176             # 810068e4
            sd $8,120($29)                 # 810068e8
            lui $8,%hi(DCACHE_MASK)        # 810068ec
            lw $8,%lo(DCACHE_MASK)($8)     # 810068f0
            sd $9,112($29)                 # 810068f4
            sd $1,136($29)                 # 810068f8
            nor $8,$8,$0                   # 810068fc
            sd $31,128($29)                # 81006900
            sd $10,104($29)                # 81006904
            sd $4,96($29)                  # 81006908
            and $9,$4,$8                   # 8100690c
            cache 0x5,0($9)                # 81006910
            nop                            # 81006914
            nop                            # 81006918
            mfc0 $8,$28                    # 8100691c
            nop                            # 81006920
            nop                            # 81006924
            srl $8,$8,0x6                  # 81006928
            andi $10,$8,0x3                # 8100692c
            beqz $10,scache_probe_way1             # 81006930
            nop                            # 81006934
            sll $10,$4,0x3                 # 81006938
            srl $8,$8,0x2                  # 8100693c
            srl $10,$10,0xf                # 81006940
            bne $8,$10,scache_probe_way1           # 81006944
            nop                            # 81006948
            b scache_probe_done                    # 8100694c
            li $2,1                        # 81006950
scache_probe_way1:
            cache 0x5,1($9)                # 81006954
            nop                            # 81006958
            nop                            # 8100695c
            mfc0 $8,$28                    # 81006960
            nop                            # 81006964
            nop                            # 81006968
            srl $8,$8,0x6                  # 8100696c
            andi $10,$8,0x3                # 81006970
            beqz $10,scache_probe_way2             # 81006974
            nop                            # 81006978
            sll $10,$4,0x3                 # 8100697c
            srl $8,$8,0x2                  # 81006980
            srl $10,$10,0xf                # 81006984
            bne $8,$10,scache_probe_way2           # 81006988
            nop                            # 8100698c
            b scache_probe_done                    # 81006990
            li $2,1                        # 81006994
scache_probe_way2:
            cache 0x7,0($9)                # 81006998
            nop                            # 8100699c
            nop                            # 810069a0
            mfc0 $8,$28                    # 810069a4
            srl $8,$8,0xa                  # 810069a8
            andi $10,$8,0x3                # 810069ac
            beqz $10,scache_probe_way3             # 810069b0
            nop                            # 810069b4
            sll $10,$4,0x3                 # 810069b8
            srl $8,$8,0x2                  # 810069bc
            srl $10,$10,0x15               # 810069c0
            bne $8,$10,scache_probe_way3           # 810069c4
            nop                            # 810069c8
            b scache_probe_done                    # 810069cc
            li $2,1                        # 810069d0
scache_probe_way3:
            cache 0x7,1($9)                # 810069d4
            nop                            # 810069d8
            nop                            # 810069dc
            mfc0 $8,$28                    # 810069e0
            nop                            # 810069e4
            nop                            # 810069e8
            srl $8,$8,0xa                  # 810069ec
            andi $10,$8,0x3                # 810069f0
            beqz $10,scache_probe_miss             # 810069f4
            nop                            # 810069f8
            sll $10,$4,0x3                 # 810069fc
            srl $8,$8,0x2                  # 81006a00
            srl $10,$10,0x15               # 81006a04
            bne $8,$10,scache_probe_miss           # 81006a08
            nop                            # 81006a0c
            b scache_probe_done                    # 81006a10
            li $2,1                        # 81006a14
scache_probe_miss:
            move $2,$0                     # 81006a18
scache_probe_done:
            ld $31,128($29)                # 81006a1c
            ld $1,136($29)                 # 81006a20
            ld $8,120($29)                 # 81006a24
            ld $9,112($29)                 # 81006a28
            ld $10,104($29)                # 81006a2c
            ld $4,96($29)                  # 81006a30
            jr $31                         # 81006a34
            addiu $29,$29,176              # 81006a38
            nop                            # 81006a3c
sync_helper:
            sync                           # 81006a40
            jr $31                         # 81006a44
            nop                            # 81006a48
    "#
);
