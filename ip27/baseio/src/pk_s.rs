//! Small callers rebuilt in Rust: functions of the monitor that pass their arguments on to one other function, some with a constant or a
//! converted argument. Each is checked against SGI's by the differential harness (scenarios_io6.py, group s) with the callee stubbed.
//! Spec: docs/research/specs/spec-io6prom-i.md.

#![allow(dead_code, unused_variables)]

use crate::hw::{rd64, rd16s, wr16, wr32, wr64, wr8};

unsafe extern "C" {
    #[link_name = "fn_75780"]
    fn f75780(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_1f7ec"]
    fn f1f7ec(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_4dc5c"]
    fn f4dc5c(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_7749c"]
    fn f7749c(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_70e54"]
    fn f70e54(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_73654"]
    fn f73654(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_76500"]
    fn f76500(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_6968c"]
    fn f6968c(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_7569c"]
    fn f7569c(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_73cb8"]
    fn f73cb8(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_63494"]
    fn f63494(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_73204"]
    fn f73204(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_16c50"]
    fn f16c50(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_00f34"]
    fn f00f34(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_01148"]
    fn f01148(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_0b144"]
    fn f0b144(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_0ec4c"]
    fn f0ec4c(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_2dbcc"]
    fn f2dbcc(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_38568"]
    fn f38568(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_3ec0c"]
    fn f3ec0c(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_488c4"]
    fn f488c4(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_4f814"]
    fn f4f814(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_55500"]
    fn f55500(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_6c784"]
    fn f6c784(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_6d650"]
    fn f6d650(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_70450"]
    fn f70450(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_749b4"]
    fn f749b4(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_771ac"]
    fn f771ac(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_78224"]
    fn f78224(a: u64, b: u64, c: u64, d: u64) -> u64;
}

// 0x22e50: hands its four arguments to 0x1148.
#[inline(never)]
#[unsafe(export_name = "rb_fn_22e50")]
#[unsafe(link_section = ".text.fn_22e50")]
pub unsafe extern "C" fn call_22e50(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f01148(a, b, c, d) } }

// 0x2a130: hands its four arguments to 0x70450.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a130")]
#[unsafe(link_section = ".text.fn_2a130")]
pub unsafe extern "C" fn call_2a130(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f70450(a, b, c, d) } }

// 0x35fdc: hands its four arguments to 0x6c784.
#[inline(never)]
#[unsafe(export_name = "rb_fn_35fdc")]
#[unsafe(link_section = ".text.fn_35fdc")]
pub unsafe extern "C" fn call_35fdc(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f6c784(a, b, c, d) } }

// 0x6c144: hands its four arguments to 0x6c784, as 0x35fdc does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6c144")]
#[unsafe(link_section = ".text.fn_6c144")]
pub unsafe extern "C" fn call_6c144(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f6c784(a, b, c, d) } }

// 0x6eff4: hands its four arguments to 0x6d650.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6eff4")]
#[unsafe(link_section = ".text.fn_6eff4")]
pub unsafe extern "C" fn call_6eff4(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f6d650(a, b, c, d) } }

// 0x13670: hands its four arguments to 0xec4c.
#[inline(never)]
#[unsafe(export_name = "rb_fn_13670")]
#[unsafe(link_section = ".text.fn_13670")]
pub unsafe extern "C" fn call_13670(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f0ec4c(a, b, c, d) } }

// 0xeebc: hands its four arguments to 0x55500.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0eebc")]
#[unsafe(link_section = ".text.fn_0eebc")]
pub unsafe extern "C" fn call_eebc(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f55500(a, b, c, d) } }

// 0xea7c: hands its four arguments to 0x771ac.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0ea7c")]
#[unsafe(link_section = ".text.fn_0ea7c")]
pub unsafe extern "C" fn call_ea7c(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f771ac(a, b, c, d) } }

// 0x3f2d8: calls 0x3ec0c with 0 and 240 as the second and third argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f2d8")]
#[unsafe(link_section = ".text.fn_3f2d8")]
pub unsafe extern "C" fn call_3f2d8(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f3ec0c(a, 0, 240, d) } }

// 0x792bc: calls 0x78224 with the second argument moved to the third and 0 in its place.
#[inline(never)]
#[unsafe(export_name = "rb_fn_792bc")]
#[unsafe(link_section = ".text.fn_792bc")]
pub unsafe extern "C" fn call_792bc(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f78224(a, 0, b, d) } }

// 0xfb8: calls 0xf34 with the second argument cut to a signed halfword.
#[inline(never)]
#[unsafe(export_name = "rb_fn_00fb8")]
#[unsafe(link_section = ".text.fn_00fb8")]
pub unsafe extern "C" fn call_fb8(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f00f34(a, b as i16 as i64 as u64, c, d) } }

// 0xb928: calls 0xb144 with 0 as the third argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b928")]
#[unsafe(link_section = ".text.fn_0b928")]
pub unsafe extern "C" fn call_b928(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f0b144(a, b, 0, d) } }

// 0x2dcac: calls 0x2dbcc with 1 as the third argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2dcac")]
#[unsafe(link_section = ".text.fn_2dcac")]
pub unsafe extern "C" fn call_2dcac(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f2dbcc(a, b, 1, d) } }

// 0x7459c: calls 0x488c4 with 1 as the third argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7459c")]
#[unsafe(link_section = ".text.fn_7459c")]
pub unsafe extern "C" fn call_7459c(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f488c4(a, b, 1, d) } }

// 0x73944: calls 0x488c4 with 0 as the third argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_73944")]
#[unsafe(link_section = ".text.fn_73944")]
pub unsafe extern "C" fn call_73944(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f488c4(a, b, 0, d) } }

// 0x65444: calls 0x38568 with 256 and 0 as the second and third argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_65444")]
#[unsafe(link_section = ".text.fn_65444")]
pub unsafe extern "C" fn call_65444(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f38568(a, 256, 0, d) } }

// 0x448e0: calls 0x4f814 with the signed halfword at +34 of the first argument in its place.
#[inline(never)]
#[unsafe(export_name = "rb_fn_448e0")]
#[unsafe(link_section = ".text.ovf.fn_448e0")]
pub unsafe extern "C" fn call_448e0(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f4f814(rd16s(a + 34) as i64 as u64, b, c, d) } }

// 0x1c4e8 and 0x7be04: the low byte of what 0x749b4 gives for two fixed indexes.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c4e8")]
#[unsafe(link_section = ".text.fn_1c4e8")]
pub unsafe extern "C" fn table_byte_13760(_a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f749b4(13760, b, c, d) & 0xff } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_7be04")]
#[unsafe(link_section = ".text.fn_7be04")]
pub unsafe extern "C" fn table_byte_14072(_a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f749b4(14072, b, c, d) & 0xff } }

// 0x75b0c: what 0x75780 gives plus 0x20000, or 0 when it gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_75b0c")]
#[unsafe(link_section = ".text.fn_75b0c")]
pub unsafe extern "C" fn offset_if_found(a: u64, b: u64, c: u64, d: u64) -> u64 {
    unsafe {
        let r = f75780(a, b, c, d);
        if r == 0 { 0 } else { r.wrapping_add(0x2_0000) }
    }
}

// 0x30210: clears the fields at +88 to +111 of a record, sets the word at +104 to 2 and calls 0x1f7ec on it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_30210")]
#[unsafe(link_section = ".text.fn_30210")]
pub unsafe extern "C" fn reset_record_fields(a: u64, b: u64, c: u64, d: u64) -> u64 {
    unsafe {
        wr64(a + 88, 0);
        wr64(a + 96, 0);
        wr8(a + 108, 0);
        wr8(a + 109, 0);
        wr16(a + 110, 0);
        wr32(a + 104, 2);
        f1f7ec(a, b, c, d)
    }
}

// 0x4ecc0: fills the first 24 bytes of a record (two doublewords from the 2nd and 3rd arguments, two zero words) and calls 0x4dc5c on it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ecc0")]
#[unsafe(link_section = ".text.fn_4ecc0")]
pub unsafe extern "C" fn init_record_and_call(a: u64, b: u64, c: u64, d: u64) -> u64 {
    unsafe {
        wr32(a + 20, 0);
        wr32(a + 16, 0);
        wr64(a + 8, c);
        wr64(a, b);
        f4dc5c(a, b, c, d)
    }
}

// 0x680bc: the low byte of 0x70e54's answer for what 0x7749c gives, sign-extended.
#[inline(never)]
#[unsafe(export_name = "rb_fn_680bc")]
#[unsafe(link_section = ".text.ovf.fn_680bc")]
pub unsafe extern "C" fn signed_byte_via(a: u64, b: u64, c: u64, d: u64) -> u64 {
    unsafe {
        let r = f7749c(a, b, c, d);
        f70e54(r, 0, 0, 0) as i8 as i64 as u64
    }
}

// 0x62c80: when 0x73654 answers a number below 0, that number; else 0x76500 with it (32 bits), 32 and the first argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_62c80")]
#[unsafe(link_section = ".text.ovf.fn_62c80")]
pub unsafe extern "C" fn call_if_not_negative(a: u64, b: u64, c: u64, d: u64) -> u64 {
    unsafe {
        let r = f73654(b, 0, 0, 0);
        if (r as i64) < 0 {
            return r;
        }
        f76500(r as i32 as i64 as u64, 32, a, 0)
    }
}

// 0x697c8: 1 when 0x6968c answers non-zero for the first, third, fourth and fifth arguments.
#[inline(never)]
#[unsafe(export_name = "rb_fn_697c8")]
#[unsafe(link_section = ".text.fn_697c8")]
pub unsafe extern "C" fn nonzero_via(a: u64, b: u64, c: u64, d: u64, e: u64) -> u64 { unsafe { (f6968c(a, c, d, e) != 0) as u64 } }

// 0x52208: calls 0x7569c with 1214, 16 and the argument, and gives the argument back.
#[inline(never)]
#[unsafe(export_name = "rb_fn_52208")]
#[unsafe(link_section = ".text.ovf.fn_52208")]
pub unsafe extern "C" fn call_7569c_with(a: u64) -> u64 {
    unsafe {
        f7569c(1214, 16, a, 0);
        a
    }
}

// 0x48c1c: calls 0x73cb8 with 4, 0 and 0 and gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_48c1c")]
#[unsafe(link_section = ".text.ovf.fn_48c1c")]
pub unsafe extern "C" fn call_73cb8_with_4() -> u64 {
    unsafe {
        f73cb8(4, 0, 0, 0);
        0
    }
}

// 0x634d8 and 0x763ac: the first argument and what 0x7749c gives for it, handed to 0x63494 and 0x73204.
#[inline(never)]
#[unsafe(export_name = "rb_fn_634d8")]
#[unsafe(link_section = ".text.ovf.fn_634d8")]
pub unsafe extern "C" fn pair_to_63494(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f63494(f7749c(a, b, c, d), a, 0, 0) } }

#[inline(never)]
#[unsafe(export_name = "rb_fn_763ac")]
#[unsafe(link_section = ".text.ovf.fn_763ac")]
pub unsafe extern "C" fn pair_to_73204(a: u64, b: u64, c: u64, d: u64) -> u64 { unsafe { f73204(f7749c(a, b, c, d), a, 0, 0) } }

// 0x2c9cc and 0x4dc5c: calls the function the record's first word holds with the second word and two constants and one more (6, 13, 100 and 520, 65, 500).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2c9cc")]
#[unsafe(link_section = ".text.fn_2c9cc")]
pub unsafe extern "C" fn call_hook_a(rec: u64) -> u64 {
    unsafe {
        let f: unsafe extern "C" fn(u64, u64, u64, u64) -> u64 = core::mem::transmute(rd64(rec));
        f(rd64(rec + 8), 6, 13, 100)
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_4dc5c")]
#[unsafe(link_section = ".text.fn_4dc5c")]
pub unsafe extern "C" fn call_hook_b(rec: u64) -> u64 {
    unsafe {
        let f: unsafe extern "C" fn(u64, u64, u64, u64) -> u64 = core::mem::transmute(rd64(rec));
        f(rd64(rec + 8), 520, 65, 500)
    }
}

// 0x555fc: 0x16c50 with the low byte of the doubleword at a fixed node register.
#[inline(never)]
#[unsafe(export_name = "rb_fn_555fc")]
#[unsafe(link_section = ".text.ovf.fn_555fc")]
pub unsafe extern "C" fn call_16c50_with_reg() -> u64 { unsafe { f16c50(rd64(0x9200_0000_0122_0048) & 0xff, 0, 0, 0) } }
