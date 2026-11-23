//! CPU identification and the R10000 family's cache set-up: the sizes read
//! from Config, the table of cache operations, and the routines behind it.
//!
//! The routines are assembly in the order and with the operands SGI's have,
//! because the sequence of `cache` and CP0 requests is what the machine sees.
//! They are linked where SGI's are: the flush runs from the uncached alias of
//! its own loop, and that address is an operand.

use core::arch::global_asm;

use crate::hw::*;
use crate::regs::*;
use crate::rt::Global;

/// Cache geometry: sizes, line sizes, index masks and the halves the flush
/// loops start from. The assembly reads these by name.
macro_rules! cache_words {
    ($($name:ident),*) => {$(
        #[unsafe(no_mangle)]
        pub static $name: Global<u32> = Global::new(0);
    )*};
}
cache_words!(
    ICACHE_SIZE, DCACHE_SIZE, SCACHE_SIZE, SCACHE_SIZE_COPY, ICACHE_LINE, DCACHE_LINE, SCACHE_LINE,
    ICACHE_MASK, DCACHE_MASK, SCACHE_MASK, DCACHE_HALF, DCACHE_HALF_COPY, SCACHE_HALF, ICACHE_HALF
);

/// Set once the CPU is initialised.
pub static CPU_READY: Global<u32> = Global::new(0);
/// 2 when the CPU's cache operations are the R10000 family's.
#[unsafe(no_mangle)]
pub static CACHE_KIND: Global<u32> = Global::new(0);

/// One routine of the table: takes an address, or ignores it.
pub type CacheOp = unsafe extern "C" fn(u32);

/// The cache-operation table. A slot is named for the operation its R10000
/// routine does; `unsupported_cache_op` fills the ones that routine set no
/// meaning for.
pub struct CacheOps {
    pub icache_index_inv: CacheOp,
    pub icache_fill: CacheOp,
    pub icache_fill_tags: CacheOp,
    pub icache_hit_inv_18: CacheOp,
    pub icache_hit_inv_1c: CacheOp,
    pub nothing: CacheOp,
    pub dcache_index_inv: CacheOp,
    pub dcache_set_tags: CacheOp,
    pub dcache_probe: CacheOp,
    pub dcache_op_19: CacheOp,
    pub dcache_op_1d: CacheOp,
    pub scache_index_inv: CacheOp,
    pub scache_set_tags: CacheOp,
    pub dcache_op_17: CacheOp,
    pub dcache_op_1b: CacheOp,
    pub dcache_op_1f: CacheOp,
    pub flush_all: CacheOp,
    pub scache_probe: CacheOp,
}

pub static OPS: Global<Option<CacheOps>> = Global::new(None);

unsafe extern "C" {
    fn cache_flush_all(a: u32);
    fn icache_index_inv(a: u32);
    fn icache_fill_tags(a: u32);
    fn icache_fill(a: u32);
    fn icache_hit_inv_18(a: u32);
    fn icache_hit_inv_1c(a: u32);
    fn cache_nothing(a: u32);
    fn dcache_index_inv(a: u32);
    fn dcache_set_tags(a: u32);
    fn dcache_probe(a: u32);
    fn dcache_op_19(a: u32);
    fn dcache_op_1d(a: u32);
    fn scache_index_inv(a: u32);
    fn scache_set_tags(a: u32);
    fn dcache_op_17(a: u32);
    fn dcache_op_1b(a: u32);
    fn dcache_op_1f(a: u32);
    fn scache_probe(a: u32);
}

/// A table slot no routine has been written for: stop where it is visible.
unsafe extern "C" fn unsupported_cache_op(_: u32) {
    crate::halt();
}

fn ops() -> &'static CacheOps {
    OPS.get().as_ref().expect("cpu::init has not run")
}

/// The CPU family byte: PRId bits 15:8, with the R5000's second part number
/// (0x28) folded onto the first (0x23).
pub fn family() -> u32 {
    (prid_normalised() >> 8) & 0xff
}

/// PRId with the second R5000 part number rewritten to the first.
pub fn prid_normalised() -> u32 {
    let id = prid();
    if id & 0xff00 == PRID_RM5200 { (id & 0xff) | PRID_R5000 } else { id }
}

/// Read the cache geometry from Config and select the cache routines.
pub fn init() {
    match family() {
        FAMILY_R10000 | FAMILY_R12000 => init_r10000(),
        // The other CPU families' set-up is not rebuilt yet.
        _ => crate::halt(),
    }
    *CPU_READY.get() = 1;
}

