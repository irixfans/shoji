//! The hand-written assembly: KX-window device access, CACHE operations and coprocessor 0
//! accesses. Everything runs under `.set noreorder` with explicit nops for CP0 hazards.
use core::arch::global_asm;

macro_rules! cache_op {
    ($name:literal, $op:literal) => {
        global_asm!(
            ".set push", ".set noreorder", ".set mips3", ".text",
            concat!(".globl ", $name),
            concat!($name, ":"),
            concat!("  cache ", $op, ", 0($4)"),
            "  jr $31",
            "  nop",
            ".set pop",
        );
    };
}

cache_op!("mmio_cache_00", "0x00");
cache_op!("mmio_cache_01", "0x01");
cache_op!("mmio_cache_03", "0x03");
cache_op!("mmio_cache_10", "0x10");
cache_op!("mmio_cache_11", "0x11");
cache_op!("mmio_cache_13", "0x13");
cache_op!("mmio_cache_15", "0x15");
cache_op!("mmio_cache_17", "0x17");

// The KX window: Status is saved, set to CU1|KX with the interrupt mask, EXL and ERL clear (NEC's
// HalpReadPhysicalAddr pattern), one access runs at the xkphys I/O address
// 0x9200_0000_0000_0000 | pa (the Octane: 0x9000_0000_0000_0000, plain uncached, feature
// `uncached-xkphys`), and Status is restored. a0/a1 are the low and high words of pa.
// The address is built in t2 ($10); t0 ($8) keeps the old Status.
#[cfg(not(feature = "uncached-xkphys"))]
macro_rules! kx_window {
    () => {
        "  lui $11, 0x9200\n"
    };
}
#[cfg(feature = "uncached-xkphys")]
macro_rules! kx_window {
    () => {
        "  lui $11, 0x9000\n"
    };
}

// The same with Hub special space's window, 0x9000_0000_0000_0000 plain uncached memory space, whatever the feature (the L1's UART).
macro_rules! kx_head_special {
    () => {
        concat!(
            "  mfc0 $8, $12\n",
            "  lui $9, 0x2000\n",
            "  ori $9, $9, 0x80\n",
            "  mtc0 $9, $12\n",
            "  nop\n  nop\n  nop\n  nop\n",
            "  dsll32 $10, $5, 0\n",
            "  dsll32 $11, $4, 0\n",
            "  dsrl32 $11, $11, 0\n",
            "  or $10, $10, $11\n",
            "  lui $11, 0x9000\n",
            "  dsll32 $11, $11, 0\n",
            "  or $10, $10, $11\n",
        )
    };
}

// The same with uncached node memory, 0x9600_0000_0000_0000.
macro_rules! kx_head_memory {
    () => {
        concat!(
            "  mfc0 $8, $12\n",
            "  lui $9, 0x2000\n",
            "  ori $9, $9, 0x80\n",
            "  mtc0 $9, $12\n",
            "  nop\n  nop\n  nop\n  nop\n",
            "  dsll32 $10, $5, 0\n",
            "  dsll32 $11, $4, 0\n",
            "  dsrl32 $11, $11, 0\n",
            "  or $10, $10, $11\n",
            "  lui $11, 0x9600\n",
            "  dsll32 $11, $11, 0\n",
            "  or $10, $10, $11\n",
        )
    };
}

macro_rules! kx_head {
    () => {
        concat!(
            "  mfc0 $8, $12\n",
            "  lui $9, 0x2000\n",
            "  ori $9, $9, 0x80\n",
            "  mtc0 $9, $12\n",
            "  nop\n  nop\n  nop\n  nop\n",
            "  dsll32 $10, $5, 0\n",
            "  dsll32 $11, $4, 0\n",
            "  dsrl32 $11, $11, 0\n",
            "  or $10, $10, $11\n",
            kx_window!(),
            "  dsll32 $11, $11, 0\n",
            "  or $10, $10, $11\n",
        )
    };
}
macro_rules! kx_tail {
    () => {
        concat!("  mtc0 $8, $12\n", "  nop\n  nop\n", "  jr $31\n", "  nop\n")
    };
}

macro_rules! kx_read {
    ($name:literal, $load:literal) => {
        global_asm!(
            ".set push", ".set noreorder", ".set mips3", ".text",
            concat!(".globl ", $name),
            concat!($name, ":"),
            kx_head!(),
            concat!("  ", $load, " $2, 0($10)\n"),
            "  nop\n",
            "  move $3, $0\n",
            kx_tail!(),
            ".set pop",
        );
    };
}

kx_read!("mmio_io_rd8", "lbu");
kx_read!("mmio_io_rd16", "lhu");
kx_read!("mmio_io_rd32", "lwu");

