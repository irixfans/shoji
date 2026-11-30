//! cache subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::read_volatile;
use crate::hw::rd64;

/// `$r` = 0xc000_0000_1fc0_0000 + (`$hi` << 16 | `$lo`): flash text or a table in the mapped window.
macro_rules! mapped {
    ($r:literal, $hi:literal, $lo:literal) => {
        concat!(
            "lui ", $r, ",0xc000\n daddiu ", $r, ",", $r, ",0\n dsll ", $r, ",", $r, ",16\n daddiu ", $r, ",", $r, ",",
            $hi, "\n dsll ", $r, ",", $r, ",16\n daddiu ", $r, ",", $r, ",", $lo, "\n"
        )
    };
}

/// `$t6` = 0xa800_0000_0000_0000, the cached XKPHYS base the cache-index loops start from.
macro_rules! cache_index_base {
    () => {
        "addiu $14,$zero,21\n dsll32 $14,$14,27\n"
    };
}



/// Reverses the word just loaded into `$r` from SGI's pattern tables: the little-endian image keeps SGI's data big-endian. Clobbers `$4`, `$5`.
#[cfg(target_endian = "little")]
macro_rules! sgi_word {
    ($r:literal) => {
        concat!(
            "srl $4,", $r, ",24\n sll $5,", $r, ",24\n or $4,$4,$5\n srl $5,", $r, ",8\n andi $5,$5,0xff00\n or $4,$4,$5\n",
            "andi $5,", $r, ",0xff00\n sll $5,$5,8\n or ", $r, ",$4,$5\n"
        )
    };
}
#[cfg(target_endian = "big")]
macro_rules! sgi_word {
    ($r:literal) => {
        ""
    };
}

/// 0x03070: returns the secondary-cache size, 0x80000 << Config[18:16], in v0 (clobbers v1, at).
#[unsafe(export_name = "rb_fn_03070")]
#[unsafe(link_section = ".text.fn_03070")]
#[unsafe(naked)]
pub unsafe extern "C" fn secondary_cache_size() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "mfc0 $3,$16\n lui $1,0x7\n and $3,$3,$1\n srl $3,$3,16\n addi $3,$3,19\n addiu $2,$zero,1\n jr $31\n sllv $2,$2,$3",
        ".set pop",
    );
}

/// 0x03090: returns the primary instruction-cache size, 0x1000 << Config[31:29], in v0.
#[unsafe(export_name = "rb_fn_03090")]
#[unsafe(link_section = ".text.fn_03090")]
#[unsafe(naked)]
pub unsafe extern "C" fn primary_icache_size() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "mfc0 $3,$16\n addiu $1,$zero,7\n dsll $1,$1,0x1d\n and $3,$3,$1\n srl $3,$3,0x1d\n addi $3,$3,12",
        "addiu $2,$zero,1\n jr $31\n sllv $2,$2,$3",
        ".set pop",
    );
}

/// 0x030b4: returns the primary data-cache size, 0x1000 << Config[28:26], in v0.
#[unsafe(export_name = "rb_fn_030b4")]
#[unsafe(link_section = ".text.fn_030b4")]
#[unsafe(naked)]
pub unsafe extern "C" fn primary_dcache_size() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "mfc0 $3,$16\n lui $1,0x1c00\n and $3,$3,$1\n srl $3,$3,0x1a\n addi $3,$3,12\n addiu $2,$zero,1\n jr $31\n sllv $2,$2,$3",
        ".set pop",
    );
}

/// 0x030d4: instruction-cache self-test. Writes each tag pattern of the table at flash 0x74b30 to
/// every set of both ways and reads it back, then does the same with the data patterns through the
/// index store/load data operations. Returns 0, or 11/12 (tag mismatch, way 0/1), 9/10 (data
/// mismatch, way 0/1).
#[unsafe(export_name = "rb_fn_030d4")]
#[unsafe(link_section = ".text.fn_030d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn icache_self_test() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "or $12,$31,$zero\n jal fn_03090\n nop\n or $31,$12,$zero",
        "srl $12,$2,7", // sets per way: size / (2 ways * 64-byte lines)
        mapped!("$2", "0x1fc7", "0x4b30"),
        "1: ", // tag test, one table entry per pass
        mapped!("$3", "0x1fc7", "0x4b90"),
        "slt $1,$2,$3\n beqz $1,5f\n nop",
        "lw $3,0($2)\n lw $15,4($2)",
        sgi_word!("$3"),
        sgi_word!("$15"),
        "or $13,$12,$zero",
        cache_index_base!(),
        "mtc0 $3,$29\n mtc0 $15,$28",
        "2: cache 0x8,0($14)\n cache 0x8,1($14)\n addi $13,$13,-1\n bgtz $13,2b\n daddiu $14,$14,64",
        "or $13,$12,$zero",
        cache_index_base!(),
        "3: cache 0x4,0($14)\n mfc0 $4,$29\n bne $4,$3,9f\n nop\n mfc0 $5,$28\n bne $5,$15,9f\n nop",
        "cache 0x4,1($14)\n mfc0 $4,$29\n bne $4,$3,10f\n nop\n mfc0 $5,$28\n bne $5,$15,10f\n nop",
        "addi $13,$13,-1\n bgtz $13,3b\n daddiu $14,$14,64",
        "j 1b\n daddi $2,$2,24",
        "5: ", // data test
        mapped!("$2", "0x1fc7", "0x4b30"),
        "6: ",
        mapped!("$3", "0x1fc7", "0x4b90"),
        "slt $1,$2,$3\n beqz $1,11f\n nop",
        "lw $9,16($2)\n lw $10,20($2)\n lw $11,8($2)",
        sgi_word!("$9"),
        sgi_word!("$10"),
        sgi_word!("$11"),
        "or $13,$12,$zero",
        cache_index_base!(),
        "mtc0 $9,$29\n mtc0 $10,$28\n mtc0 $11,$26",
        "7: addiu $8,$zero,16",
        "4: cache 0x1c,0($14)\n cache 0x1c,1($14)\n cache 0x18,0($14)",
        "mfc0 $5,$29\n mfc0 $6,$28\n mfc0 $7,$26",
        "bne $5,$9,12f\n nop\n bne $6,$10,12f\n nop\n bne $7,$11,12f\n nop",
        "cache 0x18,1($14)\n mfc0 $5,$29\n mfc0 $6,$28\n mfc0 $7,$26",
        "bne $5,$9,13f\n nop\n bne $6,$10,13f\n nop\n bne $7,$11,13f\n nop",
        "addi $8,$8,-1\n bgtz $8,4b\n daddiu $14,$14,4",
        "addi $13,$13,-1\n bgtz $13,7b\n nop",
        "j 6b\n daddiu $2,$2,24",
        "11: jr $31\n addiu $2,$zero,0",
        "9: jr $31\n addiu $2,$zero,11",
        "10: jr $31\n addiu $2,$zero,12",
        "12: jr $31\n addiu $2,$zero,9",
        "13: jr $31\n addiu $2,$zero,10",
        ".set pop",
    );
}

