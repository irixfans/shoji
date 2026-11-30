//! Work package x02: 20 small routines near the start of the flash code. Secondary-cache tag and data accesses by index (`0x3404`, `0x3424`, `0x3630`,
//! `0x3654`), a bit count and a lowest-set-bit search (`0x38d8`, `0x38fc`), the pad before `0x38a0` (`0x3894`) and the floating-point register
//! accessors for `$f16`-`$f24` and `$f14`-`$f17` (`0x3b50`-`0x3be0`). Specified in docs/research/specs/spec-ip35prom-x02.md.

use core::arch::naked_asm;

use crate::cache_op;
use crate::hw::wr64;

/// `mfc0 reg` as the 32-bit value the register holds; typed `u32` so a widening costs the shifts it needs and no mask.
macro_rules! rd_cp0 {
    ($reg:literal) => {{
        let v: u32;
        unsafe { core::arch::asm!(concat!("mfc0 {v}, $", $reg), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
}

/// Where the cache routines address a line: the cached-coherent window (attribute 5) of physical memory, plus the cache index.
const XKPHYS_CCA5: u64 = 0xa800_0000_0000_0000;

/// Index Store Tag on the secondary cache line at `index`, with the tag's high word (CP0 29) set to bits 35:32 of `tag`.
/// The low word (CP0 28) is not written here; the caller has set it. Assembly because the cache operation fills the return's delay slot,
/// which keeps it inside the 8 instructions SGI's slot holds.
#[unsafe(export_name = "rb_fn_03404")]
#[unsafe(link_section = ".text.fn_03404")]
#[unsafe(naked)]
pub unsafe extern "C" fn l2_store_tag(_index: u64, _tag: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $at, $zero, 21",
        "dsll32 $at, $at, 27",
        "dsrl32 $a1, $a1, 0",
        "andi $a1, $a1, 0xf",
        "daddu $a0, $a0, $at",
        "mtc0 $a1, $29",
        "jr $ra",
        "cache 0xb, 0($a0)",
    )
}

/// Index Load Tag on the secondary cache line at `index`; stores the tag (CP0 28 below, bits 31 and 3:0 of CP0 29 above) at `out + 16` and returns it.
#[unsafe(export_name = "rb_fn_03424")]
#[unsafe(link_section = ".text.fn_03424")]
#[inline(never)]
pub unsafe extern "C" fn l2_load_tag(index: u64, out: u64) -> u64 {
    cache_op!("7", index.wrapping_add(XKPHYS_CCA5));
    let hi = rd_cp0!("29");
    let lo = rd_cp0!("28");
    let tag = lo as u64 | ((hi & 0x8000_000f) as u64) << 32;
    unsafe { wr64(out + 16, tag) };
    tag
}

/// Index Store Data on the secondary cache at `index`: CP0 29 and 26 (ECC) get the low word of `data`, CP0 28 its high word.
/// Assembly for the same reason as `l2_store_tag`.
#[unsafe(export_name = "rb_fn_03630")]
#[unsafe(link_section = ".text.fn_03630")]
#[unsafe(naked)]
pub unsafe extern "C" fn l2_store_data(_index: u64, _data: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $at, $zero, 21",
        "dsll32 $at, $at, 27",
        "daddu $a0, $a0, $at",
        "mtc0 $a1, $29",
        "mtc0 $a1, $26",
        "dsrl32 $a1, $a1, 0",
        "mtc0 $a1, $28",
        "jr $ra",
        "cache 0x1f, 0($a0)",
    )
}

/// Index Load Data of the two doublewords at `index` and `index ^ 8`: each as (CP0 28 high, CP0 29 low) to `out + 24` and `out + 40`,
/// the ECC (CP0 26) of the first to `out + 32`; returns the second.
#[unsafe(export_name = "rb_fn_03654")]
#[unsafe(link_section = ".text.fn_03654")]
#[inline(never)]
pub unsafe extern "C" fn l2_load_data(index: u64, out: u64) -> u64 {
    let line = index.wrapping_add(XKPHYS_CCA5);
    cache_op!("0x1b", line);
    let lo = rd_cp0!("28");
    let hi = rd_cp0!("29");
    unsafe { wr64(out + 24, (lo as u64) << 32 | hi as u64) };
    let ecc = crate::mfc0!("26");
    unsafe { wr64(out + 32, ecc) };
    cache_op!("0x1b", line ^ 8);
    let lo = rd_cp0!("28");
    let hi = rd_cp0!("29");
    let second = (lo as u64) << 32 | hi as u64;
    unsafe { wr64(out + 40, second) };
    second
}

/// Three nops of alignment before `0x38a0`; no function falls into it or calls it.
#[unsafe(export_name = "rb_fn_03894")]
#[unsafe(link_section = ".text.fn_03894")]
#[inline(never)]
pub unsafe extern "C" fn pad() {}

/// Number of set bits in `v`.
#[unsafe(export_name = "rb_fn_038d8")]
#[unsafe(link_section = ".text.fn_038d8")]
#[inline(never)]
pub unsafe extern "C" fn count_bits(mut v: u64) -> u64 {
    let mut n = 0;
    while v != 0 {
        v &= v - 1;
        n += 1;
    }
    n
}

unsafe extern "C" {
    fn fn_038d8(v: u64) -> u64;
}

/// Index of the lowest set bit of `v`, or 64 when none is set: the bits below it, counted by `count_bits`.
#[unsafe(export_name = "rb_fn_038fc")]
#[unsafe(link_section = ".text.fn_038fc")]
#[inline(never)]
pub unsafe extern "C" fn lowest_set_bit(v: u64) -> u64 {
    unsafe { fn_038d8((v & v.wrapping_neg()).wrapping_sub(1)) }
}

macro_rules! set_fp {
    ($name:ident, $sym:literal, $sec:literal, $n:literal) => {
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[inline(never)]
        pub unsafe extern "C" fn $name(value: u64) {
            unsafe { core::arch::asm!(concat!("dmtc1 {v}, $f", $n), v = in(reg) value, options(nomem, nostack)) }
        }
    };
}
macro_rules! get_fp {
    ($name:ident, $sym:literal, $sec:literal, $n:literal) => {
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[inline(never)]
        pub unsafe extern "C" fn $name() -> u64 {
            let v: u64;
            unsafe { core::arch::asm!(concat!("dmfc1 {v}, $f", $n), v = out(reg) v, options(nomem, nostack)) };
            v
        }
    };
}

// One CP1 register move each; Rust has no other way to reach the floating-point registers on this soft-float target.
set_fp!(set_f16, "rb_fn_03b50", ".text.fn_03b50", "16");
set_fp!(set_f17, "rb_fn_03b5c", ".text.fn_03b5c", "17");
set_fp!(set_f18, "rb_fn_03b68", ".text.fn_03b68", "18");
set_fp!(set_f19, "rb_fn_03b74", ".text.fn_03b74", "19");
set_fp!(set_f20, "rb_fn_03b80", ".text.fn_03b80", "20");
set_fp!(set_f21, "rb_fn_03b8c", ".text.fn_03b8c", "21");
set_fp!(set_f22, "rb_fn_03b98", ".text.fn_03b98", "22");
set_fp!(set_f23, "rb_fn_03ba4", ".text.fn_03ba4", "23");
set_fp!(set_f24, "rb_fn_03bb0", ".text.fn_03bb0", "24");
get_fp!(get_f14, "rb_fn_03bbc", ".text.fn_03bbc", "14");
get_fp!(get_f15, "rb_fn_03bc8", ".text.fn_03bc8", "15");
get_fp!(get_f16, "rb_fn_03bd4", ".text.fn_03bd4", "16");
get_fp!(get_f17, "rb_fn_03be0", ".text.fn_03be0", "17");
