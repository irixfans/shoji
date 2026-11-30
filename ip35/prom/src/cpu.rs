//! The CPU subsystem (see subsystems.tsv): coprocessor 0 and floating-point register accessors, 0x3dd0 to 0x40d8, register saves, the monitor's register and TLB printers and the Config printer.
//!
//! Each write is `jr $ra` with `dmtc0 $a1, $N` (select 0) in the delay slot: the first argument is unused and the
//! second is written to register N as a doubleword. They stay assembly because Rust cannot write coprocessor 0.
//! Specified in docs/research/specs/spec-ip35prom-x05.md (0x3dd0 to 0x3e50) and spec-ip35prom-new-06.md.
//! The floating-point reads at 0x3e90 to 0x3f30 are the same shape with `dmfc1 $v0, $fN` in the delay slot.

use core::arch::{asm, naked_asm};

use crate::hw::rd64;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// Calls the routine whose address the global pointer table holds at `slot`, as SGI's code does.
macro_rules! gp_call {
    ($slot:expr, ($($t:ty),*) $(-> $r:ty)?, $($a:expr),*) => {{
        let f: unsafe extern "C" fn($($t),*) $(-> $r)? = core::mem::transmute(g!($slot));
        f($($a),*)
    }};
}

/// The formatted print routine (0x680cc), called as the global pointer table holds it.
macro_rules! say {
    ($($a:expr),+) => {{
        let print: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(g!(-31392));
        print($($a),+)
    }};
}

/// The address of the text at `off` in the pool that global pointer slot -31400 holds.
macro_rules! text {
    ($off:expr) => {
        g!(-31400) + $off
    };
}

/// `$v` as a value the compiler cannot see through, so it keeps the instruction that forms it (no folding, no hoisting).
macro_rules! opaque {
    ($v:expr) => {{
        let mut v: u64 = $v;
        asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack));
        v
    }};
}

unsafe extern "C" {
    fn fn_680cc(fmt: u64, ...) -> u64;
}

/// The pool the Config printer's formats are in: flash 0x7efa8 in the mapped window.
const CONFIG_POOL: u64 = 0xC000_0000_1FC7_EFA8;
/// The table of tables that holds the clock divider names, flash 0x8a958 in the mapped window.
const NAME_TABLES: u64 = 0xC000_0000_1FC8_A958;

/// Defines one `(unused, value)` routine that writes `value` to coprocessor 0 register `$reg` in the return's delay slot.
macro_rules! cp0_write {
    ($doc:literal, $sym:literal, $sec:literal, $fn:ident, $reg:literal) => {
        #[doc = $doc]
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $fn(_unused: u64, _value: u64) {
            naked_asm!(
                ".set noreorder",
                "jr $ra",
                concat!("dmtc0 $a1, $", $reg),
            )
        }
    };
}

cp0_write!("0x3dd0: Writes coprocessor 0 register 8, BadVAddr (read-only; the write has no effect in the architecture).", "rb_fn_03dd0", ".text.fn_03dd0", unknown_03dd0, "8");
cp0_write!("0x3dd8: Writes coprocessor 0 register 9, Count.", "rb_fn_03dd8", ".text.fn_03dd8", unknown_03dd8, "9");
cp0_write!("0x3de0: Writes coprocessor 0 register 10, EntryHi.", "rb_fn_03de0", ".text.fn_03de0", unknown_03de0, "10");
cp0_write!("0x3de8: Writes coprocessor 0 register 11, Compare.", "rb_fn_03de8", ".text.fn_03de8", unknown_03de8, "11");
cp0_write!("0x3df0: Writes coprocessor 0 register 12, Status.", "rb_fn_03df0", ".text.fn_03df0", unknown_03df0, "12");
cp0_write!("0x3df8: Writes coprocessor 0 register 13, Cause.", "rb_fn_03df8", ".text.fn_03df8", unknown_03df8, "13");
cp0_write!("0x3e00: Writes coprocessor 0 register 14, EPC.", "rb_fn_03e00", ".text.fn_03e00", unknown_03e00, "14");
cp0_write!("0x3e08: Writes coprocessor 0 register 15, PRId (read-only).", "rb_fn_03e08", ".text.fn_03e08", unknown_03e08, "15");
cp0_write!("0x3e10: Writes coprocessor 0 register 16, Config.", "rb_fn_03e10", ".text.fn_03e10", unknown_03e10, "16");
cp0_write!("0x3e18: Writes coprocessor 0 register 17, LLAddr.", "rb_fn_03e18", ".text.fn_03e18", unknown_03e18, "17");
cp0_write!("0x3e20: Writes coprocessor 0 register 18, WatchLo.", "rb_fn_03e20", ".text.fn_03e20", unknown_03e20, "18");
cp0_write!("0x3e28: Writes coprocessor 0 register 19, WatchHi.", "rb_fn_03e28", ".text.fn_03e28", unknown_03e28, "19");
cp0_write!("0x3e30: Writes coprocessor 0 register 20, XContext.", "rb_fn_03e30", ".text.fn_03e30", unknown_03e30, "20");
cp0_write!("0x3e38: Writes coprocessor 0 register 21, reserved.", "rb_fn_03e38", ".text.fn_03e38", unknown_03e38, "21");
cp0_write!("0x3e40: Writes coprocessor 0 register 22, reserved.", "rb_fn_03e40", ".text.fn_03e40", unknown_03e40, "22");
cp0_write!("0x3e48: Writes coprocessor 0 register 23, Debug.", "rb_fn_03e48", ".text.fn_03e48", unknown_03e48, "23");
cp0_write!("0x3e50: Writes coprocessor 0 register 24, DEPC.", "rb_fn_03e50", ".text.fn_03e50", unknown_03e50, "24");
cp0_write!("0x3e58: Writes coprocessor 0 register 25, PerfCnt, select 0.", "rb_fn_03e58", ".text.fn_03e58", write_perfcnt, "25");
cp0_write!("0x3e60: Writes coprocessor 0 register 26, ECC.", "rb_fn_03e60", ".text.fn_03e60", write_ecc, "26");
cp0_write!("0x3e68: Writes coprocessor 0 register 27, CacheErr.", "rb_fn_03e68", ".text.fn_03e68", write_cacheerr, "27");
cp0_write!("0x3e70: Writes coprocessor 0 register 28, TagLo.", "rb_fn_03e70", ".text.fn_03e70", write_taglo, "28");
cp0_write!("0x3e78: Writes coprocessor 0 register 29, TagHi.", "rb_fn_03e78", ".text.fn_03e78", write_taghi, "29");
cp0_write!("0x3e80: Writes coprocessor 0 register 30, ErrorEPC.", "rb_fn_03e80", ".text.fn_03e80", write_errorepc, "30");
cp0_write!("0x3e88: Writes coprocessor 0 register 31.", "rb_fn_03e88", ".text.fn_03e88", write_cp0_31, "31");