fn init_r10000() {
    let config = config();
    *ICACHE_SIZE.get() = 0x1000 << (config >> 29);
    *ICACHE_LINE.get() = 0x40;
    *ICACHE_MASK.get() = 0x3f;
    *DCACHE_SIZE.get() = 0x1000 << ((config >> 26) & 7);
    *DCACHE_LINE.get() = 0x20;
    *DCACHE_MASK.get() = 0x1f;
    let sel = (config >> 16) & 7;
    // SGI's code spins here for a secondary-cache field it has no size for.
    while sel > 5 {}
    let ssize = 0x80000u32 << sel;
    *SCACHE_SIZE.get() = ssize;
    *SCACHE_SIZE_COPY.get() = ssize;
    // With Config bit 13 set SGI's code leaves the whole cache size in the
    // line-size word; it is kept.
    let sline = if (config >> 13) & 1 != 0 { ssize } else { 0x40 };
    *SCACHE_LINE.get() = sline;
    *SCACHE_MASK.get() = sline.wrapping_sub(1);
    crate::malloc_heap::set_dma_align_mask(sline.wrapping_sub(1));
    *DCACHE_HALF.get() = *DCACHE_SIZE.get() >> 1;
    *DCACHE_HALF_COPY.get() = *DCACHE_SIZE.get() >> 1;
    *SCACHE_HALF.get() = ssize >> 1;
    *ICACHE_HALF.get() = *DCACHE_SIZE.get() >> 1;
    let none: CacheOp = unsupported_cache_op;
    let has_scache = ssize != 0;
    *OPS.get() = Some(CacheOps {
        icache_index_inv,
        icache_fill,
        icache_fill_tags,
        icache_hit_inv_18,
        icache_hit_inv_1c,
        nothing: cache_nothing,
        dcache_index_inv,
        dcache_set_tags,
        dcache_probe,
        dcache_op_19,
        dcache_op_1d,
        scache_index_inv: if has_scache { scache_index_inv } else { none },
        scache_set_tags: if has_scache { scache_set_tags } else { none },
        dcache_op_17: if has_scache { dcache_op_17 } else { none },
        dcache_op_1b: if has_scache { dcache_op_1b } else { none },
        dcache_op_1f: if has_scache { dcache_op_1f } else { none },
        flush_all: cache_flush_all,
        scache_probe,
    });
    *CACHE_KIND.get() = 2;
}

/// SGI's FlushAllCaches.
pub fn flush_all() {
    unsafe { (ops().flush_all)(0) }
}

/// Write back and invalidate the lines of every cache that hold `len` bytes
/// from `addr`, which is a cached address or its uncached alias.
pub fn cache_wb_inval(addr: u32, len: u32) {
    let start = (addr & CACHE_ADDR_MASK) | KSEG0;
    let end = start.wrapping_add(len);
    let ops = ops();
    let line_loop = |line: u32, mask: u32, op: CacheOp| {
        let last = end & !mask;
        let mut p = start & !mask;
        sync();
        loop {
            unsafe { op(p) };
            p = p.wrapping_add(line);
            if last < p {
                break;
            }
        }
    };
    line_loop(*ICACHE_LINE.get(), *ICACHE_MASK.get(), ops.icache_index_inv);
    line_loop(*DCACHE_LINE.get(), *DCACHE_MASK.get(), ops.dcache_index_inv);
    if *SCACHE_SIZE.get() != 0 && *CACHE_KIND.get() != 0 {
        line_loop(*SCACHE_LINE.get(), *SCACHE_MASK.get(), ops.scache_index_inv);
    }
}

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3

    .section .text.cacheops, "ax"
    .globl cache_flush_all
cache_flush_all:
            addiu $29,$29,-176             # 81006518
            sd $8,128($29)                 # 8100651c
            sd $9,120($29)                 # 81006520
            lui $8,%hi(flush_uncached)          # 81006524
            addiu $8,$8,%lo(flush_uncached)     # 81006528
            lui $9,0xa000                  # 8100652c
            sd $10,112($29)                # 81006530
            sd $11,104($29)                # 81006534
            sd $12,96($29)                 # 81006538
            sd $13,88($29)                 # 8100653c
            sd $14,80($29)                 # 81006540
            or $8,$8,$9                    # 81006544
            cache 0x14,0($8)               # 81006548
            jr $8                          # 8100654c
            nop                            # 81006550
flush_uncached:
            lui $8,%hi(ICACHE_HALF)        # 81006554
            lui $9,%hi(ICACHE_LINE)        # 81006558
            lw $8,%lo(ICACHE_HALF)($8)     # 8100655c
            lw $9,%lo(ICACHE_LINE)($9)     # 81006560
            sub $10,$8,$9                  # 81006564