/// 0x032b0: data-cache self-test, the same shape as `icache_self_test` over the table at flash 0x74b90
/// and the D-cache operations (32-byte lines, so one set per 64 bytes of size). Returns 0, or 3/4
/// (tag mismatch, way 0/1), 1/2 (data mismatch, way 0/1).
#[unsafe(export_name = "rb_fn_032b0")]
#[unsafe(link_section = ".text.fn_032b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn dcache_self_test() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "or $12,$31,$zero\n jal fn_030b4\n nop\n or $31,$12,$zero",
        "srl $12,$2,6", // sets per way: size / (2 ways * 32-byte lines)
        mapped!("$2", "0x1fc7", "0x4b90"),
        "1: ", // tag test, one table entry per pass
        mapped!("$3", "0x1fc7", "0x4bf0"),
        "slt $1,$2,$3\n beqz $1,5f\n nop",
        "lw $3,0($2)\n lw $15,4($2)",
        sgi_word!("$3"),
        sgi_word!("$15"),
        "or $13,$12,$zero",
        cache_index_base!(),
        "mtc0 $3,$29\n mtc0 $15,$28",
        "2: cache 0x9,0($14)\n cache 0x9,1($14)\n addi $13,$13,-1\n bgtz $13,2b\n daddiu $14,$14,32",
        "or $13,$12,$zero",
        cache_index_base!(),
        "3: cache 0x5,0($14)\n mfc0 $6,$29\n bne $6,$3,9f\n nop\n mfc0 $5,$28\n bne $5,$15,9f\n nop",
        "cache 0x5,1($14)\n mfc0 $6,$29\n bne $6,$3,10f\n nop\n mfc0 $5,$28\n bne $5,$15,10f\n nop",
        "addi $13,$13,-1\n bgtz $13,3b\n daddiu $14,$14,32",
        "j 1b\n daddiu $2,$2,24",
        "5: ", // data test
        mapped!("$2", "0x1fc7", "0x4b90"),
        "6: ",
        mapped!("$3", "0x1fc7", "0x4bf0"),
        "slt $1,$2,$3\n beqz $1,11f\n nop",
        "lw $3,20($2)\n lw $15,8($2)",
        sgi_word!("$3"),
        sgi_word!("$15"),
        "or $7,$12,$zero",
        cache_index_base!(),
        "dmtc0 $3,$28\n dmtc0 $15,$26",
        "7: addiu $4,$zero,8",
        "4: cache 0x1d,0($14)\n cache 0x1d,1($14)\n cache 0x19,0($14)",
        "mfc0 $5,$26\n bne $5,$15,12f\n nop\n mfc0 $6,$28\n bne $6,$3,12f\n nop",
        "cache 0x19,1($14)\n mfc0 $5,$26\n bne $5,$15,13f\n nop\n mfc0 $6,$28\n bne $6,$3,13f\n nop",
        "daddiu $14,$14,4\n addi $4,$4,-1\n bgtz $4,4b\n nop",
        "addi $7,$7,-1\n bgtz $7,7b\n nop",
        "j 6b\n daddiu $2,$2,24",
        "11: jr $31\n addiu $2,$zero,0",
        "9: jr $31\n addiu $2,$zero,3",
        "10: jr $31\n addiu $2,$zero,4",
        "12: jr $31\n addiu $2,$zero,1",
        "13: jr $31\n addiu $2,$zero,2",
        ".set pop",
    );
}

/// 0x03470: clears the instruction cache: zeroes TagLo/TagHi/ECC, stores that tag in every set of
/// both ways (one set more than the cache has; SGI's loop is `<=`), then zeroes the data array a
/// word at a time with the index store data operation. Returns with v0 = 0 or less.
#[unsafe(export_name = "rb_fn_03470")]
#[unsafe(link_section = ".text.fn_03470")]
#[unsafe(naked)]
pub unsafe extern "C" fn icache_clear() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "or $12,$31,$zero\n jal fn_03090\n nop\n or $31,$12,$zero",
        "srl $2,$2,7", // sets per way
        "mtc0 $zero,$28\n mtc0 $zero,$29\n dmtc0 $zero,$26\n or $12,$zero,$zero",
        "addiu $13,$zero,21\n dsll32 $13,$13,27",
        "1: cache 0x8,0($13)\n cache 0x8,1($13)\n daddiu $13,$13,64\n addi $12,$12,1\n slt $1,$2,$12\n beqz $1,1b\n nop",
        "addiu $13,$zero,21\n dsll32 $13,$13,27\n addiu $12,$zero,64\n mult $2,$12\n mflo $2",
        "2: cache 0x1c,0($13)\n cache 0x1c,1($13)\n addi $2,$2,-4\n daddiu $13,$13,4\n bgtz $2,2b\n nop",
        "jr $31\n nop",
        ".set pop",
    );
}

// ---- cache set-up: no stack, run through the mapped window ----