/// 0x3e90: Returns floating-point register `$fN`, N the argument (0 to 31), by jumping into the table of eight-byte
/// `jr $ra; dmfc1 $v0, $fN` entries that starts at 0x3eb8 (the first entry, `$f0`, is the last two words of this routine).
/// The return address is borrowed to find the table's address and restored before the jump. Assembly: the position-relative
/// jump into the table has no Rust form.
#[unsafe(export_name = "rb_fn_03e90")]
#[unsafe(link_section = ".text.fn_03e90")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_fp_register_by_number(_n: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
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
        "jr $ra",
        "dmfc1 $v0, $f0",
    )
}

/// Defines one routine that returns floating-point register `$fN`, read in the delay slot of the return.
macro_rules! get_fp {
    ($doc:literal, $sym:literal, $sec:literal, $fn:ident, $reg:literal) => {
        #[doc = $doc]
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $fn() -> u64 {
            naked_asm!(
                ".set noreorder",
                "jr $ra",
                concat!("dmfc1 $v0, $f", $reg),
            )
        }
    };
}

get_fp!("0x3ec0: Returns floating-point register $f1.", "rb_fn_03ec0", ".text.fn_03ec0", get_f1, "1");
get_fp!("0x3ec8: Returns floating-point register $f2.", "rb_fn_03ec8", ".text.fn_03ec8", get_f2, "2");
get_fp!("0x3ed0: Returns floating-point register $f3.", "rb_fn_03ed0", ".text.fn_03ed0", get_f3_slot, "3");
get_fp!("0x3ed8: Returns floating-point register $f4.", "rb_fn_03ed8", ".text.fn_03ed8", get_f4_slot, "4");
get_fp!("0x3ee0: Returns floating-point register $f5.", "rb_fn_03ee0", ".text.fn_03ee0", get_f5, "5");
get_fp!("0x3ee8: Returns floating-point register $f6.", "rb_fn_03ee8", ".text.fn_03ee8", get_f6_slot, "6");
get_fp!("0x3ef0: Returns floating-point register $f7.", "rb_fn_03ef0", ".text.fn_03ef0", get_f7_slot, "7");
get_fp!("0x3ef8: Returns floating-point register $f8.", "rb_fn_03ef8", ".text.fn_03ef8", get_f8, "8");
get_fp!("0x3f00: Returns floating-point register $f9.", "rb_fn_03f00", ".text.fn_03f00", get_f9, "9");
get_fp!("0x3f08: Returns floating-point register $f10.", "rb_fn_03f08", ".text.fn_03f08", get_f10, "10");
get_fp!("0x3f10: Returns floating-point register $f11.", "rb_fn_03f10", ".text.fn_03f10", get_f11, "11");
get_fp!("0x3f18: Returns floating-point register $f12.", "rb_fn_03f18", ".text.fn_03f18", get_f12, "12");
get_fp!("0x3f20: Returns floating-point register $f13.", "rb_fn_03f20", ".text.fn_03f20", get_f13, "13");
get_fp!("0x3f28: Returns floating-point register $f14.", "rb_fn_03f28", ".text.fn_03f28", get_f14, "14");
get_fp!("0x3f30: Returns floating-point register $f15.", "rb_fn_03f30", ".text.fn_03f30", get_f15, "15");

/// 0x40f0: Spins forever; the PROM stops here when it has nothing left to run.
#[unsafe(export_name = "rb_fn_040f0")]
#[unsafe(link_section = ".text.fn_040f0")]
#[inline(never)]
pub unsafe extern "C" fn halt() -> ! {
    loop {}
}

