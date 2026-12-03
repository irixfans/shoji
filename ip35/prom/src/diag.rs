//! The diagnostics subsystem (see subsystems.tsv): the test pattern and diagnostic code helpers and the memory test reports.
//! Scenarios are in tools/promdiff/scenarios_ip35_diag1.py, scenarios_ip35_diag_r5.py, scenarios_ip35_diag_r9.py, scenarios_ip35_unknown2_r10.py, scenarios_ip35_diag_h5.py and scenarios_ip35_diag_h6.py.

use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _};
use crate::{c16, c32, c64};

#[inline(always)]
unsafe fn lw(a: u64) -> u64 {
    unsafe { rd32(a) as i32 as i64 as u64 }
}

/// The address of a word of the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
/// The same for the pool before it, which holds the diagnostic names.
const POOL_LOW: u64 = 0xC000_0000_1FC6_EFA8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    #[cfg(free_link)]
    fn fn_2b9fc();
    #[cfg(free_link)]
    fn fn_4247c();
    #[cfg(free_link)]
    fn fn_4ca98();
    #[cfg(free_link)]
    fn fn_46fa0();
    #[cfg(free_link)]
    fn fn_2b0d4();
    #[cfg(free_link)]
    fn fn_0c540();
    fn fn_0f640(brick: u64, bus: u64) -> i64;
    fn fn_0fb58(args: u64, count: u64, mode: *mut u32, slot: *mut i16, bank: *mut u32, cpu: *mut u32) -> u64;
    fn fn_2c7c0(node: u64) -> u64;
    fn fn_4be6c(flags: u64, address: u64);
    fn fn_68ba0(node: u64) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_305a4(sel: u64) -> u64;
    fn fn_55180(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64);
    fn fn_5573c(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64);
    fn fn_55940(out: u64, fmt: u64, ...) -> i64;
    fn fn_30cd4(a: u64, b: u64, c: u64) -> i64;
    fn fn_313dc(node: u64, rec: u64);
    fn fn_3d28c(rec: u64) -> u64;
    fn fn_439b8(node: u64, rec: u64) -> u64;
    fn fn_55b34(node: u64, out: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6280c(group: u64, detail: u64) -> u64;
    fn fn_3a4c0(dev: u64, addr: u64);
    fn fn_32264(flag: u64, addr: u64, one: u64) -> i64;
    fn fn_5f798(mode: u64) -> u64;
    fn fn_5875c(target: u64, a1: u64, reg: u64, out: u64) -> i64;
    fn fn_34abc(status: i64) -> u64;
    fn fn_34b50() -> u64;
    fn fn_58714(target: u64, a1: u64, reg: u64, value: u64) -> i64;
    fn fn_6b530() -> u64;
    fn fn_62750(name: u64, id: u64, slice: u64);
    fn fn_69728(code: u64) -> u64;
    fn fn_6967c(name: u64, code: u64, text: u64);
    fn fn_64258(name: u64, mode: u64) -> u64;
    fn fn_03c40(reg: u64) -> u64;
    fn fn_30df8(addr: u64) -> i64;
    fn fn_30e80(addr: u64, value: u64) -> i64;
    fn fn_30f0c(rec: u64, show_hub: u64, caught: u64);
    fn fn_31264(cause: u64, out: u64);
    fn fn_45208(dst: u64, src: u64, n: u64) -> u64;
    fn fn_41fb8(a: u64, b: u64, n: u64) -> i64;
    fn fn_6b79c(us: u64);
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
}

/// 0x305a4: A 64-bit memory test data pattern from `sel`: the low nibble twice in a byte, the second copy inverted
/// when bit 4 is set; that byte twice in a halfword, the second copy inverted when bit 5 is set; the halfword four times.
#[unsafe(export_name = "rb_fn_305a4")]
#[unsafe(link_section = ".text.fn_305a4")]
#[inline(never)]
pub unsafe extern "C" fn make_test_pattern(sel: u64) -> u64 {
    let n = sel & 0xF;
    let b = n | ((n << 4) ^ if sel & 0x10 != 0 { 0xF0 } else { 0 });
    let h = b | ((b << 8) ^ if sel & 0x20 != 0 { 0xFF00 } else { 0 });
    h | (h << 16) | (h << 32) | (h << 48)
}

/// 0x30d60: Runs 0x30cd4 on the result of 0x3d28c on `rec`, 1 and the word at +16 of the record at +8 of `rec`, and prints
/// "Memory BIST passed." or "Memory BIST failed." by its sign.
#[unsafe(export_name = "rb_fn_30d60")]
#[unsafe(link_section = ".text.fn_30d60")]
#[inline(never)]
pub unsafe extern "C" fn print_pass_fail(rec: u64) {
    unsafe {
        let r = fn_30cd4(fn_3d28c(rec), 1, rd32(rd64(rec + 8) + 16) as i32 as i64 as u64);
        fn_680cc(POOL + 6112, POOL + if r < 0 { 6096 } else { 6104 });
    }
}

/// 0x30e80: 0 when 0x439b8 has nothing to say about the node in bits 39:33 of `addr`; else prints "Error storing
/// <value> into <addr>:", reports through 0x313dc and 0x55b34 for the node and gives -1.
#[unsafe(export_name = "rb_fn_30e80")]
#[unsafe(link_section = ".text.fn_30e80")]
#[inline(never)]
pub unsafe extern "C" fn report_node_store_error(addr: u64, value: u64) -> i64 {
    unsafe {
        // Kept in memory across the call, as SGI's does: four more saved registers would not fit its size.
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let p = keep.as_mut_ptr() as *mut u64;
        p.sgi_write(addr);
        p.add(1).sgi_write(value);
        let node = (addr >> 33) & 0x7F;
        if fn_439b8(node, 0) == 0 {
            return 0;
        }
        fn_680cc(POOL + 19368, p.add(1).sgi_read(), p.sgi_read());
        fn_313dc(node, 0);
        fn_55b34(node, 0);
        -1
    }
}

