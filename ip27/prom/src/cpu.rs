//! cpu subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};

/// `$r` = Hub address `win` + `off`.
macro_rules! hub {
    ($r:literal, $win:ident, $off:ident) => {
        concat!(
            "lui ", $r, ",0x9200\n dsll ", $r, ",", $r, ",16\n ori ", $r, ",", $r, ",", win!($win), "\n dsll ", $r,
            ",", $r, ",16\n ori ", $r, ",", $r, ",", off!($off), "\n"
        )
    };
}

// Hub registers are `0x9200_0000_<window>_<offset>`: an uncached XKPHYS address on the local node,
// built with SGI's lui/dsll/ori/dsll/ori sequence; `<window>` is 0x100 plus the Hub offset >> 16.
macro_rules! win {
    (PI) => { "0x100" }; // processor interface, Hub offset 0x000000
    (MD_USER) => { "0x122" }; // memory/directory user registers, Hub offset 0x220000
}

macro_rules! off {
    (PI_CPU_NUM) => { "0x20" };
    (MD_LED0) => { "0x50" }; // the Origin 2000 indicator, 8 bytes per processor
    (MD_ORIGIN200_LED_A) => { "0x80" }; // the Origin 200 indicator, 0x20 bytes per processor
}

const PI_CPU_NUM: u64 = HUB_LOCAL + 0x20;

/// Node-local alias of the Hub's register space (uncached, node-number bits zero).
const HUB_LOCAL: u64 = 0x9200_0000_0100_0000;



/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// `c` when `bit` of `v` is set, else a blank, as one `%c` argument.
#[inline(always)]
fn flag(v: u64, bit: u64, c: u8) -> u64 {
    if v & bit != 0 { c as u64 } else { b' ' as u64 }
}

/// 0x03f58: the processor revision register (CP0 15). Hand assembly like the other CP0 readers.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03f58")]
#[unsafe(link_section = ".text.fn_03f58")]
pub unsafe extern "C" fn read_prid() -> u64 {
    naked_asm!(".set push", ".set noreorder", "mfc0 $v0, $15", "jr $ra", "nop", ".set pop")
}

/// 0x3f64: read floating-point control register 0 (the revision).
#[inline(never)]
#[unsafe(export_name = "rb_fn_03f64")]
#[unsafe(link_section = ".text.fn_03f64")]
pub unsafe extern "C" fn get_fcr0() -> u64 {
    let v: u64;
    unsafe { asm!("cfc1 {v}, $0", v = out(reg) v, options(nomem, nostack)) }
    v
}

// ---- floating-point registers used as PROM globals ----

/// 0x03f74: store `v` in FP register 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03f74")]
#[unsafe(link_section = ".text.fn_03f74")]
pub unsafe extern "C" fn set_f0(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f0", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x03f80: read FP register 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03f80")]
#[unsafe(link_section = ".text.fn_03f80")]
pub unsafe extern "C" fn get_f0() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc1 {v}, $f0", v = out(reg) v, options(nomem, nostack)) }
    v
}

/// 0x03f8c: store `v` in FP register 3.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03f8c")]
#[unsafe(link_section = ".text.fn_03f8c")]
pub unsafe extern "C" fn set_f3(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f3", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x03f98: read FP register 3.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03f98")]
#[unsafe(link_section = ".text.fn_03f98")]
pub unsafe extern "C" fn get_f3() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc1 {v}, $f3", v = out(reg) v, options(nomem, nostack)) }
    v
}

/// 0x03fa4: set bit 16 of FP register 0 when `on` is nonzero, clear it otherwise.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03fa4")]
#[unsafe(link_section = ".text.fn_03fa4")]
pub unsafe extern "C" fn set_f0_bit16(on: u64) {
    let mut v: u64;
    unsafe { asm!("dmfc1 {v}, $f0", v = out(reg) v, options(nomem, nostack)) }
    v &= !0x1_0000;
    if on != 0 {
        v |= 0x1_0000;
    }
    unsafe { asm!("dmtc1 {v}, $f0", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x03fe0: store `v` in FP register 4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03fe0")]
#[unsafe(link_section = ".text.fn_03fe0")]
pub unsafe extern "C" fn set_f4(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f4", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x03fec: read FP register 4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03fec")]
#[unsafe(link_section = ".text.fn_03fec")]
pub unsafe extern "C" fn get_f4() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc1 {v}, $f4", v = out(reg) v, options(nomem, nostack)) }
    v
}

/// 0x401c: `(sp)`: sets the stack pointer in the delay slot of the return.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0401c")]
#[unsafe(link_section = ".text.fn_0401c")]
pub unsafe extern "C" fn set_sp() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "or $29,$4,$0",
        ".set pop",
    )
}

/// 0x4024: returns the stack pointer.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04024")]
#[unsafe(link_section = ".text.fn_04024")]
pub unsafe extern "C" fn get_sp() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "or $2,$29,$0",
        ".set pop",
    )
}

/// 0x402c: `(gp)`: sets the global pointer.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0402c")]
#[unsafe(link_section = ".text.fn_0402c")]
pub unsafe extern "C" fn set_gp() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "or $28,$4,$0",
        ".set pop",
    )
}

/// 0x4034: returns the global pointer.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04034")]
#[unsafe(link_section = ".text.fn_04034")]
pub unsafe extern "C" fn get_gp() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "or $2,$28,$0",
        ".set pop",
    )
}

/// 0x403c: returns its own return address.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0403c")]
#[unsafe(link_section = ".text.fn_0403c")]
pub unsafe extern "C" fn get_ra() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "or $2,$31,$0",
        ".set pop",
    )
}

/// 0x04044: store `v` in FP register 14.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04044")]
#[unsafe(link_section = ".text.fn_04044")]
pub unsafe extern "C" fn set_f14(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f14", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x04050: store `v` in FP register 15.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04050")]
#[unsafe(link_section = ".text.fn_04050")]
pub unsafe extern "C" fn set_f15(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f15", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x0405c: store `v` in FP register 16.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0405c")]
#[unsafe(link_section = ".text.fn_0405c")]
pub unsafe extern "C" fn set_f16(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f16", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x04068: store `v` in FP register 17.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04068")]
#[unsafe(link_section = ".text.fn_04068")]
pub unsafe extern "C" fn set_f17(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f17", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x04074: store `v` in FP register 18.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04074")]
#[unsafe(link_section = ".text.fn_04074")]
pub unsafe extern "C" fn set_f18(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f18", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x04080: store `v` in FP register 19.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04080")]
#[unsafe(link_section = ".text.fn_04080")]
pub unsafe extern "C" fn set_f19(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f19", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x0408c: store `v` in FP register 20.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0408c")]
#[unsafe(link_section = ".text.fn_0408c")]
pub unsafe extern "C" fn set_f20(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f20", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x04098: store `v` in FP register 21.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04098")]
#[unsafe(link_section = ".text.fn_04098")]
pub unsafe extern "C" fn set_f21(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f21", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x040a4: store `v` in FP register 22.
#[inline(never)]
#[unsafe(export_name = "rb_fn_040a4")]
#[unsafe(link_section = ".text.fn_040a4")]
pub unsafe extern "C" fn set_f22(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f22", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x040b0: read FP register 14.
#[inline(never)]
#[unsafe(export_name = "rb_fn_040b0")]
#[unsafe(link_section = ".text.fn_040b0")]
pub unsafe extern "C" fn get_f14() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc1 {v}, $f14", v = out(reg) v, options(nomem, nostack)) }
    v
}

// 0x40bc-0x4110: v0 = floating-point register 15 to 22, 12 bytes each (the move, then the return and its nop).

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_040bc")]
#[unsafe(link_section = ".text.fn_040bc")]
pub unsafe extern "C" fn read_f15() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f15", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_040c8")]
#[unsafe(link_section = ".text.fn_040c8")]
pub unsafe extern "C" fn read_f16() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f16", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_040d4")]
#[unsafe(link_section = ".text.fn_040d4")]
pub unsafe extern "C" fn read_f17() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f17", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_040e0")]
#[unsafe(link_section = ".text.fn_040e0")]
pub unsafe extern "C" fn read_f18() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f18", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_040ec")]
#[unsafe(link_section = ".text.fn_040ec")]
pub unsafe extern "C" fn read_f19() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f19", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_040f8")]
#[unsafe(link_section = ".text.fn_040f8")]
pub unsafe extern "C" fn read_f20() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f20", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04104")]
#[unsafe(link_section = ".text.fn_04104")]
pub unsafe extern "C" fn read_f21() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f21", "jr $ra", "nop", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04110")]
#[unsafe(link_section = ".text.fn_04110")]
pub unsafe extern "C" fn read_f22() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc1 $v0, $f22", "jr $ra", "nop", ".set pop")
}