/// 0x4104: 1 when Config bit 15 (BE) is clear, so the processor runs little-endian, else 0.
#[unsafe(export_name = "rb_fn_04104")]
#[unsafe(link_section = ".text.fn_04104")]
#[inline(never)]
pub unsafe extern "C" fn is_little_endian() -> u64 {
    ((crate::mfc0!("16") >> 15) & 1) ^ 1
}

/// 0x4388: Performance counter `n` (0 to 3), read with `mfpc`, else 0. The assembler does not know `mfpc`, so each read is
/// its word (`mfpc $v0, n` is 0x4002c801 plus twice `n`).
#[unsafe(export_name = "rb_fn_04388")]
#[unsafe(link_section = ".text.fn_04388")]
#[inline(never)]
pub unsafe extern "C" fn read_perf_counter(n: u64) -> u64 {
    unsafe {
        let v: u64;
        if n == 0 {
            core::arch::asm!(".word 0x4002c801", out("$2") v, options(nomem, nostack));
        } else if n == 1 {
            core::arch::asm!(".word 0x4002c803", out("$2") v, options(nomem, nostack));
        } else if n == 2 {
            core::arch::asm!(".word 0x4002c805", out("$2") v, options(nomem, nostack));
        } else if n == 3 {
            core::arch::asm!(".word 0x4002c807", out("$2") v, options(nomem, nostack));
        } else {
            v = 0;
        }
        v
    }
}
// $f16 to $f19 are the n64 ABI's floating-point argument slots 4 to 7, so a function that returns that argument's bits
// is SGI's two instructions. The signatures are the register choice, not callable interfaces.
/// 0x3f38: Returns floating-point register $f16.
#[unsafe(export_name = "rb_fn_03f38")]
#[unsafe(link_section = ".text.fn_03f38")]
#[inline(never)]
pub extern "C" fn get_f16(_a0: u64, _a1: u64, _a2: u64, _a3: u64, f: f64) -> u64 {
    f.to_bits()
}

/// 0x3f40: Returns floating-point register $f17.
#[unsafe(export_name = "rb_fn_03f40")]
#[unsafe(link_section = ".text.fn_03f40")]
#[inline(never)]
pub extern "C" fn get_f17(_a0: u64, _a1: u64, _a2: u64, _a3: u64, _a4: u64, f: f64) -> u64 {
    f.to_bits()
}

/// 0x3f48: Returns floating-point register $f18.
#[unsafe(export_name = "rb_fn_03f48")]
#[unsafe(link_section = ".text.fn_03f48")]
#[inline(never)]
pub extern "C" fn get_f18_slot(_a0: u64, _a1: u64, _a2: u64, _a3: u64, _a4: u64, _a5: u64, f: f64) -> u64 {
    f.to_bits()
}

/// 0x3f50: Returns floating-point register $f19.
#[unsafe(export_name = "rb_fn_03f50")]
#[unsafe(link_section = ".text.fn_03f50")]
#[inline(never)]
pub extern "C" fn get_f19_slot(_a0: u64, _a1: u64, _a2: u64, _a3: u64, _a4: u64, _a5: u64, _a6: u64, f: f64) -> u64 {
    f.to_bits()
}

get_fp!("0x3f58: Returns floating-point register $f20.", "rb_fn_03f58", ".text.fn_03f58", get_f20_slot, "20");
get_fp!("0x3f60: Returns floating-point register $f21.", "rb_fn_03f60", ".text.fn_03f60", get_f21_slot, "21");
get_fp!("0x3f68: Returns floating-point register $f22.", "rb_fn_03f68", ".text.fn_03f68", get_f22_slot, "22");
get_fp!("0x3f70: Returns floating-point register $f23.", "rb_fn_03f70", ".text.fn_03f70", get_f23_slot, "23");
get_fp!("0x3f78: Returns floating-point register $f24.", "rb_fn_03f78", ".text.fn_03f78", get_f24_slot, "24");
get_fp!("0x3f80: Returns floating-point register $f25.", "rb_fn_03f80", ".text.fn_03f80", get_f25, "25");
get_fp!("0x3f88: Returns floating-point register $f26.", "rb_fn_03f88", ".text.fn_03f88", get_f26, "26");
get_fp!("0x3f90: Returns floating-point register $f27.", "rb_fn_03f90", ".text.fn_03f90", get_f27, "27");
get_fp!("0x3f98: Returns floating-point register $f28.", "rb_fn_03f98", ".text.fn_03f98", get_f28, "28");
get_fp!("0x3fa0: Returns floating-point register $f29.", "rb_fn_03fa0", ".text.fn_03fa0", get_f29, "29");
get_fp!("0x3fa8: Returns floating-point register $f30.", "rb_fn_03fa8", ".text.fn_03fa8", get_f30, "30");
get_fp!("0x3fb0: Returns floating-point register $f31.", "rb_fn_03fb0", ".text.fn_03fb0", get_f31, "31");

