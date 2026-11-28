//! Work package e: 44 more routines slice 2 runs, all SGI's instruction sequences in `naked_asm`: the cache, TLB and coprocessor 0 leaves
//! and the small routines that make one call. Specified in docs/research/specs/spec-ip35prom-e.md.

use core::arch::naked_asm;

/// Walks a table of eight 208-byte records in the PROM's data: TagHi and TagLo and one cache op 0x8 per record, then sixteen (TagHi, TagLo, ECC, cache op 0x1c) ones.
#[unsafe(export_name = "rb_fn_028cc")]
#[unsafe(link_section = ".text.fn_028cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn restore_cache_tags() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v0, 0xc000",
        "daddiu $v0, $v0, 0",
        "dsll $v0, $v0, 0x10",
        "daddiu $v0, $v0, 8137",
        "dsll $v0, $v0, 0x10",
        "daddiu $v0, $v0, -26080",
        "lui $v1, 0xc000",
        "daddiu $v1, $v1, 0",
        "dsll $v1, $v1, 0x10",
        "daddiu $v1, $v1, 8137",
        "dsll $v1, $v1, 0x10",
        "daddiu $v1, $v1, -24416",
        "2:",
        "ld $t0, 0($v0)",
        "lwu $a0, 8($v0)",
        "mtc0 $a0, $29",
        "lwu $a0, 12($v0)",
        "mtc0 $a0, $28",
        "cache 0x8, 0($t0)",
        "daddiu $v0, $v0, 16",
        "addiu $a1, $zero, 16",
        "1:",
        "lwu $t1, 0($v0)",
        "mtc0 $t1, $29",
        "lwu $t2, 4($v0)",
        "mtc0 $t2, $28",
        "lwu $t3, 8($v0)",
        "mtc0 $t3, $26",
        "cache 0x1c, 0($t0)",
        "daddiu $t0, $t0, 4",
        "daddiu $v0, $v0, 12",
        "addi $a1, $a1, -1",
        "bgtz $a1, 1b",
        "nop",
        "bne $v0, $v1, 2b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Index `cache` ops with tag registers set, a pattern stored to a node register, then a wait of 0x393870 counter ticks.
#[unsafe(export_name = "rb_fn_029a4")]
#[unsafe(link_section = ".text.fn_029a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_caches_and_wait() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $k0, $zero, 21",
        "dsll32 $k0, $k0, 0x1b",
        "addiu $k1, $zero, -1",
        "dmtc0 $zero, $28",
        "dmtc0 $zero, $28",
        "dmtc0 $zero, $28",
        "cache 0xb, 0($k0)",
        "cache 0x1f, 0($k0)",
        "cache 0x1f, 8($k0)",
        "cache 0x7, 0($k0)",
        "cache 0x1b, 0($k0)",
        "cache 0x1b, 8($k0)",
        "dmtc0 $k1, $28",
        "dmtc0 $k1, $29",
        "dmtc0 $k1, $26",
        "cache 0xb, 0($k0)",
        "cache 0x1f, 0($k0)",
        "cache 0x1f, 8($k0)",
        "cache 0x7, 0($k0)",
        "cache 0x1b, 0($k0)",
        "cache 0x1b, 8($k0)",
        "mtc0 $zero, $28",
        "mtc0 $zero, $29",
        "mtc0 $zero, $26",
        "addiu $k0, $zero, 21",
        "dsll32 $k0, $k0, 0x1b",
        "addiu $k1, $zero, 512",
        "1:",
        "addi $k1, $k1, -1",
        "cache 0xb, 0($k0)",
        "cache 0xb, 1($k0)",
        "cache 0x1f, 0($k0)",
        "cache 0x1f, 1($k0)",
        "cache 0x1f, 16($k0)",
        "cache 0x1f, 17($k0)",
        "cache 0x1f, 32($k0)",
        "cache 0x1f, 33($k0)",
        "cache 0x1f, 48($k0)",
        "cache 0x1f, 49($k0)",
        "cache 0x1f, 64($k0)",
        "cache 0x1f, 65($k0)",
        "cache 0x1f, 80($k0)",
        "cache 0x1f, 81($k0)",
        "cache 0x1f, 96($k0)",
        "cache 0x1f, 97($k0)",
        "cache 0x1f, 112($k0)",
        "cache 0x1f, 113($k0)",
        "bgez $k1, 1b",
        "daddiu $k0, $k0, 128",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x20",
        "lui $k1, 0xdead",
        "ori $k1, $k1, 0xbeef",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0xcafe",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0xcafe",
        "sd $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x103",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "ld $k0, 0($k0)",
        "lui $k1, 0x39",
        "ori $k1, $k1, 0x3870",
        "daddu $k1, $k1, $k0",
        "2:",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x103",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "ld $k0, 0($k0)",
        "sltu $at, $k0, $k1",
        "bnez $at, 2b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Secondary cache size in bytes from Config bits 18:16: 1 << (19 + field).