/// 0x034ec: zero the primary data cache's tags and data, both ways, by index.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_034ec")]
#[unsafe(link_section = ".text.fn_034ec")]
pub unsafe extern "C" fn clear_primary_dcache() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31", // no stack: keep the return address in a register across the call
        "jal fn_030b4",  // primary data-cache size in bytes
        "nop",
        "move $31, $12",
        "srl $2, $2, 6",
        "lui $12, 0x2000",
        "mtc0 $0, $28",  // TagLo
        "mtc0 $12, $29", // TagHi
        "dmtc0 $0, $26", // ECC
        "move $12, $0",
        "li $13, 21",
        "dsll32 $13, $13, 27", // XKPHYS cached base, index 0
        "1:",
        "cache 0x9, 0($13)", // index store tag, way 0
        "cache 0x9, 1($13)", // way 1
        "daddiu $13, $13, 32",
        "addi $12, $12, 1",
        "slt $1, $2, $12",
        "beqz $1, 1b",
        "nop",
        "li $13, 21",
        "dsll32 $13, $13, 27",
        "li $12, 32",
        "mult $2, $12",
        "mflo $2",
        "2:",
        "cache 0x1d, 0($13)", // index store data, way 0
        "cache 0x1d, 1($13)", // way 1
        "addi $2, $2, -4",
        "daddiu $13, $13, 4",
        "bgez $2, 2b",
        "nop",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x0356c: zero the secondary cache's tags and data, both ways, by index.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0356c")]
#[unsafe(link_section = ".text.fn_0356c")]
pub unsafe extern "C" fn clear_secondary_cache() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31",
        "jal fn_03070", // secondary cache size in bytes
        "nop",
        "move $31, $12",
        "dsrl $12, $2, 8",
        "mtc0 $0, $28",
        "mtc0 $0, $29",
        "mtc0 $0, $26",
        "li $2, 21",
        "dsll32 $2, $2, 27",
        "1:",
        "cache 0xb, 0($2)", // index store tag, way 0
        "cache 0xb, 1($2)",
        "cache 0x1f, 0($2)", // index store data, 16 bytes at a time, both ways
        "cache 0x1f, 1($2)",
        "cache 0x1f, 16($2)",
        "cache 0x1f, 17($2)",
        "cache 0x1f, 32($2)",
        "cache 0x1f, 33($2)",
        "cache 0x1f, 48($2)",
        "cache 0x1f, 49($2)",
        "cache 0x1f, 64($2)",
        "cache 0x1f, 65($2)",
        "cache 0x1f, 80($2)",
        "cache 0x1f, 81($2)",
        "cache 0x1f, 96($2)",
        "cache 0x1f, 97($2)",
        "cache 0x1f, 112($2)",
        "cache 0x1f, 113($2)",
        "daddiu $2, $2, 128",
        "addi $12, $12, -1",
        "bgez $12, 1b",
        "nop",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x035f4: tests the secondary cache's tag and data arrays with index cache operations on both ways; 0, or 5, 6 (data) and 18,