/// 0x3fb8: Sets floating-point register `$fN` to the second argument, N the first (0 to 31), by jumping into the table of
/// eight-byte `jr $ra; dmtc1 $a1, $fN` entries that starts at 0x3fe0 (the first, `$f0`, is the last two words of this
/// routine). Assembly for the same reason as `read_fp_register_by_number`.
#[unsafe(export_name = "rb_fn_03fb8")]
#[unsafe(link_section = ".text.fn_03fb8")]
#[unsafe(naked)]
pub unsafe extern "C" fn write_fp_register_by_number(_n: u64, _value: u64) {
    naked_asm!(
        ".set noreorder",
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
        "jr $ra",
        "dmtc1 $a1, $f0",
    )
}

/// Defines one `(unused, value)` routine that writes `value` to floating-point register `$fN` in the return's delay slot.
macro_rules! set_fp {
    ($doc:literal, $sym:literal, $sec:literal, $fn:ident, $reg:literal) => {
        #[doc = $doc]
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $fn(_unused: u64, _value: u64) {
            naked_asm!(
                ".set noreorder",
                "jr $ra",
                concat!("dmtc1 $a1, $f", $reg),
            )
        }
    };
}

set_fp!("0x3fe8: Sets floating-point register $f1 to the second argument.", "rb_fn_03fe8", ".text.fn_03fe8", set_f1, "1");
set_fp!("0x3ff0: Sets floating-point register $f2 to the second argument.", "rb_fn_03ff0", ".text.fn_03ff0", set_f2, "2");
set_fp!("0x3ff8: Sets floating-point register $f3 to the second argument.", "rb_fn_03ff8", ".text.fn_03ff8", set_f3_slot, "3");
set_fp!("0x4000: Sets floating-point register $f4 to the second argument.", "rb_fn_04000", ".text.fn_04000", set_f4_slot, "4");
set_fp!("0x4008: Sets floating-point register $f5 to the second argument.", "rb_fn_04008", ".text.fn_04008", set_f5_slot, "5");
set_fp!("0x4010: Sets floating-point register $f6 to the second argument.", "rb_fn_04010", ".text.fn_04010", set_f6_slot, "6");
set_fp!("0x4018: Sets floating-point register $f7 to the second argument.", "rb_fn_04018", ".text.fn_04018", set_f7_slot, "7");
set_fp!("0x4020: Sets floating-point register $f8 to the second argument.", "rb_fn_04020", ".text.fn_04020", set_f8, "8");
set_fp!("0x4028: Sets floating-point register $f9 to the second argument.", "rb_fn_04028", ".text.fn_04028", set_f9, "9");
set_fp!("0x4030: Sets floating-point register $f10 to the second argument.", "rb_fn_04030", ".text.fn_04030", set_f10, "10");
set_fp!("0x4038: Sets floating-point register $f11 to the second argument.", "rb_fn_04038", ".text.fn_04038", set_f11, "11");
set_fp!("0x4040: Sets floating-point register $f12 to the second argument.", "rb_fn_04040", ".text.fn_04040", set_f12, "12");
set_fp!("0x4048: Sets floating-point register $f13 to the second argument.", "rb_fn_04048", ".text.fn_04048", set_f13, "13");
set_fp!("0x4050: Sets floating-point register $f14 to the second argument.", "rb_fn_04050", ".text.fn_04050", set_f14_slot, "14");
set_fp!("0x4058: Sets floating-point register $f15 to the second argument.", "rb_fn_04058", ".text.fn_04058", set_f15_slot, "15");
set_fp!("0x4060: Sets floating-point register $f16 to the second argument.", "rb_fn_04060", ".text.fn_04060", set_f16, "16");
set_fp!("0x4068: Sets floating-point register $f17 to the second argument.", "rb_fn_04068", ".text.fn_04068", set_f17, "17");
set_fp!("0x4070: Sets floating-point register $f18 to the second argument.", "rb_fn_04070", ".text.fn_04070", set_f18, "18");
set_fp!("0x4078: Sets floating-point register $f19 to the second argument.", "rb_fn_04078", ".text.fn_04078", set_f19, "19");
set_fp!("0x4080: Sets floating-point register $f20 to the second argument.", "rb_fn_04080", ".text.fn_04080", set_f20, "20");
set_fp!("0x4088: Sets floating-point register $f21 to the second argument.", "rb_fn_04088", ".text.fn_04088", set_f21, "21");
set_fp!("0x4090: Sets floating-point register $f22 to the second argument.", "rb_fn_04090", ".text.fn_04090", set_f22, "22");
set_fp!("0x4098: Sets floating-point register $f23 to the second argument.", "rb_fn_04098", ".text.fn_04098", set_f23, "23");
set_fp!("0x40a0: Sets floating-point register $f24 to the second argument.", "rb_fn_040a0", ".text.fn_040a0", set_f24, "24");
set_fp!("0x40a8: Sets floating-point register $f25 to the second argument.", "rb_fn_040a8", ".text.fn_040a8", set_f25, "25");
set_fp!("0x40b0: Sets floating-point register $f26 to the second argument.", "rb_fn_040b0", ".text.fn_040b0", set_f26, "26");
set_fp!("0x40b8: Sets floating-point register $f27 to the second argument.", "rb_fn_040b8", ".text.fn_040b8", set_f27, "27");
set_fp!("0x40c0: Sets floating-point register $f28 to the second argument.", "rb_fn_040c0", ".text.fn_040c0", set_f28, "28");
set_fp!("0x40c8: Sets floating-point register $f29 to the second argument.", "rb_fn_040c8", ".text.fn_040c8", set_f29, "29");
set_fp!("0x40d0: Sets floating-point register $f30 to the second argument.", "rb_fn_040d0", ".text.fn_040d0", set_f30, "30");
set_fp!("0x40d8: Sets floating-point register $f31 to the second argument.", "rb_fn_040d8", ".text.fn_040d8", set_f31, "31");

