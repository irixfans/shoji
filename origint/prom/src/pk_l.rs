//! Work package l (flash 0x55590-0x57e78): string helpers, console printf and choice, IOC3 UART and
//! xtalk set-up, Hub error and network-interface init. Spec: docs/research/specs/spec-ip27prom-l.md.

use core::arch::asm;
use core::ffi::VaList;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, wr32, wr64};

/// The 64-bit entry at `$off` in SGI's gp-relative flash table (no side effect). SGI loads every
/// register address and string base this way; so do we, to stay near its sizes.
macro_rules! slot {
    ($off:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack)) };
        v
    }};
}

// Table entries and what each holds in the 6.156 image. LOCAL is the node-local Hub window
// 0x9200_0000_0100_0000; the offsets after it are from that base.
const S_POOL_A: i64 = -31024; // flash 0x5dfe8, base of the strings fn_56a24 prints
const S_POOL_B: i64 = -31000; // flash 0x65fe8, base of the strings fn_57a7c and fn_5714c print
const S_CONSOLES: i64 = -30984; // flash 0x74cc8: console descriptors, stride 72 from +24
const S_PRINTF_DEV: i64 = -30976; // flash 0x32740: output descriptor console_printf prints through
const S_POOL_C: i64 = -30968; // flash 0x6dfe8, base of the strings fn_56ad0 and fn_56b9c print
const S_IIO_SCRATCH0: i64 = -30920; // LOCAL + 0x400150
const S_PI_490: i64 = -30896; // LOCAL + 0x490
const S_IO_C00000: i64 = -30888; // 0x9200_0000_01c0_0000: Hub window base, nasid in bits 39:32
const S_MACHINE_TYPE: i64 = -30880; // 0x9000_0000_1000_0090: non-zero on an Origin 200
const S_WIDGET8_SMALL: i64 = -30200; // 0x9200_0000_0800_0000: widget 8 window, nasid 0
const S_REMOTE_HUB: i64 = -30856; // 0x9200_0000_0180_0000: a node's Hub window, nasid 0
const S_HUB_BASE: i64 = -30576; // LOCAL
const S_NI_STATUS: i64 = -30624; // LOCAL + 0x600000 NI_STATUS_REV_ID
const S_NI_PORT_ERROR: i64 = -30632; // LOCAL + 0x608008
const S_NI_PORT_ERROR_CLR: i64 = -30336; // LOCAL + 0x608088, read to clear
const S_NI_PORT_PARMS: i64 = -30176; // LOCAL + 0x608000
const S_NI_PROTECTION: i64 = -29688; // LOCAL + 0x600010
const S_NI_REG_18: i64 = -29672; // LOCAL + 0x600018
const S_NI_REG_18_VALUE: i64 = -29680; // 0x03ff_ffe0_00f0_0f0 style constant stored to NI_REG_18
const S_NI_DIAG_PARMS: i64 = -30328; // LOCAL + 0x600110
const S_NI_VECTOR: i64 = -30560; // LOCAL + 0x600208
const S_NI_VECTOR_DATA: i64 = -30536; // LOCAL + 0x600210
const S_NI_VECTOR_STATUS: i64 = -30520; // LOCAL + 0x600300
const S_NI_RETURN_VECTOR: i64 = -30552; // LOCAL + 0x600308
const S_NI_VECTOR_READ_DATA: i64 = -30544; // LOCAL + 0x600310
const S_NI_IO_PROTECT: i64 = -29664; // LOCAL + 0x600400
const S_NI_AGE0: i64 = -29656; // LOCAL + 0x600500, then +8 each to 0x600538
const S_NI_AGE1: i64 = -29648;
const S_NI_AGE2: i64 = -29640;
const S_NI_AGE3: i64 = -29632;
const S_NI_AGE4: i64 = -29624;
const S_NI_AGE5: i64 = -29616;
const S_NI_AGE6: i64 = -29608;
const S_NI_AGE7: i64 = -29600;
const S_PI_CPU_PRESENT_A: i64 = -30032; // LOCAL + 0x40
const S_PI_CPU_PRESENT_B: i64 = -30016; // LOCAL + 0x48
const S_PI_ERR_INT_PEND: i64 = -29880; // LOCAL + 0x400
const S_PI_408: i64 = -29568; // LOCAL + 0x408
const S_PI_410: i64 = -29560; // LOCAL + 0x410
const S_PI_ERR_STATUS1_A_RCLR: i64 = -29552; // LOCAL + 0x448
const S_PI_ERR_STATUS1_B_RCLR: i64 = -29544; // LOCAL + 0x468
const S_PI_4A8: i64 = -29584; // LOCAL + 0x4a8
const S_PI_4B0: i64 = -29576; // LOCAL + 0x4b0
const S_PI_4B8: i64 = -29592; // LOCAL + 0x4b8
const S_MD_DIR_ERROR_CLR: i64 = -29536; // LOCAL + 0x200058
const S_MD_MEM_ERROR_CLR: i64 = -29528; // LOCAL + 0x200078
const S_MD_MISC_ERROR_CLR: i64 = -29520; // LOCAL + 0x200088
const S_MD_PROTOCOL_ERROR_CLR: i64 = -29512; // LOCAL + 0x200068
const S_IIO_IECLR: i64 = -29504; // LOCAL + 0x4001f8
const S_MD_PERF_CNT0: i64 = -29824; // LOCAL + 0x210010
const S_MD_PERF_CNT2: i64 = -29440; // LOCAL + 0x210020
const S_MD_PERF_CNT3: i64 = -29432; // LOCAL + 0x210028
const S_MD_PERF_CNT4: i64 = -29424; // LOCAL + 0x210030
const S_MD_PERF_CNT5: i64 = -29416; // LOCAL + 0x210038
const S_RAM_104400: i64 = -29800; // 0xa800_0000_0010_4400, PROM statics in RAM
const S_RAM_104408: i64 = -29496;
const S_RAM_104458: i64 = -29488;
const S_RAM_1044A8: i64 = -29480;
const S_RAM_104568: i64 = -29472;
const S_RAM_104588: i64 = -29464;

