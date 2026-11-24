//! The CPU-family dispatch of the cache set-up, the names every initialiser uses for the cache variables and
//! table routines, and the R10000 family's initialiser. The initialisers run against `Hw` so a host test can
//! replay SGI's stores and reads; the target's `Hw` is in `cpu`.

use crate::cache_config_decode::{fill_nop, load_cache_stub_table};
use crate::regs::{PRID_R5000, PRID_RM5200};

/// A cache variable. `Ready` is the flag the rest of the firmware reads once the CPU is set up; `DmaMask` is
/// the heap's DMA alignment mask, which the initialisers keep in step with the cache line size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    ISize,
    DSize,
    SSize,
    SSizeCopy,
    TSize,
    ILine,
    DLine,
    SLine,
    TLine,
    IMask,
    DMask,
    SMask,
    DHalf,
    IHalf,
    SHalf,
    WayStride,
    Kind,
    DmaMask,
    Ready,
}

/// A routine of the cache-operation table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Routine {
    // The one-instruction stubs the table starts from.
    Nop,
    IndexInvalidateI,
    IndexLoadTagI,
    IndexStoreTagI,
    HitInvalidateI,
    FillI,
    FillISecond,
    IndexWbInvalD,
    IndexLoadTagD,
    IndexStoreTagD,
    CreateDirtyExclusiveD,
    HitInvalidateD,
    HitWbInvalD,
    HitWbInvalDSecond,
    IndexWbInvalS,
    IndexLoadTagS,
    IndexStoreTagS,
    CreateDirtyExclusiveS,
    HitInvalidateS,
    HitWbInvalS,
    HitWbInvalSSecond,
    HitSetVirtualSd,
    // The R10000 family's.
    R10kFlushAll,
    R10kIcacheIndexInv,
    R10kIcacheFillTags,
    R10kIcacheFill,
    R10kIcacheHitInv18,
    R10kIcacheHitInv1c,
    R10kNothing,
    R10kDcacheIndexInv,
    R10kDcacheSetTags,
    R10kDcacheProbe,
    R10kDcacheOp19,
    R10kDcacheOp1d,
    R10kScacheIndexInv,
    R10kScacheSetTags,
    R10kDcacheOp17,
    R10kDcacheOp1b,
    R10kDcacheOp1f,
    R10kScacheProbe,
    // The R4600/R4700/R5000, R4000/R4400 and RM7000's flush-all and probe routines, and the RM7000's
    // index operations that touch every way.
    R5000FlushAll,
    R5000Probe,
    R4x00FlushAll,
    R4x00Probe,
    Rm7000FlushAll,
    Rm7000Probe,
    Rm7000IcacheIndexInv,
    Rm7000DcacheIndexInv,
}

/// The table's 32 slots: SGI's 30 operation slots, then the flush-all routine and the probe.
pub const SLOT_FLUSH_ALL: usize = 30;
pub const SLOT_PROBE: usize = 31;

/// What the table starts from (SGI's pointer table of 30 stubs).
pub const DEFAULT_SLOTS: [Routine; 30] = {
    use Routine::*;
    [
        IndexInvalidateI, IndexLoadTagI, IndexStoreTagI, Nop, HitInvalidateI, FillI, FillISecond, Nop, Nop, Nop,
        IndexWbInvalD, IndexLoadTagD, IndexStoreTagD, CreateDirtyExclusiveD, HitInvalidateD, HitWbInvalD,
        HitWbInvalDSecond, Nop, Nop, Nop, IndexWbInvalS, IndexLoadTagS, IndexStoreTagS, CreateDirtyExclusiveS,
        HitInvalidateS, HitWbInvalS, HitWbInvalSSecond, HitSetVirtualSd, Nop, Nop,
    ]
};

/// What an initialiser needs from the machine: CP0 reads, the cache variables, the table and the two
/// assembly helpers that issue `cache` and CP0 requests.
pub trait Hw {
    /// PRId, with implementation 0x28 read as 0x23.
    fn read_prid(&mut self) -> u32;
    fn read_config(&mut self) -> u32;
    fn get(&self, w: Word) -> u32;
    fn set(&mut self, w: Word, v: u32);
    fn slot(&mut self, i: usize, r: Routine);
    /// Print the unsupported-CPU message for `family` and assert.
    fn unsupported_cpu(&mut self, family: u32);
    /// R4000/R4400: size the secondary cache by writing tags, from the uncached alias.
    fn r4x00_scache_size(&mut self) -> u32;
    /// RM7000: clear the cache tags from the uncached alias; returns Config as it ends.
    fn rm7000_reset_tags(&mut self) -> u32;
}