/// 0x343bc: Bits 1:0 of the node register at 0x9200000001680000.
#[unsafe(export_name = "rb_fn_343bc")]
#[unsafe(link_section = ".text.fn_343bc")]
#[inline(never)]
pub unsafe extern "C" fn link_state_bits() -> u64 {
    unsafe { rd64(0x9200_0000_0168_0000) & 3 }
}

/// 0x344b8: The link error detection test (`mode` 2 skips it, 3 prints what it finds). With the link up (0x34b50) it reads the
/// far chip's identity (route 0, register 0x600000, bits 27:12: 0x3012 hub, 0x3017 router, else code 255), flips one bit of
/// a register of it (hub 0x680018 bit 0; router 0x30, the bit its port count names) and reads it back. A failed access
/// gives the code for its status; no local error counts (0x9200000001680100) gives code 152, else 0.
#[unsafe(export_name = "rb_fn_344b8")]
#[unsafe(link_section = ".text.fn_344b8")]
#[inline(never)]
pub unsafe extern "C" fn check_link_error_detection(mode: u64) -> u64 {
    unsafe {
        const HUB: u64 = POOL + 23208;
        const ROUTER: u64 = POOL + 23240;
        if mode == 2 {
            return 0;
        }
        if fn_34b50() == 0 {
            fn_680cc(POOL + 22952);
            return 0;
        }
        let mut word = c64!(rd64(0x9200_0000_0168_0120));
        let wp = &mut word as *mut u64 as u64;
        fn_5875c(0, 0, 0x60_0000, wp);
        let chip = (c64!(word) >> 12) & 0xFFFF;
        // The test the failed access belongs to, and its status.
        let failed: Option<(u64, i64)> = 'probe: {
            macro_rules! step {
                ($name:expr, $r:expr) => {{
                    let r = $r;
                    if r != 0 {
                        break 'probe Some(($name, r));
                    }
                }};
            }
            if chip == 0x3012 {
                if mode == 3 {
                    fn_680cc(POOL + 22984);
                }
                step!(HUB, fn_5875c(0, 0, 0x68_0018, wp));
                step!(HUB, fn_58714(0, 0, 0x68_0018, c64!(word) ^ 1));
                step!(HUB, fn_5875c(0, 0, 0x68_0018, wp));
            } else if chip == 0x3017 {
                if mode == 3 {
                    fn_680cc(POOL + 23088);
                }
                step!(ROUTER, fn_5875c(0, 0, 0, wp));
                let ports = (c64!(word) >> 52) & 0xF;
                step!(ROUTER, fn_5875c(0, 0, 0x30, wp));
                step!(ROUTER, fn_58714(0, 0, 0x30, c64!(word) ^ (1u64 << (ports.wrapping_sub(1) & 63))));
                step!(ROUTER, fn_5875c(0, 0, 0x30, wp));
            } else {
                fn_680cc(POOL + 23264, c64!(word));
                let text = fn_69728(0xFF);
                fn_6967c(ROUTER, 0xFF, text);
                return 0xFF;
            }
            None
        };
        if let Some((name, r)) = failed {
            let code = fn_34abc(r);
            let text = fn_69728(code);
            fn_6967c(name, code, text);
            return code;
        }
        let errors = rd64(0x9200_0000_0168_0100);
        let sn = errors & 0xFF;
        let cb = (errors >> 8) & 0xFF;
        if mode == 3 {
            fn_680cc(POOL + 23120, cb, sn);
        }
        if sn | cb == 0 {
            let code = make_diag_code(0, 152);
            let text = fn_69728(code);
            fn_6967c(ROUTER, code, text);
            code
        } else {
            let code = make_diag_code(0, 0);
            fn_64258(POOL + 23320, mode);
            code
        }
    }
}

/// 0x349dc: The link error detection test as a table entry: runs 0x344b8 with mode 1 unless bits 15:12 of the register at
/// 0x9000000014000000 are 4, when it says the test is not implemented on this platform instead (named IP34, IP45 for 8 or
/// IP35 for any other value, by two more reads) and gives that print's result.
#[unsafe(export_name = "rb_fn_349dc")]
#[unsafe(link_section = ".text.fn_349dc")]
#[inline(never)]
pub unsafe extern "C" fn run_link_error_test_unless_ip34() -> u64 {
    unsafe {
        const KIND: u64 = 0x9000_0000_1400_0000;
        if rd64(KIND) & 0xF000 != 0x4000 {
            return check_link_error_detection(1);
        }
        let platform = if rd64(KIND) & 0xF000 == 0x4000 {
            POOL + 4416
        } else if rd64(KIND) & 0xF000 == 0x8000 {
            POOL + 4424
        } else {
            POOL + 4432
        };
        fn_680cc(POOL + 4384, platform)
    }
}