#[unsafe(export_name = "rb_fn_02af0")]
#[unsafe(link_section = ".text.fn_02af0")]
#[unsafe(naked)]
pub unsafe extern "C" fn scache_size() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $v1, $16",
        "lui $at, 0x7",
        "and $v1, $v1, $at",
        "srl $v1, $v1, 0x10",
        "addi $v1, $v1, 19",
        "addiu $v0, $zero, 1",
        "jr $ra",
        "sllv $v0, $v0, $v1",
    )
}

/// Instruction cache size in bytes from Config bits 31:29: 1 << (12 + field).
#[unsafe(export_name = "rb_fn_02b10")]
#[unsafe(link_section = ".text.fn_02b10")]
#[unsafe(naked)]
pub unsafe extern "C" fn icache_size() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $v1, $16",
        "addiu $at, $zero, 7",
        "dsll $at, $at, 0x1d",
        "and $v1, $v1, $at",
        "srl $v1, $v1, 0x1d",
        "addi $v1, $v1, 12",
        "addiu $v0, $zero, 1",
        "jr $ra",
        "sllv $v0, $v0, $v1",
    )
}

/// Data cache size in bytes from Config bits 28:26: 1 << (12 + field).
#[unsafe(export_name = "rb_fn_02b34")]
#[unsafe(link_section = ".text.fn_02b34")]
#[unsafe(naked)]
pub unsafe extern "C" fn dcache_size() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $v1, $16",
        "lui $at, 0x1c00",
        "and $v1, $v1, $at",
        "srl $v1, $v1, 0x1a",
        "addi $v1, $v1, 12",
        "addiu $v0, $zero, 1",
        "jr $ra",
        "sllv $v0, $v0, $v1",
    )
}

/// The Cause register.
#[unsafe(export_name = "rb_fn_03cd0")]
#[unsafe(link_section = ".text.fn_03cd0")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cause() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmfc0 $v0, $13",
    )
}

/// The PRId register.
#[unsafe(export_name = "rb_fn_03ce0")]
#[unsafe(link_section = ".text.fn_03ce0")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_prid() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmfc0 $v0, $15",
    )
}

/// The ErrorEPC register.
#[unsafe(export_name = "rb_fn_03d58")]
#[unsafe(link_section = ".text.fn_03d58")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_error_epc() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmfc0 $v0, $30",
    )
}

