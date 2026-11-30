//! Work package x04: the accessors of coprocessor 0 registers 1 to 4 and 16 to 31 that sit in the two number-indexed tables at the start of the flash code
//! (`0x3c68` reads, `0x3d90` writes), and the dispatcher that writes a register by number.
//! Specified in docs/research/specs/spec-ip35prom-x04.md.

use core::arch::naked_asm;

/// Returns coprocessor 0 Config (register 16) as a doubleword.
#[unsafe(export_name = "rb_fn_03ce8")]
#[unsafe(link_section = ".text.fn_03ce8")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_16() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $16")
}

/// Returns coprocessor 0 LLAddr (register 17) as a doubleword.
#[unsafe(export_name = "rb_fn_03cf0")]
#[unsafe(link_section = ".text.fn_03cf0")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_17() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $17")
}

/// Returns coprocessor 0 WatchLo (register 18) as a doubleword.
#[unsafe(export_name = "rb_fn_03cf8")]
#[unsafe(link_section = ".text.fn_03cf8")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_18() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $18")
}

/// Returns coprocessor 0 WatchHi (register 19) as a doubleword.
#[unsafe(export_name = "rb_fn_03d00")]
#[unsafe(link_section = ".text.fn_03d00")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_19() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $19")
}

/// Returns coprocessor 0 XContext (register 20) as a doubleword.
#[unsafe(export_name = "rb_fn_03d08")]
#[unsafe(link_section = ".text.fn_03d08")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_20() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $20")
}

/// Returns coprocessor 0 register 21 (reserved on the R14000) (register 21) as a doubleword.
#[unsafe(export_name = "rb_fn_03d10")]
#[unsafe(link_section = ".text.fn_03d10")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_21() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $21")
}

/// Returns coprocessor 0 register 22 (reserved) (register 22) as a doubleword.
#[unsafe(export_name = "rb_fn_03d18")]
#[unsafe(link_section = ".text.fn_03d18")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_22() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $22")
}

/// Returns coprocessor 0 register 23 (reserved) (register 23) as a doubleword.
#[unsafe(export_name = "rb_fn_03d20")]
#[unsafe(link_section = ".text.fn_03d20")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_23() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $23")
}

/// Returns coprocessor 0 register 24 (reserved) (register 24) as a doubleword.
#[unsafe(export_name = "rb_fn_03d28")]
#[unsafe(link_section = ".text.fn_03d28")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_24() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $24")
}

/// Returns coprocessor 0 PerfCnt (select 0) (register 25) as a doubleword.
#[unsafe(export_name = "rb_fn_03d30")]
#[unsafe(link_section = ".text.fn_03d30")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_25() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $25")
}

/// Returns coprocessor 0 ECC (register 26) as a doubleword.
#[unsafe(export_name = "rb_fn_03d38")]
#[unsafe(link_section = ".text.fn_03d38")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_26() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $26")
}

/// Returns coprocessor 0 CacheErr (register 27) as a doubleword.
#[unsafe(export_name = "rb_fn_03d40")]
#[unsafe(link_section = ".text.fn_03d40")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_27() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $27")
}

/// Returns coprocessor 0 TagLo (register 28) as a doubleword.
#[unsafe(export_name = "rb_fn_03d48")]
#[unsafe(link_section = ".text.fn_03d48")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_28() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $28")
}

/// Returns coprocessor 0 TagHi (register 29) as a doubleword.
#[unsafe(export_name = "rb_fn_03d50")]
#[unsafe(link_section = ".text.fn_03d50")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_29() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $29")
}

/// Returns coprocessor 0 register 31 (reserved) (register 31) as a doubleword.
#[unsafe(export_name = "rb_fn_03d60")]
#[unsafe(link_section = ".text.fn_03d60")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_cp0_31() -> u64 {
    naked_asm!(".set noreorder", "jr $ra", "dmfc0 $v0, $31")
}

/// `(n, value)`: writes coprocessor 0 register `n` by jumping into the table of `jr ra; dmtc0 a1` pairs that starts at 0x3d90 (entry `n` is 8 bytes on).
/// Assembly because the register is named in the instruction; the table's fixed flash addresses make the jump a PC-relative one. `$v0`, `$k0` and `$k1` are scratch.
#[unsafe(export_name = "rb_fn_03d68")]
#[unsafe(link_section = ".text.fn_03d68")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cp0_by_number(_n: u64, _value: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsll $v0, $a0, 3",
        "move $k1, $ra",
        "bal 2f",
        "nop",
        "2:",
        "move $k0, $ra",
        "move $ra, $k1",
        "daddu $k0, $k0, $v0",
        "daddiu $k0, $k0, 24",
        "jr $k0",
        "nop",
        // table entry 0: Index
        "jr $ra",
        "dmtc0 $a1, $0",
    )
}

/// Coprocessor 0 Random (register 1) = `value`.
#[unsafe(export_name = "rb_fn_03d98")]
#[unsafe(link_section = ".text.fn_03d98")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cp0_1(_n: u64, _value: u64) {
    naked_asm!(".set noreorder", "jr $ra", "dmtc0 $a1, $1")
}

/// Coprocessor 0 EntryLo0 (register 2) = `value`.
#[unsafe(export_name = "rb_fn_03da0")]
#[unsafe(link_section = ".text.fn_03da0")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cp0_2(_n: u64, _value: u64) {
    naked_asm!(".set noreorder", "jr $ra", "dmtc0 $a1, $2")
}

/// Coprocessor 0 EntryLo1 (register 3) = `value`.
#[unsafe(export_name = "rb_fn_03da8")]
#[unsafe(link_section = ".text.fn_03da8")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cp0_3(_n: u64, _value: u64) {
    naked_asm!(".set noreorder", "jr $ra", "dmtc0 $a1, $3")
}

/// Coprocessor 0 Context (register 4) = `value`.
#[unsafe(export_name = "rb_fn_03db0")]
#[unsafe(link_section = ".text.fn_03db0")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_cp0_4(_n: u64, _value: u64) {
    naked_asm!(".set noreorder", "jr $ra", "dmtc0 $a1, $4")
}
