//! The diagnostics subsystem (see subsystems.tsv): the test pattern and diagnostic code helpers and the memory test reports.
//! Scenarios are in tools/ip27prom-diff/scenarios_ip35_diag1.py and scenarios_ip35_diag_r5.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr32, wr64, wr8};

#[inline(always)]
unsafe fn lw(a: u64) -> u64 {
    unsafe { rd32(a) as i32 as i64 as u64 }
}

/// The address of a word of the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_305a4(sel: u64) -> u64;
    fn fn_55180(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64);
    fn fn_5573c(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64);
    fn fn_55940(out: u64, fmt: u64, ...) -> i64;
    fn fn_30cd4(a: u64, b: u64, c: u64) -> i64;
    fn fn_313dc(node: u64, flag: u64);
    fn fn_3d28c(rec: u64) -> u64;
    fn fn_439b8(node: u64, flag: u64) -> u64;
    fn fn_55b34(node: u64, flag: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_3a4c0(dev: u64, addr: u64);
    fn fn_32264(flag: u64, addr: u64, one: u64) -> i64;
    fn fn_5f798(mode: u64) -> u64;
    fn fn_5875c(target: u64, a1: u64, reg: u64, out: u64) -> i64;
    fn fn_34abc(status: i64) -> u64;
    fn fn_6b530() -> u64;
    fn fn_62750(name: u64, id: u64, slice: u64);
    fn fn_69728(code: u64) -> u64;
    fn fn_6967c(name: u64, code: u64, text: u64);
    fn fn_64258(name: u64, mode: u64) -> u64;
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
        p.write_volatile(addr);
        p.add(1).write_volatile(value);
        let node = (addr >> 33) & 0x7F;
        if fn_439b8(node, 0) == 0 {
            return 0;
        }
        fn_680cc(POOL + 19368, p.add(1).read_volatile(), p.read_volatile());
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
        let mut res = 0u64;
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
                        res = rd64(0x9200_0000_0168_0100);
                    } else {
                        read!($l, near, 0x68_0100);
                    }
                } else {
                    let p = port + 1;
                    read!($l, near, ((p & 1) << 11) | ((p & 0xE) << 15) | 8);
                }
                (res >> 8) & 0xFF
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
            let far0 = (res >> 8) & 0xFF;
            let near0 = near_count!('out);
            for _ in 0..32 {
                read!('out, far, 0x60_8000);
                read!('out, far, 0x60_8008);
            }
            read!('out, far, 0x68_0100);
            let c = (res >> 8) & 0xFF;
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