const IIO_ILCSR: u64 = 0x40_0128; // I/O interface link control: bit 10 link enable, bit 13 ready
const IO_SPACE: u64 = 0x9200_0000_0000_0000; // uncached I/O space, nasid in bits 39:32

/// A byte read through the aligned word that holds it, which is how SGI's string code reads.
#[inline(always)]
unsafe fn byte_via_word(p: u64) -> u8 {
    let w = unsafe { rd32(p & !3) } as i32;
    ((w << ((p & 3) * 8)) >> 24) as u8
}

unsafe extern "C" {
    fn fn_05ef8();
    fn fn_05f40(a0: u64);
    fn fn_03f74(a0: u64);
    fn fn_03f80() -> u64;
    fn fn_03fe0(a0: u64);
    fn fn_26310(dev: u64, a1: u64, fmt: *const u8, ap: VaList<'_>) -> u64;
    fn fn_26bf0(fmt: *const u8, ap: VaList<'_>) -> u64;
    fn fn_26c1c(a0: u64, a1: u64) -> u64;
    fn fn_26d3c(a0: u64) -> u64;
    fn fn_26d78(a0: u64);
    fn fn_37c68(base: u64, ctx: u64, flags: u64, a2: u64, a4: u64);
    fn fn_37df0(a0: u64);
    fn fn_37e30() -> u64;
    fn fn_3bc04(a0: u64, a1: u64);
    fn fn_43e80(a0: u64, a1: u64);
    fn fn_43fbc(a0: u64, a1: u64);
    fn fn_4421c(a0: u64, a1: u64);
    fn fn_443d0(a0: u64, a1: *mut u16, a2: *mut u32);
    fn fn_444b0(a0: u64, a1: u64) -> u64;
    fn fn_45334(a0: u64, a1: u64) -> u64;
    fn fn_45350(a0: u64);
    fn fn_45390(a0: u64);
    fn fn_453d0(a0: u64, a1: u64);
    fn fn_45424(a0: u64) -> u64;
    fn fn_45440(a0: u64, a1: u64);
    fn fn_45494(a0: u64) -> u64;
    fn fn_451ec(a0: u64, a1: u64) -> u64;
    fn fn_454fc(a0: u64);
    fn fn_4553c(a0: u64);
    fn fn_53a70(a0: u64, a1: u64);
    fn fn_53b14(a0: u64, a1: u64);
    fn fn_53c2c(a0: u64, a1: u64);
    fn fn_53d30(a0: u64, a1: u64);
    fn fn_53e3c() -> u64;
    fn fn_53f34(a0: u64, a1: *mut u8, a2: u64, a3: u64) -> i64;
    fn fn_5399c(a0: u64, a1: u64);
    fn fn_541c0(a0: u64, a1: u64) -> i64;
    fn fn_5485c(a0: u64) -> u64;
    fn fn_549b8() -> u64;
    fn fn_580e8(a0: u64);
    fn fn_581b4(a0: u64, a1: u64);
    fn fn_585a8() -> u64;
    fn fn_5862c();
    fn fn_58b30(a0: u64) -> u64;
    fn fn_5aa30() -> u64;
    fn fn_5ab14(a0: u64);
    fn fn_5ac1c() -> u64;
    fn fn_5aee4(buf: *mut u64, saved: *mut u64) -> u64;
    fn fn_5af4c(a0: u64);
}

/// 0x55590: decimal string to int, with an optional leading '-'. SGI accumulates negatively and
/// negates at the end for a positive number.
#[unsafe(export_name = "rb_fn_55590")]
#[unsafe(link_section = ".text.fn_55590")]
#[inline(never)]
pub unsafe extern "C" fn parse_decimal(s: u64) -> i32 {
    unsafe {
        let mut p = s;
        let mut c = byte_via_word(p);
        let mut neg = false;
        if c == b'-' {
            p += 1;
            c = byte_via_word(p);
            neg = true;
        }
        let mut acc: i32 = 0;
        while c.is_ascii_digit() {
            p += 1;
            let d = (c - b'0') as i32;
            c = byte_via_word(p);
            acc = acc.wrapping_mul(10).wrapping_sub(d);
        }
        if neg { acc } else { acc.wrapping_neg() }
    }
}

/// 0x5566c: address of the first byte equal to `c` in the string, or 0 at the terminator.
#[unsafe(export_name = "rb_fn_5566c")]
#[unsafe(link_section = ".text.fn_5566c")]
#[inline(never)]
pub unsafe extern "C" fn find_char(s: u64, c: u64) -> u64 {
    unsafe {
        let mut p = s;
        loop {
            let b = byte_via_word(p);
            if b == 0 {
                return 0;
            }
            if b as u64 == c {
                return p;
            }
            p += 1;
        }
    }
}

/// 0x556d8: clears bit `n` of MD_PERF_CNT0, between the PROM's interrupt-mask enter and leave calls.
#[unsafe(export_name = "rb_fn_556d8")]
#[unsafe(link_section = ".text.fn_556d8")]
#[inline(never)]
pub unsafe extern "C" fn clear_perf_cnt0_bit(n: u64) {
    unsafe {
        fn_05f40(n);
        let reg = slot!(S_MD_PERF_CNT0);
        let keep: u64;
        asm!("li {m}, 1", "dsllv {m}, {m}, {n}", "nor {m}, {m}, $zero", m = out(reg) keep, n = in(reg) n, options(pure, nomem, nostack));
        wr64(reg, rd64(reg) & keep);
        fn_05ef8();
    }
}

/// 0x56610: printf to the console the processor's state selects (the default descriptor, or the
/// second or fourth when the $f0 flags and the IIO scratch bit say so), restoring the old one.
#[unsafe(export_name = "rb_fn_56610")]
#[unsafe(link_section = ".text.ovf.fn_56610")]
#[inline(never)]
pub unsafe extern "C" fn console_printf_locked(fmt: *const u8, args: ...) -> i32 {
    unsafe {
        let saved = fn_58b30(0);
        let base = slot!(S_CONSOLES);
        let mut dev = base + 24;
        if fn_03f80() & 0x80 != 0 {
            if fn_5aa30() != 0 {
                dev = base + 96;
            } else if rd64(slot!(S_IIO_SCRATCH0)) & (1 << 32) != 0 {
                dev = base + 240;
            }
        }
        fn_58b30(dev);
        fn_26bf0(fmt, args);
        fn_58b30(saved);
        0
    }
}

/// 0x569a8: low nibble of fn_549b8's result.
#[unsafe(export_name = "rb_fn_569a8")]
#[unsafe(link_section = ".text.fn_569a8")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn slot_nibble() -> u64 {
    unsafe { fn_549b8() & 0xf }
}

/// 0x56a24: sets the IOC3 SIO control register for the console UART, then the baud rate. `ctx`:
/// IOC3 handle +0, register base +16, baud (16 bits) +24.
#[unsafe(export_name = "rb_fn_56a24")]
#[unsafe(link_section = ".text.fn_56a24")]
#[inline(never)]
pub unsafe extern "C" fn ioc3_uart_setup(ctx: u64) -> u64 {
    unsafe {
        fn_03fe0(rd64(ctx));
        let baud = rd16(ctx + 24) as i16 as i64 as u64;
        let regs = rd64(ctx + 16);
        let pool = slot!(S_POOL_A);
        console_printf_locked((pool + 31544) as *const u8, regs + 40);
        fn_26d78(ctx);
        wr32(rd64(ctx + 16) + 40, 0x2_2e5e);
        console_printf_locked((slot!(S_POOL_A) + 31576) as *const u8, rd32(rd64(ctx + 16) + 40));
        wr32(rd64(ctx + 16) + 60, 0);
        wr32(rd64(ctx + 16) + 52, 0x30_00c0);
        let rate = if fn_26d3c(baud) != 0 { baud } else { 9600 };
        fn_26c1c(rd64(ctx), rate)
    }
}

/// 0x56ad0: attaches the console UART on this node's Hub I/O link. Clears the context, checks the
/// link is enabled and ready, has fn_37c68 fill in the UART base at `ctx[0]` and returns 0 if it did.
#[unsafe(export_name = "rb_fn_56ad0")]
#[unsafe(link_section = ".text.fn_56ad0")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn uart_attach(ctx: u64, flags: u64, a2: u64, _a3: u64, a4: u64) -> i32 {
    unsafe {
        wr64(ctx + 40, 0);
        wr32(ctx + 28, 0);
        wr64(ctx, 0);
        let base = (fn_5ac1c() << 32).wrapping_add(slot!(S_REMOTE_HUB));
        let ilcsr = rd64(base + IIO_ILCSR);
        if (ilcsr >> 12) & 2 == 0 || ((ilcsr << 53) as i64) >= 0 {
            return -1;
        }
        fn_37c68(base, ctx, flags, a2, a4);
        if flags & 1 != 0 {
            console_printf((slot!(S_POOL_C) + 19472) as *const u8, rd64(ctx));
        }
        if rd64(ctx) == 0 { -1 } else { 0 }
    }
}