/// Three TLB routines that run through the uncached alias: write an entry, read an entry's EntryHi, read one of its EntryLo words.
#[unsafe(export_name = "rb_fn_05b30")]
#[unsafe(link_section = ".text.fn_05b30")]
#[unsafe(naked)]
pub unsafe extern "C" fn tlb_access(_index: u64, _hi: u64, _mask: u64, _lo0: u64, _lo1: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dla $t1, rb_fn_05b30_at_28",
        "lui $at, 0xa000",
        "or $t1, $t1, $at",
        "jr $t1",
        "nop",
        ".global rb_fn_05b30_at_28",
        "rb_fn_05b30_at_28:",
        "addiu $at, $zero, -32768",
        "and $a2, $a2, $at",
        "or $a1, $a1, $a2",
        "dmtc0 $a1, $10",
        "dmtc0 $a3, $2",
        "dmtc0 $a4, $3",
        "mtc0 $a0, $0",
        "tlbwi",
        "jr $ra",
        "nop",
        ".global rb_fn_05b30_at_50",
        "rb_fn_05b30_at_50:",
        "dla $t1, rb_fn_05b30_at_78",
        "lui $at, 0xa000",
        "or $t1, $t1, $at",
        "jr $t1",
        "nop",
        ".global rb_fn_05b30_at_78",
        "rb_fn_05b30_at_78:",
        "dmfc0 $v1, $10",
        "mtc0 $a0, $0",
        "tlbr",
        "dmfc0 $v0, $10",
        "dmtc0 $v1, $10",
        "jr $ra",
        "nop",
        ".global rb_fn_05b30_at_94",
        "rb_fn_05b30_at_94:",
        "dla $t1, rb_fn_05b30_at_bc",
        "lui $at, 0xa000",
        "or $t1, $t1, $at",
        "jr $t1",
        "nop",
        ".global rb_fn_05b30_at_bc",
        "rb_fn_05b30_at_bc:",
        "dmfc0 $v1, $10",
        "mtc0 $a0, $0",
        "tlbr",
        "bnez $a1, 1f",
        "nop",
        "mfc0 $v0, $2",
        "dmtc0 $v1, $10",
        "jr $ra",
        "nop",
        "1:",
        "mfc0 $v0, $3",
        "dmtc0 $v1, $10",
        "jr $ra",
        "nop",
    )
}

/// Writes a zero entry with EntryHi 0xc000000000000000 to TLB indices 63 down to 0; returns -1.
#[unsafe(export_name = "rb_fn_05c20")]
#[unsafe(link_section = ".text.fn_05c20")]
#[unsafe(naked)]
pub unsafe extern "C" fn clear_tlb() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dmtc0 $zero, $2",
        "dmtc0 $zero, $3",
        "addiu $v0, $zero, 63",
        "addiu $a0, $zero, 3",
        "dsll32 $a0, $a0, 0x1e",
        "dmtc0 $a0, $10",
        "1:",
        "dmtc0 $v0, $0",
        "tlbwi",
        "addi $v0, $v0, -1",
        "bgez $v0, 1b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// Calls 0x6624 on (dst, value, base, digits); for a negative value first stores '-' and passes its negation.
#[unsafe(export_name = "rb_fn_066a8")]
#[unsafe(link_section = ".text.fn_066a8")]
#[unsafe(naked)]
pub unsafe extern "C" fn number_to_text_signed() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "bltz $a1, 1f",
        "sd $ra, 0($sp)",
        "2:",
        "jal fn_06624",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "1:",
        "dsubu $a1, $zero, $a1",
        "addiu $at, $zero, 45",
        "sb $at, 0($a0)",
        "b 2b",
        "daddiu $a0, $a0, 1",
    )
}

/// Calls 0x12788 with its fifth argument the address of flash offset 0xcc7c.
#[unsafe(export_name = "rb_fn_12758")]
#[unsafe(link_section = ".text.fn_12758")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_12788_a() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "lui $a4, 0xc000",
        "lui $a5, %hi(fn_0cc7c)",
        "daddiu $a4, $a4, 0",
        "daddiu $a5, $a5, %lo(fn_0cc7c)",
        "dsll32 $a4, $a4, 0x0",
        "sd $ra, 0($sp)",
        "jal fn_12788",
        "dadd $a4, $a4, $a5",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x12788 with its fifth argument the address of flash offset 0xcc88.
#[unsafe(export_name = "rb_fn_12908")]
#[unsafe(link_section = ".text.fn_12908")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_12788_b() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "lui $a4, 0xc000",
        "lui $a5, %hi(fn_0cc88)",
        "daddiu $a4, $a4, 0",
        "daddiu $a5, $a5, %lo(fn_0cc88)",
        "dsll32 $a4, $a4, 0x0",
        "sd $ra, 0($sp)",
        "jal fn_12788",
        "dadd $a4, $a4, $a5",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x12758 and returns what it does.
#[unsafe(export_name = "rb_fn_12e70")]
#[unsafe(link_section = ".text.fn_12e70")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_12758() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_12758",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x132b8 with 85 and 152 as its second and third arguments.
#[unsafe(export_name = "rb_fn_132d0")]
#[unsafe(link_section = ".text.fn_132d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_132b8_85_152() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "addiu $a2, $zero, 152",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_132b8",
        "addiu $a1, $zero, 85",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x132b8 with 0 and 240 as its second and third arguments.