flush_icache_loop:
            lui $12,0x8000                 # 81006568
            or $12,$12,$10                 # 8100656c
            cache 0x0,0($12)               # 81006570
            sub $10,$10,$9                 # 81006574
            nop                            # 81006578
            cache 0x0,1($12)               # 8100657c
            nop                            # 81006580
            bgez $10,flush_icache_loop             # 81006584
            cache 0x14,0($12)              # 81006588
            lui $8,%hi(DCACHE_HALF)        # 8100658c
            lui $9,%hi(DCACHE_LINE)        # 81006590
            lw $8,%lo(DCACHE_HALF)($8)     # 81006594
            lw $9,%lo(DCACHE_LINE)($9)     # 81006598
            lui $13,%hi(SCACHE_HALF)       # 8100659c
            lui $14,%hi(SCACHE_LINE)       # 810065a0
            lw $13,%lo(SCACHE_HALF)($13)   # 810065a4
            lw $14,%lo(SCACHE_LINE)($14)   # 810065a8
            sub $10,$8,$9                  # 810065ac
flush_dcache_loop:
            lui $12,0x8000                 # 810065b0
            or $12,$12,$10                 # 810065b4
            cache 0x1,0($12)               # 810065b8
            sub $10,$10,$9                 # 810065bc
            nop                            # 810065c0
            cache 0x1,1($12)               # 810065c4
            nop                            # 810065c8
            bgez $10,flush_dcache_loop             # 810065cc
            cache 0x14,0($12)              # 810065d0
            beqz $13,flush_done             # 810065d4
            nop                            # 810065d8
            sub $10,$13,$14                # 810065dc
flush_scache_loop:
            lui $12,0x8000                 # 810065e0
            or $12,$12,$10                 # 810065e4
            cache 0x3,0($12)               # 810065e8
            sub $10,$10,$14                # 810065ec
            nop                            # 810065f0
            cache 0x3,1($12)               # 810065f4
            nop                            # 810065f8
            bgez $10,flush_scache_loop             # 810065fc
            cache 0x14,0($12)              # 81006600
flush_done:
            ld $8,128($29)                 # 81006604
            ld $9,120($29)                 # 81006608
            ld $10,112($29)                # 8100660c
            ld $11,104($29)                # 81006610
            ld $12,96($29)                 # 81006614
            ld $13,88($29)                 # 81006618
            ld $14,80($29)                 # 8100661c
            jr $31                         # 81006620
            addiu $29,$29,176              # 81006624
    .globl icache_index_inv
icache_index_inv:
            cache 0x0,1($4)                # 81006628
            nop                            # 8100662c
            nop                            # 81006630
            cache 0x0,0($4)                # 81006634
            jr $31                         # 81006638
            nop                            # 8100663c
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
    .globl icache_fill
icache_fill:
            jr $31                         # 810066f0
            cache 0x14,0($4)               # 810066f4
    .globl icache_hit_inv_18
icache_hit_inv_18:
            jr $31                         # 810066f8
            cache 0x18,0($4)               # 810066fc
    .globl icache_hit_inv_1c
icache_hit_inv_1c:
            jr $31                         # 81006700
            cache 0x1c,0($4)               # 81006704
    .globl cache_nothing
cache_nothing:
            jr $31                         # 81006708
            nop                            # 8100670c
    .globl dcache_index_inv
dcache_index_inv:
            cache 0x1,1($4)                # 81006710
            nop                            # 81006714
            nop                            # 81006718
            cache 0x1,0($4)                # 8100671c
            jr $31                         # 81006720
            nop                            # 81006724
    .globl dcache_set_tags
dcache_set_tags:
            addiu $29,$29,-176             # 81006728
            sd $8,128($29)                 # 8100672c
            sd $9,120($29)                 # 81006730
            cache 0x1,1($4)                # 81006734
            sll $9,$4,0x3                  # 81006738
            cache 0x1,0($4)                # 8100673c
            lui $8,0x4000                  # 81006740
            mtc0 $8,$29                    # 81006744
            srl $9,$9,0xf                  # 81006748
            sll $9,$9,0x8                  # 8100674c
            ori $9,$9,0xc8                 # 81006750
            mtc0 $9,$28                    # 81006754
            nop                            # 81006758
            nop                            # 8100675c
            cache 0x9,0($4)                # 81006760
            sd $8,128($29)                 # 81006764
            sd $9,120($29)                 # 81006768
            jr $31                         # 8100676c
            addiu $29,$29,176              # 81006770
    .globl dcache_probe