/// 0x56b9c: probes the widget at a node's I/O space and sets it up (Bridge/XBridge or xbow-class).
/// Returns -1 on a down Hub link or a caught bus error (setjmp-style fn_5aee4/fn_5af4c), else 0.
#[unsafe(export_name = "rb_fn_56b9c")]
#[unsafe(link_section = ".text.fn_56b9c")]
#[inline(never)]
pub unsafe extern "C" fn xtalk_probe_widget(nasid: u64, con: u64, probe_only: u64) -> i32 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved: u64 = 0;
        if fn_5aee4(buf.as_mut_ptr().cast(), &mut saved) != 0 {
            let slot_no = fn_5485c(nasid);
            console_printf((slot!(S_POOL_C) + 26424) as *const u8, nasid, slot_no & 0xf);
            fn_5af4c(saved);
            return -1;
        }
        let hub = (nasid << 32).wrapping_add(slot!(S_REMOTE_HUB));
        let ilcsr = rd64(hub + IIO_ILCSR);
        if (ilcsr >> 12) & 2 == 0 || ((ilcsr << 53) as i64) >= 0 {
            fn_5af4c(saved);
            return -1;
        }
        let io = IO_SPACE + (((hub >> 32) & 0xff) << 32);
        let part = (rd32(io + 4) >> 12) & 0xffff;
        if part == 0xc002 || part == 0xd002 {
            let w = (((hub >> 32) & 0xff) << 32).wrapping_add(slot!(S_WIDGET8_SMALL));
            if fn_444b0(con, w) != 0 {
                let mut a: u16 = 0;
                let mut b: u32 = 0;
                fn_443d0(w, &mut a, &mut b);
                console_printf((slot!(S_POOL_C) + 19616) as *const u8, a as i16 as i64, b as i32 as i64);
            }
            fn_4421c(w, con);
            let r = rd32(w + 36) as i32 as i64 as u64;
            wr32(w + 36, ((r & !0xf000) | 0x4000) as u32);
        } else if part == 0 || part == 0xd000 || part == 0xd100 {
            fn_43fbc(io, con);
            if probe_only != 0 {
                fn_43e80(io, con);
            }
        }
        fn_5af4c(saved);
        0
    }
}