/// 0x41f8: Stores `s0` to `s7` and `s8` at +0 to +64 of `buf`.
#[unsafe(export_name = "rb_fn_041f8")]
#[unsafe(link_section = ".text.fn_041f8")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_callee_regs(_buf: *mut u64) {
    naked_asm!(
        ".set noreorder",
        "sd $s0, 0($a0)",
        "sd $s1, 8($a0)",
        "sd $s2, 16($a0)",
        "sd $s3, 24($a0)",
        "sd $s4, 32($a0)",
        "sd $s5, 40($a0)",
        "sd $s6, 48($a0)",
        "sd $s7, 56($a0)",
        "sd $s8, 64($a0)",
        "jr $ra",
        "nop",
    )
}

/// 0x4224: Loads `s0` to `s7` and `s8` from +0 to +64 of `buf`, the inverse of 0x41f8.
#[unsafe(export_name = "rb_fn_04224")]
#[unsafe(link_section = ".text.fn_04224")]
#[unsafe(naked)]
pub unsafe extern "C" fn load_callee_regs(_buf: *const u64) {
    naked_asm!(
        ".set noreorder",
        "ld $s0, 0($a0)",
        "ld $s1, 8($a0)",
        "ld $s2, 16($a0)",
        "ld $s3, 24($a0)",
        "ld $s4, 32($a0)",
        "ld $s5, 40($a0)",
        "ld $s6, 48($a0)",
        "ld $s7, 56($a0)",
        "ld $s8, 64($a0)",
        "jr $ra",
        "nop",
    )
}

/// 0x4250: Stores every general register except `zero`, `a0` and `ra` at its register number times 8 in `buf`.
/// Assembly: the registers are the caller's, which Rust cannot name.
#[unsafe(export_name = "rb_fn_04250")]
#[unsafe(link_section = ".text.fn_04250")]
#[unsafe(naked)]
pub unsafe extern "C" fn save_other_regs(_buf: *mut u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "sd $at, 8($a0)",
        "sd $v0, 16($a0)",
        "sd $v1, 24($a0)",
        "sd $a1, 40($a0)",
        "sd $a2, 48($a0)",
        "sd $a3, 56($a0)",
        "sd $a4, 64($a0)",
        "sd $a5, 72($a0)",
        "sd $a6, 80($a0)",
        "sd $a7, 88($a0)",
        "sd $t0, 96($a0)",
        "sd $t1, 104($a0)",
        "sd $t2, 112($a0)",
        "sd $t3, 120($a0)",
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
        "sd $s8, 240($a0)",
        "jr $ra",
        "nop",
    )
}

/// 0x5390: Moves 23 general registers into floating-point registers so a routine with no stack can keep them: `at` into
/// $f6, `a0` to `a2` into $f7 to $f9, `v0` and `v1` into $f10 and $f11, `t0` to `t3` into $f12 to $f15, `a4` to `a7` into
/// $f16 to $f19, `s0` to `s5` into $f20 to $f25, `t8`, `t9` and `sp` into $f27 to $f29. The four words after the return
/// (set Status bits 26 and 29, FR and CU1) are an entry of their own that this function never runs. Assembly: coprocessor 1 moves.
#[unsafe(export_name = "rb_fn_05390")]
#[unsafe(link_section = ".text.fn_05390")]
#[unsafe(naked)]
pub unsafe extern "C" fn park_regs() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dmtc1 $at, $f6",
        "dmtc1 $a0, $f7",
        "dmtc1 $a1, $f8",
        "dmtc1 $a2, $f9",
        "dmtc1 $v0, $f10",
        "dmtc1 $v1, $f11",
        "dmtc1 $t0, $f12",
        "dmtc1 $t1, $f13",
        "dmtc1 $t2, $f14",
        "dmtc1 $t3, $f15",
        "dmtc1 $a4, $f16",
        "dmtc1 $a5, $f17",
        "dmtc1 $a6, $f18",
        "dmtc1 $a7, $f19",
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
        "mfc0 $k0, $12",
        "lui $k1, 0x2400",
        "or $k0, $k0, $k1",
        "mtc0 $k0, $12",
    )
}

/// 0x5404: The inverse of 0x5390: reads the same floating-point registers back into the same general registers.
#[unsafe(export_name = "rb_fn_05404")]
#[unsafe(link_section = ".text.fn_05404")]
#[unsafe(naked)]
pub unsafe extern "C" fn unpark_regs() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dmfc1 $at, $f6",
        "dmfc1 $a0, $f7",
        "dmfc1 $a1, $f8",
        "dmfc1 $a2, $f9",
        "dmfc1 $v0, $f10",
        "dmfc1 $v1, $f11",
        "dmfc1 $t0, $f12",
        "dmfc1 $t1, $f13",
        "dmfc1 $t2, $f14",
        "dmfc1 $t3, $f15",
        "dmfc1 $a4, $f16",
        "dmfc1 $a5, $f17",
        "dmfc1 $a6, $f18",
        "dmfc1 $a7, $f19",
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
    )
}