global_asm!(
    ".set push", ".set noreorder", ".set mips3", ".text",
    // u64 mmio_io_rd64(lo, hi): one `ld`, result in v0 (low) and v1 (high).
    ".globl mmio_io_rd64",
    "mmio_io_rd64:",
    kx_head!(),
    "  ld $2, 0($10)\n  nop\n  dsra32 $3, $2, 0\n  sll $2, $2, 0\n",
    kx_tail!(),
    ".set pop",
);

global_asm!(
    ".set push", ".set noreorder", ".set mips3", ".text",
    // u64 mmio_sp_rd64(lo, hi): one `ld` in Hub special space.
    ".globl mmio_sp_rd64",
    "mmio_sp_rd64:",
    kx_head_special!(),
    "  ld $2, 0($10)\n  nop\n  dsra32 $3, $2, 0\n  sll $2, $2, 0\n",
    kx_tail!(),
    // void mmio_sp_wr64(lo, hi, vlo, vhi): one `sd` in Hub special space.
    ".globl mmio_sp_wr64",
    "mmio_sp_wr64:",
    kx_head_special!(),
    "  dsll32 $12, $7, 0\n  dsll32 $13, $6, 0\n  dsrl32 $13, $13, 0\n  or $12, $12, $13\n",
    "  sd $12, 0($10)\n",
    kx_tail!(),
    ".set pop",
);

global_asm!(
    ".set push", ".set noreorder", ".set mips3", ".text",
    // u64 mmio_mem_rd64(lo, hi): one `ld` in uncached node memory.
    ".globl mmio_mem_rd64",
    "mmio_mem_rd64:",
    kx_head_memory!(),
    "  ld $2, 0($10)\n  nop\n  dsra32 $3, $2, 0\n  sll $2, $2, 0\n",
    kx_tail!(),
    // u64 mmio_prom_call(args, slot): the PROM entry at 0xbfc00000 + slot with the six doublewords at `args` in a0 to a5, as IRIX
    // and OpenBSD call the launch entry. The callee-saved registers are kept whole, since the PROM's code is 64-bit.
    ".globl mmio_prom_call",
    "mmio_prom_call:",
    "  addiu $29, $29, -96",
    "  sd $16, 0($29)", "  sd $17, 8($29)", "  sd $18, 16($29)", "  sd $19, 24($29)",
    "  sd $20, 32($29)", "  sd $21, 40($29)", "  sd $22, 48($29)", "  sd $23, 56($29)",
    "  sd $28, 64($29)", "  sd $30, 72($29)", "  sd $31, 80($29)",
    "  mfc0 $16, $12",
    "  lui $9, 0x2000",
    "  ori $9, $9, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $25, 0xbfc0",
    "  addu $25, $25, $5",
    "  move $2, $4",
    "  ld $4, 0($2)", "  ld $5, 8($2)", "  ld $6, 16($2)", "  ld $7, 24($2)", "  ld $8, 32($2)", "  ld $9, 40($2)",
    "  jalr $25",
    "  nop",
    "  mtc0 $16, $12",
    "  nop", "  nop",
    "  dsra32 $3, $2, 0",
    "  sll $2, $2, 0",
    "  ld $16, 0($29)", "  ld $17, 8($29)", "  ld $18, 16($29)", "  ld $19, 24($29)",
    "  ld $20, 32($29)", "  ld $21, 40($29)", "  ld $22, 48($29)", "  ld $23, 56($29)",
    "  ld $28, 64($29)", "  ld $30, 72($29)", "  ld $31, 80($29)",
    "  jr $31",
    "  addiu $29, $29, 96",
    // The PROM's loop runs these for `launch`: they start at the restart block's a0 and entry, as the layer's park code does. The
    // IP27's first turns off the cached alias the PROM leaves on, which would show another node's processor its own page 0.
    ".globl mmio_launched_calias_off",
    "mmio_launched_calias_off:",
    "  lui $8, 0x9200",
    "  dsll32 $8, $8, 0",
    "  lui $9, 0x0100",
    "  ori $9, $9, 0x28",
    "  or $8, $8, $9",
    "  sd $0, 0($8)",
    ".globl mmio_launched",
    "mmio_launched:",
    "  lw $9, 44($4)",
    "  lw $4, 40($4)",
    "  mtc0 $0, $13",
    "  lui $8, 0x2000",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $9",
    "  nop",
    ".set pop",
);

macro_rules! kx_write {
    ($name:literal, $store:literal) => {
        global_asm!(
            ".set push", ".set noreorder", ".set mips3", ".text",
            concat!(".globl ", $name),
            concat!($name, ":"),
            kx_head!(),
            concat!("  ", $store, " $6, 0($10)\n"),
            kx_tail!(),
            ".set pop",
        );
    };
}