// 0x0411c: read CP0 register a0 by jumping into the table of two-word readers at 0x4144 (reader n at
// 0x4144 + 8 n). Reader 0 is this function's last two words; the rest are SGI's functions 0x414c on.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0411c")]
#[unsafe(link_section = ".text.fn_0411c")]
pub unsafe extern "C" fn read_cp0_register(reg: u64) -> u64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "dsll $v0, $a0, 3",
        "move $k1, $ra", // k1 keeps the caller's return address across the bal
        "bal 1f",
        "nop",
        "1:",
        "move $k0, $ra",
        "move $ra, $k1",
        "daddu $k0, $k0, $v0",
        "daddiu $k0, $k0, 2f - 1b", // reader 0
        "jr $k0",
        "nop",
        "2:",
        "jr $ra",
        "dmfc0 $v0, $0", // Index
        ".set pop",
    )
}

// 0x414c-0x4204: v0 = CP0 register 1 to 24 but 13 and 15 (0x041ac and 0x041bc are in pk_c2), 8 bytes each, entered by the
// dispatcher at 0x411c with the move in the return's delay slot.

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0414c")]
#[unsafe(link_section = ".text.fn_0414c")]
pub unsafe extern "C" fn read_cp0_random() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $1", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04154")]
#[unsafe(link_section = ".text.fn_04154")]
pub unsafe extern "C" fn read_cp0_entrylo0() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $2", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0415c")]
#[unsafe(link_section = ".text.fn_0415c")]
pub unsafe extern "C" fn read_cp0_entrylo1() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $3", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04164")]
#[unsafe(link_section = ".text.fn_04164")]
pub unsafe extern "C" fn read_cp0_context() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $4", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0416c")]
#[unsafe(link_section = ".text.fn_0416c")]
pub unsafe extern "C" fn read_cp0_pagemask() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $5", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04174")]
#[unsafe(link_section = ".text.fn_04174")]
pub unsafe extern "C" fn read_cp0_wired() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $6", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0417c")]
#[unsafe(link_section = ".text.fn_0417c")]
pub unsafe extern "C" fn read_cp0_7() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $7", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04184")]
#[unsafe(link_section = ".text.fn_04184")]
pub unsafe extern "C" fn read_cp0_badvaddr() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $8", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0418c")]
#[unsafe(link_section = ".text.fn_0418c")]
pub unsafe extern "C" fn read_cp0_count() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $9", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04194")]
#[unsafe(link_section = ".text.fn_04194")]
pub unsafe extern "C" fn read_cp0_entryhi() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $10", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0419c")]
#[unsafe(link_section = ".text.fn_0419c")]
pub unsafe extern "C" fn read_cp0_compare() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $11", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041a4")]
#[unsafe(link_section = ".text.fn_041a4")]
pub unsafe extern "C" fn read_cp0_status() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $12", ".set pop")
}

// 0x041ac, 0x041bc, 0x04234: readers 13, 15 and 30 of the table above.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041ac")]
#[unsafe(link_section = ".text.fn_041ac")]
pub unsafe extern "C" fn read_cause() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $13", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041b4")]
#[unsafe(link_section = ".text.fn_041b4")]
pub unsafe extern "C" fn read_cp0_epc() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $14", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041bc")]
#[unsafe(link_section = ".text.fn_041bc")]
pub unsafe extern "C" fn read_processor_id() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $15", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041c4")]
#[unsafe(link_section = ".text.fn_041c4")]
pub unsafe extern "C" fn read_cp0_config() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $16", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041cc")]
#[unsafe(link_section = ".text.fn_041cc")]
pub unsafe extern "C" fn read_cp0_lladdr() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $17", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041d4")]
#[unsafe(link_section = ".text.fn_041d4")]
pub unsafe extern "C" fn read_cp0_watchlo() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $18", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041dc")]
#[unsafe(link_section = ".text.fn_041dc")]
pub unsafe extern "C" fn read_cp0_watchhi() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $19", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041e4")]
#[unsafe(link_section = ".text.fn_041e4")]
pub unsafe extern "C" fn read_cp0_xcontext() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $20", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041ec")]
#[unsafe(link_section = ".text.fn_041ec")]
pub unsafe extern "C" fn read_cp0_21() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $21", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041f4")]
#[unsafe(link_section = ".text.fn_041f4")]
pub unsafe extern "C" fn read_cp0_22() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $22", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_041fc")]
#[unsafe(link_section = ".text.fn_041fc")]
pub unsafe extern "C" fn read_cp0_23() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $23", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04204")]
#[unsafe(link_section = ".text.fn_04204")]
pub unsafe extern "C" fn read_cp0_24() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $24", ".set pop")
}

// Readers 25 to 29 and 31 of the table at 0x4144 (reader n at 0x4144 + 8 n); 30 is `read_error_epc` in pk_c2.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0420c")]
#[unsafe(link_section = ".text.fn_0420c")]
pub unsafe extern "C" fn read_cp0_25() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $25", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04214")]
#[unsafe(link_section = ".text.fn_04214")]
pub unsafe extern "C" fn read_cp0_26() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $26", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0421c")]
#[unsafe(link_section = ".text.fn_0421c")]
pub unsafe extern "C" fn read_cp0_27() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $27", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04224")]
#[unsafe(link_section = ".text.fn_04224")]
pub unsafe extern "C" fn read_cp0_28() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $28", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0422c")]
#[unsafe(link_section = ".text.fn_0422c")]
pub unsafe extern "C" fn read_cp0_29() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $29", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04234")]
#[unsafe(link_section = ".text.fn_04234")]
pub unsafe extern "C" fn read_error_epc() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $30", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0423c")]
#[unsafe(link_section = ".text.fn_0423c")]
pub unsafe extern "C" fn read_cp0_31() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmfc0 $v0, $31", ".set pop")
}

// 0x04244: write a1 to CP0 register a0 by jumping into the table of two-word writers at 0x426c (writer n
// at 0x426c + 8 n). Writer 0 is this function's last two words; the rest are the functions at 0x4274 on.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04244")]
#[unsafe(link_section = ".text.fn_04244")]
pub unsafe extern "C" fn write_cp0_register(reg: u64, value: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "dsll $v0, $a0, 3",
        "move $k1, $ra", // k1 keeps the caller's return address across the bal
        "bal 1f",
        "nop",
        "1:",
        "move $k0, $ra",
        "move $ra, $k1",
        "daddu $k0, $k0, $v0",
        "daddiu $k0, $k0, 2f - 1b", // writer 0
        "jr $k0",
        "nop",
        "2:",
        "jr $ra",
        "dmtc0 $a1, $0", // Index
        ".set pop",
    )
}

