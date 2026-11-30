//! The node's microsecond timer, `0x6b600` to `0x6b84c` (the time subsystem; see subsystems.tsv).
//!
//! The real-time counter at `+0x1030100` of the node window ticks at the bus-clock-derived rate the divider
//! register at `+0x1604200` describes; every wait in the PROM converts between microseconds and counter ticks
//! with the divider's bits 13:4 (`((reg & 0x3ff0) >> 3) + 2` ticks per 200 microseconds). Specified in
//! docs/research/specs/spec-ip35prom-a.md.

use core::arch::naked_asm;

use crate::hw::{rd64, rd8, wr64};

unsafe extern "C" {
    fn fn_57264(s: u64, c: u64) -> u64;
    fn fn_67518(s: u64) -> u64;
}

/// The divider register (node-local block, `+0x1604200`).
const DIVIDER: u64 = 0x9200_0000_0160_4200;

/// 0x6b600: Starts the counter: divider set to 1 in bit 32, counter cleared, then the divider rewritten from the
/// record's bus clock (word at +0x18) and clock for the counter (word at +0x20): their quotient less one in
/// bits 13:4, with bit 32 and bit 0 set. SGI's instructions: QEMU schedules the two processors by instruction
/// count, and the Rust was two instructions shorter.
#[unsafe(export_name = "rb_fn_6b600")]
#[unsafe(link_section = ".text.fn_6b600")]
#[unsafe(naked)]
pub unsafe extern "C" fn start_counter() {
    naked_asm!(
        "# leasm: outline",
        ".set noreorder",
        "lui $a1, 0x9200",
        "li $v0, 1",
        "lui $a2, 0x9200",
        "dsll $a1, $a1, 16",
        "lui $a3, 0x9000",
        "ori $a1, $a1, 0x160",
        "dsll $a2, $a2, 16",
        "dsll $a3, $a3, 16",
        "ori $a2, $a2, 0x103",
        "dsll $a1, $a1, 16",
        "ori $a3, $a3, 0x1800",
        "dsll $a2, $a2, 16",
        "ori $a1, $a1, 0x4200",
        "dsll $a3, $a3, 16",
        "ori $a2, $a2, 0x100",
        "dsll32 $v0, $v0, 0",
        "ori $a3, $a3, 0x60",
        "sd $v0, 0($a1)",
        "sd $zero, 0($a2)",
        "ld $v0, 0x18($a3)",
        "ld $v1, 0x20($a3)",
        "ddivu $zero, $v0, $v1",
        "bnez $v1, 1f",
        "addu $zero, $zero, $zero",
        "break 7",
        "1:",
        "li $v1, 1",
        "dsll32 $v1, $v1, 0",
        "ori $v1, $v1, 1",
        "mflo $v0",
        "dsrl $v0, $v0, 1",
        "daddi $v0, $v0, -1",
        "dsll $v0, $v0, 4",
        "or $v0, $v0, $v1",
        "jr $ra",
        "sd $v0, 0($a1)",
    )
}

/// 0x6b68c: Clears bit 0 of the divider register.
#[unsafe(export_name = "rb_fn_6b68c")]
#[unsafe(link_section = ".text.fn_6b68c")]
#[inline(never)]
pub unsafe extern "C" fn hold_counter() {
    unsafe { wr64(DIVIDER, rd64(DIVIDER) & !1) }
}

/// 0x6b6b4: Sets bit 0 of the divider register.
#[unsafe(export_name = "rb_fn_6b6b4")]
#[unsafe(link_section = ".text.fn_6b6b4")]
#[inline(never)]
pub unsafe extern "C" fn release_counter() {
    unsafe { wr64(DIVIDER, rd64(DIVIDER) | 1) }
}

/// 0x6b6d8: Loads the counter with a time in microseconds, converted to ticks. SGI's instructions, for the instruction
/// count (see `start_counter`).
#[unsafe(export_name = "rb_fn_6b6d8")]
#[unsafe(link_section = ".text.fn_6b6d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_counter(_microseconds: u64) {
    naked_asm!(
        ".set noreorder",
        "li $a2, 200",
        "lui $a1, 0x9200",
        "dmultu $a0, $a2",
        "lui $a2, 0x9200",
        "dsll $a2, $a2, 16",
        "ori $a2, $a2, 0x160",
        "dsll $a1, $a1, 16",
        "dsll $a2, $a2, 16",
        "ori $a1, $a1, 0x103",
        "ori $a2, $a2, 0x4200",
        "dsll $a1, $a1, 16",
        "ld $a2, 0($a2)",
        "mflo $a0",
        "ori $a1, $a1, 0x100",
        "andi $a2, $a2, 0x3ff0",
        "dsrl $a2, $a2, 3",
        "daddi $a2, $a2, 2",
        "ddivu $zero, $a0, $a2",
        "bnez $a2, 1f",
        "addu $zero, $zero, $zero",
        "break 7",
        "1:",
        "mflo $a0",
        "sd $a0, 0($a1)",
        "jr $ra",
        "nop",
    )
}