// Off: with the I/O-interface helpers rebuilt (package j) this function makes the PROM take a bus error
// it should catch (the integrated image stops before the banner); SGI's bytes run instead.
#[cfg(feature = "wip-56d68")]
/// 0x56d68: brings up the network link of the node an address belongs to. Returns 0 when the node
/// has no link to bring up or none is found, else fn_451ec's result.
#[unsafe(export_name = "rb_fn_56d68")]
#[unsafe(link_section = ".text.fn_56d68")]
#[inline(never)]
pub unsafe extern "C" fn node_link_bringup(addr: u64) -> u64 {
    unsafe {
        let n = (addr >> 32) & 0xff;
        fn_4553c(n);
        fn_454fc(n);
        if fn_45494(n) == 0 {
            return 0;
        }
        let w = (n << 32).wrapping_add(slot!(S_IO_C00000));
        wr64(w + 504, 0xf_ffff);
        let v = rd64(w + 920);
        wr64(w + 920, (v & !0x7f00) | 0x2800);
        fn_45440(n, 0);
        let v = fn_45424(n);
        fn_453d0(n, v);
        fn_45390(n);
        if rd32(slot!(S_MACHINE_TYPE)) == 0 {
            fn_45350(0x4c_4b40);
        }
        let r = fn_45334(n, 0);
        if r == !0 {
            return 0;
        }
        fn_451ec(n, r)
    }
}