#[unsafe(export_name = "rb_fn_134b8")]
#[unsafe(link_section = ".text.fn_134b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_132b8_0_240() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $a1, $zero, $zero",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_132b8",
        "addiu $a2, $zero, 240",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x134b8 and returns what it does.
#[unsafe(export_name = "rb_fn_1371c")]
#[unsafe(link_section = ".text.fn_1371c")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_134b8() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_134b8",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x12de4 and returns what it does.
#[unsafe(export_name = "rb_fn_1ed30")]
#[unsafe(link_section = ".text.fn_1ed30")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_12de4() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_12de4",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Clears the words at a1 and a2, stores gp[-31600] at record + 144, calls 0x132f0; returns its result, else -6 when the record's word at +8 is below 0x200000, else 0.
#[unsafe(export_name = "rb_fn_1edec")]
#[unsafe(link_section = ".text.fn_1edec")]
#[unsafe(naked)]
pub unsafe extern "C" fn check_size_132f0() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $zero, 0($a2)",
        "sw $zero, 0($a1)",
        "ld $v0, -31600($gp)",
        "daddiu $sp, $sp, -16",
        "sd $a0, 8($sp)",
        "sd $ra, 0($sp)",
        "jal fn_132f0",
        "sd $v0, 144($a0)",
        "beqz $v0, 1f",
        "ld $ra, 0($sp)",
        "2:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "1:",
        "ld $v1, 8($sp)",
        "lw $v1, 8($v1)",
        "lui $a0, 0x20",
        "slt $v1, $v1, $a0",
        "bnez $v1, 2b",
        "addiu $v0, $zero, -6",
        "b 2b",
        "or $v0, $zero, $zero",
    )
}

/// Calls the function the record's first doubleword points to with the second doubleword, 520, 65 and 500.
#[unsafe(export_name = "rb_fn_2ab6c")]
#[unsafe(link_section = ".text.fn_2ab6c")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_record_callback() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "ld $at, 0($a0)",
        "daddiu $sp, $sp, -16",
        "addiu $a3, $zero, 500",
        "addiu $a2, $zero, 65",
        "sd $ra, 0($sp)",
        "addiu $a1, $zero, 520",
        "jalr $at",
        "ld $a0, 8($a0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Stores a1 and a2 as doublewords and two zero words in the record at a0, then calls 0x2ab6c on it.
#[unsafe(export_name = "rb_fn_2ae60")]
#[unsafe(link_section = ".text.fn_2ae60")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_callback_record() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sw $zero, 20($a0)",
        "sw $zero, 16($a0)",
        "sd $a2, 8($a0)",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_2ab6c",
        "sd $a1, 0($a0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x29548 with 0x3c994 as its output routine and a pointer slot at the buffer, then stores a zero byte where the slot ends; returns 0.
#[unsafe(export_name = "rb_fn_3368c")]
#[unsafe(link_section = ".text.fn_3368c")]
#[unsafe(naked)]
pub unsafe extern "C" fn format_into_buffer() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $a3, $a2, $zero",
        "daddiu $sp, $sp, -48",
        "or $at, $a1, $zero",
        "daddiu $a1, $sp, 16",
        "or $a2, $at, $zero",
        "lui $v0, 0xc000",
        "lui $v1, %hi(fn_3c994)",
        "daddiu $v0, $v0, 0",
        "sd $a0, 16($sp)",
        "daddiu $v1, $v1, %lo(fn_3c994)",
        "dsll32 $v0, $v0, 0x0",
        "sd $ra, 0($sp)",
        "jal fn_29548",
        "dadd $a0, $v0, $v1",
        "ld $ra, 0($sp)",
        "ld $v1, 16($sp)",
        "or $v0, $zero, $zero",
        "daddiu $sp, $sp, 48",
        "jr $ra",
        "sb $zero, 0($v1)",
    )
}