// Writers 1 to 23 of the table at 0x426c (writer n at 0x426c + 8 n): `dmtc0 a1, $n` in the delay slot.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04274")]
#[unsafe(link_section = ".text.fn_04274")]
pub unsafe extern "C" fn write_cp0_1(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $1", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0427c")]
#[unsafe(link_section = ".text.fn_0427c")]
pub unsafe extern "C" fn write_cp0_2(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $2", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04284")]
#[unsafe(link_section = ".text.fn_04284")]
pub unsafe extern "C" fn write_cp0_3(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $3", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0428c")]
#[unsafe(link_section = ".text.fn_0428c")]
pub unsafe extern "C" fn write_cp0_4(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $4", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04294")]
#[unsafe(link_section = ".text.fn_04294")]
pub unsafe extern "C" fn write_cp0_5(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $5", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0429c")]
#[unsafe(link_section = ".text.fn_0429c")]
pub unsafe extern "C" fn write_cp0_6(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $6", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042a4")]
#[unsafe(link_section = ".text.fn_042a4")]
pub unsafe extern "C" fn write_cp0_7(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $7", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042ac")]
#[unsafe(link_section = ".text.fn_042ac")]
pub unsafe extern "C" fn write_cp0_8(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $8", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042b4")]
#[unsafe(link_section = ".text.fn_042b4")]
pub unsafe extern "C" fn write_cp0_9(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $9", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042bc")]
#[unsafe(link_section = ".text.fn_042bc")]
pub unsafe extern "C" fn write_cp0_10(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $10", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042c4")]
#[unsafe(link_section = ".text.fn_042c4")]
pub unsafe extern "C" fn write_cp0_11(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $11", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042cc")]
#[unsafe(link_section = ".text.fn_042cc")]
pub unsafe extern "C" fn write_cp0_12(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $12", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042d4")]
#[unsafe(link_section = ".text.fn_042d4")]
pub unsafe extern "C" fn write_cp0_13(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $13", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042dc")]
#[unsafe(link_section = ".text.fn_042dc")]
pub unsafe extern "C" fn write_cp0_14(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $14", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042e4")]
#[unsafe(link_section = ".text.fn_042e4")]
pub unsafe extern "C" fn write_cp0_15(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $15", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042ec")]
#[unsafe(link_section = ".text.fn_042ec")]
pub unsafe extern "C" fn write_cp0_16(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $16", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042f4")]
#[unsafe(link_section = ".text.fn_042f4")]
pub unsafe extern "C" fn write_cp0_17(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $17", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_042fc")]
#[unsafe(link_section = ".text.fn_042fc")]
pub unsafe extern "C" fn write_cp0_18(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $18", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04304")]
#[unsafe(link_section = ".text.fn_04304")]
pub unsafe extern "C" fn write_cp0_19(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $19", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0430c")]
#[unsafe(link_section = ".text.fn_0430c")]
pub unsafe extern "C" fn write_cp0_20(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $20", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04314")]
#[unsafe(link_section = ".text.fn_04314")]
pub unsafe extern "C" fn write_cp0_21(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $21", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0431c")]
#[unsafe(link_section = ".text.fn_0431c")]
pub unsafe extern "C" fn write_cp0_22(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $22", ".set pop")
}

#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04324")]
#[unsafe(link_section = ".text.fn_04324")]
pub unsafe extern "C" fn write_cp0_23(_reg: u64, value: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "dmtc0 $a1, $23", ".set pop")
}

/// 0x0432c: `(_, v)`: writes `v` to CP0 register 24.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0432c")]
#[unsafe(link_section = ".text.fn_0432c")]
pub unsafe extern "C" fn write_cp0_24(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $24", ".set pop")
}

/// 0x04334: `(_, v)`: writes `v` to CP0 register 25.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04334")]
#[unsafe(link_section = ".text.fn_04334")]
pub unsafe extern "C" fn write_cp0_25(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $25", ".set pop")
}

/// 0x0433c: `(_, v)`: writes `v` to CP0 register 26.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0433c")]
#[unsafe(link_section = ".text.fn_0433c")]
pub unsafe extern "C" fn write_cp0_26(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $26", ".set pop")
}

/// 0x04344: `(_, v)`: writes `v` to CP0 register 27.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04344")]
#[unsafe(link_section = ".text.fn_04344")]
pub unsafe extern "C" fn write_cp0_27(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $27", ".set pop")
}

/// 0x0434c: `(_, v)`: writes `v` to CP0 register 28.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0434c")]
#[unsafe(link_section = ".text.fn_0434c")]
pub unsafe extern "C" fn write_cp0_28(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $28", ".set pop")
}

/// 0x04354: `(_, v)`: writes `v` to CP0 register 29.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04354")]
#[unsafe(link_section = ".text.fn_04354")]
pub unsafe extern "C" fn write_cp0_29(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $29", ".set pop")
}

/// 0x0435c: `(_, v)`: writes `v` to CP0 register 30.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0435c")]
#[unsafe(link_section = ".text.fn_0435c")]
pub unsafe extern "C" fn write_cp0_30(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $30", ".set pop")
}

/// 0x04364: `(_, v)`: writes `v` to CP0 register 31.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04364")]
#[unsafe(link_section = ".text.fn_04364")]
pub unsafe extern "C" fn write_cp0_31(_n: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc0 $5, $31", ".set pop")
}

/// 0x436c: `(n) -> $f<n>`: jumps into the table of `dmfc1` entries that starts at 0x4394 (`$f0`, the last two words of this routine). The
/// computed target is the return address of a `bal` plus 24 plus 8 * n, so the table must stay at SGI's address. `dmfc1 $2, $f0` is a
/// `.word` because the assembler turns that one into `dmfc0 $2, $0`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0436c")]
#[unsafe(link_section = ".text.fn_0436c")]
pub unsafe extern "C" fn read_fpr(n: u64) -> u64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "dsll $2, $4, 3",
        "or $27, $31, $0",
        "bal 1f",
        "nop",
        "1:",
        "or $26, $31, $0",
        "or $31, $27, $0",
        "daddu $26, $26, $2",
        "daddiu $26, $26, 24",
        "jr $26",
        "nop",
        "jr $31",
        ".word 0x44220000",
        ".set pop",
    )
}

/// 0x0439c: reads FP register 1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0439c")]
#[unsafe(link_section = ".text.fn_0439c")]
pub unsafe extern "C" fn read_fpr_1() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f1", ".set pop")
}

/// 0x043a4: reads FP register 2.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043a4")]
#[unsafe(link_section = ".text.fn_043a4")]
pub unsafe extern "C" fn read_fpr_2() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f2", ".set pop")
}

/// 0x043ac: reads FP register 3.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043ac")]
#[unsafe(link_section = ".text.fn_043ac")]
pub unsafe extern "C" fn read_fpr_3() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f3", ".set pop")
}

/// 0x043b4: reads FP register 4.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043b4")]
#[unsafe(link_section = ".text.fn_043b4")]
pub unsafe extern "C" fn read_fpr_4() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f4", ".set pop")
}

/// 0x043bc: reads FP register 5.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043bc")]
#[unsafe(link_section = ".text.fn_043bc")]
pub unsafe extern "C" fn read_fpr_5() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f5", ".set pop")
}

/// 0x043c4: reads FP register 6.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043c4")]
#[unsafe(link_section = ".text.fn_043c4")]
pub unsafe extern "C" fn read_fpr_6() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f6", ".set pop")
}

/// 0x043cc: reads FP register 7.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043cc")]
#[unsafe(link_section = ".text.fn_043cc")]
pub unsafe extern "C" fn read_fpr_7() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f7", ".set pop")
}

/// 0x043d4: reads FP register 8.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043d4")]
#[unsafe(link_section = ".text.fn_043d4")]
pub unsafe extern "C" fn read_fpr_8() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f8", ".set pop")
}

/// 0x043dc: reads FP register 9.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043dc")]
#[unsafe(link_section = ".text.fn_043dc")]
pub unsafe extern "C" fn read_fpr_9() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f9", ".set pop")
}

/// 0x043e4: reads FP register 10.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043e4")]
#[unsafe(link_section = ".text.fn_043e4")]
pub unsafe extern "C" fn read_fpr_10() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f10", ".set pop")
}

/// 0x043ec: reads FP register 11.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043ec")]
#[unsafe(link_section = ".text.fn_043ec")]
pub unsafe extern "C" fn read_fpr_11() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f11", ".set pop")
}

/// 0x043f4: reads FP register 12.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043f4")]
#[unsafe(link_section = ".text.fn_043f4")]
pub unsafe extern "C" fn read_fpr_12() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f12", ".set pop")
}

/// 0x043fc: reads FP register 13.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_043fc")]
#[unsafe(link_section = ".text.fn_043fc")]
pub unsafe extern "C" fn read_fpr_13() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f13", ".set pop")
}

/// 0x04404: reads FP register 14.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04404")]
#[unsafe(link_section = ".text.fn_04404")]
pub unsafe extern "C" fn read_fpr_14() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f14", ".set pop")
}

/// 0x0440c: reads FP register 15.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0440c")]
#[unsafe(link_section = ".text.fn_0440c")]
pub unsafe extern "C" fn read_fpr_15() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f15", ".set pop")
}