/// 0x34b70: The hub send data error test (`mode` 2 skips it, 3 prints what it finds). With the link up (0x34b50) it reads the far
/// chip's identity (route 0, register 0x600000, bits 27:12: 0x3012 hub, 0x3017 router, else code 255) and flips bit 0 of the local
/// node register at 0x9200000001680018 while that chip is made to send bad data: the hub gets 0x604000 written with all ones, the
/// router the register 0x88 selected by its port count and then register 0x30 written back. The local error counts
/// (0x9200000001680120, one byte each) are then read: none gives code 152 for a hub and 205 for a router, else 0. A failed access
/// gives the code for its status, reported unless it is one of the router's first two.
#[unsafe(export_name = "rb_fn_34b70")]
#[unsafe(link_section = ".text.fn_34b70")]
#[inline(never)]
pub unsafe extern "C" fn check_send_data_error_detection(mode: u64) -> u64 {
    unsafe {
        const NAME: u64 = POOL + 23008;
        const CTRL: u64 = 0x9200_0000_0168_0018;
        const COUNTS: u64 = 0x9200_0000_0168_0120;
        if mode == 2 {
            return 0;
        }
        if fn_34b50() == 0 {
            fn_680cc(POOL + 22952);
            return 0;
        }
        let _ = rd64(COUNTS);
        let saved = rd64(CTRL);
        let mut word = c64!(0u64);
        let wp = &mut word as *mut u64 as u64;
        fn_5875c(0, 0, 0x60_0000, wp);
        let chip = (c64!(word) >> 12) & 0xFFFF;
        let mut val = c64!(0u64);
        let vp = &mut val as *mut u64 as u64;
        macro_rules! rd_val {
            () => {
                (&val as *const u64).sgi_read()
            };
        }
        macro_rules! report {
            ($code:expr) => {{
                let code: u64 = $code;
                let text = fn_69728(code);
                fn_6967c(NAME, code, text);
                code
            }};
        }
        macro_rules! step {
            ($r:expr) => {{
                let r = $r;
                if r != 0 {
                    return report!(fn_34abc(r));
                }
            }};
        }
        // The two error counts: what the test found, with `$none` the code for neither being set.
        macro_rules! verdict {
            ($text:expr, $none:expr) => {{
                let v = rd_val!();
                let (sn, cb) = (v & 0xFF, (v >> 8) & 0xFF);
                if mode == 3 {
                    fn_680cc($text, cb, sn);
                }
                if sn | cb == 0 {
                    report!(make_diag_code(0, $none))
                } else {
                    let code = make_diag_code(0, 0);
                    fn_64258(POOL + 23056, mode);
                    code
                }
            }};
        }
        if chip == 0x3012 {
            if mode == 3 {
                fn_680cc(POOL + 22984);
            }
            step!(fn_5875c(0, 0, 0x68_0120, vp));
            wr64(CTRL, saved ^ 1);
            step!(fn_58714(0, 0, 0x60_4000, !0));
            step!(fn_5875c(0, 0, 0x68_0120, vp));
            verdict!(POOL + 23032, 152)
        } else if chip == 0x3017 {
            if mode == 3 {
                fn_680cc(POOL + 23088);
            }
            let r = fn_5875c(0, 0, 0, vp);
            if r != 0 {
                return fn_34abc(r);
            }
            let ports = (rd_val!() >> 52) & 0xF;
            let next = ports + 1;
            let sel = ((next & 1) << 11) | ((next & 0xE) << 15);
            let r = fn_58714(0, 0, sel | 0x88, 0);
            if r != 0 {
                return fn_34abc(r);
            }
            wr64(CTRL, saved ^ 1);
            fn_5875c(0, 0, 0x30, vp);
            step!(fn_58714(0, 0, 0x30, rd_val!()));
            step!(fn_5875c(0, 0, sel | 8, vp));
            verdict!(POOL + 23120, 205)
        } else {
            fn_680cc(POOL + 23152, c64!(word));
            report!(0xFF)
        }
    }
}

/// 0x6280c: A diagnostic code: `group` in bits 31:16 (the 32-bit result sign-extended) or `detail`.
#[unsafe(export_name = "rb_fn_6280c")]
#[unsafe(link_section = ".text.fn_6280c")]
#[inline(never)]
pub unsafe extern "C" fn make_diag_code(group: u64, detail: u64) -> u64 {
    let hi: u64;
    // `sll`: left to itself the compiler first sign-extends `group`, one instruction over SGI's size.
    unsafe { asm!("sll {hi}, {g}, 16", hi = out(reg) hi, g = in(reg) group, options(pure, nomem, nostack)) };
    hi | detail
}

/// 0x305f4: Reports `n` failed memory test records (56 bytes from `rec`) of `node` to the stream `out` through 0x55940:
/// a banner per record, then a directory report for bit 49 of its first word and a memory report for bit 48. The first
/// negative print ends it with that result; else the closing line's.
#[unsafe(export_name = "rb_fn_305f4")]
#[unsafe(link_section = ".text.fn_305f4")]
#[inline(never)]
pub unsafe extern "C" fn report_data_mismatch(node: u64, a1: u64, a2: u64, _a3: u64, rec: u64, n: u64, out: u64) -> i64 {
    unsafe {
        macro_rules! chk {
            ($e:expr) => {{
                let r = $e;
                if r < 0 {
                    return r;
                }
            }};
        }
        // Opaque, so each text is one add off a register rather than a spilled address built before the loop.
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(pure, nomem, nostack, preserves_flags));
        let m: u64 = 0xF_FFFF_FFFF;
        let base = node << 33;
        let id = ((rd64(0x9200_0000_01E1_0000u64.wrapping_add(base).wrapping_sub(32760)) >> 43) as i16) as i64 as u64;
        let dir_reg = 0x9200_0000_01FC_0000u64.wrapping_add(base);
        let twice: u64;
        // `addu`: the compiler needs two shifts and a reload for it.
        asm!("addu {t}, {a}, {a}", t = out(reg) twice, a = in(reg) a1, options(pure, nomem, nostack));
        // The shifted word's sign is the flag: `dsll` and `bltz`, where a mask test needs a constant kept in a register.
        macro_rules! flag {
            ($w:expr, $n:literal) => {{
                let t: i64;
                asm!("dsll {t}, {w}, {n}", t = out(reg) t, w = in(reg) $w, n = const $n, options(pure, nomem, nostack));
                t < 0
            }};
        }
        let mut p = rec;
        let mut i = 0u64;
        while (n as i64) > 0 {
            chk!(fn_55940(out, pool + 18664, i));
            let mut r0 = rd64(p);
            {
                if flag!(r0, 14) {
                    let s5 = r0 & 0x7FFF;
                    fn_680cc(pool + 18492);
                    chk!(fn_55940(out, pool + 18736, id, a1, a2, (rd64(p) >> 32) & 0x7FFF, s5));
                    fn_680cc(pool - 31676);
                    chk!(fn_55940(out, pool + 18936, rd64(p + 8)));
                    let bit = rd64(dir_reg) & 1;
                    let f = lw(p + 48);
                    let v = fn_305a4(f);
                    let mut s6 = v ^ 0u64.wrapping_sub(r0 & (f >> 6) & 1);
                    s6 &= if bit != 0 { 0xFFFF_FFFF } else { 0xFFFF };
                    chk!(fn_55940(out, pool + 18960, s6));
                    fn_5573c(node, twice, a2, rd64(p + 8) ^ s6, bit);
                    r0 = rd64(p);
                }
                if flag!(r0, 15) {
                    let s5 = (r0 >> 16) & 0x7FFF;
                    fn_680cc(pool + 18492);
                    chk!(fn_55940(out, pool + 18984, id, a1, a2, (rd64(p) >> 32) & 0x7FFF, s5));
                    fn_680cc(pool - 31676);
                    let (w16, w24, w32, w40) = (rd64(p + 16), rd64(p + 24), rd64(p + 32), rd64(p + 40));
                    chk!(fn_55940(out, pool + 19176, w16, w24, w32, w40));
                    let f = lw(p + 48);
                    let v = fn_305a4(f);
                    let s6 = v ^ 0u64.wrapping_sub((r0 >> 16) & (f >> 6) & 1);
                    let s5 = if f & 0x20 != 0 { !s6 } else { s6 };
                    chk!(fn_55940(out, pool + 19224, s6 & m, s6.rotate_right(36) & m, s6.rotate_right(8) & m, s6.rotate_right(44) & m));
                    let diff = ((s6 & 0xFF) | ((s5 & 0xFF) << 8)) ^ (((w24 >> 28) & 0xFF) | ((w40 >> 20) & 0xFF00));
                    fn_55180(node, twice, a2, s6 ^ (w16 | (w24 << 36)), s5 ^ (w32 | (w40 << 36)), diff & 0xFFFF);
                }
            }
            i = i.wrapping_add(1);
            if i == n {
                break;
            }
            p += 56;
        }
        fn_55940(out, pool + 19272)
    }
}