/// 0x5764: Dumps the registers 0x5390 parked, with the ones it did not, into a 40-doubleword record at `buf`, at each
/// register's number times 8: zero at +0, the parked floating-point registers where their general registers go, `a3`, `s7`,
/// `k0`, `k1`, `gp` and `s8` as they are, $f26 and $f31 at +176 and +248 (stored as floating-point registers), then
/// Status at +256, Cause at +264, EPC at +272, BadVAddr at +280, ErrorEPC at +288, CacheErr at +296 and LLAddr at +304.
/// Assembly: coprocessor 0 and 1 stores.
#[unsafe(export_name = "rb_fn_05764")]
#[unsafe(link_section = ".text.fn_05764")]
#[unsafe(naked)]
pub unsafe extern "C" fn dump_parked_regs(_buf: *mut u64) {
    naked_asm!(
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
        "sd $s8, 240($a0)",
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
    )
}

/// 0x5824: Calls `f` with `gp` set to `gp_value`, then restores the caller's `gp` and `ra` and returns what `f` left in
/// `v0`. `f` runs on a 32-byte frame. Assembly: Rust cannot set `gp`.
#[unsafe(export_name = "rb_fn_05824")]
#[unsafe(link_section = ".text.fn_05824")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_with_gp(_a0: u64, _a1: u64, _a2: u64, _a3: u64, _f: u64, _gp_value: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "daddiu $sp, $sp, -32",
        "sd $gp, 8($sp)",
        "or $gp, $a5, $a5",
        "sd $ra, 16($sp)",
        "jalr $a4",
        "nop",
        "ld $ra, 16($sp)",
        "ld $gp, 8($sp)",
        "daddiu $sp, $sp, 32",
        "jr $ra",
        "nop",
    )
}

/// 0x5dd8: Maps flash-window TLB entry 59 (page mask code 4) for the node in `a0` through 0x5b30, with the entry words
/// built from the node's address (`a0` shifted up 33 bits) at 0x1a00000 and 0x1b00000, running from the uncached alias
/// of flash, then returns to its caller through the mapped alias. Assembly: Rust cannot choose the alias the code runs
/// from or where it returns to.
#[unsafe(export_name = "rb_fn_05dd8")]
#[unsafe(link_section = ".text.fn_05dd8")]
#[unsafe(naked)]
pub unsafe extern "C" fn enter_uncached_node(_node: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "or $t0, $ra, $zero",
        "dla $t1, rb_fn_05dd8_at_2c",
        "lui $at, 0xa000",
        "or $t1, $t1, $at",
        "jr $t1",
        "nop",
        ".global rb_fn_05dd8_at_2c",
        "rb_fn_05dd8_at_2c:",
        "dsll32 $t1, $a0, 1",
        "addiu $a0, $zero, 59",
        "addiu $a1, $zero, 4",
        "lui $a2, 0xc000",
        "dsll $a2, $a2, 0x10",
        "ori $a2, $a2, 0x1fc0",
        "dsll $a2, $a2, 0x10",
        "lui $t2, 0x1a0",
        "or $t2, $t2, $t1",
        "dsrl $t2, $t2, 6",
        "addiu $a3, $zero, 46",
        "or $a3, $a3, $t2",
        "lui $t2, 0x1b0",
        "or $t2, $t2, $t1",
        "dsrl $t2, $t2, 6",
        "addiu $a4, $zero, 46",
        "or $a4, $a4, $t2",
        "jal fn_05b30",
        "nop",
        "lui $at, 0x1fff",
        "ori $at, $at, 0xffff",
        "and $t0, $t0, $at",
        "addiu $at, $zero, 3",
        "dsll32 $at, $at, 0x1e",
        "or $t0, $t0, $at",
        "jr $t0",
        "nop",
    )
}

/// 0x5e70: `address` moved into the uncached window (or'd with 0xffffffffa0000000) when the current ASID (EntryHi bits 7:0)
/// is 1, else `address` itself.
#[unsafe(export_name = "rb_fn_05e70")]
#[unsafe(link_section = ".text.fn_05e70")]
#[inline(never)]
pub unsafe extern "C" fn uncached_if_asid1(address: u64) -> u64 {
    if crate::dmfc0!("10") & 0xff == 1 { address | 0xFFFF_FFFF_A000_0000 } else { address }
}