/// 0x04414: reads FP register 16.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04414")]
#[unsafe(link_section = ".text.fn_04414")]
pub unsafe extern "C" fn read_fpr_16() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f16", ".set pop")
}

/// 0x0441c: reads FP register 17.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0441c")]
#[unsafe(link_section = ".text.fn_0441c")]
pub unsafe extern "C" fn read_fpr_17() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f17", ".set pop")
}

/// 0x04424: reads FP register 18.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04424")]
#[unsafe(link_section = ".text.fn_04424")]
pub unsafe extern "C" fn read_fpr_18() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f18", ".set pop")
}

/// 0x0442c: reads FP register 19.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0442c")]
#[unsafe(link_section = ".text.fn_0442c")]
pub unsafe extern "C" fn read_fpr_19() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f19", ".set pop")
}

/// 0x04434: reads FP register 20.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04434")]
#[unsafe(link_section = ".text.fn_04434")]
pub unsafe extern "C" fn read_fpr_20() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f20", ".set pop")
}

/// 0x0443c: reads FP register 21.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0443c")]
#[unsafe(link_section = ".text.fn_0443c")]
pub unsafe extern "C" fn read_fpr_21() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2, $f21", ".set pop")
}

// ---- `dmfc1` of $f22 to $f31 into v0 ----
// SGI's two instructions: `jr ra` with the move in its delay slot. Rust was tried: the inline `dmfc1` stays out of the delay slot, so each came
// out 12 bytes against SGI's 8, and the next function starts there.

/// 0x04444: read FP register 22.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04444")]
#[unsafe(link_section = ".text.fn_04444")]
pub unsafe extern "C" fn get_f22() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f22", ".set pop")
}

/// 0x0444c: read FP register 23.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0444c")]
#[unsafe(link_section = ".text.fn_0444c")]
pub unsafe extern "C" fn get_f23() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f23", ".set pop")
}

/// 0x04454: read FP register 24.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04454")]
#[unsafe(link_section = ".text.fn_04454")]
pub unsafe extern "C" fn get_f24() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f24", ".set pop")
}

/// 0x0445c: read FP register 25.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0445c")]
#[unsafe(link_section = ".text.fn_0445c")]
pub unsafe extern "C" fn get_f25() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f25", ".set pop")
}

/// 0x04464: read FP register 26.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04464")]
#[unsafe(link_section = ".text.fn_04464")]
pub unsafe extern "C" fn get_f26() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f26", ".set pop")
}

/// 0x0446c: read FP register 27.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0446c")]
#[unsafe(link_section = ".text.fn_0446c")]
pub unsafe extern "C" fn get_f27() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f27", ".set pop")
}

/// 0x04474: read FP register 28.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04474")]
#[unsafe(link_section = ".text.fn_04474")]
pub unsafe extern "C" fn get_f28() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f28", ".set pop")
}

/// 0x0447c: read FP register 29.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0447c")]
#[unsafe(link_section = ".text.fn_0447c")]
pub unsafe extern "C" fn get_f29() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f29", ".set pop")
}

/// 0x04484: read FP register 30.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04484")]
#[unsafe(link_section = ".text.fn_04484")]
pub unsafe extern "C" fn get_f30() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f30", ".set pop")
}

/// 0x0448c: read FP register 31.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0448c")]
#[unsafe(link_section = ".text.fn_0448c")]
pub unsafe extern "C" fn get_f31() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmfc1 $2,$f31", ".set pop")
}

// ---- `dmtc1` of a1 into one FP register, by index ----

/// 0x04494: `(idx, v)`: stores `v` in FP register `idx` by jumping into the table of `jr ra` and `dmtc1` pairs that starts at 0x044bc, eight bytes
/// to a register, whose first pair is the last two words of this function. There is no bounds check: an index past 31 runs the code after the table.
/// SGI's instructions: the entry is found from the address `bal` leaves in ra, so it works at either alias of the flash, and k0 and k1 are scratch.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04494")]
#[unsafe(link_section = ".text.fn_04494")]
pub unsafe extern "C" fn set_fp_by_index(_idx: u64, _v: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsll $2,$4,3",
        "or $27,$31,$0",
        "bal 1f",
        "nop",
        "1:",
        "or $26,$31,$0",
        "or $31,$27,$0",
        "daddu $26,$26,$2",
        "daddiu $26,$26,24",
        "jr $26",
        "nop",
        "jr $31",
        "dmtc1 $5,$f0",
        ".set pop",
    )
}

// Index 1 to 19 of that table, each also called on its own with the value in a1. Rust was tried: the inline `dmtc1` stays out of the
// delay slot, so each came out 12 bytes against SGI's 8, and the next function starts there.
/// 0x044c4: store `v` in FP register 1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044c4")]
#[unsafe(link_section = ".text.fn_044c4")]
pub unsafe extern "C" fn set_f1_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f1", ".set pop")
}

/// 0x044cc: store `v` in FP register 2.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044cc")]
#[unsafe(link_section = ".text.fn_044cc")]
pub unsafe extern "C" fn set_f2_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f2", ".set pop")
}

/// 0x044d4: store `v` in FP register 3.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044d4")]
#[unsafe(link_section = ".text.fn_044d4")]
pub unsafe extern "C" fn set_f3_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f3", ".set pop")
}

/// 0x044dc: store `v` in FP register 4.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044dc")]
#[unsafe(link_section = ".text.fn_044dc")]
pub unsafe extern "C" fn set_f4_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f4", ".set pop")
}

/// 0x044e4: store `v` in FP register 5.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044e4")]
#[unsafe(link_section = ".text.fn_044e4")]
pub unsafe extern "C" fn set_f5_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f5", ".set pop")
}

/// 0x044ec: store `v` in FP register 6.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044ec")]
#[unsafe(link_section = ".text.fn_044ec")]
pub unsafe extern "C" fn set_f6_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f6", ".set pop")
}

/// 0x044f4: store `v` in FP register 7.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044f4")]
#[unsafe(link_section = ".text.fn_044f4")]
pub unsafe extern "C" fn set_f7_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f7", ".set pop")
}

/// 0x044fc: store `v` in FP register 8.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_044fc")]
#[unsafe(link_section = ".text.fn_044fc")]
pub unsafe extern "C" fn set_f8_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f8", ".set pop")
}

/// 0x04504: store `v` in FP register 9.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04504")]
#[unsafe(link_section = ".text.fn_04504")]
pub unsafe extern "C" fn set_f9_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f9", ".set pop")
}

/// 0x0450c: store `v` in FP register 10.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0450c")]
#[unsafe(link_section = ".text.fn_0450c")]
pub unsafe extern "C" fn set_f10_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f10", ".set pop")
}

/// 0x04514: store `v` in FP register 11.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04514")]
#[unsafe(link_section = ".text.fn_04514")]
pub unsafe extern "C" fn set_f11_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f11", ".set pop")
}

/// 0x0451c: store `v` in FP register 12.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0451c")]
#[unsafe(link_section = ".text.fn_0451c")]
pub unsafe extern "C" fn set_f12_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f12", ".set pop")
}

/// 0x04524: store `v` in FP register 13.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04524")]
#[unsafe(link_section = ".text.fn_04524")]
pub unsafe extern "C" fn set_f13_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f13", ".set pop")
}

/// 0x0452c: store `v` in FP register 14.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0452c")]
#[unsafe(link_section = ".text.fn_0452c")]
pub unsafe extern "C" fn set_f14_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f14", ".set pop")
}

/// 0x04534: store `v` in FP register 15.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04534")]
#[unsafe(link_section = ".text.fn_04534")]
pub unsafe extern "C" fn set_f15_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f15", ".set pop")
}

/// 0x0453c: store `v` in FP register 16.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0453c")]
#[unsafe(link_section = ".text.fn_0453c")]
pub unsafe extern "C" fn set_f16_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f16", ".set pop")
}

/// 0x04544: store `v` in FP register 17.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04544")]
#[unsafe(link_section = ".text.fn_04544")]
pub unsafe extern "C" fn set_f17_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f17", ".set pop")
}

/// 0x0454c: store `v` in FP register 18.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0454c")]
#[unsafe(link_section = ".text.fn_0454c")]
pub unsafe extern "C" fn set_f18_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f18", ".set pop")
}