kx_write!("mmio_io_wr8", "sb");
kx_write!("mmio_io_wr16", "sh");
kx_write!("mmio_io_wr32", "sw");

global_asm!(
    ".set push", ".set noreorder", ".set mips3", ".text",
    // void mmio_io_wr64(lo, hi, vlo, vhi): one `sd`.
    ".globl mmio_io_wr64",
    "mmio_io_wr64:",
    kx_head!(),
    "  dsll32 $12, $7, 0\n  dsll32 $13, $6, 0\n  dsrl32 $13, $13, 0\n  or $12, $12, $13\n",
    "  sd $12, 0($10)\n",
    kx_tail!(),
    // void mmio_ram_sd(addr, lo, hi): one aligned `sd` to RAM.
    ".globl mmio_ram_sd",
    "mmio_ram_sd:",
    "  dsll32 $3, $6, 0",
    "  dsll32 $2, $5, 0",
    "  dsrl32 $2, $2, 0",
    "  or $3, $3, $2",
    "  jr $31",
    "  sd $3, 0($4)",
    // u32 mmio_ram_lw(addr): one aligned `lw` from RAM.
    ".globl mmio_ram_lw",
    "mmio_ram_lw:",
    "  jr $31",
    "  lw $2, 0($4)",
    ".globl mmio_sync",
    "mmio_sync:",
    "  jr $31",
    "  sync",
    ".globl mmio_nops",
    "mmio_nops:",
    "1:",
    "  beqz $4, 2f",
    "  nop",
    "  b 1b",
    "  addiu $4, $4, -1",
    "2:",
    "  jr $31",
    "  nop",
    ".globl mmio_mfc0_status",
    "mmio_mfc0_status:",
    "  mfc0 $2, $12",
    "  jr $31",
    "  nop",
    ".globl mmio_mtc0_status",
    "mmio_mtc0_status:",
    "  mtc0 $4, $12",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    ".globl mmio_mfc0_prid",
    "mmio_mfc0_prid:",
    "  mfc0 $2, $15",
    "  jr $31",
    "  nop",
    ".globl mmio_mfc0_cause",
    "mmio_mfc0_cause:",
    "  mfc0 $2, $13",
    "  jr $31",
    "  nop",
    ".globl mmio_mfc0_wired",
    "mmio_mfc0_wired:",
    "  mfc0 $2, $6",
    "  jr $31",
    "  nop",
    ".globl mmio_mtc0_wired",
    "mmio_mtc0_wired:",
    "  mtc0 $4, $6",
    "  jr $31",
    "  nop",
    // FrameMask, CP0 register 21: the R10000 family's mask of EntryLo frame-number bits.
    ".globl mmio_mtc0_framemask",
    "mmio_mtc0_framemask:",
    "  mtc0 $4, $21",
    "  nop",
    "  jr $31",
    "  nop",
    ".globl mmio_mfc0_entryhi",
    "mmio_mfc0_entryhi:",
    "  mfc0 $2, $10",
    "  jr $31",
    "  nop",
    ".globl mmio_mfc0_count",
    "mmio_mfc0_count:",
    "  mfc0 $2, $9",
    "  jr $31",
    "  nop",
    ".globl mmio_mtc0_count",
    "mmio_mtc0_count:",
    "  mtc0 $4, $9",
    "  nop",
    "  jr $31",
    "  nop",
    // Writing Compare also clears a pending IP7.
    ".globl mmio_mtc0_compare",
    "mmio_mtc0_compare:",
    "  mtc0 $4, $11",
    "  nop",
    "  jr $31",
    "  nop",
    // void mmio_tlbwi(index, hi, lo, mask): EntryHi is saved and restored (it carries the running
    // process's ASID, which a TLB write must not change); `lo` points at EntryLo0 then EntryLo1, loaded as 64-bit
    // values (the I/O attribute is bits 63:62). PageMask is `mask`, and goes back to 4 KiB after the write.
    ".globl mmio_tlbwi",
    "mmio_tlbwi:",
    "  dmfc0 $10, $10",
    "  mtc0 $5, $10",
    "  ld $8, 0($6)",
    "  ld $9, 8($6)",
    "  dmtc0 $8, $2",
    "  dmtc0 $9, $3",
    "  mtc0 $7, $5",
    "  mtc0 $4, $0",
    "  nop",
    "  nop",
    "  nop",
    "  nop",
    "  tlbwi",
    "  nop",
    "  nop",
    "  nop",
    "  nop",
    "  mtc0 $0, $5",
    "  dmtc0 $10, $10",
    "  nop",
    "  nop",
    "  jr $31",
    "  nop",
    ".set pop",
);