/// 0x5706c: resets the node's network-interface registers (protection, vector, age and I/O
/// protect registers) and sets the port parameters for the chip revision NI_STATUS reports.
#[unsafe(export_name = "rb_fn_5706c")]
#[unsafe(link_section = ".text.fn_5706c")]
#[inline(never)]
pub unsafe extern "C" fn ni_reset_state() {
    unsafe {
        let status = slot!(S_NI_STATUS);
        wr64(status, 0x2_0000);
        wr64(slot!(S_NI_PROTECTION), 1);
        wr64(slot!(S_NI_REG_18), slot!(S_NI_REG_18_VALUE));
        wr64(slot!(S_NI_DIAG_PARMS), 0);
        wr64(slot!(S_NI_VECTOR), 0);
        wr64(slot!(S_NI_VECTOR_DATA), 0);
        wr64(slot!(S_NI_VECTOR_STATUS), 0);
        wr64(slot!(S_NI_RETURN_VECTOR), 0);
        wr64(slot!(S_NI_VECTOR_READ_DATA), 0);
        wr64(slot!(S_NI_IO_PROTECT), !0);
        wr64(slot!(S_NI_AGE0), 0);
        wr64(slot!(S_NI_AGE1), 0);
        wr64(slot!(S_NI_AGE2), 0);
        wr64(slot!(S_NI_AGE3), 0);
        wr64(slot!(S_NI_AGE4), 0);
        wr64(slot!(S_NI_AGE5), 0);
        wr64(slot!(S_NI_AGE6), 0);
        wr64(slot!(S_NI_AGE7), 0);
        let rev = (rd64(status) >> 4) & 0xf;
        wr64(slot!(S_NI_PORT_PARMS), if rev == 2 { 2032 } else { 7152 });
        wr64(slot!(S_NI_PORT_ERROR), 0);
        let _ = rd64(slot!(S_NI_PORT_ERROR_CLR));
    }
}

