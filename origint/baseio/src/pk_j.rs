//! Functions of slices 2 to 4 rebuilt in Rust: the string and memory helpers, the constant and field accessors and the small
//! table routines. Each is checked against SGI's by the differential harness (scenarios_io6.py, groups b to d). Spec: docs/research/specs/spec-io6prom-b.md.

#![allow(dead_code)]

use crate::hw::{rd16s, rd32s, rd64, rd8, sx, wr32, wr64, wr8};

// Words of the monitor's own memory that the routines below read or write.
const GLOBALS_A: u64 = 0xc000_0000_11c9_cd48;
const GLOBALS_B: u64 = 0xc000_0000_11ca_cd48;
const GLOBALS_C: u64 = 0xc000_0000_11cb_5070;
const GLOBALS_D: u64 = 0xc000_0000_11ec_5070;
const GLOBALS_F: u64 = 0xc000_0000_11f4_5070;
const HUB_ID: u64 = 0x9200_0000_0100_0020;         // a Hub register read for its low 16 bits
const HUB_STATUS: u64 = 0x9200_0000_0140_0150;     // two status bits, 0x400000 and 0x800000

#[inline(never)]
#[unsafe(export_name = "rb_fn_19a38")]
#[unsafe(link_section = ".text.fn_19a38")]
pub unsafe extern "C" fn always_one() -> u64 { 1 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_0ea98")]
#[unsafe(link_section = ".text.fn_0ea98")]
pub unsafe extern "C" fn always_zero() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_10b54")]
#[unsafe(link_section = ".text.fn_10b54")]
pub unsafe extern "C" fn always_three() -> u64 { 3 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_2e064")]
#[unsafe(link_section = ".text.fn_2e064")]
pub unsafe extern "C" fn always_zero_2e064() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_2e2e4")]
#[unsafe(link_section = ".text.fn_2e2e4")]
pub unsafe extern "C" fn always_zero_2e2e4() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_2e6ac")]
#[unsafe(link_section = ".text.fn_2e6ac")]
pub unsafe extern "C" fn always_zero_2e6ac() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_2ec50")]
#[unsafe(link_section = ".text.fn_2ec50")]
pub unsafe extern "C" fn always_zero_2ec50() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_454a0")]
#[unsafe(link_section = ".text.fn_454a0")]
pub unsafe extern "C" fn always_zero_454a0() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_45548")]
#[unsafe(link_section = ".text.fn_45548")]
pub unsafe extern "C" fn always_zero_45548() -> u64 { 0 }

#[inline(never)]
#[unsafe(export_name = "rb_fn_6c160")]
#[unsafe(link_section = ".text.fn_6c160")]
pub unsafe extern "C" fn always_zero_6c160() -> u64 { 0 }

// 0xab0: the low 16 bits of a Hub register, as a signed number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_00ab0")]
#[unsafe(link_section = ".text.fn_00ab0")]
pub unsafe extern "C" fn hub_id_low() -> u64 { unsafe { rd64(HUB_ID) as i16 as i64 as u64 } }

// 0x16c14: reads the status register twice, once for each bit, and gives how many of the two bits are set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16c14")]
#[unsafe(link_section = ".text.fn_16c14")]
pub unsafe extern "C" fn hub_status_bits() -> u64 {
    unsafe {
        let a = rd64(HUB_STATUS) & 0x40_0000 != 0;
        let b = rd64(HUB_STATUS) & 0x80_0000 != 0;
        a as u64 + b as u64
    }
}

// The monitor's globals: words read, written and cleared.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7d2c8")]
#[unsafe(link_section = ".text.fn_7d2c8")]
pub unsafe extern "C" fn global_7d2c8() -> u64 { unsafe { rd64(GLOBALS_A + 19680) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_36578")]
#[unsafe(link_section = ".text.fn_36578")]
pub unsafe extern "C" fn global_36578() -> u64 { unsafe { sx(rd32s(GLOBALS_B + 28024)) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_7ccc0")]
#[unsafe(link_section = ".text.fn_7ccc0")]
pub unsafe extern "C" fn set_global_7ccc0(v: u64) { unsafe { wr32(GLOBALS_B + 28024, v as u32) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_5bbe8")]
#[unsafe(link_section = ".text.fn_5bbe8")]
pub unsafe extern "C" fn set_global_5bbe8() { unsafe { wr64(GLOBALS_C + 144, 0xa800_0000_0150_0000) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_6d824")]
#[unsafe(link_section = ".text.fn_6d824")]
pub unsafe extern "C" fn global_or_field(p: u64) -> u64 {
    unsafe { if p == 0 { rd64(GLOBALS_A + 22568) } else { rd64(p + 72) } }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_6e430")]
#[unsafe(link_section = ".text.fn_6e430")]
pub unsafe extern "C" fn clear_6e430() { unsafe { wr32(GLOBALS_D + 2244, 0) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_65464")]
#[unsafe(link_section = ".text.fn_65464")]
pub unsafe extern "C" fn set_65464(v: u64) {
    unsafe {
        wr32(GLOBALS_F + 30096, 0);
        wr32(GLOBALS_F + 30100, v as u32);
    }
}

// Stores into the record `p` points at.
#[inline(never)]
#[unsafe(export_name = "rb_fn_00cf8")]
#[unsafe(link_section = ".text.fn_00cf8")]
pub unsafe extern "C" fn set_pair(v: u64, p: u64) {
    unsafe {
        wr64(p + 8, v);
        wr64(p, 0);
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_372b4")]
#[unsafe(link_section = ".text.fn_372b4")]
pub unsafe extern "C" fn set_second(p: u64, v: u64) -> u64 {
    unsafe {
        wr64(p + 8, v);
        0
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_74904")]
#[unsafe(link_section = ".text.fn_74904")]
pub unsafe extern "C" fn init_list(p: u64) {
    unsafe {
        wr64(p, 0);
        wr32(p + 1800, 0);
        wr64(p + 1792, p + 512);
    }
}
// Field readers: `p` is a record, the result a number built from two of its fields.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a844")]
#[unsafe(link_section = ".text.fn_2a844")]
pub unsafe extern "C" fn field_sum_a(p: u64) -> u64 {
    unsafe { sx((rd8(p + 24) as u32).wrapping_add((rd16s(p + 34) as i32 as u32) << 5) as i32) }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_2a85c")]
#[unsafe(link_section = ".text.fn_2a85c")]
pub unsafe extern "C" fn field_sum_b(p: u64) -> u64 {
    unsafe { sx((rd8(p + 24) as u32).wrapping_add((rd32s(p + 28) as u32) << 5) as i32) }
}

// Strings.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7134c")]
#[unsafe(link_section = ".text.fn_7134c")]
pub unsafe extern "C" fn str_len(s: u64) -> u64 {
    unsafe {
        let mut n = 0u32;
        while rd8(s + n as u64) != 0 {
            n = n.wrapping_add(1);
        }
        n as u64
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_71318")]
#[unsafe(link_section = ".text.fn_71318")]
pub unsafe extern "C" fn str_copy(d: u64, s: u64) -> u64 {
    unsafe {
        let (mut p, mut q) = (d, s);
        loop {
            let b = rd8(q);
            wr8(p, b);
            if b == 0 {
                return d;
            }
            p += 1;
            q += 1;
        }
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_698c0")]
#[unsafe(link_section = ".text.fn_698c0")]
pub unsafe extern "C" fn str_ncopy(d: u64, s: u64, n: u64) -> u64 {
    unsafe {
        let n = n as i32 as i64;
        let mut i = 0;
        while i < n {
            let b = rd8(s + i as u64);
            wr8(d + i as u64, b);
            if b == 0 {
                let mut j = i + 1;
                while j < n {
                    wr8(d + j as u64, 0);
                    j += 1;
                }
                break;
            }
            i += 1;
        }
        d
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_72c04")]
#[unsafe(link_section = ".text.fn_72c04")]
pub unsafe extern "C" fn str_cat(d: u64, s: u64) -> u64 {
    unsafe {
        let mut p = d;
        while rd8(p) != 0 {
            p += 1;
        }
        let mut q = s;
        loop {
            let b = rd8(q);
            wr8(p, b);
            if b == 0 {
                return d;
            }
            p += 1;
            q += 1;
        }
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_35f7c")]
#[unsafe(link_section = ".text.fn_35f7c")]
pub unsafe extern "C" fn str_ncat(d: u64, s: u64, n: u64) -> u64 {
    unsafe {
        let mut p = d;
        while rd8(p) != 0 {
            p += 1;
        }
        let mut k = (n as i32).wrapping_sub(1);
        let mut q = s;
        let b = rd8(q);
        q += 1;
        wr8(p, b);
        if b == 0 {
            return d;
        }
        loop {
            if k < 0 {
                wr8(p, 0);
                return d;
            }
            let b = rd8(q);
            k = k.wrapping_sub(1);
            p += 1;
            q += 1;
            wr8(p, b);
            if b == 0 {
                return d;
            }
        }
    }
}

// 0xa8e4: (x, y, out) -> overflow: the 128-bit signed sum of two (high, low) doubleword pairs, stored low half first; 1 when it overflowed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0a8e4")]
#[unsafe(link_section = ".text.fn_0a8e4")]
pub unsafe extern "C" fn add128(x: u64, y: u64, out: u64) -> u64 {
    unsafe {
        let (xh, yh) = (rd64(x) as i64, rd64(y) as i64);
        let lo = rd64(x + 8).wrapping_add(rd64(y + 8));
        wr64(out + 8, lo);
        let carry = lo < rd64(x + 8) || lo < rd64(y + 8);
        let hi = (rd64(x) as i64).wrapping_add(rd64(y) as i64).wrapping_add(carry as i64);
        wr64(out, hi as u64);
        ((xh < 0 && yh < 0 && hi >= 0) || (xh >= 0 && yh >= 0 && hi < 0)) as u64
    }
}