/// 19 (tag) with ten registers stored through `out`. Instruction for instruction as SGI's: the loops run on the cache's timing.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_035f4")]
#[unsafe(link_section = ".text.fn_035f4")]
pub unsafe extern "C" fn test_secondary_cache(out: u64) -> u64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $9, $4",
        "move $12, $31",
        "jal fn_03070",
        "nop",
        "move $31, $12",
        "srl $8, $2, 0x8",
        "lui $2, 0xc000",
        "daddiu $2, $2, 0",
        "dsll $2, $2, 0x10",
        "daddiu $2, $2, 8135",
        "dsll $2, $2, 0x10",
        "daddiu $2, $2, 19200",
        "L35f4_3624:",
        "lui $3, 0xc000",
        "daddiu $3, $3, 0",
        "dsll $3, $3, 0x10",
        "daddiu $3, $3, 8135",
        "dsll $3, $3, 0x10",
        "daddiu $3, $3, 19248",
        "slt $1, $2, $3",
        "beqz $1, L35f4_3700",
        "nop",
        "li $3, 21",
        "dsll32 $3, $3, 0x1b",
        "move $7, $8",
        "lw $13, 4($2)",
        "lw $14, 0($2)",
        "li $15, -12801",
        "li $12, 15",
        "L35f4_3664:",
        "xor $13, $13, $15",
        "xor $14, $14, $12",
        "mtc0 $13, $28",
        "mtc0 $14, $29",
        "cache 0xb, 0($3)",
        "xor $13, $13, $15",
        "xor $14, $14, $12",
        "mtc0 $13, $28",
        "mtc0 $14, $29",
        "cache 0xb, 1($3)",
        "addiu $7, $7, -1",
        "bgtz $7, L35f4_3664",
        "daddiu $3, $3, 128",
        "li $3, 21",
        "dsll32 $3, $3, 0x1b",
        "move $7, $8",
        "L35f4_36a4:",
        "xor $13, $13, $15",
        "xor $14, $14, $12",
        "cache 0x7, 0($3)",
        "mfc0 $5, $28",
        "mfc0 $6, $29",
        "bne $13, $5, L35f4_3a4c",
        "nop",
        "bne $14, $6, L35f4_3a4c",
        "nop",
        "xor $13, $13, $15",
        "xor $14, $14, $12",
        "cache 0x7, 1($3)",
        "mfc0 $5, $28",
        "mfc0 $6, $29",
        "bne $13, $5, L35f4_3a7c",
        "nop",
        "bne $14, $6, L35f4_3a7c",
        "nop",
        "addiu $7, $7, -1",
        "bgtz $7, L35f4_36a4",
        "daddiu $3, $3, 128",
        "b L35f4_3624",
        "daddiu $2, $2, 24",
        "L35f4_3700:",
        "li $3, 21",
        "dsll32 $3, $3, 0x1b",
        "move $7, $8",
        "move $13, $0",
        "move $14, $0",
        "L35f4_3714:",
        "and $13, $13, $15",
        "mtc0 $13, $28",
        "mtc0 $14, $29",
        "cache 0xb, 0($3)",
        "addiu $13, $13, 16385",
        "addiu $14, $14, 1",
        "mtc0 $13, $28",
        "mtc0 $14, $29",
        "cache 0xb, 1($3)",
        "addiu $13, $13, 16385",
        "addiu $14, $14, 1",
        "addiu $7, $7, -1",
        "bgtz $7, L35f4_3714",
        "daddiu $3, $3, 128",
        "li $3, 21",
        "dsll32 $3, $3, 0x1b",
        "move $7, $8",
        "move $13, $0",
        "move $14, $0",
        "L35f4_3760:",
        "and $13, $13, $15",
        "and $14, $14, $12",
        "cache 0x7, 0($3)",
        "mfc0 $5, $28",
        "mfc0 $6, $29",
        "and $5, $5, $15",
        "and $6, $6, $12",
        "bne $13, $5, L35f4_3a4c",
        "nop",
        "bne $14, $6, L35f4_3a4c",
        "nop",
        "addiu $13, $13, 16385",
        "addiu $14, $14, 1",
        "cache 0x7, 1($3)",
        "mfc0 $5, $28",
        "mfc0 $6, $29",
        "and $5, $5, $15",
        "and $6, $6, $12",
        "bne $13, $5, L35f4_3a7c",
        "nop",
        "bne $14, $6, L35f4_3a7c",
        "nop",
        "addiu $13, $13, 16385",
        "addiu $14, $14, 1",
        "addiu $7, $7, -1",
        "bgtz $7, L35f4_3760",
        "daddiu $3, $3, 128",
        "lui $2, 0xc000",
        "daddiu $2, $2, 0",
        "dsll $2, $2, 0x10",
        "daddiu $2, $2, 8135",
        "dsll $2, $2, 0x10",
        "daddiu $2, $2, 19200",
        "L35f4_37e4:",
        "lui $3, 0xc000",
        "daddiu $3, $3, 0",
        "dsll $3, $3, 0x10",
        "daddiu $3, $3, 8135",
        "dsll $3, $3, 0x10",
        "daddiu $3, $3, 19248",
        "slt $1, $2, $3",
        "beqz $1, L35f4_3928",
        "nop",
        "li $3, 8",
        "L35f4_380c:",
        "li $15, 21",
        "dsll32 $15, $15, 0x1b",
        "daddu $15, $15, $3",
        "lw $7, 8($2)",
        "dmtc0 $7, $26",
        "lw $5, 20($2)",
        "lw $6, 16($2)",
        "mtc0 $5, $28",
        "mtc0 $6, $29",
        "li $4, 8",
        "multu $4, $8",
        "mflo $4",
        "L35f4_383c:",
        "cache 0x1f, 0($15)",
        "cache 0x1f, 1($15)",
        "cache 0x1f, 16($15)",
        "cache 0x1f, 17($15)",
        "addiu $4, $4, -2",
        "bgtz $4, L35f4_383c",
        "daddiu $15, $15, 32",
        "li $15, 21",
        "dsll32 $15, $15, 0x1b",
        "daddu $15, $15, $3",
        "li $4, 8",
        "multu $4, $8",
        "mflo $4",
        "L35f4_3870:",
        "cache 0x1b, 0($15)",
        "mfc0 $12, $26",
        "mfc0 $13, $29",
        "mfc0 $14, $28",
        "bne $12, $7, L35f4_39ec",
        "nop",
        "bne $13, $6, L35f4_39ec",
        "nop",
        "bne $14, $5, L35f4_39ec",
        "nop",
        "cache 0x1b, 1($15)",
        "mfc0 $12, $26",
        "mfc0 $13, $29",
        "mfc0 $14, $28",
        "bne $12, $7, L35f4_3a1c",
        "nop",
        "bne $13, $6, L35f4_3a1c",
        "nop",
        "bne $14, $5, L35f4_3a1c",
        "nop",
        "cache 0x1b, 16($15)",
        "mfc0 $12, $26",
        "mfc0 $13, $29",
        "mfc0 $14, $28",
        "bne $12, $7, L35f4_39ec",
        "nop",
        "bne $13, $6, L35f4_39ec",
        "nop",
        "bne $14, $5, L35f4_39ec",
        "nop",
        "cache 0x1b, 17($15)",
        "mfc0 $12, $26",
        "mfc0 $13, $29",
        "mfc0 $14, $28",
        "bne $12, $7, L35f4_3a1c",
        "nop",
        "bne $13, $6, L35f4_3a1c",
        "nop",
        "bne $14, $5, L35f4_3a1c",
        "addiu $4, $4, -2",
        "bgtz $4, L35f4_3870",
        "daddiu $15, $15, 32",
        "bnez $3, L35f4_380c",
        "move $3, $0",
        "b L35f4_37e4",
        "daddiu $2, $2, 24",
        "L35f4_3928:",
        "li $3, 8",
        "L35f4_392c:",
        "li $15, 21",
        "dsll32 $15, $15, 0x1b",
        "daddu $15, $15, $3",
        "dmtc0 $0, $26",
        "li $4, 8",
        "multu $4, $8",
        "mflo $4",
        "L35f4_3948:",
        "mtc0 $15, $28",
        "daddiu $6, $15, 4",
        "mtc0 $6, $29",
        "cache 0x1f, 0($15)",
        "cache 0x1f, 1($15)",
        "addiu $4, $4, -1",
        "bgtz $4, L35f4_3948",
        "daddiu $15, $15, 16",
        "li $15, 21",
        "dsll32 $15, $15, 0x1b",
        "daddu $15, $15, $3",
        "li $4, 8",
        "multu $4, $8",
        "mflo $4",
        "move $12, $0",
        "move $7, $0",
        "li $2, -1",
        "dsrl32 $2, $2, 0x0",
        "L35f4_3990:",
        "and $5, $15, $2",
        "daddiu $6, $15, 4",
        "and $6, $6, $2",
        "cache 0x1b, 0($15)",
        "mfc0 $13, $29",
        "mfc0 $14, $28",
        "bne $13, $6, L35f4_39ec",
        "nop",
        "bne $14, $5, L35f4_39ec",
        "nop",
        "cache 0x1b, 1($15)",
        "mfc0 $13, $29",
        "mfc0 $14, $28",
        "bne $13, $6, L35f4_3a1c",
        "nop",
        "bne $14, $5, L35f4_3a1c",
        "addiu $4, $4, -1",
        "bgtz $4, L35f4_3990",
        "daddiu $15, $15, 16",
        "bnez $3, L35f4_392c",
        "move $3, $0",
        "jr $31",
        "li $2, 0",
        "L35f4_39ec:",
        "sd $12, 0($9)",
        "sd $13, 8($9)",
        "sd $14, 16($9)",
        "sd $15, 24($9)",
        "sd $4, 32($9)",
        "sd $5, 40($9)",
        "sd $6, 48($9)",
        "sd $7, 56($9)",
        "sd $2, 64($9)",
        "sd $3, 72($9)",
        "jr $31",
        "li $2, 5",
        "L35f4_3a1c:",
        "sd $12, 0($9)",
        "sd $13, 8($9)",
        "sd $14, 16($9)",
        "sd $15, 24($9)",
        "sd $4, 32($9)",
        "sd $5, 40($9)",
        "sd $6, 48($9)",
        "sd $7, 56($9)",
        "sd $2, 64($9)",
        "sd $3, 72($9)",
        "jr $31",
        "li $2, 6",
        "L35f4_3a4c:",
        "sd $12, 0($9)",
        "sd $13, 8($9)",
        "sd $14, 16($9)",
        "sd $15, 24($9)",
        "sd $4, 32($9)",
        "sd $5, 40($9)",
        "sd $6, 48($9)",
        "sd $7, 56($9)",
        "sd $2, 64($9)",
        "sd $3, 72($9)",
        "jr $31",
        "li $2, 18",
        "L35f4_3a7c:",
        "sd $12, 0($9)",
        "sd $13, 8($9)",
        "sd $14, 16($9)",
        "sd $15, 24($9)",
        "sd $4, 32($9)",
        "sd $5, 40($9)",
        "sd $6, 48($9)",
        "sd $7, 56($9)",
        "sd $2, 64($9)",
        "sd $3, 72($9)",
        "jr $31",
        "li $2, 19",

        ".set pop",
    )
}