/// Calls 0x42f84 with bits 39:33 of a0, the address of a stack slot and 0; returns 1 when it does, else the slot.
#[unsafe(export_name = "rb_fn_43004")]
#[unsafe(link_section = ".text.fn_43004")]
#[unsafe(naked)]
pub unsafe extern "C" fn lookup_42f84() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsrl32 $a0, $a0, 0x1",
        "or $a2, $zero, $zero",
        "andi $a0, $a0, 0x7f",
        "daddiu $sp, $sp, -16",
        "dsll32 $a0, $a0, 0x10",
        "daddiu $a1, $sp, 0",
        "sd $ra, 8($sp)",
        "jal fn_42f84",
        "dsra32 $a0, $a0, 0x10",
        "beqz $v0, 1f",
        "ld $ra, 8($sp)",
        "addiu $v0, $zero, 1",
        "2:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "1:",
        "b 2b",
        "ld $v0, 0($sp)",
    )
}

/// Calls 0x2ae88 with a string address at flash offset 0x61fc and its own two arguments.
#[unsafe(export_name = "rb_fn_49b84")]
#[unsafe(link_section = ".text.fn_49b84")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_2ae88_text() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $a2, $a1, $zero",
        "or $at, $a0, $zero",
        "lui $a0, 0xc000",
        "lui $a1, %hi(rb_fn_06144_at_b8)",
        "daddiu $a0, $a0, 0",
        "daddiu $a1, $a1, %lo(rb_fn_06144_at_b8)",
        "dsll32 $a0, $a0, 0x0",
        "daddiu $sp, $sp, -16",
        "dadd $a0, $a0, $a1",
        "sd $ra, 0($sp)",
        "jal fn_2ae88",
        "or $a1, $at, $zero",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x4d20c with its third argument 0x0f003200.
#[unsafe(export_name = "rb_fn_4bdb4")]
#[unsafe(link_section = ".text.fn_4bdb4")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_4d20c_mask() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a2, 0xf00",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_4d20c",
        "ori $a2, $a2, 0x3200",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Waits a0 microseconds through 0x6b79c unless a word in the PROM's data is non-zero.
#[unsafe(export_name = "rb_fn_4d61c")]
#[unsafe(link_section = ".text.fn_4d61c")]
#[unsafe(naked)]
pub unsafe extern "C" fn delay_unless_flag() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $at, 0xc000",
        "lui $v0, 0x1fd5",
        "daddiu $at, $at, 0",
        "daddiu $v0, $v0, 10584",
        "dsll32 $at, $at, 0x0",
        "dadd $at, $at, $v0",
        "lw $at, 3584($at)",
        "daddiu $sp, $sp, -16",
        "beqz $at, 1f",
        "sd $ra, 0($sp)",
        "2:",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        "1:",
        "jal fn_6b79c",
        "nop",
        "b 2b",
        "ld $ra, 0($sp)",
    )
}

/// Sets bits 15:13 of the doubleword at node window +0x1c00020 to a1 & 7, then waits 10000 counts.
#[unsafe(export_name = "rb_fn_4dc44")]
#[unsafe(link_section = ".text.fn_4dc44")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_set_field_15_13() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a2, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x1",
        "or $v1, $v1, $a2",
        "addiu $a0, $zero, 10000",
        "daddu $v0, $v0, $v1",
        "daddiu $sp, $sp, -16",
        "ori $a2, $zero, 0xe000",
        "ld $at, 32($v0)",
        "nor $a2, $a2, $zero",
        "andi $v1, $a1, 0x7",
        "sd $ra, 0($sp)",
        "dsll $v1, $v1, 0xd",
        "and $at, $at, $a2",
        "or $at, $at, $v1",
        "jal fn_040e0",
        "sd $at, 32($v0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Sets bit 4 of the doubleword at node window +0x1c00020, then waits 10000 counts.
#[unsafe(export_name = "rb_fn_4dc98")]
#[unsafe(link_section = ".text.fn_4dc98")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_set_bit4() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a1, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x1",
        "or $v1, $v1, $a1",
        "daddu $v0, $v0, $v1",
        "daddiu $sp, $sp, -16",
        "ld $at, 32($v0)",
        "addiu $a0, $zero, 10000",
        "sd $ra, 0($sp)",
        "ori $at, $at, 0x10",
        "jal fn_040e0",
        "sd $at, 32($v0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x17354 with its third argument 1.
#[unsafe(export_name = "rb_fn_4ea30")]
#[unsafe(link_section = ".text.fn_4ea30")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_17354_flag() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_17354",
        "addiu $a2, $zero, 1",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Sets bits 3:0 of the doubleword at node window +0x1c00020 to a1 & 15, clears bit 4, then waits 10000 counts.