/// 0x1dc74: Prints the fields of the Config register value `config`, one line per field or group from bit 0 up. The
/// two clock divider fields print the name the table at 0x153760 holds for them and the cache size field prints
/// `1 << (field - 1)` as a 32-bit shift. A non-zero `brief` leaves out the last three lines (bits 22 and up).
#[unsafe(export_name = "rb_fn_1dc74")]
#[unsafe(link_section = ".text.fn_1dc74")]
#[inline(never)]
pub unsafe extern "C" fn print_config_fields(config: u64, brief: u64) {
    unsafe {
        let names = NAME_TABLES + 0xC8E08;
        fn_680cc(CONFIG_POOL + 24784, config & 7);
        fn_680cc(CONFIG_POOL + 24808, (config >> 3) & 3);
        fn_680cc(CONFIG_POOL + 24832, (config >> 5) & 1);
        fn_680cc(CONFIG_POOL + 24864, (config >> 6) & 1);
        fn_680cc(CONFIG_POOL + 24896, (config >> 7) & 3);
        let clock = (config >> 9) & 0xF;
        fn_680cc(CONFIG_POOL + 24928, clock, rd64(names + clock * 8));
        fn_680cc(CONFIG_POOL + 24960, (config >> 13) & 1, if (config >> 13) & 1 != 0 { 32u64 } else { 16 });
        fn_680cc(CONFIG_POOL + 24992, (config >> 14) & 1);
        fn_680cc(CONFIG_POOL + 25016, (config >> 15) & 1);
        let size = (config >> 16) & 7;
        fn_680cc(CONFIG_POOL + 25040, size, 1u32.wrapping_shl(size.wrapping_sub(1) as u32) as i32 as i64 as u64);
        let divider = (config >> 19) & 7;
        fn_680cc(CONFIG_POOL + 25072, divider, rd64(names + 128 + divider * 8));
        fn_680cc(CONFIG_POOL + 25104, (config >> 23) & 1);
        if brief == 0 {
            fn_680cc(CONFIG_POOL + 25128, ((config >> 18) & 0x10) | ((config >> 25) & 0xF));
            fn_680cc(CONFIG_POOL + 25160, (config >> 30) & 1);
            fn_680cc(CONFIG_POOL + 25192, config >> 31);
        }
    }
}

/// 0x38838: Prints TLB entry `index`: EntryHi and both EntryLo words (read through the global pointer table), then the
/// entry's ASID, VPN, each page's frame number and its D, V and G bits as letters (a space when clear).
#[unsafe(export_name = "rb_fn_38838")]
#[unsafe(link_section = ".text.fn_38838")]
#[inline(never)]
pub unsafe extern "C" fn print_tlb_entry(index: u64) {
    unsafe {
        let hi = gp_call!(-31056, (u64) -> u64, index);
        let lo0 = gp_call!(-31048, (u64, u64) -> u64, index, 0);
        let lo1 = gp_call!(-31048, (u64, u64) -> u64, index, 1);
        say!(g!(-31376) + 11624, hi, lo0, lo1);
        let bit = |v: u64, mask: u64, c: u64| if v & mask != 0 { c } else { 32 };
        say!(
            g!(-31376) + 11664,
            index,
            hi & 0xFF,
            opaque!(hi >> 13) << 1,
            lo0 >> 6,
            bit(lo0, 4, 68),
            bit(lo0, 2, 86),
            bit(lo0, 1, 71),
            crate::c64!(lo1 >> 6),
            crate::c64u32!(bit(lo1, 4, 68)),
            crate::c64u32!(bit(lo1, 2, 86)),
            crate::c64u32!(bit(lo1, 1, 71))
        );
    }
}

/// 0x38948: Prints TLB slot `slot` with 0x38838 (through the global pointer table), all 64 slots when `slot` is negative,
/// and a message when it is 64 or more.
#[unsafe(export_name = "rb_fn_38948")]
#[unsafe(link_section = ".text.fn_38948")]
#[inline(never)]
pub unsafe extern "C" fn print_tlb_slot(slot: u64) {
    unsafe {
        let (mut i, end) = if (slot as i64) < 0 {
            (0, 64)
        } else if slot < 64 {
            (slot, slot + 1)
        } else {
            say!(g!(-31376) + 11728);
            return;
        };
        while i != end {
            gp_call!(-31040, (u64), i);
            i += 1;
        }
    }
}

/// 0x3b5c0: The monitor's show-floating-point-registers command: with `one` not zero, pops a register number from `args`
/// and prints that register's value (read by 0x3e90, through the global pointer table), or a message when it is 32 or
/// more; with `one` zero, prints all 32 registers two to a line with their numbers.
#[unsafe(export_name = "rb_fn_3b5c0")]
#[unsafe(link_section = ".text.fn_3b5c0")]
#[inline(never)]
pub unsafe extern "C" fn print_fp_registers(args: u64, one: u64) {
    unsafe {
        if one != 0 {
            let n = gp_call!(-31280, (u64) -> u64, args);
            if n < 32 {
                let v = gp_call!(-30584, (u64) -> u64, n);
                say!(text!(1264), n, v);
            } else {
                say!(text!(1216));
            }
        } else {
            let mut i = 0u64;
            while i < 32 {
                let a = gp_call!(-30584, (u64) -> u64, i);
                let b = gp_call!(-30584, (u64) -> u64, i + 1);
                say!(text!(1280), i, a, i + 1, b);
                i = opaque!(i + 2);
            }
        }
    }
}

/// 0x3bc18: Prints the 32 general registers of the saved set whose address the doubleword at `regs` holds, two to a
/// line, each with its number and its name from the name table at +0xa1638 from the base slot -31384 holds.
#[unsafe(export_name = "rb_fn_3bc18")]
#[unsafe(link_section = ".text.fn_3bc18")]
#[inline(never)]
pub unsafe extern "C" fn print_general_registers(regs: u64) {
    unsafe {
        let names = g!(-31384) + 0xA1638;
        for i in 0..16u64 {
            let set = rd64(regs) + i * 16;
            say!(text!(1072), 2 * i, rd64(names + i * 16), rd64(set), 2 * i + 1, rd64(names + i * 16 + 8), rd64(set + 8));
        }
    }
}