/// 0x03aac: invalidates every line of both ways of the secondary cache by index. No stack, the
/// return address kept in a register across the size read.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03aac")]
#[unsafe(link_section = ".text.fn_03aac")]
pub unsafe extern "C" fn invalidate_secondary_cache() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31",
        "jal fn_03070", // secondary cache size in bytes
        "nop",
        "move $31, $12",
        "dsrl $12, $2, 8", // lines per way, less one at the loop test
        "mtc0 $0, $28",
        "mtc0 $0, $29",
        "mtc0 $0, $26",
        "li $2, 21",
        "dsll32 $2, $2, 27", // XKPHYS cached base, index 0
        "1:",
        "cache 0x3, 0($2)", // index invalidate, way 0
        "cache 0x3, 1($2)", // way 1
        "addi $12, $12, -1",
        "bgez $12, 1b",
        "daddiu $2, $2, 128",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x03b10: give primary data-cache lines tags for the physical range starting at `phys` and
/// `bytes` long, and zero their data, so the cache stands in for RAM before memory works. `idx`
/// is the XKPHYS index address of the first line; way 0 is filled first, then way 1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03b10")]
#[unsafe(link_section = ".text.fn_03b10")]
pub unsafe extern "C" fn tag_dcache_lines(idx: u64, phys: u64, bytes: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $7, $31",  // a3 keeps the return address
        "move $15, $4",  // t7: index address, walks the lines
        "srl $6, $6, 5", // a2: line count
        "li $4, 3",
        "jal fn_03e30", // parity of 3, shifted into the tag's parity bits
        "nop",
        "dsll $2, $2, 2",
        "lui $13, 0x2000",
        "dsll32 $13, $13, 0",
        "ori $13, $13, 0xc0", // t5: tag template
        "or $13, $13, $2",
        "jal fn_030b4",
        "nop",
        "srl $14, $2, 6", // t6: lines per way
        "slt $1, $14, $6",
        "bnez $1, 2f",
        "nop",
        "move $14, $6",
        "2:",
        "sub $6, $6, $14",
        // way 0
        "3:",
        "blez $14, 5f",
        "nop",
        "dsrl $12, $5, 4",
        "li $1, -1",
        "dsll32 $1, $1, 4",
        "dsrl $1, $1, 28",
        "and $12, $12, $1", // tag address bits
        "jal fn_03e30",
        "move $4, $12",
        "daddu $2, $2, $0",
        "or $12, $12, $2",
        "or $12, $12, $13",
        "mtc0 $12, $28", // TagLo
        "dsrl32 $12, $12, 0",
        "mtc0 $12, $29", // TagHi
        "cache 0x9, 0($15)", // index store tag
        "dmtc0 $0, $26",
        "mtc0 $0, $28",
        "daddiu $8, $15, 32",
        "4:",
        "cache 0x1d, 0($15)", // index store data, a word at a time
        "daddiu $15, $15, 4",
        "sltu $1, $15, $8",
        "bnez $1, 4b",
        "nop",
        "daddiu $5, $5, 32",
        "b 3b",
        "addi $14, $14, -1",
        // way 1
        "5:",
        "move $14, $6",
        "6:",
        "blez $14, 8f",
        "nop",
        "dsrl $12, $5, 4",
        "li $1, -1",
        "dsll32 $1, $1, 4",
        "dsrl $1, $1, 28",
        "and $12, $12, $1",
        "jal fn_03e30",
        "move $4, $12",
        "daddu $2, $2, $0",
        "or $12, $12, $2",
        "or $12, $12, $13",
        "mtc0 $12, $28",
        "dsrl32 $12, $12, 0",
        "mtc0 $12, $29",
        "cache 0x9, 1($15)",
        "dmtc0 $0, $26",
        "mtc0 $0, $28",
        "daddiu $8, $15, 32",
        "7:",
        "cache 0x1d, 1($15)",
        "daddiu $15, $15, 4",
        "sltu $1, $15, $8",
        "bnez $1, 7b",
        "nop",
        "daddiu $5, $5, 32",
        "b 6b",
        "addi $14, $14, -1",
        "8:",
        "jr $7",
        "nop",
        ".set pop",
    )
}

/// 0x3c40: `(addr, buf)`: with `buf` set, runs cache op 0x18 at each word of the 64 bytes from `addr`, storing CP0 register 28 after each; then cache op 0x4 and returns registers 29:28 as one doubleword.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03c40")]
#[unsafe(link_section = ".text.fn_03c40")]
pub unsafe extern "C" fn cache_read_i_line() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $7,$4,$0",
        "beq $5,$0,L03c40_3c70",
        "sll $0,$0,0x0",
        "daddiu $6,$4,64",
        "L03c40_3c50:",
        "cache 0x18,0($4)",
        "mfc0 $2,$28",
        "sw $2,0($5)",
        "daddiu $4,$4,4",
        "daddiu $5,$5,4",
        "slt $1,$4,$6",
        "bne $1,$0,L03c40_3c50",
        "sll $0,$0,0x0",
        "L03c40_3c70:",
        "cache 0x4,0($7)",
        "mfc0 $2,$29",
        "mfc0 $3,$28",
        "dsll32 $2,$2,0x0",
        "jr $31",
        "or $2,$2,$3",
        ".set pop",
    )
}