#[unsafe(export_name = "rb_fn_4ea4c")]
#[unsafe(link_section = ".text.fn_4ea4c")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_set_field_3_0() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a2, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x1",
        "or $v1, $v1, $a2",
        "daddu $v0, $v0, $v1",
        "addiu $a0, $zero, 10000",
        "ld $v1, 32($v0)",
        "daddiu $sp, $sp, -16",
        "addiu $a2, $zero, -16",
        "andi $at, $a1, 0xf",
        "and $v1, $v1, $a2",
        "sd $ra, 0($sp)",
        "or $at, $at, $v1",
        "addiu $v1, $zero, -17",
        "and $at, $at, $v1",
        "jal fn_040e0",
        "sd $at, 32($v0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x4e080 and returns what it does.
#[unsafe(export_name = "rb_fn_4eaa0")]
#[unsafe(link_section = ".text.fn_4eaa0")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_4e080() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_4e080",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Sets bit 10 of the doubleword at node window +0x1c00128, then waits 10000 counts.
#[unsafe(export_name = "rb_fn_4eabc")]
#[unsafe(link_section = ".text.fn_4eabc")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_set_bit10() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a1, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x1",
        "or $v1, $v1, $a1",
        "daddu $v0, $v0, $v1",
        "daddiu $sp, $sp, -16",
        "ld $at, 296($v0)",
        "addiu $a0, $zero, 10000",
        "sd $ra, 0($sp)",
        "ori $at, $at, 0x400",
        "jal fn_040e0",
        "sd $at, 296($v0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Sets bit 17 of the doubleword at node window +0x1c00020 to a1 & 1, then waits 10000 counts.
#[unsafe(export_name = "rb_fn_4eafc")]
#[unsafe(link_section = ".text.fn_4eafc")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_set_bit17() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a2, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x1",
        "or $v1, $v1, $a2",
        "addiu $a0, $zero, 10000",
        "daddu $v0, $v0, $v1",
        "daddiu $sp, $sp, -16",
        "lui $a2, 0x2",
        "ld $at, 32($v0)",
        "nor $a2, $a2, $zero",
        "andi $v1, $a1, 0x1",
        "sd $ra, 0($sp)",
        "dsll $v1, $v1, 0x11",
        "and $at, $at, $a2",
        "or $at, $at, $v1",
        "jal fn_040e0",
        "sd $at, 32($v0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Sets bits 27:26 of the doubleword at node window +0x1c00128 to a1 & 3, then waits 10000 counts.
#[unsafe(export_name = "rb_fn_4eb50")]
#[unsafe(link_section = ".text.fn_4eb50")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_set_field_27_26() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $v1, 0x9200",
        "lui $a2, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x1",
        "or $v1, $v1, $a2",
        "addiu $a0, $zero, 10000",
        "daddu $v0, $v0, $v1",
        "daddiu $sp, $sp, -16",
        "lui $a2, 0xc00",
        "ld $at, 296($v0)",
        "nor $a2, $a2, $zero",
        "andi $v1, $a1, 0x3",
        "sd $ra, 0($sp)",
        "dsll $v1, $v1, 0x1a",
        "and $at, $at, $a2",
        "or $at, $at, $v1",
        "jal fn_040e0",
        "sd $at, 296($v0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x0f308 and returns what it does.
#[unsafe(export_name = "rb_fn_503bc")]
#[unsafe(link_section = ".text.fn_503bc")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_0f308() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_0f308",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Spills a2 to a7 and calls 0x62418 with a0 as a signed 16-bit number, a1, a2 and the address of the spilled a3.
#[unsafe(export_name = "rb_fn_53220")]
#[unsafe(link_section = ".text.fn_53220")]
#[unsafe(naked)]
pub unsafe extern "C" fn spill_args_62418() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -80",
        "sd $a7, 72($sp)",
        "sd $a2, 32($sp)",
        "sd $a6, 64($sp)",
        "sd $a5, 56($sp)",
        "dsll32 $a0, $a0, 0x10",
        "sd $ra, 0($sp)",
        "dsra32 $a0, $a0, 0x10",
        "sd $a3, 40($sp)",
        "daddiu $a3, $sp, 40",
        "jal fn_62418",
        "sd $a4, 48($sp)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 80",
    )
}