/// 0x04554: store `v` in FP register 19.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04554")]
#[unsafe(link_section = ".text.fn_04554")]
pub unsafe extern "C" fn set_f19_from_a1(_idx: u64, _v: u64) {
    naked_asm!(".set push", ".set noreorder", "jr $31", "dmtc1 $5,$f19", ".set pop")
}

/// 0x455c: `(_, v)`: moves `a1` into FP register 20 in the return's delay slot. The FP registers hold the PROM's scratch state; 0x455c to 0x45b4 are one 8-byte routine per register 20 to 31.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0455c")]
#[unsafe(link_section = ".text.fn_0455c")]
pub unsafe extern "C" fn put_f20() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f20",
        ".set pop",
    )
}

/// 0x4564: as 0x455c, FP register 21.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04564")]
#[unsafe(link_section = ".text.fn_04564")]
pub unsafe extern "C" fn put_f21() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f21",
        ".set pop",
    )
}

/// 0x456c: as 0x455c, FP register 22.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0456c")]
#[unsafe(link_section = ".text.fn_0456c")]
pub unsafe extern "C" fn put_f22() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f22",
        ".set pop",
    )
}

/// 0x4574: as 0x455c, FP register 23.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04574")]
#[unsafe(link_section = ".text.fn_04574")]
pub unsafe extern "C" fn put_f23() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f23",
        ".set pop",
    )
}

/// 0x457c: as 0x455c, FP register 24.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0457c")]
#[unsafe(link_section = ".text.fn_0457c")]
pub unsafe extern "C" fn put_f24() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f24",
        ".set pop",
    )
}

/// 0x4584: as 0x455c, FP register 25.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04584")]
#[unsafe(link_section = ".text.fn_04584")]
pub unsafe extern "C" fn put_f25() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f25",
        ".set pop",
    )
}

/// 0x458c: as 0x455c, FP register 26.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0458c")]
#[unsafe(link_section = ".text.fn_0458c")]
pub unsafe extern "C" fn put_f26() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f26",
        ".set pop",
    )
}

/// 0x4594: as 0x455c, FP register 27.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04594")]
#[unsafe(link_section = ".text.fn_04594")]
pub unsafe extern "C" fn put_f27() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f27",
        ".set pop",
    )
}

/// 0x459c: as 0x455c, FP register 28.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0459c")]
#[unsafe(link_section = ".text.fn_0459c")]
pub unsafe extern "C" fn put_f28() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f28",
        ".set pop",
    )
}

/// 0x45a4: as 0x455c, FP register 29.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_045a4")]
#[unsafe(link_section = ".text.fn_045a4")]
pub unsafe extern "C" fn put_f29() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f29",
        ".set pop",
    )
}

/// 0x45ac: as 0x455c, FP register 30.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_045ac")]
#[unsafe(link_section = ".text.fn_045ac")]
pub unsafe extern "C" fn put_f30() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f30",
        ".set pop",
    )
}

/// 0x45b4: as 0x455c, FP register 31.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_045b4")]
#[unsafe(link_section = ".text.fn_045b4")]
pub unsafe extern "C" fn put_f31() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "dmtc1 $a1, $f31",
        ".set pop",
    )
}

/// 0x45cc: An endless branch to itself.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_045cc")]
#[unsafe(link_section = ".text.fn_045cc")]
pub unsafe extern "C" fn hang() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "1:",
        "beq $zero, $zero, 1b",
        "nop",
        ".set pop",
    )
}

/// 0x045d4: a memory barrier.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_045d4")]
#[unsafe(link_section = ".text.fn_045d4")]
pub unsafe extern "C" fn barrier() {
    naked_asm!(".set push", ".set noreorder", "sync", "jr $31", "nop", ".set pop")
}

/// 0x45e0: 1 when bit 15 of CP0 Config is clear, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_045e0")]
#[unsafe(link_section = ".text.fn_045e0")]
pub unsafe extern "C" fn config_bit15_clear() -> u64 {
    let c: u64;
    unsafe { asm!("mfc0 {c}, $16", c = out(reg) c, options(nomem, nostack, preserves_flags)) };
    ((c >> 15) & 1) ^ 1
}

/// 0x46d4: `(buf)`: stores `s0` to `s7` and `s8` at +0 to +64 of `buf`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_046d4")]
#[unsafe(link_section = ".text.fn_046d4")]
pub unsafe extern "C" fn save_callee_regs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sd $s0, 0($a0)",
        "sd $s1, 8($a0)",
        "sd $s2, 16($a0)",
        "sd $s3, 24($a0)",
        "sd $s4, 32($a0)",
        "sd $s5, 40($a0)",
        "sd $s6, 48($a0)",
        "sd $s7, 56($a0)",
        "sd $fp, 64($a0)",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x4700: `(buf)`: loads `s0` to `s7` and `s8` from +0 to +64 of `buf`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04700")]
#[unsafe(link_section = ".text.fn_04700")]
pub unsafe extern "C" fn load_callee_regs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "ld $s0, 0($a0)",
        "ld $s1, 8($a0)",
        "ld $s2, 16($a0)",
        "ld $s3, 24($a0)",
        "ld $s4, 32($a0)",
        "ld $s5, 40($a0)",
        "ld $s6, 48($a0)",
        "ld $s7, 56($a0)",
        "ld $fp, 64($a0)",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x472c: `(buf)`: stores `at`, `v0`, `v1`, `a1` to `t7`, `s0` to `s7`, `t8`, `t9`, `k0`, `k1`, `gp`, `sp` and `s8` at their register number times 8 in `buf`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0472c")]
#[unsafe(link_section = ".text.fn_0472c")]
pub unsafe extern "C" fn save_other_regs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sd $at, 8($a0)",
        "sd $v0, 16($a0)",
        "sd $v1, 24($a0)",
        "sd $a1, 40($a0)",
        "sd $a2, 48($a0)",
        "sd $a3, 56($a0)",
        "sd $8, 64($a0)",
        "sd $9, 72($a0)",
        "sd $10, 80($a0)",
        "sd $11, 88($a0)",
        "sd $t4, 96($a0)",
        "sd $t5, 104($a0)",
        "sd $t6, 112($a0)",
        "sd $t7, 120($a0)",
        "sd $s0, 128($a0)",
        "sd $s1, 136($a0)",
        "sd $s2, 144($a0)",
        "sd $s3, 152($a0)",
        "sd $s4, 160($a0)",
        "sd $s5, 168($a0)",
        "sd $s6, 176($a0)",
        "sd $s7, 184($a0)",
        "sd $t8, 192($a0)",
        "sd $t9, 200($a0)",
        "sd $k0, 208($a0)",
        "sd $k1, 216($a0)",
        "sd $gp, 224($a0)",
        "sd $sp, 232($a0)",
        "sd $fp, 240($a0)",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x50c8: Moves `at`, `a0` to `a2`, `v0`, `v1`, `t4` to `t7`, `t0` to `t3`, `s0` to `s5`, `t8`, `t9` and `sp` into FP registers 6 to 25, 27, 28 and 29, and returns.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_050c8")]
#[unsafe(link_section = ".text.fn_050c8")]
pub unsafe extern "C" fn park_regs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dmtc1 $at, $f6",
        "dmtc1 $a0, $f7",
        "dmtc1 $a1, $f8",
        "dmtc1 $a2, $f9",
        "dmtc1 $v0, $f10",
        "dmtc1 $v1, $f11",
        "dmtc1 $t4, $f12",
        "dmtc1 $t5, $f13",
        "dmtc1 $t6, $f14",
        "dmtc1 $t7, $f15",
        "dmtc1 $8, $f16",
        "dmtc1 $9, $f17",
        "dmtc1 $10, $f18",
        "dmtc1 $11, $f19",
        "dmtc1 $s0, $f20",
        "dmtc1 $s1, $f21",
        "dmtc1 $s2, $f22",
        "dmtc1 $s3, $f23",
        "dmtc1 $s4, $f24",
        "dmtc1 $s5, $f25",
        "dmtc1 $t8, $f27",
        "dmtc1 $t9, $f28",
        "dmtc1 $sp, $f29",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x512c: Sets bits 29 and 26 of CP0 Status. Ends where 0x513c starts and runs on into it.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0512c")]