/// 0x45578: Initializes the four 28-byte records at +784 of `rec`: the first word 0x201ff, the next four zero (in SGI's order, the zeros first).
#[unsafe(export_name = "rb_fn_45578")]
#[unsafe(link_section = ".text.fn_45578")]
#[inline(never)]
pub unsafe extern "C" fn init_four_records(rec: u64) {
    unsafe {
        wr32(rec + 872, 0);
        wr32(rec + 844, 0);
        wr32(rec + 816, 0);
        wr32(rec + 788, 0);
        wr32(rec + 884, 0);
        wr32(rec + 856, 0);
        wr32(rec + 828, 0);
        wr32(rec + 800, 0);
        wr32(rec + 880, 0);
        wr32(rec + 852, 0);
        wr32(rec + 824, 0);
        wr32(rec + 796, 0);
        wr32(rec + 876, 0);
        wr32(rec + 848, 0);
        wr32(rec + 820, 0);
        wr32(rec + 792, 0);
        wr32(rec + 868, 0x201FF);
        wr32(rec + 840, 0x201FF);
        wr32(rec + 812, 0x201FF);
        wr32(rec + 784, 0x201FF);
    }
}

/// 0x3a1ec: Pops a value and an address from `dev`'s stack with 0x3d28c, stores the value there and, when it does not
/// read back, prints "Stored <value> at <address>, but read back <read>".
#[unsafe(export_name = "rb_fn_3a1ec")]
#[unsafe(link_section = ".text.fn_3a1ec")]
#[inline(never)]
pub unsafe extern "C" fn report_readback_mismatch(dev: u64) {
    unsafe {
        let v = fn_3d28c(dev);
        let a = fn_3d28c(dev);
        wr64(a, v);
        let r = rd64(a);
        if v != r {
            fn_680cc(POOL + 3928, v, a, r);
        }
    }
}

/// 0x327c0: Pops an address from `dev`'s stack, checks it with 0x3a4c0, runs 0x32264 on it (the flag is bit 0 of the node
/// register at 0x1fc0000 of the node in bits 39:33 of the address) and prints "Sanity test passed." or "failed" by its sign.
#[unsafe(export_name = "rb_fn_327c0")]
#[unsafe(link_section = ".text.fn_327c0")]
#[inline(never)]
pub unsafe extern "C" fn print_test_result(dev: u64) {
    unsafe {
        let addr = fn_3d28c(dev);
        fn_3a4c0(dev, addr);
        let flag = rd64(0x9200_0000_01FC_0000u64 + (((addr >> 33) & 0x7F) << 33)) & 1;
        let r = fn_32264((flag != 0) as u64, addr, 1);
        fn_680cc(POOL + 6072, POOL + if r < 0 { 6096 } else { 6104 });
    }
}

/// 0x343d8: Runs the hub local link diagnostic (mode 1) unless bits 15:12 of the register at 0x9000000014000000 are 4; then
/// prints "Not implemented on <IP34, IP45 or IP35> platform" by a second and third read of it.
#[unsafe(export_name = "rb_fn_343d8")]
#[unsafe(link_section = ".text.fn_343d8")]
#[inline(never)]
pub unsafe extern "C" fn run_link_diag_unless_ip34() {
    unsafe {
        const REG: u64 = 0x9000_0000_1400_0000;
        if rd64(REG) & 0xF000 != 0x4000 {
            fn_5f798(1);
            return;
        }
        let name = if rd64(REG) & 0xF000 == 0x4000 {
            4416
        } else if rd64(REG) & 0xF000 == 0x8000 {
            4424
        } else {
            4432
        };
        fn_680cc(POOL + 4384, POOL + name);
    }
}

/// 0x439b8: Counts the error words of `node` with flags set, each read from the record `rec` when it is not 0 (words at
/// +8, +24, +40, +56 and +64) else from the node's registers: bits 63:60 of the first, bits 61:60, 57:56 and 53:52 of the
/// second, bit 63 of the third and bits 63:48 of the fourth and fifth.
#[unsafe(export_name = "rb_fn_439b8")]
#[unsafe(link_section = ".text.fn_439b8")]
#[inline(never)]
pub unsafe extern "C" fn count_node_error_flags(node: u64, rec: u64) -> u64 {
    unsafe {
        let b = node << 33;
        let w = |from_rec: u64, base: u64, off: u64| if rec != 0 { rd64(rec + from_rec) } else { rd64(base + b + off) };
        let mut n = ((w(8, g!(-32272), 16) >> 60) != 0) as u64;
        let t = w(24, g!(-32112), 16);
        n += ((t >> 60) & 3 != 0 || (t >> 56) & 3 != 0 || (t >> 52) & 3 != 0) as u64;
        n += (w(40, g!(-32272), 32) >> 63) as u64;
        n += ((w(56, g!(-32104), 64) >> 48) != 0) as u64;
        n += ((w(64, g!(-32104), 72) >> 48) != 0) as u64;
        n
    }
}