/// 0x6b73c: The counter in microseconds. SGI's instructions, for the instruction count (see `start_counter`).
#[unsafe(export_name = "rb_fn_6b73c")]
#[unsafe(link_section = ".text.fn_6b73c")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_counter() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a2, 0x9200",
        "li $at, 200",
        "dsll $a2, $a2, 16",
        "ori $a2, $a2, 0x160",
        "lui $a1, 0x9200",
        "dsll $a2, $a2, 16",
        "dsll $a1, $a1, 16",
        "ori $a2, $a2, 0x4200",
        "ld $a2, 0($a2)",
        "ori $a1, $a1, 0x103",
        "dsll $a1, $a1, 16",
        "andi $a2, $a2, 0x3ff0",
        "ori $a1, $a1, 0x100",
        "dsrl $a2, $a2, 3",
        "ld $v0, 0($a1)",
        "daddi $a2, $a2, 2",
        "dmultu $v0, $a2",
        "mflo $v0",
        "nop",
        "nop",
        "ddivu $zero, $v0, $at",
        "mflo $v0",
        "jr $ra",
        "nop",
    )
}

/// 0x6b79c: Waits a number of microseconds on the counter. Hand assembly in SGI's instructions: the loop's length
/// sets how often the counter is read, and the pass count of a wait follows it (the divisions by one are
/// SGI's, kept so the pass is the same length).
#[unsafe(export_name = "rb_fn_6b79c")]
#[unsafe(link_section = ".text.fn_6b79c")]
#[unsafe(naked)]
pub unsafe extern "C" fn delay(_microseconds: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "li $a2, 200",
        "lui $a1, 0x9200",
        "dmultu $a0, $a2",
        "lui $a2, 0x9200",
        "dsll $a2, $a2, 16",
        "ori $a2, $a2, 0x160",
        "dsll $a1, $a1, 16",
        "dsll $a2, $a2, 16",
        "ori $a1, $a1, 0x103",
        "ori $a2, $a2, 0x4200",
        "dsll $a1, $a1, 16",
        "ld $a2, 0($a2)",
        "mflo $a0",
        "ori $a1, $a1, 0x100",
        "ld $v0, 0($a1)",
        "andi $a2, $a2, 0x3ff0",
        "dsrl $a2, $a2, 3",
        "daddi $a2, $a2, 2",
        "ddivu $zero, $a0, $a2",
        "bnez $a2, 1f",
        "addu $zero, $zero, $zero",
        "break 7",
        "1:",
        "li $a2, 1",
        "mflo $a0",
        "dadd $a0, $a0, $v0",
        "nop",
        "2:",
        "ddivu $zero, $a1, $a2",
        "bnez $a2, 3f",
        "addu $zero, $zero, $zero",
        "break 7",
        "3:",
        "mflo $a1",
        "nop",
        "nop",
        "ddivu $zero, $a1, $a2",
        "bnez $a2, 4f",
        "addu $zero, $zero, $zero",
        "break 7",
        "4:",
        "mflo $a1",
        "ld $v0, 0($a1)",
        "sltu $at, $v0, $a0",
        "bnez $at, 2b",
        "nop",
        "jr $ra",
        "nop",
    )
}

/// `v / ten` as the signed divide instruction: Rust would turn a constant divisor into a multiply by the reciprocal, which does not
/// fit SGI's size.
#[inline(always)]
unsafe fn div(v: i32, ten: i32) -> i32 {
    let r: i32;
    unsafe { core::arch::asm!("div $zero, {v}, {ten}", "mflo {r}", v = in(reg) v, ten = in(reg) ten, r = out(reg) r, options(pure, nomem, nostack)) };
    r
}

/// 0x1e58c: Seconds in a decimal string to microseconds: the whole part (0x67518) times 1,000,000 plus the digits after the first
/// point, each worth a tenth of the one before (32-bit arithmetic, as SGI's).
/// Overflow code: 8 bytes over SGI's.
#[unsafe(export_name = "rb_fn_1e58c")]
#[unsafe(link_section = ".text.ovf.fn_1e58c")]
#[inline(never)]
pub unsafe extern "C" fn parse_micros(text: u64) -> i32 {
    unsafe {
        let mut micros = (fn_67518(text) as i32).wrapping_mul(1_000_000);
        let point = fn_57264(text, 0x2e);
        if point != 0 && rd8(point + 1) != 0 {
            let mut at = point + 1;
            let mut scale = 1_000_000i32;
            let mut ten = 10i32;
            core::arch::asm!("/* {0} */", inout(reg) ten, options(pure, nomem, nostack, preserves_flags));
            let mut digit = rd8(point + 1) as i32 - 48;
            loop {
                scale = div(scale, ten);
                let next = rd8(at + 1) as i32 - 48;
                at += 1;
                micros = micros.wrapping_add(scale.wrapping_mul(digit));
                if next == -48 {
                    break;
                }
                digit = next;
            }
        }
        micros
    }
}