/// 0x3c88: `(addr, buf)`: the same shape as 0x3c40 with cache ops 0x19 and 0x5 and eight words.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03c88")]
#[unsafe(link_section = ".text.fn_03c88")]
pub unsafe extern "C" fn cache_read_d_line() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $7,$4,$0",
        "beq $5,$0,L03c88_3cbc",
        "sll $0,$0,0x0",
        "or $6,$4,$0",
        "daddiu $6,$6,32",
        "L03c88_3c9c:",
        "cache 0x19,0($4)",
        "mfc0 $2,$28",
        "sw $2,0($5)",
        "daddiu $4,$4,4",
        "daddiu $5,$5,4",
        "slt $1,$4,$6",
        "bne $1,$0,L03c88_3c9c",
        "sll $0,$0,0x0",
        "L03c88_3cbc:",
        "cache 0x5,0($7)",
        "mfc0 $2,$29",
        "mfc0 $3,$28",
        "dsll32 $2,$2,0x0",
        "jr $31",
        "or $2,$2,$3",
        ".set pop",
    )
}

/// 0x3cd4: `(addr, tagbuf, flag, databuf)`: stores the cache op 0x7 tag at `*tagbuf` when set; when `flag` is set, calls 0x3070 for a size and leaves a line index in v1; when `databuf` is set, reads 17 tag pairs by cache op 0x1b.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03cd4")]
#[unsafe(link_section = ".text.fn_03cd4")]
pub unsafe extern "C" fn cache_read_s_line() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "beq $5,$0,L03cd4_3d00",
        "sll $0,$0,0x0",
        "cache 0x7,0($4)",
        "mfc0 $2,$29",
        "mfc0 $3,$28",
        "dsll32 $2,$2,0x0",
        "addiu $1,$0,-1",
        "dsrl32 $1,$1,0x0",
        "and $3,$3,$1",
        "or $2,$2,$3",
        "sd $2,0($5)",
        "L03cd4_3d00:",
        "beq $6,$0,L03cd4_3d38",
        "sll $0,$0,0x0",
        "or $12,$31,$0",
        "jal fn_03070",
        "sll $0,$0,0x0",
        "or $31,$12,$0",
        "srl $2,$2,0x1",
        "addi $2,$2,-1",
        "and $2,$4,$2",
        "srl $2,$2,0x7",
        "sll $2,$2,0x4",
        "andi $3,$4,0x1",
        "sll $3,$3,0x3",
        "daddu $3,$3,$2",
        "L03cd4_3d38:",
        "beq $7,$0,L03cd4_3d6c",
        "sll $0,$0,0x0",
        "addiu $2,$0,16",
        "L03cd4_3d44:",
        "cache 0x1b,0($4)",
        "mfc0 $3,$29",
        "sw $3,0($7)",
        "mfc0 $3,$28",
        "sw $3,4($7)",
        "addi $2,$2,-1",
        "daddiu $7,$7,8",
        "daddiu $4,$4,8",
        "bgez $2,L03cd4_3d44",
        "sll $0,$0,0x0",
        "L03cd4_3d6c:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x3d74: the check bits of `data`'s low word: one parity bit per word of the 14-word table at flash 0x74bf0, first word in the top bit.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03d74")]
#[unsafe(link_section = ".text.fn_03d74")]
pub unsafe extern "C" fn check_bits(data: u64) -> u64 {
    let mut p = 0xc000_0000_1fc7_4bf0u64 as *const u32;
    let end = 0xc000_0000_1fc7_4c28u64 as *const u32;
    let mut bits = 0u64;
    while p != end {
        let mut w = unsafe { read_volatile(p) } & data as u32;
        w ^= w >> 16;
        w ^= w >> 8;
        w ^= w >> 4;
        w ^= w >> 2;
        w ^= w >> 1;
        bits = bits << 1 | (w & 1) as u64;
        p = unsafe { p.add(1) };
    }
    bits
}

/// 0x3df4: `(addr, taglo, taghi)`: writes CP0 registers 28 and 29 and runs cache op 0x1f at `addr`. Its delay slot is the first word of 0x3e04.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03df4")]
#[unsafe(link_section = ".text.fn_03df4")]
pub unsafe extern "C" fn cache_set_tag() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mtc0 $5,$28",
        "mtc0 $6,$29",
        "cache 0x1f,0($4)",
        "jr $31",
        ".set pop",
    )
}

/// 0x3e04: the entry that is also 0x3df4's delay slot: writes register 28 from a1 and falls into 0x3e08.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03e04")]
#[unsafe(link_section = ".text.fn_03e04")]
pub unsafe extern "C" fn set_taglo_entry() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mtc0 $5,$28",
        ".set pop",
    )
}

/// 0x3e08: `(addr, taglo, taghi, way)`: writes register 29, then runs cache op 0xb at `addr` with offset 1 when `way` is set, else 0. Entered at 0x3e04 it writes register 28 first.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03e08")]
#[unsafe(link_section = ".text.fn_03e08")]
pub unsafe extern "C" fn cache_hit_op() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mtc0 $6,$29",
        "bne $7,$0,L03e08_3e20",
        "sll $0,$0,0x0",
        "cache 0xb,0($4)",
        "jr $31",
        "sll $0,$0,0x0",
        "L03e08_3e20:",
        "cache 0xb,1($4)",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x3e2c: one padding word after 0x3e08.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03e2c")]
#[unsafe(link_section = ".text.fn_03e2c")]
pub unsafe extern "C" fn pad_nop() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// `ld` from SGI's global-pointer table, which holds the base of each string pool and table.
macro_rules! gp_slot {
    ($off:literal) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack, preserves_flags))
        };
        v
    }};
}



/// Sign-extend the low 32 bits, as MIPS 32-bit operations leave a register.
#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

/// The 32-bit word at `p`, zero-extended.
#[inline(always)]
unsafe fn word(p: u64) -> u64 {
    unsafe { *(p as *const u32) as u64 }
}