/// 0x5714c: programs the PI error and arbitration registers (0x490, 0x4b8, NACK counters, and with
/// `a1` the spool compare words). Does nothing when `a2` is zero.
#[unsafe(export_name = "rb_fn_5714c")]
#[unsafe(link_section = ".text.ovf.fn_5714c")]
#[inline(never)]
pub unsafe extern "C" fn pi_error_setup(a0: u64, a1: u64, a2: u64) {
    unsafe {
        if a2 == 0 {
            return;
        }
        let ctl = slot!(S_PI_490);
        wr64(ctl, a0 & !0x10);
        if a0 & 0x10 != 0
            && rd64(slot!(S_PI_CPU_PRESENT_A)) != 0
            && rd64(slot!(S_PI_CPU_PRESENT_B)) != 0
        {
            wr64(ctl, rd64(ctl) | 0x10);
        }
        wr64(slot!(S_PI_4B8), 0xf_ffff);
        let rev = (rd64(slot!(S_NI_STATUS)) >> 4) & 0xf;
        if rev == 2 {
            console_printf((slot!(S_POOL_B) + 18768) as *const u8);
            wr64(slot!(S_PI_4A8), 0);
            wr64(slot!(S_PI_4B0), 0);
        } else {
            if rd64(slot!(S_PI_CPU_PRESENT_A)) != 0 {
                wr64(slot!(S_PI_4A8), 0x10_0000);
            }
            if rd64(slot!(S_PI_CPU_PRESENT_B)) != 0 {
                wr64(slot!(S_PI_4B0), 0x10_0000);
            }
        }
        if a1 != 0 {
            if rd64(slot!(S_PI_CPU_PRESENT_B)) == 0 {
                wr64(slot!(S_PI_408), 0x1aa_aaaa);
            } else if rd64(slot!(S_PI_CPU_PRESENT_A)) == 0 {
                wr64(slot!(S_PI_410), 0x155_5555);
            } else {
                wr64(slot!(S_PI_408), 0x165_55aa);
                wr64(slot!(S_PI_410), 0x9a_aa55);
            }
        }
    }
}

/// 0x57288: sets PI_ERR_INT_PEND, reads (and so clears) the PI, MD and NI error-clear registers,
/// then sets IIO_IECLR.
#[unsafe(export_name = "rb_fn_57288")]
#[unsafe(link_section = ".text.ovf.fn_57288")]
#[inline(never)]
pub unsafe extern "C" fn hub_clear_errors() -> u64 {
    unsafe {
        wr64(slot!(S_PI_ERR_INT_PEND), !0);
        let _ = rd64(slot!(S_PI_ERR_STATUS1_A_RCLR));
        let _ = rd64(slot!(S_PI_ERR_STATUS1_B_RCLR));
        let _ = rd64(slot!(S_MD_DIR_ERROR_CLR));
        let _ = rd64(slot!(S_MD_MEM_ERROR_CLR));
        let _ = rd64(slot!(S_MD_MISC_ERROR_CLR));
        let _ = rd64(slot!(S_MD_PROTOCOL_ERROR_CLR));
        wr64(slot!(S_IIO_IECLR), !0);
        rd64(slot!(S_NI_PORT_ERROR_CLR))
    }
}