#[unsafe(link_section = ".text.fn_0512c")]
pub unsafe extern "C" fn enable_fp() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mfc0 $k0, $12",
        "lui $k1, 0x2400",
        "or $k0, $k0, $k1",
        "mtc0 $k0, $12",
        ".set pop",
    )
}

/// 0x513c: The inverse of 0x50c8: moves FP registers 6 to 25, 27, 28 and 29 back into the same general registers, and returns.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0513c")]
#[unsafe(link_section = ".text.fn_0513c")]
pub unsafe extern "C" fn unpark_regs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dmfc1 $at, $f6",
        "dmfc1 $a0, $f7",
        "dmfc1 $a1, $f8",
        "dmfc1 $a2, $f9",
        "dmfc1 $v0, $f10",
        "dmfc1 $v1, $f11",
        "dmfc1 $t4, $f12",
        "dmfc1 $t5, $f13",
        "dmfc1 $t6, $f14",
        "dmfc1 $t7, $f15",
        "dmfc1 $8, $f16",
        "dmfc1 $9, $f17",
        "dmfc1 $10, $f18",
        "dmfc1 $11, $f19",
        "dmfc1 $s0, $f20",
        "dmfc1 $s1, $f21",
        "dmfc1 $s2, $f22",
        "dmfc1 $s3, $f23",
        "dmfc1 $s4, $f24",
        "dmfc1 $s5, $f25",
        "dmfc1 $t8, $f27",
        "dmfc1 $t9, $f28",
        "dmfc1 $sp, $f29",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x54d8: `(buf)`: stores zero, the parked FP registers (0x50c8's), `a3`, `s7`, `k0`, `k1`, `gp`, `s8` and `$f31` at their register number times 8 in `buf`, then CP0 Status (+256), Cause (+264), EPC (+272), BadVAddr (+280), ErrorEPC (+288), CacheErr (+296) and LLAddr (+304).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_054d8")]
#[unsafe(link_section = ".text.fn_054d8")]
pub unsafe extern "C" fn dump_parked_regs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sd $zero, 0($a0)",
        "sdc1 $f6, 8($a0)",
        "sdc1 $f10, 16($a0)",
        "sdc1 $f11, 24($a0)",
        "sdc1 $f7, 32($a0)",
        "sdc1 $f8, 40($a0)",
        "sdc1 $f9, 48($a0)",
        "sd $a3, 56($a0)",
        "sdc1 $f16, 64($a0)",
        "sdc1 $f17, 72($a0)",
        "sdc1 $f18, 80($a0)",
        "sdc1 $f19, 88($a0)",
        "sdc1 $f12, 96($a0)",
        "sdc1 $f13, 104($a0)",
        "sdc1 $f14, 112($a0)",
        "sdc1 $f15, 120($a0)",
        "sdc1 $f20, 128($a0)",
        "sdc1 $f21, 136($a0)",
        "sdc1 $f22, 144($a0)",
        "sdc1 $f23, 152($a0)",
        "sdc1 $f24, 160($a0)",
        "sdc1 $f25, 168($a0)",
        "sdc1 $f26, 176($a0)",
        "sd $s7, 184($a0)",
        "sdc1 $f27, 192($a0)",
        "sdc1 $f28, 200($a0)",
        "sd $k0, 208($a0)",
        "sd $k1, 216($a0)",
        "sd $gp, 224($a0)",
        "sdc1 $f29, 232($a0)",
        "sd $fp, 240($a0)",
        "sdc1 $f31, 248($a0)",
        "mfc0 $at, $12",
        "sd $at, 256($a0)",
        "mfc0 $at, $17",
        "sd $at, 304($a0)",
        "mfc0 $at, $13",
        "sd $at, 264($a0)",
        "dmfc0 $at, $8",
        "sd $at, 280($a0)",
        "dmfc0 $at, $30",
        "sd $at, 288($a0)",
        "dmfc0 $at, $14",
        "sd $at, 272($a0)",
        "dmfc0 $at, $27",
        "sd $at, 296($a0)",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x5598: Calls `t0` with `gp` set to `t1`, on a 32-byte frame that keeps the caller's `gp` and `ra`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05598")]
#[unsafe(link_section = ".text.fn_05598")]
pub unsafe extern "C" fn call_with_gp() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -32",
        "sd $gp, 8($sp)",
        "or $gp, $9, $9",
        "sd $ra, 16($sp)",
        "jalr $8",
        "nop",
        "ld $ra, 16($sp)",
        "ld $gp, 8($sp)",
        "daddiu $sp, $sp, 32",
        "jr $ra",
        "nop",
        "nop",
        "nop",
        "nop",
        ".set pop",
    )
}

/// 0x57ec: A single `nop` that runs on into 0x57f0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_057ec")]
#[unsafe(link_section = ".text.fn_057ec")]
pub unsafe extern "C" fn pad_nop() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "nop",
        ".set pop",
    )
}

// ---- TLB writers, run through the reset-vector alias ----

/// 0x057f0: write TLB entry `index` with EntryHi `hi_bits | (va & !0x7fff)`, EntryLo0 `lo0` and
/// EntryLo1 `lo1`. Entered through the mapped window or the reset-vector alias, it first jumps
/// to its own tail at the alias, so the entry it rewrites is not the one it executes from.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_057f0")]
#[unsafe(link_section = ".text.k1.fn_057f0")]
pub unsafe extern "C" fn write_tlb_entry(index: u64, hi_bits: u64, va: u64, lo0: u64, lo1: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dla $13, 2f", // link address of the label: the reset-vector alias
        "jr $13",
        "nop",
        "2:",
        "li $1, -32768",
        "and $6, $6, $1",
        "or $5, $5, $6",
        "dmtc0 $5, $10", // EntryHi
        "dmtc0 $7, $2",  // EntryLo0
        "dmtc0 $8, $3",  // EntryLo1
        "mtc0 $4, $0",   // Index
        "tlbwi",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x5840: jumps to its own body through the uncached alias and returns EntryHi of TLB entry `a0`.
#[unsafe(export_name = "rb_fn_05840")]
#[unsafe(link_section = ".text.fn_05840")]
#[unsafe(naked)]
pub unsafe extern "C" fn tlb_entry_hi() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dla $13, rb_fn_05840_at_28",
        "lui $1, 0xa000",
        "or $13, $13, $1",
        "jr $13",
        "nop",
        ".global rb_fn_05840_at_28",
        "rb_fn_05840_at_28:",
        "dmfc0 $3, $10",
        "mtc0 $4, $0",
        "tlbr",
        "dmfc0 $2, $10",
        "dmtc0 $3, $10",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x5884: as 0x5840 for EntryLo0, or EntryLo1 when `a1` is non-zero.
#[unsafe(export_name = "rb_fn_05884")]
#[unsafe(link_section = ".text.fn_05884")]
#[unsafe(naked)]
pub unsafe extern "C" fn tlb_entry_lo() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dla $13, rb_fn_05884_at_28",
        "lui $1, 0xa000",
        "or $13, $13, $1",
        "jr $13",
        "nop",
        ".global rb_fn_05884_at_28",
        "rb_fn_05884_at_28:",
        "dmfc0 $3, $10",
        "mtc0 $4, $0",
        "tlbr",
        "bne $5, $0, 1f",
        "nop",
        "mfc0 $2, $2",
        "dmtc0 $3, $10",
        "jr $31",
        "nop",
        "1:",
        "mfc0 $2, $3",
        "dmtc0 $3, $10",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x058e0: write all 64 TLB entries with EntryHi 0xc000000000000000 and zero EntryLo, which
/// invalidates them; index 63 first.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_058e0")]
#[unsafe(link_section = ".text.k1.fn_058e0")]
pub unsafe extern "C" fn invalidate_tlb() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dmtc0 $0, $2",
        "dmtc0 $0, $3",
        "li $2, 63",
        "li $4, 3",
        "dsll32 $4, $4, 30",
        "dmtc0 $4, $10", // EntryHi
        "1:",
        "dmtc0 $2, $0", // Index
        "tlbwi",
        "addi $2, $2, -1",
        "bgez $2, 1b",
        "nop",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x05914: map the boot flash (TLB index 62, ASID 1, 1 MB pages, uncached) and return into the
/// mapped window. The tail runs at the reset-vector alias; the return address is rebuilt as
/// `0xc000000000000000 | (ra & 0x1fffffff)`. The little-endian build sets the entries' uncached attribute to 3.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05914")]
#[unsafe(link_section = ".text.k1.fn_05914")]
pub unsafe extern "C" fn map_boot_flash() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31",
        "dla $13, 2f",
        "jr $13",
        "nop",
        "2:",
        "lui $2, 0x1f",
        "ori $2, $2, 0xe000",
        "mtc0 $2, $5", // PageMask
        "mtc0 $0, $21",
        "li $4, 62", // index
        "li $5, 1",  // ASID 1
        "lui $6, 0xc000",
        "dsll $6, $6, 16",
        "ori $6, $6, 0x1fc0",
        "dsll $6, $6, 16", // va 0xc00000001fc00000
        "lui $7, 0x7f",
        "ori $7, $7, 0x12", // EntryLo0
        // Uncached attribute 3 (EntryLo bits 63:62): QEMU's little-endian flash lane is only in that window.
        #[cfg(target_endian = "little")]
        "li $1, 3",
        #[cfg(target_endian = "little")]
        "dsll32 $1, $1, 30",
        #[cfg(target_endian = "little")]
        "or $7, $7, $1",
        #[cfg(target_endian = "little")]
        "daddiu $8, $7, 0x4000", // EntryLo1
        #[cfg(target_endian = "big")]
        "lui $8, 0x7f",
        #[cfg(target_endian = "big")]
        "ori $8, $8, 0x4012", // EntryLo1
        "jal k1_fn_057f0",
        "nop",
        "lui $1, 0x1fff",
        "ori $1, $1, 0xffff",
        "and $12, $12, $1",
        "li $1, 3",
        "dsll32 $1, $1, 30",
        "or $12, $12, $1",
        "jr $12",
        "nop",
        ".set pop",
    )
}