/// The doubleword `$off` past `$base`, the way SGI reads a table at `lui` plus a 16-bit offset.
macro_rules! table_at {
    ($base:expr, $off:literal) => {{
        let v: u64;
        unsafe { asm!("# leasm: swap", "ld {v}, {o}({b})", v = out(reg) v, b = in(reg) $base, o = const $off, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// Pops the line index, parking it in a stack slot as SGI does so no callee-saved register holds it.
#[inline(always)]
unsafe fn popped_index(args: u64, slot: &mut u64) -> u64 {
    unsafe {
        let v = sext32(names::pop_word(args));
        core::ptr::write_volatile(slot, v);
        v
    }
}

/// Base of the uncached cache-index window, where a cache op's address is an index and a way.
const INDEX_WINDOW: u64 = 0xa800_0000_0000_0000;

/// The Hub register holding the node number in bits 16:8.
const NI_STATUS: u64 = 0x9200_0000_0160_0000;

/// 0x5464: `(top)`: clears the caches, moves the stack to `top - 1024`, builds a node context there and
/// enters the POD monitor with a message saying so. Does not return.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05464")]
#[unsafe(link_section = ".text.fn_05464")]
pub unsafe extern "C" fn enter_pod_with_new_stack(top: u64) -> ! {
    unsafe {
        let stack = top.wrapping_sub(1024);
        names::icache_clear();
        names::clear_primary_dcache();
        names::clear_secondary_cache();
        // Rust has no way to set the stack pointer; nothing after this reads the old frame.
        asm!("move $sp, {s}", s = in(reg) stack, options(preserves_flags));
        names::set_f5(stack);
        names::init_node_context(stack, (rd64(NI_STATUS) & 0x1ff00) >> 8);
        names::pod_monitor_loop(0, 0xfd, gp_slot!(-32408) - 0x30, 0)
    }
}

/// 0x2e924: `(tag, addr, data)`: prints a secondary-cache tag (address, state, index, check bits, MRU), or with
/// `data` its 128 bytes four words to a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e924")]
#[unsafe(link_section = ".text.fn_2e924")]
pub unsafe extern "C" fn print_secondary_cache_line(tag: u64, addr: u64, data: u64) {
    unsafe {
        if data == 0 {
            let state = (tag >> 10) & 3;
            let phys = (((tag >> 14) & 0x3f_ffff) << 18) + (addr & 0x3f);
            names::console_printf(
                gp_slot!(-32440) + 12272,
                tag & gp_slot!(-30320),
                phys,
                state,
                rd64(gp_slot!(-32408) + 0x55700 + state * 8),
                (tag >> 7) & 3,
                tag & 0x7f,
                tag >> 63,
            );
        } else {
            let mut p = data;
            for _ in 0..8 {
                names::console_printf(gp_slot!(-32440) + 12248, word(p), word(p + 4), word(p + 8), word(p + 12));
                p += 16;
            }
        }
    }
}

/// 0x2ea24: `(args)`: shows both ways of the secondary-cache line the popped index names, with their words.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ea24")]
#[unsafe(link_section = ".text.fn_2ea24")]
pub unsafe extern "C" fn dump_secondary_cache_index(args: u64) {
    unsafe {
        let mut index = 0u64;
        let first = popped_index(args, &mut index);
        names::read_print_secondary_line(first, 0, 1);
        names::read_print_secondary_line(read_volatile(&index), 1, 1);
    }
}

/// 0x2e6ec: `(addr, way, with_data)`: reads and prints way `way` of the secondary-cache line `addr` falls in, the address as the tag shows it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e6ec")]
#[unsafe(link_section = ".text.fn_2e6ec")]
pub unsafe extern "C" fn read_print_secondary_line_at(addr: u64, way: u64, with_data: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u32; 32]>::uninit();
        let mut tag = 0u64;
        let words = if with_data != 0 { buf.as_mut_ptr() as u64 } else { 0 };
        let at = addr | INDEX_WINDOW;
        names::cache_read_s_line(way + (at & !127), &mut tag, 0, words);
        names::print_secondary_cache_line(tag, at, words);
    }
}

/// 0x2e7a4: `(addr, way, with_data)`: reads and prints way `way` of the instruction-cache line `addr` falls in, the address as its line start. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e7a4")]
#[unsafe(link_section = ".text.fn_2e7a4")]
pub unsafe extern "C" fn read_print_icache_line_at(addr: u64, way: u64, with_data: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u32; 16]>::uninit();
        let words = if with_data != 0 { buf.as_mut_ptr() as u64 } else { 0 };
        let line = (addr | INDEX_WINDOW) & !63;
        let tag = names::cache_read_i_line(way + line, words);
        names::print_primary_cache_line(tag, line, words, 64);
        0
    }
}

/// 0x2e820: `(args)`: pops an address and shows both ways of the instruction-cache line there, without its words. Rust is 4 bytes over SGI's 68 (a nop in the first delay slot), so it runs from overflow.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e820")]
#[unsafe(link_section = ".text.ovf.fn_2e820")]
pub unsafe extern "C" fn print_both_icache_ways(args: u64) -> u64 {
    unsafe {
        let addr = sext32(names::pop_word(args));
        names::read_print_icache_line_at(addr, 0, 0);
        names::read_print_icache_line_at(addr, 1, 0)
    }
}

/// 0x2e864: `(addr, way, with_data)`: reads and prints way `way` of the data-cache line `addr` falls in, the address as its line start. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e864")]
#[unsafe(link_section = ".text.fn_2e864")]
pub unsafe extern "C" fn read_print_dcache_line_at(addr: u64, way: u64, with_data: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u32; 8]>::uninit();
        let words = if with_data != 0 { buf.as_mut_ptr() as u64 } else { 0 };
        let line = (addr | INDEX_WINDOW) & !31;
        let tag = names::cache_read_d_line(way + line, words);
        names::print_primary_cache_line(tag, line, words, 32);
        0
    }
}

/// 0x2e8e0: `(args)`: pops an address and shows both ways of the data-cache line there, without its words. Rust is 4 bytes over SGI's 68 (a nop in the first delay slot), so it runs from overflow.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e8e0")]
#[unsafe(link_section = ".text.ovf.fn_2e8e0")]
pub unsafe extern "C" fn print_both_dcache_ways(args: u64) -> u64 {
    unsafe {
        let addr = sext32(names::pop_word(args));
        names::read_print_dcache_line_at(addr, 0, 0);
        names::read_print_dcache_line_at(addr, 1, 0)
    }
}