/// 0x572d8: node-level Hub init: error-pending and IECLR set-up, then the five table set-up
/// routines.
#[unsafe(export_name = "rb_fn_572d8")]
#[unsafe(link_section = ".text.ovf.fn_572d8")]
#[inline(never)]
pub unsafe extern "C" fn hub_node_init() {
    unsafe {
        let v = fn_53e3c();
        wr64(slot!(S_RAM_104400), v);
        wr64(slot!(S_PI_ERR_INT_PEND), 12);
        if rd64(slot!(S_NI_PORT_ERROR)) & (16127 << 24) == 1 << 37 {
            let _ = rd64(slot!(S_NI_PORT_ERROR_CLR));
        }
        let hub = slot!(S_HUB_BASE);
        wr64(slot!(S_IIO_IECLR), 0x1_0000);
        fn_53d30(hub, slot!(S_RAM_104408));
        fn_53c2c(hub, slot!(S_RAM_104458));
        fn_53b14(hub, slot!(S_RAM_1044A8));
        fn_53a70(hub, slot!(S_RAM_104568));
        fn_5399c(hub, slot!(S_RAM_104588));
    }
}

/// 0x57384: reports progress `code` through fn_5ab14 and, when fn_585a8 says so and IIO scratch
/// bit 21 is clear, passes it on to fn_3bc04 with the slot nibble.
#[unsafe(export_name = "rb_fn_57384")]
#[unsafe(link_section = ".text.ovf.fn_57384")]
#[inline(never)]
pub unsafe extern "C" fn checkpoint(code: u64) {
    unsafe {
        fn_5ab14(code);
        if fn_585a8() != 0 && ((rd64(slot!(S_IIO_SCRATCH0)) << 42) as i64) >= 0 {
            fn_3bc04(slot_nibble(), code);
        }
    }
}

/// 0x57474: saves the $f0 flag word in MD_PERF_CNT2..5 while fn_585a8 is non-zero, and merges the
/// `mask` bits back into $f0 once it is zero.
#[unsafe(export_name = "rb_fn_57474")]
#[unsafe(link_section = ".text.ovf.fn_57474")]
#[inline(never)]
pub unsafe extern "C" fn flags_scratch_sync(mask: u64) {
    unsafe {
        let f0 = fn_03f80();
        if fn_585a8() != 0 {
            wr64(slot!(S_MD_PERF_CNT2), f0 >> 60);
            wr64(slot!(S_MD_PERF_CNT3), f0 >> 40);
            wr64(slot!(S_MD_PERF_CNT4), f0 >> 20);
            wr64(slot!(S_MD_PERF_CNT5), f0);
        }
        fn_5862c();
        if fn_585a8() != 0 {
            return;
        }
        const M: u64 = 0xf_ffff;
        let c5 = rd64(slot!(S_MD_PERF_CNT5));
        let c4 = rd64(slot!(S_MD_PERF_CNT4));
        let c2 = rd64(slot!(S_MD_PERF_CNT2));
        let c3 = rd64(slot!(S_MD_PERF_CNT3));
        let saved = (c2 << 60) | ((c3 & M) << 40) | ((c4 & M) << 20) | (c5 & M);
        fn_03f74((fn_03f80() & !mask) | (mask & saved));
    }
}

/// 0x57844: printf to the PROM's console output descriptor.
#[unsafe(export_name = "rb_fn_57844")]
#[unsafe(link_section = ".text.ovf.fn_57844")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn console_printf(fmt: *const u8, args: ...) -> i32 {
    unsafe {
        fn_26310(slot!(S_PRINTF_DEV), 0, fmt, args);
        0
    }
}

/// 0x57894: picks the console from the letters of the console string: 'j', 'e' and 'i' choose the
/// second, fourth and third descriptor; the first letter that succeeds ends the scan.
#[unsafe(export_name = "rb_fn_57894")]
#[unsafe(link_section = ".text.ovf.fn_57894")]
#[inline(never)]
pub unsafe extern "C" fn console_select_by_spec(ctx: u64, spec: u64, a2: u64, a3: u64, a4: u64) {
    unsafe {
        let con = slot!(S_CONSOLES);
        fn_58b30(con + 24);
        fn_580e8(a4);
        let mut p = spec;
        let mut e_result: i64 = 0;
        let mut chosen: u64 = 0;
        loop {
            let c = byte_via_word(p);
            if c == 0 {
                break;
            }
            if c == b'j' {
                if fn_585a8() != 0 && (fn_5aa30() as i64) > 0 {
                    chosen = con + 96;
                }
            } else if c == b'e' {
                if e_result >= 0 {
                    fn_5ab14(26);
                    e_result = fn_37e30() as i64;
                    fn_5ab14(28);
                    if e_result > 0 {
                        chosen = con + 240;
                    }
                }
            } else if c == b'i' && fn_585a8() != 0 && rd64(slot!(S_IIO_SCRATCH0)) & (1 << 34) == 0 {
                fn_5ab14(83);
                let r = uart_attach(ctx, 2, a2, !0, a3);
                fn_5ab14(84);
                if r >= 0 {
                    fn_03fe0(rd64(ctx));
                    chosen = con + 168;
                }
            }
            p += 1;
            if chosen != 0 {
                fn_58b30(chosen);
                break;
            }
        }
        fn_5ab14(29);
        fn_37df0(ctx);
        fn_5ab14(30);
    }
}