/// 0x3bcd4: Prints one general register of the saved set `regs` points to (as 0x3bc18): number `n`, or the one 0x3d28c pops
/// from `regs` when `n` is -1. Number 32 shows register 31; a number above 32 gets a message.
#[unsafe(export_name = "rb_fn_3bcd4")]
#[unsafe(link_section = ".text.fn_3bcd4")]
#[inline(never)]
pub unsafe extern "C" fn print_general_register(regs: u64, n: u64) {
    unsafe {
        let n = if n == u64::MAX { gp_call!(-31280, (u64) -> u64, regs) } else { n };
        if n < 33 {
            let i = if n == 32 { 31 } else { n };
            say!(text!(1056), i, rd64(g!(-31384) + 0xA1638 + i * 8), rd64(rd64(regs) + i * 8));
        } else {
            say!(text!(1024));
        }
    }
}

/// 0x6b860: Returns coprocessor 0 register 14, EPC, as a doubleword.
#[unsafe(export_name = "rb_fn_6b860")]
#[unsafe(link_section = ".text.fn_6b860")]
#[inline(never)]
pub unsafe extern "C" fn read_epc() -> u64 {
    crate::dmfc0!("14")
}

/// 0x6b86c: Returns coprocessor 0 register 8, BadVAddr, as a doubleword.
#[unsafe(export_name = "rb_fn_6b86c")]
#[unsafe(link_section = ".text.fn_6b86c")]
#[inline(never)]
pub unsafe extern "C" fn read_badvaddr() -> u64 {
    crate::dmfc0!("8")
}

/// 0x6b878: Returns coprocessor 0 register 13, Cause, as a doubleword.
#[unsafe(export_name = "rb_fn_6b878")]
#[unsafe(link_section = ".text.fn_6b878")]
#[inline(never)]
pub unsafe extern "C" fn read_cause_doubleword() -> u64 {
    crate::dmfc0!("13")
}

/// 0x6b884: Returns coprocessor 0 register 17, LLAddr, as a doubleword.
#[unsafe(export_name = "rb_fn_6b884")]
#[unsafe(link_section = ".text.fn_6b884")]
#[inline(never)]
pub unsafe extern "C" fn read_lladdr() -> u64 {
    crate::dmfc0!("17")
}

/// 0x6b89c: Returns coprocessor 0 register 20, XContext.
#[unsafe(export_name = "rb_fn_6b89c")]
#[unsafe(link_section = ".text.fn_6b89c")]
#[inline(never)]
pub unsafe extern "C" fn read_xcontext() -> u64 {
    crate::dmfc0!("20")
}

/// 0x6b8a8: Writes `value` to coprocessor 0 register 20, XContext, as a doubleword.
#[unsafe(export_name = "rb_fn_6b8a8")]
#[unsafe(link_section = ".text.fn_6b8a8")]
#[inline(never)]
pub unsafe extern "C" fn write_xcontext(value: u64) {
    crate::dmtc0!("20", value);
}

/// 0x6b8f4: Reloads what 0x6b8c0 saved in the buffer at `buf` (return address, stack pointer, `s8`, `s0` to `s7`) and
/// returns `value` at the saved return address, or 1 when `value` is 0. Assembly: Rust cannot swap its own stack and return address.
#[unsafe(export_name = "rb_fn_6b8f4")]
#[unsafe(link_section = ".text.fn_6b8f4")]
#[unsafe(naked)]
pub unsafe extern "C" fn restore_context(_buf: u64, _value: u64) -> u64 {
    naked_asm!(
        "# leasm: outline",
        ".set noreorder",
        "move $v0, $a1",
        "ld $ra, 0($a0)",
        "ld $sp, 8($a0)",
        "ld $s8, 16($a0)",
        "ld $s0, 24($a0)",
        "ld $s1, 32($a0)",
        "ld $s2, 40($a0)",
        "ld $s3, 48($a0)",
        "ld $s4, 56($a0)",
        "ld $s5, 64($a0)",
        "ld $s6, 72($a0)",
        "bnez $v0, 1f",
        "ld $s7, 80($a0)",
        "li $v0, 1",
        "1:",
        "jr $ra",
        "nop",
    )
}

/// 0x3b53c: The monitor's set-floating-point-register command: pops a value from `dev` (0x3d28c) and sets the register `reg`
/// to it (0x3fb8, through the table), or, for -1, pops the register number as well. Says the number is out of range from 32 up.
/// Overflow code: 12 bytes over SGI's.
#[unsafe(export_name = "rb_fn_3b53c")]
#[unsafe(link_section = ".text.ovf.fn_3b53c")]
#[inline(never)]
pub unsafe extern "C" fn set_fp_register_command(dev: u64, reg: u64) {
    unsafe {
        let value = gp_call!(-31280, (u64) -> u64, dev);
        let reg = if reg == u64::MAX { gp_call!(-31280, (u64) -> u64, dev) } else { reg };
        if reg < 32 {
            gp_call!(-30576, (u64, u64), reg, value);
        } else {
            say!(text!(1216));
        }
    }
}