/// 0x2ec14: `(index, way, with_data)`: reads and prints one secondary-cache line by index and way.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ec14")]
#[unsafe(link_section = ".text.fn_2ec14")]
pub unsafe extern "C" fn read_print_secondary_line(index: u64, way: u64, with_data: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u32; 32]>::uninit();
        let mut tag = 0u64;
        let words = if with_data != 0 { buf.as_mut_ptr() as u64 } else { 0 };
        let addr = way + sext32(index << 7) + INDEX_WINDOW;
        names::cache_read_s_line(addr, &mut tag, 0, words);
        names::print_secondary_cache_line(tag, addr, words);
    }
}

/// 0x2ec84: `(with_data)`: reads and prints both ways of every index of the secondary cache.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ec84")]
#[unsafe(link_section = ".text.fn_2ec84")]
pub unsafe extern "C" fn dump_all_secondary_cache(with_data: u64) {
    unsafe {
        let half = (names::secondary_cache_size() as i32) / 128 / 2;
        let mut index = 0u64;
        while (index as i64) < half as i64 {
            names::read_print_secondary_line(index, 0, with_data);
            names::read_print_secondary_line(index, 1, with_data);
            index += 1;
        }
    }
}

/// 0x2eaac: `(tag, idx, data, len)`: prints a primary-cache tag, and with `data` the `len` bytes of the line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2eaac")]
#[unsafe(link_section = ".text.fn_2eaac")]
pub unsafe extern "C" fn print_primary_cache_line(tag: u64, idx: u64, data: u64, len: u64) {
    unsafe {
        let s = (tag >> 6) & 3;
        let sm = tag >> 61;
        let tbl = gp_slot!(-32408) + 0x50000;
        let addr = (idx & sext32(((len as i32) / 2 - 1) as u64)) | (((tag >> 8) & 0x0fff_ffff) << 12);
        names::console_printf(
            gp_slot!(-32440) + 12176,
            tag & gp_slot!(-30312),
            addr,
            s,
            table_at!(tbl + s * 8, 0x56e0),
            sm,
            table_at!(tbl + sm * 8, 0x56a8),
        );
        names::console_printf(gp_slot!(-32440) + 12224, (tag & 4 != 0) as u64, (tag & 2 != 0) as u64, (tag & 8 != 0) as u64);
        if len != 0 && data != 0 {
            let mut p = data;
            let mut left = len as i32;
            loop {
                names::console_printf(gp_slot!(-32440) + 12248, word(p), word(p + 4), word(p + 8), word(p + 12));
                left = left.wrapping_sub(16);
                p = p.wrapping_add(16);
                if left == 0 || p == 0 {
                    break;
                }
            }
        }
    }
}

/// 0x2ebd0: `(args)`: shows both ways of the data-cache line the popped index names, with their words.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ebd0")]
#[unsafe(link_section = ".text.fn_2ebd0")]
pub unsafe extern "C" fn dump_dcache_index(args: u64) {
    unsafe {
        let mut index = 0u64;
        let first = popped_index(args, &mut index);
        names::read_print_dcache_line(first, 0, 1);
        names::read_print_dcache_line(read_volatile(&index), 1, 1);
    }
}

/// 0x2ed5c: `(index, way, with_data)`: reads and prints one instruction-cache line; 1 when `index` is past the end.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ed5c")]
#[unsafe(link_section = ".text.fn_2ed5c")]
pub unsafe extern "C" fn read_print_icache_line(index: u64, way: u64, with_data: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u32; 16]>::uninit();
        let lines = (names::primary_icache_size() as i32) / 64;
        if (index as i64) >= lines as i64 {
            return 1;
        }
        let words = if with_data != 0 { buf.as_mut_ptr() as u64 } else { 0 };
        let addr = way + (index << 6) + INDEX_WINDOW;
        let tag = names::cache_read_i_line(addr, words);
        names::print_primary_cache_line(tag, addr, words, 64);
        0
    }
}

/// 0x2ee0c: `(args, set)`: with `set`, shows both ways of the instruction-cache line the popped index names; else says dumping it all is not implemented.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ee0c")]
#[unsafe(link_section = ".text.ovf.fn_2ee0c")]
pub unsafe extern "C" fn dump_icache_command(args: u64, set: u64) {
    unsafe {
        if set == 0 {
            names::console_printf(gp_slot!(-32424) + 11080);
            return;
        }
        let mut index = 0u64;
        let first = popped_index(args, &mut index);
        names::read_print_icache_line(first, 0, 0);
        names::read_print_icache_line(read_volatile(&index), 1, 0);
    }
}

/// 0x2ee64: `(index, way, with_data)`: reads and prints one data-cache line; 1 when `index` is past the end.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ee64")]
#[unsafe(link_section = ".text.fn_2ee64")]
pub unsafe extern "C" fn read_print_dcache_line(index: u64, way: u64, with_data: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u32; 8]>::uninit();
        let lines = (names::primary_dcache_size() as i32) / 32;
        if (index as i64) >= lines as i64 {
            return 1;
        }
        let words = if with_data != 0 { buf.as_mut_ptr() as u64 } else { 0 };
        let addr = way + (index << 5) + INDEX_WINDOW;
        let tag = names::cache_read_d_line(addr, words);
        names::print_primary_cache_line(tag, addr, words, 32);
        0
    }
}

/// 0x2ef14: `(with_data)`: reads and prints both ways of every index of the primary data cache.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ef14")]
#[unsafe(link_section = ".text.fn_2ef14")]
pub unsafe extern "C" fn dump_all_dcache(with_data: u64) {
    unsafe {
        let half = (names::primary_dcache_size() as i32) / 32 / 2;
        let mut index = 0u64;
        while (index as i64) < half as i64 {
            names::read_print_dcache_line(index, 0, with_data);
            names::read_print_dcache_line(index, 1, with_data);
            index += 1;
        }
    }
}

/// 0x2ef98: `(args, set)`: with `set`, shows both ways of the data-cache line the popped index names; else dumps the whole cache.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ef98")]
#[unsafe(link_section = ".text.ovf.fn_2ef98")]
pub unsafe extern "C" fn dump_dcache_command(args: u64, set: u64) {
    unsafe {
        if set != 0 {
            let mut index = 0u64;
            let first = popped_index(args, &mut index);
            names::read_print_dcache_line(first, 0, 0);
            names::read_print_dcache_line(read_volatile(&index), 1, 0);
        } else {
            core::hint::cold_path();
            names::dump_all_dcache(1);
        }
    }
}