dcache_probe:
            addiu $29,$29,-176             # 81006774
            sd $8,128($29)                 # 81006778
            sll $8,$4,0x3                  # 8100677c
            sd $9,120($29)                 # 81006780
            sd $10,112($29)                # 81006784
            sd $11,104($29)                # 81006788
            srl $8,$8,0xf                  # 8100678c
            cache 0x5,0($4)                # 81006790
            li $9,255                      # 81006794
            nor $9,$9,$0                   # 81006798
            mfc0 $10,$28                   # 8100679c
            and $9,$9,$10                  # 810067a0
            bne $8,$9,dcache_probe_second            # 810067a4
            nop                            # 810067a8
            andi $10,$10,0xc0              # 810067ac
            bnez $10,dcache_probe_hit             # 810067b0
            nop                            # 810067b4
dcache_probe_second:
            cache 0x5,1($4)                # 810067b8
            li $9,255                      # 810067bc
            nor $9,$9,$0                   # 810067c0
            mfc0 $10,$28                   # 810067c4
            and $9,$9,$10                  # 810067c8
            bne $8,$9,dcache_probe_done            # 810067cc
            nop                            # 810067d0
            andi $10,$10,0xc0              # 810067d4
            beqz $10,dcache_probe_done             # 810067d8
            nop                            # 810067dc
dcache_probe_hit:
            cache 0x15,0($4)               # 810067e0
            nop                            # 810067e4
            nop                            # 810067e8
            lw $9,0($4)                    # 810067ec
dcache_probe_done:
            ld $8,128($29)                 # 810067f0
            ld $9,120($29)                 # 810067f4
            ld $10,112($29)                # 810067f8
            ld $11,104($29)                # 810067fc
            jr $31                         # 81006800
            addiu $29,$29,176              # 81006804
    .globl dcache_op_19
dcache_op_19:
            jr $31                         # 81006808
            cache 0x19,0($4)               # 8100680c
    .globl dcache_op_1d
dcache_op_1d:
            jr $31                         # 81006810
            cache 0x1d,0($4)               # 81006814
    .globl scache_index_inv
scache_index_inv:
            cache 0x3,1($4)                # 81006818
            nop                            # 8100681c
            nop                            # 81006820
            cache 0x3,0($4)                # 81006824
            jr $31                         # 81006828
            nop                            # 8100682c
    .globl scache_set_tags
scache_set_tags:
            addiu $29,$29,-176             # 81006830
            sd $31,128($29)                # 81006834
            sd $8,120($29)                 # 81006838
            sd $9,112($29)                 # 8100683c
            bal dcache_set_tags                  # 81006840
            sd $10,104($29)                # 81006844
            andi $10,$4,0x3000             # 81006848
            cache 0x3,1($4)                # 8100684c
            sll $9,$4,0x3                  # 81006850
            cache 0x3,0($4)                # 81006854
            lui $8,0x8000                  # 81006858
            mtc0 $8,$29                    # 8100685c
            srl $9,$9,0x15                 # 81006860
            sll $9,$9,0xd                  # 81006864
            ori $9,$9,0xc00                # 81006868
            or $9,$9,$10                   # 8100686c
            mtc0 $9,$28                    # 81006870
            nop                            # 81006874
            nop                            # 81006878
            cache 0xb,0($4)                # 8100687c
            sd $31,128($29)                # 81006880
            sd $8,120($29)                 # 81006884
            sd $9,112($29)                 # 81006888
            sd $10,104($29)                # 8100688c
            jr $31                         # 81006890
            addiu $29,$29,176              # 81006894
    .globl dcache_op_17
dcache_op_17:
            addi $29,$29,-176              # 81006898
            sd $8,128($29)                 # 8100689c
            sd $9,120($29)                 # 810068a0
            cache 0x17,0($4)               # 810068a4
            nop                            # 810068a8
            mfc0 $8,$12                    # 810068ac
            lui $9,0x4                     # 810068b0
            and $8,$8,$9                   # 810068b4
            beqz $8,dcache_op_17_done              # 810068b8
            nop                            # 810068bc
            lw $9,0($4)                    # 810068c0
dcache_op_17_done:
            ld $8,128($29)                 # 810068c4
            ld $9,120($29)                 # 810068c8
            jr $31                         # 810068cc
            addiu $29,$29,176              # 810068d0
    .globl dcache_op_1b
dcache_op_1b:
            jr $31                         # 810068d4
            cache 0x1b,0($4)               # 810068d8
    .globl dcache_op_1f
dcache_op_1f:
            jr $31                         # 810068dc
            cache 0x1f,0($4)               # 810068e0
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