/// 0x57a7c: reads the node's hex environment setting. Returns a negative status from the first two
/// steps as they gave it, else the value parsed from the text the second one filled in.
#[unsafe(export_name = "rb_fn_57a7c")]
#[unsafe(link_section = ".text.fn_57a7c")]
#[inline(never)]
pub unsafe extern "C" fn env_hex_setting(ctx: u64) -> i64 {
    unsafe {
        let mut text = MaybeUninit::<[u8; 96]>::uninit();
        fn_581b4(ctx + 440, slot!(S_POOL_B) + 26088);
        let r = fn_541c0(ctx, 0);
        if r < 0 {
            return r;
        }
        let r = fn_53f34(ctx, text.as_mut_ptr().cast(), 0, 0);
        if r < 0 {
            return r;
        }
        strtoul(text.as_ptr().cast(), core::ptr::null_mut(), 16) as i32 as i64
    }
}

#[inline(always)]
fn digit_value(c: u8) -> i64 {
    match c {
        b'0'..=b'9' => (c - b'0') as i64,
        b'A'..=b'Z' => (c - b'A') as i64 + 10,
        _ => (c - b'a') as i64 + 10,
    }
}

/// 0x57afc: strtoul. Spaces and tabs, one sign, "0x"/"0b"/leading-0 base detection; a prefix is
/// skipped only when a digit follows. `endptr` gets the start when nothing parses.
#[unsafe(export_name = "rb_fn_57afc")]
#[unsafe(link_section = ".text.fn_57afc")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn strtoul(nptr: *const u8, endptr: *mut *const u8, base: i64) -> u64 {
    unsafe {
        if !endptr.is_null() {
            *endptr = nptr;
        }
        let mut p = nptr;
        let mut c = *p;
        let mut neg = false;
        if !c.is_ascii_alphanumeric() {
            if c == b' ' || c == b'\t' {
                loop {
                    c = *p.add(1);
                    p = p.add(1);
                    if c != b' ' && c != b'\t' {
                        break;
                    }
                }
            }
            if c == b'-' || c == b'+' {
                neg = c == b'-';
                p = p.add(1);
                c = *p;
            }
        }
        let mut base = base;
        if base == 0 {
            base = 10;
            if c == b'0' {
                base = match *p.add(1) {
                    b'x' | b'X' => 16,
                    b'b' | b'B' => 2,
                    _ => 8,
                };
            }
        }
        if !c.is_ascii_alphanumeric() || digit_value(c) >= base {
            return 0;
        }
        if c == b'0' && base == 16 && matches!(*p.add(1), b'x' | b'X') && (*p.add(2)).is_ascii_hexdigit() {
            p = p.add(2);
            c = *p;
        } else if c == b'0' && base == 2 && matches!(*p.add(1), b'b' | b'B') && matches!(*p.add(2), b'0' | b'1') {
            p = p.add(2);
            c = *p;
        }
        let mut acc = digit_value(c) as u64;
        p = p.add(1);
        c = *p;
        while c.is_ascii_alphanumeric() && digit_value(c) < base {
            acc = acc.wrapping_mul(base as u64).wrapping_add(digit_value(c) as u64);
            p = p.add(1);
            c = *p;
        }
        if !endptr.is_null() {
            *endptr = p;
        }
        if neg { acc.wrapping_neg() } else { acc }
    }
}