/// 0x059a0: runs the body that follows its entry through the uncached alias of flash (the PROM is
/// about to change the cache attributes of its own window), then returns through the mapped alias.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_059a0")]
#[unsafe(link_section = ".text.fn_059a0")]
pub unsafe extern "C" fn enter_uncached_a() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31",
        // The body's address is SGI's flash offset in the default layout and found from the pc in a free link.
        #[cfg(free_link)]
        "bal 1f",
        #[cfg(free_link)]
        "nop",
        #[cfg(free_link)]
        "1: daddiu $13, $31, 20",
        #[cfg(not(free_link))]
        "lui $13, 0xc000",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 0",
        #[cfg(not(free_link))]
        "dsll $13, $13, 16",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 8128", // 0x1fc0
        #[cfg(not(free_link))]
        "dsll $13, $13, 16",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 22988", // flash offset of the body below
        "lui $1, 0xa000",
        "or $13, $13, $1", // the uncached alias of that address
        "jr $13",
        "nop",
        // The body: fn_057f0(61, 2, the flash base, 0x68016, 0x6c016).
        "li $4, 61",
        "li $5, 2",
        "lui $6, 0xc000",
        "dsll $6, $6, 16",
        "ori $6, $6, 0x1fc0",
        "dsll $6, $6, 16",
        "lui $7, 0x6",
        "ori $7, $7, 0x8016",
        "lui $8, 0x6",
        "ori $8, $8, 0xc016",
        "jal fn_057f0",
        "nop",
        "lui $1, 0x1fff",
        "ori $1, $1, 0xffff",
        "and $12, $12, $1",
        "li $1, 3",
        "dsll32 $1, $1, 30",
        "or $12, $12, $1", // back through the mapped window
        "jr $12",
        "nop",
        ".set pop",
    )
}

/// 0x05a1c: as 0x059a0, for the call fn_057f0(60, 3, the flash base, 0x6802e, 0x6c02e).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05a1c")]
#[unsafe(link_section = ".text.fn_05a1c")]
pub unsafe extern "C" fn enter_uncached_b() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31",
        #[cfg(free_link)]
        "bal 1f",
        #[cfg(free_link)]
        "nop",
        #[cfg(free_link)]
        "1: daddiu $13, $31, 20",
        #[cfg(not(free_link))]
        "lui $13, 0xc000",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 0",
        #[cfg(not(free_link))]
        "dsll $13, $13, 16",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 8128",
        #[cfg(not(free_link))]
        "dsll $13, $13, 16",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 23112",
        "lui $1, 0xa000",
        "or $13, $13, $1",
        "jr $13",
        "nop",
        "li $4, 60",
        "li $5, 3",
        "lui $6, 0xc000",
        "dsll $6, $6, 16",
        "ori $6, $6, 0x1fc0",
        "dsll $6, $6, 16",
        "lui $7, 0x6",
        "ori $7, $7, 0x802e",
        "lui $8, 0x6",
        "ori $8, $8, 0xc02e",
        "jal fn_057f0",
        "nop",
        "lui $1, 0x1fff",
        "ori $1, $1, 0xffff",
        "and $12, $12, $1",
        "li $1, 3",
        "dsll32 $1, $1, 30",
        "or $12, $12, $1",
        "jr $12",
        "nop",
        ".set pop",
    )
}

/// 0x05a98: as 0x05a1c (the body runs through the uncached alias of flash, then the return goes back through the mapped window),
/// for fn_057f0(59, 4, the flash base, 46 | (0x1a00000 | node << 32) >> 6, 46 | (0x1b00000 | node << 32) >> 6).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05a98")]
#[unsafe(link_section = ".text.fn_05a98")]
pub unsafe extern "C" fn enter_uncached_node(node: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $12, $31",
        #[cfg(free_link)]
        "bal 1f",
        #[cfg(free_link)]
        "nop",
        #[cfg(free_link)]
        "1: daddiu $13, $31, 20",
        #[cfg(not(free_link))]
        "lui $13, 0xc000",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 0",
        #[cfg(not(free_link))]
        "dsll $13, $13, 16",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 8128",
        #[cfg(not(free_link))]
        "dsll $13, $13, 16",
        #[cfg(not(free_link))]
        "daddiu $13, $13, 23236",
        "lui $1, 0xa000",
        "or $13, $13, $1",
        "jr $13",
        "nop",
        "dsll32 $13, $4, 0",
        "li $4, 59",
        "li $5, 4",
        "lui $6, 0xc000",
        "dsll $6, $6, 16",
        "ori $6, $6, 0x1fc0",
        "dsll $6, $6, 16",
        "lui $14, 0x1a0",
        "or $14, $14, $13",
        "dsrl $14, $14, 6",
        "li $7, 46",
        "or $7, $7, $14",
        "lui $14, 0x1b0",
        "or $14, $14, $13",
        "dsrl $14, $14, 6",
        "li $8, 46",
        "or $8, $8, $14",
        "jal fn_057f0",
        "nop",
        "lui $1, 0x1fff",
        "ori $1, $1, 0xffff",
        "and $12, $12, $1",
        "li $1, 3",
        "dsll32 $1, $1, 30",
        "or $12, $12, $1",
        "jr $12",
        "nop",
        ".set pop",
    )
}

/// 0x5b30: `(a)`: `a` in the uncached window when the current ASID is 1, else `a`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05b30")]
#[unsafe(link_section = ".text.fn_05b30")]
pub unsafe extern "C" fn uncached_if_asid1(a: u64) -> u64 {
    if crate::dmfc0!("10") & 0xff == 1 { a | 0xffff_ffff_a000_0000 } else { a }
}

/// 0x06464: `PI_CPU_NUM + 2 * fn_569a8() - 2`, as a sign-extended 32-bit value (`fn_569a8`
/// returns at most 0xff, so the 64-bit sum equals SGI's 32-bit one).
#[inline(never)]
#[unsafe(export_name = "rb_fn_06464")]
#[unsafe(link_section = ".text.fn_06464")]
pub unsafe extern "C" fn processor_index() -> u64 {
    unsafe {
        let node = names::slot_nibble();
        let cpu: u64;
        // The load is written out so the compiler keeps its address setup after the call.
        asm!("# leasm: swap", "dli {a}, {n}", "ld {v}, 0({a})", n = const PI_CPU_NUM, a = out(reg) _, v = out(reg) cpu, options(nostack, readonly));
        // 32-bit arithmetic in asm: a Rust i32 cast would add a sign-extension SGI's routine does not have.
        let r: u64;
        asm!("sll {t}, {n}, 1", "addu {t}, {t}, {c}", "addiu {r}, {t}, -2", n = in(reg) node, c = in(reg) cpu, t = out(reg) _, r = out(reg) r, options(pure, nomem, nostack));
        r
    }
}