/// 0x25088: Checks a link's error counts (bits 15:8 of a router port register) for growth, with the records of `tbl` (1024 bytes
/// each). Returns 0 for mode 2. Reads the far chip's register 0 for its port count (bits 55:52), then the register of port count + 1
/// (bit 0 in bit 11, bits 3:1 in bits 17:15, plus 8) of `far` and, from `near` (the local register when 0 and the byte at +32 of
/// `rec_a` is 1), the near side's count; 64 reads of 0x100 of `far` later it reads the far count again. Growth of 6 or more on the far
/// side sets bit `ports` of the byte at +192 of `rec_b`; on the near side the same, and either marks `rec_a` (bit 25 of the word at +36
/// when its byte at +32 is 1, else bit `port` of the byte at +192) and returns a diagnostic code (206; 150 for the near side with that
/// byte 1). A failed register read gives the code for its status, after its report.
#[unsafe(export_name = "rb_fn_25088")]
#[unsafe(link_section = ".text.fn_25088")]
#[inline(never)]
pub unsafe extern "C" fn router_link_error_growth_diag(mode: u64, tbl: u64, rec_a: u64, port: u64, rec_b: u64, near: u64, far: u64) -> u64 {
    unsafe {
        let name = g!(-31608) + 23608;
        let mut res = c64!(0u64);
        let rp = &mut res as *mut u64 as u64;
        let a = tbl + (rec_a << 10);
        macro_rules! read {
            ($l:lifetime, $target:expr, $reg:expr) => {{
                let r = fn_5875c($target, 0, $reg, rp);
                if r != 0 {
                    break $l fn_34abc(r);
                }
            }};
        }
        // The register of port `p` (its bit 0 in bit 11 and bits 3:1 in bits 17:15).
        macro_rules! port_reg {
            ($p:expr) => {{
                let p = $p;
                ((p & 1) << 11) | ((p & 0xE) << 15) | 8
            }};
        }
        macro_rules! near_count {
            ($l:lifetime) => {{
                if rd8(a + 32) == 1 {
                    if near == 0 {
                        res = c64!(rd64(g!(-32496)));
                    } else {
                        read!($l, near, 0x68_0100);
                    }
                } else {
                    read!($l, near, port_reg!(port + 1));
                }
                (c64!(res) >> 8) & 0xFF
            }};
        }
        macro_rules! mark {
            ($ports:expr, $equal:expr) => {{
                let b = tbl + (rec_b << 10);
                wr8(b + 192, rd8(b + 192) | (1u32 << ($ports & 31)) as u8);
                if rd8(a + 32) == 1 {
                    wr32(a + 36, rd32(a + 36) | 0x200_0000);
                    make_diag_code(0, $equal)
                } else {
                    wr8(a + 192, rd8(a + 192) | (1u32 << (port & 31)) as u8);
                    make_diag_code(0, 206)
                }
            }};
        }
        if mode == 2 {
            return 0;
        }
        let code = 'out: {
            read!('out, far, 0);
            let ports = (c64!(res) >> 52) & 0xF;
            read!('out, far, port_reg!(ports + 1));
            let far0 = (c64!(res) >> 8) & 0xFF;
            let near0 = near_count!('out);
            for _ in 0..64 {
                read!('out, far, 0x100);
            }
            read!('out, far, port_reg!(ports + 1));
            let far1 = (c64!(res) >> 8) & 0xFF;
            if far1 >= far0 + 6 {
                break 'out mark!(ports, 206);
            }
            let near1 = near_count!('out);
            if near1 >= near0 + 6 {
                break 'out mark!(ports, 150);
            }
            fn_64258(name, mode);
            return 0;
        };
        let text = fn_69728(code);
        fn_6967c(name, code, text);
        code
    }
}

/// 0x25c90: Checks a link for new CB errors with the records of `tbl` (1024 bytes each) and prints a report. Returns 0 for
/// mode 2; reads the error count (bits 15:8 of register 0x680100) of `far` first, then of `near` (0 is this node's own
/// register, read directly); reads 0x608000 and 0x608008 of `far` 32 times between them and again reads its count. A count
/// that has grown by 6 or more on either side is reported with the count it started at, and marks the record `rec_a`
/// (bit 25 of the word at +36 when its byte at +32 is 1, else bit `port` of the byte at +192) and `rec_b` (bit 25 of the
/// word at +36); the result is a diagnostic code. A failed register read gives the code for its status, after its report.
#[unsafe(export_name = "rb_fn_25c90")]
#[unsafe(link_section = ".text.fn_25c90")]
#[inline(never)]
pub unsafe extern "C" fn link_cb_error_diag(mode: u64, tbl: u64, rec_a: u64, port: u64, rec_b: u64, near: u64, far: u64) -> u64 {
    unsafe {
        const NAME: u64 = POOL + 23384;
        let mut res = c64!(0u64);
        let rp = &mut res as *mut u64 as u64;
        let a = tbl + (rec_a << 10);
        macro_rules! read {
            ($l:lifetime, $target:expr, $reg:expr) => {{
                let r = fn_5875c($target, 0, $reg, rp);
                if r != 0 {
                    break $l (fn_34abc(r), false);
                }
            }};
        }
        // The port's register: its bit 0 + 1 in bit 11 and bits 3:1 + 1 in bits 17:15.
        macro_rules! near_count {
            ($l:lifetime) => {{
                if rd8(a + 32) == 1 {
                    if near == 0 {
                        res = c64!(rd64(0x9200_0000_0168_0100));
                    } else {
                        read!($l, near, 0x68_0100);
                    }
                } else {
                    let p = port + 1;
                    read!($l, near, ((p & 1) << 11) | ((p & 0xE) << 15) | 8);
                }
                (c64!(res) >> 8) & 0xFF
            }};
        }
        macro_rules! mark_a {
            () => {
                if rd8(a + 32) == 1 {
                    wr32(a + 36, rd32(a + 36) | 0x200_0000);
                    make_diag_code(0, 150)
                } else {
                    wr8(a + 192, rd8(a + 192) | (1u32 << (port & 31)) as u8);
                    make_diag_code(0, 206)
                }
            };
        }
        macro_rules! mark_b {
            () => {
                let b = tbl + (rec_b << 10);
                wr32(b + 36, rd32(b + 36) | 0x200_0000);
            };
        }
        if mode == 2 {
            return 0;
        }
        // One report for every way out: the code, and whether `rec_b` is marked after it.
        let (code, after) = 'out: {
            read!('out, far, 0x68_0100);
            let far0 = (c64!(res) >> 8) & 0xFF;
            let near0 = near_count!('out);
            for _ in 0..32 {
                read!('out, far, 0x60_8000);
                read!('out, far, 0x60_8008);
            }
            read!('out, far, 0x68_0100);
            let c = (c64!(res) >> 8) & 0xFF;
            if c >= far0 + 6 {
                fn_680cc(POOL + 23408, c - far0);
                fn_680cc(POOL + 23480, far0);
                break 'out (mark_a!(), true);
            }
            let near1 = near_count!('out);
            if near1 >= near0 + 6 {
                fn_680cc(POOL + 23536, near1 - near0);
                fn_680cc(POOL + 23480, near0);
                mark_b!();
                break 'out (mark_a!(), false);
            }
            fn_64258(NAME, mode);
            return 0;
        };
        let slice = fn_6b530();
        fn_62750(NAME, (rd64(0x9200_0000_0160_8008) >> 43) & 0xFFFF, slice);
        let text = fn_69728(code);
        fn_6967c(NAME, code, text);
        if after {
            mark_b!();
        }
        code
    }
}

/// The base of the register space every node's blocks sit in (bits 63:56 `0x92`).
const NODE_BASE: u64 = 0x9200_0000_0000_0000;

/// 0xfdfc: The crossbar diagnostic command: reads its options (0xfb58, `count` of them from `args`: mode, slot) with the
/// slot the local node by default, and when they parse runs the diagnostic (0x4be6c) on that node's crossbar with mode bit 6 set.
#[unsafe(export_name = "rb_fn_0fdfc")]
#[unsafe(link_section = ".text.fn_0fdfc")]
#[inline(never)]
pub unsafe extern "C" fn xbow_diagnostic_command(args: u64, count: u64) {
    unsafe {
        // SGI keeps `count` in a stack slot across the call; a volatile local does the same and saves a register.
        let keep = count;
        let mut mode = c32!(0u32);
        let mut slot = (c16!(fn_6b5d0() as i16 as u16) as i16);
        let parsed = fn_0fb58(args, core::ptr::read_volatile(&keep), &mut mode, &mut slot, core::ptr::null_mut(), core::ptr::null_mut());
        // Read before the test, as SGI's code does, so the load fills the branch's delay slot.
        let flags = crate::hw::sgi_read(&mode) | 0x40;
        if parsed != 0 {
            fn_4be6c(flags as i32 as u64, (((c16!(slot as u16) as i16) as i64 as u64) << 33).wrapping_add(NODE_BASE));
        }
    }
}

/// 0xf754: Parses the options (0xfb58) of a device diagnostic command and calls the diagnostic its kind (bits 7:4 of
/// `packed`, 4 to 9) names on the widget of the bank's bus; kind 7 is refused when the word at `args + 8` points to is zero.
#[unsafe(export_name = "rb_fn_0f754")]
#[unsafe(link_section = ".text.fn_0f754")]
#[inline(never)]
pub unsafe extern "C" fn run_device_diagnostic(args: u64, packed: u64) {
    unsafe {
        let kind = (packed >> 4) & 0xF;
        if kind == 7 && rd32(rd64(args + 8)) == 0 {
            fn_680cc(POOL + 13472);
            return;
        }
        let mut mode = c32!(0u32);
        let mut slot = (c16!(fn_6b5d0() as i16 as u16) as i16);
        let id = 0x9000_0000_1400_0000u64;
        let mut bank = c32!(3u32);
        if rd64(id) & 0xF000 != 0x8000 && rd64(id) & 0xF000 != 0x4000 && fn_68ba0(fn_6b5d0()) == 0 && fn_2c7c0((c16!(slot as u16) as i16) as i64 as u64) != 0 {
            bank = c32!(5);
        }
        let mut cpu = c32!(if fn_68ba0(fn_6b5d0()) == 0 { 4u32 } else { 1 });
        if fn_0fb58(args, packed & 0xF, &mut mode, &mut slot, &mut bank, &mut cpu) == 0 {
            return;
        }
        if kind != 7 && kind != 8 && c32!(mode) == 4 {
            mode = c32!(3);
        }
        mode = c32!(c32!(mode) | 0x40);
        if !(4..=9).contains(&kind) {
            return;
        }
        let low = ((fn_0f640(114, c32!(bank) as i32 as u64) as u64) << 32) >> 8;
        let address = (((c16!(slot as u16) as i16) as i64 as u64) << 33).wrapping_add(low).wrapping_add(NODE_BASE);
        let target = match kind {
            4 => crate::code_at!(0x2B9FC, fn_2b9fc),
            5 => crate::code_at!(0x4247C, fn_4247c),
            6 => crate::code_at!(0x4CA98, fn_4ca98),
            7 => crate::code_at!(0x46FA0, fn_46fa0),
            8 => crate::code_at!(0x2B0D4, fn_2b0d4),
            _ => crate::code_at!(0xC540, fn_0c540),
        };
        // The callees' third and fourth arguments are whatever SGI's code left in those registers.
        let (x2, x3) = match kind {
            5 | 6 => (NODE_BASE, low),
            9 => (c32!(cpu) as i32 as u64, 0),
            _ => (c32!(cpu) as i32 as u64, NODE_BASE),
        };
        let call: unsafe extern "C" fn(u64, u64, u64, u64) = core::mem::transmute(target);
        call(c32!(mode) as i32 as u64, address, x2, x3);
    }
}

/// The exception guard's context: 13 register words, the previous guard and the address of the access in flight.
type Catch = [u64; 15];
const SAVED: usize = 13;

/// 0x32264: Tests the directory word and then the memory word of `addr`'s node. The directory word is written 0 and
/// then all ones (64 bits when `wide` is set, else the low 32) and read back each time, a fault being reported with the
/// Cause register, and the memory word at `addr` is written 0 and then all ones and read back. Each stuck bit prints
/// the actual and expected values and the failure; `verbose` adds progress lines. Returns -1 on any failure, else 0.
#[unsafe(export_name = "rb_fn_32264")]
#[unsafe(link_section = ".text.fn_32264")]
#[inline(never)]
pub unsafe extern "C" fn test_directory_and_memory_bits(wide: u64, addr: u64, verbose: u64) -> i64 {
    unsafe {
        const DIR: u64 = 0x9000_0001_C000_0000;
        let node = (addr >> 33) & 0x7F;
        let mut words = MaybeUninit::<[u64; 12]>::uninit();
        let wp = words.as_mut_ptr() as u64;
        let mut result = 0i64;
        if verbose != 0 {
            fn_680cc(POOL + 19432);
        }
        fn_55b34(node, 0);
        fn_55b34(node, wp);
        if fn_439b8(node, wp) != 0 {
            fn_680cc(POOL + 19472);
            fn_313dc(node, wp);
            result = -1;
        }
        if verbose != 0 {
            fn_680cc(POOL + 19512);
        }
        let mut c = MaybeUninit::<Catch>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            fn_680cc(POOL + 19544, node);
            let cause = fn_03c40(13);
            let mut text = MaybeUninit::<[u8; 80]>::uninit();
            fn_31264(cause, text.as_mut_ptr() as u64);
            fn_680cc(POOL + 19608, cause, text.as_mut_ptr() as u64);
            fn_6967c(POOL_LOW + 26728, 44, POOL + 19632);
            fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
            return -1;
        }
        let x = addr >> 3;
        let node_bits = addr & (0x7F << 33);
        let first = DIR | node_bits | (x & 0x3FFF_FFF0);
        let mask = if wide != 0 { !0 } else { 0xFFFF_FFFF };
        wr64(first, 0);
        let v = rd64(first) & mask;
        if v != 0 {
            fn_680cc(POOL + 19656, v, 0);
            fn_6967c(POOL_LOW + 26728, 44, POOL + 19712);
            result = -1;
        }
        wr64(first, mask);
        let v = rd64(first) & mask;
        if v != mask {
            fn_680cc(POOL + 19728, v);
            fn_6967c(POOL_LOW + 26728, 44, POOL + 19784);
            result = -1;
        }
        let second = (DIR | 0x408) | node_bits | (x & 0x3FFF_F800) | (x & 0x30);
        wr64(first, 0);
        wr64(second, 0);
        if verbose != 0 {
            fn_680cc(POOL + 19800);
        }
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        if fn_6b934(cp as u64, cp.add(SAVED) as u64) != 0 {
            let mut rec = MaybeUninit::<[u64; 14]>::uninit();
            let rp = rec.as_mut_ptr().cast::<u64>();
            wr64(0x9200_0000_0100_0020, 0x1111_1111);
            rp.add(1).sgi_write(0);
            rp.sgi_write(addr);
            fn_55b34(node, rp.add(5) as u64);
            fn_30f0c(rp as u64, 1, 1);
            fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
            return -1;
        }
        wr64(addr, 0xDAED_BAEF_DAED_BAEF);
        fn_55b34(node, 0);
        wr64(addr, 0);
        result |= fn_30e80(addr, 0);
        let v = rd64(addr);
        result |= fn_30df8(addr);
        if v != 0 {
            fn_680cc(POOL + 19824, v, 0);
            fn_6967c(POOL_LOW + 26776, 43, POOL + 19712);
            result = -1;
        }
        wr64(addr, !0);
        result |= fn_30e80(addr, 0);
        let v = rd64(addr);
        result |= fn_30df8(addr);
        if v != !0 {
            fn_680cc(POOL + 19880, v, !0u64);
            fn_6967c(POOL_LOW + 26776, 43, POOL + 19784);
            result = -1;
        }
        fn_55b34(node, 0);
        fn_6b99c(crate::hw::sgi_read(cp.add(SAVED)));
        result
    }
}

/// 0x454f4: Sets up the four serial ports' DMA at `regs`: ring base words from `ring` (the second 4096 on, bit 31 set), each
/// port's control word to 0x100201ff and timer word to 0xfff, and the interrupt words to all ones. `rec` takes bits 47:31
/// of `ring` and the low nibble of the doubleword the PROM's pointer names at +0x84.
#[unsafe(export_name = "rb_fn_454f4")]
#[unsafe(link_section = ".text.fn_454f4")]
#[inline(never)]
pub unsafe extern "C" fn init_serial_dma_rings(regs: u64, rec: u64, ring: u64) {
    unsafe {
        let chip = rd64(g!(-32064)) & 0xF;
        wr32(rec + 0x84, (((ring >> 31) & 0x1_FFFF) | (chip << 20)) as u32);
        let flag = 0x8000_0000u64;
        wr32(regs + 0x300, (flag | ring) as u32);
        wr32(regs + 0x308, (flag | (ring + 4096)) as u32);
        wr32(regs + 0x378, 0xFFF);
        wr32(regs + 0x35C, 0xFFF);
        wr32(regs + 0x340, 0xFFF);
        wr32(regs + 0x324, 0xFFF);
        wr32(regs + 0x364, 0x1002_01FF);
        wr32(regs + 0x348, 0x1002_01FF);
        wr32(regs + 0x32C, 0x1002_01FF);
        wr32(regs + 0x310, 0x1002_01FF);
        wr32(regs + 8, !0);
        wr32(regs + 0x18, !0);
    }
}

/// 0x455d4: Resets the four serial ports at `regs`: stores 0x80000000 in the control word of each (+0x310, +0x32c,
/// +0x348, +0x364), waits 2 microseconds (0x6b79c) and stores 1 in each.
#[unsafe(export_name = "rb_fn_455d4")]
#[unsafe(link_section = ".text.fn_455d4")]
#[inline(never)]
pub unsafe extern "C" fn pulse_serial_port_resets(regs: u64) {
    unsafe {
        wr32(regs + 0x310, 0x8000_0000);
        wr32(regs + 0x32C, 0x8000_0000);
        wr32(regs + 0x348, 0x8000_0000);
        wr32(regs + 0x364, 0x8000_0000);
        fn_6b79c(2);
        wr32(regs + 0x310, 1);
        wr32(regs + 0x32C, 1);
        wr32(regs + 0x348, 1);
        wr32(regs + 0x364, 1);
    }
}

/// 0x456a0: Takes `size` bytes from the local node's heap, whose next free offset is the doubleword at +128 of the
/// record the PROM's pointer names. Returns the address (offset, local node in bits 39:33 and the 0xa8 uncached
/// window), or 0 after a report when the offset is below the heap's start or when the heap would pass its end.
#[unsafe(export_name = "rb_fn_456a0")]
#[unsafe(link_section = ".text.fn_456a0")]
#[inline(never)]
pub unsafe extern "C" fn alloc_local_heap(size: u64) -> u64 {
    unsafe {
        let heap = g!(-29000);
        let start = g!(-32056);
        let next = rd64(heap + 128);
        if next < start {
            fn_680cc(g!(-29016) + 896, next);
            return 0;
        }
        let end = next + size;
        if g!(-32520) < end {
            return 0;
        }
        wr64(heap + 128, end);
        let node = fn_6b5d0();
        (next & 0xFF_FFFF_FFFF) | (node << 33) | 0xA800_0000_0000_0000
    }
}

/// 0x62750: When the first three characters of the test name `name` (14 of them copied) are "hub", prints that the
/// test failed on the nodeboard in module `id` (its low 16 bits) run by the CPU `slice` (its low 32).
#[unsafe(export_name = "rb_fn_62750")]
#[unsafe(link_section = ".text.fn_62750")]
#[inline(never)]
pub unsafe extern "C" fn report_hub_test_failure(name: u64, id: u64, slice: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 16]>::uninit();
        let bp = buf.as_mut_ptr() as u64;
        fn_45208(bp, name, 14);
        wr8(bp + 14, 0);
        if fn_41fb8(bp, POOL + 32336, 3) == 0 {
            fn_680cc(POOL + 32344, bp, id as i16 as i64 as u64, slice as i32 as i64 as u64);
        }
    }
}

/// 0x6967c: Prints that the test `name` failed with `text`, then a result line of the name cut to 14 characters, `code`
/// and the text cut to 26.
#[unsafe(export_name = "rb_fn_6967c")]
#[unsafe(link_section = ".text.fn_6967c")]
#[inline(never)]
pub unsafe extern "C" fn report_test_failure(name: u64, code: u64, text: u64) {
    unsafe {
        let mut short_name = MaybeUninit::<[u8; 16]>::uninit();
        let mut short_text = MaybeUninit::<[u8; 32]>::uninit();
        // Kept in memory across the calls, as SGI's does: a third saved register would not fit its size.
        let keep = code;
        fn_45208(short_name.as_mut_ptr() as u64, name, 14);
        wr8(short_name.as_mut_ptr() as u64 + 14, 0);
        fn_45208(short_text.as_mut_ptr() as u64, text, 26);
        wr8(short_text.as_mut_ptr() as u64 + 26, 0);
        fn_680cc(POOL + 32264, name, text);
        fn_680cc(POOL + 32280, short_name.as_mut_ptr() as u64, core::ptr::read_volatile(&keep), short_text.as_mut_ptr() as u64);
    }
}

/// 0x34abc: The diagnostic code for a status (its low 32 bits) from 0 to -9, built through 0x6280c with no group: 0 for 0, 202 for -1, 201 for -2
/// and -3, 150 for -4 and -5, 203 for -6, 200 for -7 and -9, 204 for -8, and 151 for any other status.
/// Overflow code: 32 bytes over SGI's, which jumps into the cases at 0x34b18 where Rust has no form for a jump table; the cases
/// and their end (0x34b04) stay in place.
#[unsafe(export_name = "rb_fn_34abc")]
#[unsafe(link_section = ".text.ovf.fn_34abc")]
#[inline(never)]
pub unsafe extern "C" fn diag_code_for_status(status: i32) -> u64 {
    // The codes for the statuses -9 to -2, one byte each from the low end (a table in memory has no place in the image).
    const CODES: u64 = 0xC9_C9_96_96_CB_C8_CC_C8;
    let index = status.wrapping_add(9) as u32 as u64;
    let code = if index < 8 {
        (CODES >> (index * 8)) & 0xFF
    } else if index == 8 {
        202
    } else if index == 9 {
        0
    } else {
        151
    };
    unsafe { fn_6280c(0, code) }
}

/// 0x34b04: The end of SGI's 0x34abc, which the seven status cases from 0x34b18 branch into with the code in `$a1` and 0x34abc's
/// frame (the return address at 0): reports the code through 0x6280c and returns from that frame. Not a routine to call.
#[unsafe(export_name = "rb_fn_34b04")]
#[unsafe(link_section = ".text.fn_34b04")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_rejoin() {
    naked_asm!(
        ".set noreorder",
        "jal fn_6280c",
        "move $a0, $zero",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
}