/// Calls 0x33598 with its second argument 0.
#[unsafe(export_name = "rb_fn_5fef0")]
#[unsafe(link_section = ".text.fn_5fef0")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_33598_zero() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_33598",
        "or $a1, $zero, $zero",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x42020 with its fifth argument the fourth and its fourth 0.
#[unsafe(export_name = "rb_fn_62fe8")]
#[unsafe(link_section = ".text.fn_62fe8")]
#[unsafe(naked)]
pub unsafe extern "C" fn shift_args_42020() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $a4, $a3, $zero",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_42020",
        "or $a3, $zero, $zero",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x41fb8 with its third argument 0x7fffffff.
#[unsafe(export_name = "rb_fn_667f0")]
#[unsafe(link_section = ".text.fn_667f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn compare_bounded() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a2, 0x7fff",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_41fb8",
        "ori $a2, $a2, 0xffff",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x675c8 with a0 at the string's terminator; returns the string.
#[unsafe(export_name = "rb_fn_674d8")]
#[unsafe(link_section = ".text.fn_674d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_675c8_at_end() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lbu $at, 0($a0)",
        "daddiu $sp, $sp, -16",
        "sd $s0, 0($sp)",
        "or $s0, $a0, $zero",
        "beqz $at, 1f",
        "sd $ra, 8($sp)",
        "2:",
        "lbu $v0, 1($a0)",
        "bnez $v0, 2b",
        "daddiu $a0, $a0, 1",
        "1:",
        "jal fn_675c8",
        "nop",
        "ld $ra, 8($sp)",
        "or $v0, $s0, $zero",
        "ld $s0, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x6b54c and returns what it does.
#[unsafe(export_name = "rb_fn_67b74")]
#[unsafe(link_section = ".text.fn_67b74")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_6b54c() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_6b54c",
        "nop",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Calls 0x503bc with its third argument 15.
#[unsafe(export_name = "rb_fn_68f48")]
#[unsafe(link_section = ".text.fn_68f48")]
#[unsafe(naked)]
pub unsafe extern "C" fn forward_503bc_15() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_503bc",
        "addiu $a2, $zero, 15",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}

/// Unless a flag word is set: stores $f1 at *old when old is non-null, sets $f1 to new and, for a non-zero new, goes on in the register-save routine at 0x6b8c0. Returns 0.
#[unsafe(export_name = "rb_fn_6b934")]
#[unsafe(link_section = ".text.fn_6b934")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_f1_context(_new: u64, _old: u64) -> u64 {
    naked_asm!(
        "# leasm: outline",
        ".set noreorder",
        ".set noat",
        "lui $t0, 0xc000",
        "daddiu $t0, $t0, 0",
        "dsll $t0, $t0, 0x10",
        "daddiu $t0, $t0, 8137",
        "dsll $t0, $t0, 0x10",
        "daddiu $t0, $t0, -22064",
        "lw $t0, 0($t0)",
        "bnez $t0, 1f",
        "addiu $v0, $zero, 0",
        "beqz $a1, 2f",
        "nop",
        ".word 0x442c0800", // dmfc1 t0,$f1
        "sd $t0, 0($a1)",
        "2:",
        ".word 0x44a40800", // dmtc1 a0,$f1
        "bnez $a0, fn_6b8c0",
        "nop",
        "1:",
        "jr $ra",
        "nop",
    )
}

/// Unless the flag word is set, a sync and $f1 = value.
#[unsafe(export_name = "rb_fn_6b99c")]
#[unsafe(link_section = ".text.fn_6b99c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_f1_unless_flag(_value: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t0, 0xc000",
        "daddiu $t0, $t0, 0",
        "dsll $t0, $t0, 0x10",
        "daddiu $t0, $t0, 8137",
        "dsll $t0, $t0, 0x10",
        "daddiu $t0, $t0, -22064",
        "lw $t0, 0($t0)",
        "bnez $t0, 1f",
        "nop",
        "sync",
        ".word 0x44a40800", // dmtc1 a0,$f1
        "1:",
        "jr $ra",
        "nop",
    )
}