/// This processor's number on its node (`PI_CPU_NUM`). Hand assembly like the other leaf routines that
/// callers' varargs frames can capture registers across: it clobbers only what SGI's does.
#[unsafe(export_name = "rb_fn_5aa80")]
#[unsafe(link_section = ".text.fn_5aa80")]
#[unsafe(naked)]
pub unsafe extern "C" fn cpu_number() -> u64 {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        hub!("$1", PI, PI_CPU_NUM),
        "jr $31",
        "ld $2,0($1)",
        ".set pop",
    )
}

/// Reads CP0 register 17, LLAddr.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5ae34")]
#[unsafe(link_section = ".text.fn_5ae34")]
pub unsafe extern "C" fn read_lladdr() -> u64 {
    crate::dmfc0!("17")
}

/// Writes CP0 register 17, LLAddr.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5ae40")]
#[unsafe(link_section = ".text.fn_5ae40")]
pub unsafe extern "C" fn write_lladdr(value: u64) {
    crate::dmtc0!("17", value);
}

/// Saves ra, sp, s8 and s0..s7 in the buffer at a0 (offsets 0, 8, 16, 24 ...) and returns 0.
#[unsafe(export_name = "rb_fn_5ae70")]
#[unsafe(link_section = ".text.fn_5ae70")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_context(_buf: *mut u64) -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "sd $31,0($4)",
        "move $2,$zero",
        "sd $29,8($4)",
        "sd $30,16($4)",
        "sd $16,24($4)",
        "sd $17,32($4)",
        "sd $18,40($4)",
        "sd $19,48($4)",
        "sd $20,56($4)",
        "sd $21,64($4)",
        "sd $22,72($4)",
        "jr $31",
        "sd $23,80($4)",
        ".set pop",
    )
}

/// Restores what `save_context` saved in the buffer at a0 and returns `value` (1 when it is 0) at the
/// saved return address.
#[unsafe(export_name = "rb_fn_5aea4")]
#[unsafe(link_section = ".text.fn_5aea4")]
#[unsafe(naked)]
pub unsafe extern "C" fn restore_context(_buf: *const u64, _value: u64) -> ! {
    naked_asm!(
        ".set push\n .set noreorder",
        "move $2,$5",
        "ld $31,0($4)",
        "ld $29,8($4)",
        "ld $30,16($4)",
        "ld $16,24($4)",
        "ld $17,32($4)",
        "ld $18,40($4)",
        "ld $19,48($4)",
        "ld $20,56($4)",
        "ld $21,64($4)",
        "ld $22,72($4)",
        "bnez $2,1f",
        "ld $23,80($4)",
        "li $2,1",
        "1: jr $31",
        "nop",
        ".set pop",
    )
}

/// Installs the jump buffer at a0 as the handler held in FP register 1, unless the image's flag word at
/// flash 0x74cd4 is set. The old handler goes to the doubleword at a1 when a1 is not null; a non-null
/// a0 also saves the context in it and returns 0 as `save_context` does.
#[unsafe(export_name = "rb_fn_5aee4")]
#[unsafe(link_section = ".text.fn_5aee4")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_handler(_buf: *mut u64, _old: *mut u64) -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "lui $12,0xc000\n daddiu $12,$12,0\n dsll $12,$12,16\n daddiu $12,$12,8135\n dsll $12,$12,16\n daddiu $12,$12,19668",
        "lw $12,0($12)",
        "bnez $12,2f",
        "li $2,0",
        "beqz $5,1f",
        "nop",
        "dmfc1 $12,$f1",
        "sd $12,0($5)",
        "1: dmtc1 $4,$f1",
        "bnez $4,fn_5ae70",
        "nop",
        "2: jr $31",
        "nop",
        ".set pop",
    )
}

/// Loads FP register 1 with a0 after a `sync`, unless the image's flag word at flash 0x74cd4 is set.
#[unsafe(export_name = "rb_fn_5af4c")]
#[unsafe(link_section = ".text.fn_5af4c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_handler_plain(_handler: u64) {
    naked_asm!(
        ".set push\n .set noreorder",
        "lui $12,0xc000\n daddiu $12,$12,0\n dsll $12,$12,16\n daddiu $12,$12,8135\n dsll $12,$12,16\n daddiu $12,$12,19668",
        "lw $12,0($12)",
        "bnez $12,1f",
        "nop",
        "sync",
        "dmtc1 $4,$f1",
        "1: jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x2efec: prints TLB entry `index`: the raw hi, lo0 and lo1 words, then ASID, VPN and each half's
/// frame number with its dirty, valid and global flags.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2efec")]
#[unsafe(link_section = ".text.fn_2efec")]
pub unsafe extern "C" fn print_tlb_entry(index: u64) {
    unsafe {
        let hi = names::tlb_entry_hi(index);
        let lo0 = names::tlb_entry_lo(index, 0);
        let mut lo1 = names::tlb_entry_lo(index, 1);
        core::ptr::write_volatile(&mut lo1, lo1);
        names::console_printf(g!(-32440) + 12040, hi, lo0, lo1);
        let lo1 = core::ptr::read_volatile(&lo1);
        let vpn: u64;
        asm!("dsrl {v}, {h}, 13\n dsll {v}, {v}, 1", v = out(reg) vpn, h = in(reg) hi, options(nomem, nostack, preserves_flags));
        names::console_printf(
            g!(-32440) + 12080, index, hi & 0xff, vpn,
            lo0 >> 6, flag(lo0, 4, b'D'), flag(lo0, 2, b'V'), flag(lo0, 1, b'G'),
            lo1 >> 6, flag(lo1, 4, b'D'), flag(lo1, 2, b'V'), flag(lo1, 1, b'G'),
        );
    }
}

/// 0x2f0e8: prints TLB entry `slot`, every entry when `slot` is negative, or a range complaint.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f0e8")]
#[unsafe(link_section = ".text.fn_2f0e8")]
pub unsafe extern "C" fn print_tlb_slots(slot: i64) {
    unsafe {
        if slot >= 64 {
            names::console_printf(g!(-32440) + 12144);
        } else {
            let (mut i, end) = if slot < 0 { (0, 64) } else { (slot, slot + 1) };
            while i != end {
                names::print_tlb_entry(i as u64);
                i += 1;
            }
        }
    }
}

/// 0x2f15c: the TLB print command: prints the slot popped from the argument stack, or every slot when `set` is zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f15c")]
#[unsafe(link_section = ".text.fn_2f15c")]
pub unsafe extern "C" fn tlb_print_command(args: u64, set: u64) {
    unsafe {
        if set != 0 {
            names::print_tlb_slots(names::pop_word(args) as i32 as i64);
        } else {
            names::print_tlb_slots(-1);
        }
    }
}

/// 0x2f194: the TLB flush command: with a slot argument it says flush by index is not implemented, but still pops it;
/// with none it invalidates every entry.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f194")]
#[unsafe(link_section = ".text.fn_2f194")]
pub unsafe extern "C" fn tlb_flush_command(args: u64, set: u64) {
    unsafe {
        let mut keep = args;
        core::ptr::write_volatile(&mut keep, args);
        if set != 0 {
            names::console_printf(g!(-32424) + 11048);
            names::pop_word(core::ptr::read_volatile(&keep));
        } else {
            names::invalidate_tlb();
        }
    }
}

/// 0x2f1d4: when the pair read at 0x2f204 on `dev` returns zero, invalidates the secondary cache; returns whichever result came last.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f1d4")]
#[unsafe(link_section = ".text.fn_2f1d4")]
pub unsafe extern "C" fn check_pair_entry(dev: u64) -> u64 {
    unsafe {
        let r = names::read_pair_entry(dev, 0);
        if r != 0 { r } else { names::invalidate_secondary_cache() }
    }
}