/// PRId implementations (bits 15:8) with their own initialiser.
const FAMILY_R4X00: u32 = 0x04;
const FAMILY_R10000: u32 = 0x09;
const FAMILY_R12000: u32 = 0x0e;
const FAMILY_R4600: u32 = 0x20;
const FAMILY_R4700: u32 = 0x21;
const FAMILY_R46XX_OTHER: u32 = 0x22;
const FAMILY_R5000: u32 = 0x23;
const FAMILY_RM7000: u32 = 0x27;

// 0x81049b30, 0x81049b5c, 0x81049b68
pub const UNSUPPORTED_FORMAT: &[u8] = b"Not supported CPU type. PRid<impl>=0x%x\n\0";
pub const ASSERT_EXPR: &[u8] = b"IMPOSSIBLE\0";
pub const ASSERT_FILE: &[u8] = b"cache_mi.c\0";
pub const ASSERT_LINE: u32 = 233;

/// PRId as the firmware reads it: the first read, unless the implementation byte of the second is the
/// RM5200's, in which case the R5000's. SGI's code reads the register twice.
pub fn normalise_prid(first: u32, second: u32) -> u32 {
    if second & 0xff00 == PRID_RM5200 { (first & 0xff) | PRID_R5000 } else { first }
}

/// The variables the dispatch clears first, in SGI's order.
const CLEARED: [Word; 15] = {
    use Word::*;
    [SSizeCopy, SSize, DSize, ISize, SLine, DLine, ILine, SMask, DMask, IMask, SHalf, IHalf, DHalf, Kind, WayStride]
};

/// Clear the cache variables, run the initialiser of the CPU's family and mark the CPU ready.
pub fn init<H: Hw>(h: &mut H) {
    let family = (h.read_prid() >> 8) & 0xff;
    for w in CLEARED {
        h.set(w, 0);
    }
    match family {
        FAMILY_R10000 | FAMILY_R12000 => init_r10000(h),
        FAMILY_RM7000 => crate::cache_rm7000::init(h),
        FAMILY_R5000 => crate::cache_r5000::init(h),
        FAMILY_R4600 | FAMILY_R4700 | FAMILY_R46XX_OTHER => crate::cache_r46xx::init(h),
        FAMILY_R4X00 => crate::cache_r4x00::init(h),
        _ => h.unsupported_cpu(family),
    }
    h.set(Word::Ready, 1);
}

/// R10000 and R12000: sizes from Config, fixed line sizes.
fn init_r10000<H: Hw>(h: &mut H) {
    use Word::*;
    let config = h.read_config();
    h.set(ISize, 0x1000 << (config >> 29));
    h.set(ILine, 0x40);
    h.set(IMask, 0x3f);
    h.set(DSize, 0x1000 << ((config >> 26) & 7));
    h.set(DLine, 0x20);
    h.set(DMask, 0x1f);
    let sel = (config >> 16) & 7;
    // SGI's code spins here for a secondary-cache field it has no size for.
    while sel > 5 {}
    let ssize = 0x80000u32 << sel;
    h.set(SSize, ssize);
    h.set(SSizeCopy, ssize);
    // With Config bit 13 set SGI's code leaves the whole cache size in the line-size word; it is kept.
    let sline = if (config >> 13) & 1 != 0 { ssize } else { 0x40 };
    h.set(SLine, sline);
    h.set(SMask, sline.wrapping_sub(1));
    h.set(DmaMask, sline.wrapping_sub(1));
    h.set(DHalf, h.get(DSize) >> 1);
    h.set(IHalf, h.get(DSize) >> 1);
    h.set(SHalf, h.get(SSize) >> 1);
    load_cache_stub_table(h, 30);
    use Routine::*;
    for (i, r) in [
        (0, R10kIcacheIndexInv), (3, R10kIcacheFill), (8, R10kIcacheHitInv18), (9, R10kIcacheHitInv1c),
        (5, R10kIcacheFillTags), (6, R10kNothing), (10, R10kDcacheIndexInv), (13, R10kDcacheSetTags),
        (16, R10kDcacheProbe), (18, R10kDcacheOp19), (19, R10kDcacheOp1d),
    ] {
        h.slot(i, r);
    }
    if h.get(SSize) != 0 {
        for (i, r) in [
            (20, R10kScacheIndexInv), (23, R10kScacheSetTags), (26, R10kDcacheOp17), (28, R10kDcacheOp1b),
            (29, R10kDcacheOp1f),
        ] {
            h.slot(i, r);
        }
    } else {
        // SGI's code fills slots 5 to 14 here, not the secondary cache's 20 to 29; never reached, the size is not 0.
        fill_nop(h, 5, 10);
    }
    h.slot(SLOT_FLUSH_ALL, R10kFlushAll);
    h.slot(SLOT_PROBE, R10kScacheProbe);
    h.set(Kind, 2);
}

#[cfg(test)]
#[path = "cache_select_tests.rs"]
mod tests;
