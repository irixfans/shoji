//! uart subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8};

macro_rules! pool_b { ($o:expr) => { gp_ld!(-32544) + $o }; } // 0x5dfe8: path words around +31712..+31752, "About to read" at +31520

macro_rules! pool_c { ($o:expr) => { gp_ld!(-32512) + $o }; } // 0x6dfe8: path parser strings, UART timeout message

macro_rules! tables { ($o:expr) => { gp_ld!(-32536) + $o }; } // 0x74cc8: the baud table sits 0x57050 above

/// A pointer-table slot SGI's code loads relative to $gp (the register holds the table's middle).
macro_rules! gp_ld {
    ($off:literal) => {{
        let v: u64;
        core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(readonly, nostack));
        v
    }};
}

/// The 64-bit entry at `$off` in SGI's gp-relative flash table (no side effect). SGI loads every
/// register address and string base this way; so do we, to stay near its sizes.
macro_rules! slot {
    ($off:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack)) };
        v
    }};
}

/// Transmit-holding-empty bit of the UART line status at +5, and the wait for it (counter units).
const UART_LSR: u64 = 5;

const UART_THRE: u8 = 0x20;

const UART_WAIT: u64 = 10_000;

/// `lw`: a 32-bit load whose result stays sign-extended in the 64-bit register, with no re-extension.
#[inline(always)]
unsafe fn lw(addr: u64) -> i64 {
    let v: i64;
    unsafe { core::arch::asm!("lw {v}, 0({a})", v = out(reg) v, a = in(reg) addr, options(readonly, nostack)) };
    v
}

/// `lbu` with a constant offset: keeps the two UART status reads as two separate loads.
#[inline(always)]
unsafe fn lbu<const OFF: i64>(base: u64) -> u32 {
    let v: u32;
    unsafe { core::arch::asm!("lbu {v}, {off}({a})", v = out(reg) v, a = in(reg) base, off = const OFF, options(readonly, nostack)) };
    v
}

/// `lbu` whose result is the full 64-bit register, for a returned byte.
#[inline(always)]
unsafe fn lbu64<const OFF: i64>(base: u64) -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("lbu {v}, {off}({a})", v = out(reg) v, a = in(reg) base, off = const OFF, options(readonly, nostack)) };
    v
}

/// Reserves `N` bytes of stack so the frame is as large as SGI's, which keeps callee frames at the
/// same addresses.
#[inline(always)]
fn frame_pad<T, const N: usize>(pad: &mut MaybeUninit<[T; N]>) {
    unsafe { core::arch::asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack)) };
}

const GP_HUB_PI: i64 = -30856; // 0x9200000001800000: PI block through the node alias

const GP_HUB_JUNK_UART: i64 = -30784; // 0x9200000001a20000: junk-bus UART (data +0, status +8)

const PI_CPU_NUM: u64 = 0x20;

const JUNK_UART_STATUS: u64 = 0x8;

// SGI's own strings, read in place from the flash image through the pools above.
/// The doubleword at `gp + OFF`, the way SGI's code loads its pointer-table entries.
#[inline(always)]
unsafe fn gp_ptr<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nomem, nostack, preserves_flags, pure)) };
    v
}

// Table entries and what each holds in the 6.156 image. LOCAL is the node-local Hub window
// 0x9200_0000_0100_0000; the offsets after it are from that base.
const S_POOL_A: i64 = -31024; // flash 0x5dfe8, base of the strings fn_56a24 prints

const S_POOL_C: i64 = -30968; // flash 0x6dfe8, base of the strings fn_56ad0 and fn_56b9c print

const S_REMOTE_HUB: i64 = -30856; // 0x9200_0000_0180_0000: a node's Hub window, nasid 0

const IIO_ILCSR: u64 = 0x40_0128; // I/O interface link control: bit 10 link enable, bit 13 ready

unsafe extern "C" {
    fn fn_04010() -> u64;
    fn fn_03fec() -> u64;
    fn fn_5ad4c() -> u64;
    fn fn_045bc(ticks: u64);
    fn fn_56610(fmt: u64, a1: u64);
    fn fn_57844(fmt: u64, a1: u64, a2: u64);
    fn fn_5ad88(us: u64);
    fn fn_05ea8(node: u64) -> u64;
    fn fn_5485c(node: u64) -> u64;
    fn fn_03fe0(a0: u64);
    fn fn_26c1c(a0: u64, a1: u64) -> u64;
    fn fn_26d3c(a0: u64) -> u64;
    fn fn_26d78(a0: u64);
    fn fn_37c68(base: u64, ctx: u64, flags: u64, a2: u64, a4: u64);
    fn fn_5ac1c() -> u64;
}

/// 0x3ff8: the console's default baud rate.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03ff8")]
#[unsafe(link_section = ".text.fn_03ff8")]
pub unsafe extern "C" fn default_baud() -> u64 {
    9600
}

/// 0x04004: store `v` in FP register 5.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04004")]
#[unsafe(link_section = ".text.fn_04004")]
pub unsafe extern "C" fn set_f5(v: u64) {
    unsafe { asm!("dmtc1 {v}, $f5", v = in(reg) v, options(nomem, nostack)) }
}

/// 0x04010: read FP register 5.
#[inline(never)]
#[unsafe(export_name = "rb_fn_04010")]
#[unsafe(link_section = ".text.fn_04010")]
pub unsafe extern "C" fn get_f5() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc1 {v}, $f5", v = out(reg) v, options(nomem, nostack)) }
    v
}

/// 0x26c1c: programs the 16550-style UART at `base` for `baud`: waits (bounded) for the transmitter
/// to empty, then sets the divisor, 8N1, FIFO and modem lines.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26c1c")]
#[unsafe(link_section = ".text.fn_26c1c")]
pub unsafe extern "C" fn uart_init(base: u64, baud: i64) {
    unsafe {
        let mut slots = MaybeUninit::<[u64; 3]>::uninit();
        let slot = slots.as_mut_ptr() as *mut i64;
        frame_pad(&mut slots);
        core::ptr::write_volatile(slot, baud);
        fn_56610(pool_b!(31520), base);
        let deadline = fn_5ad4c().wrapping_add(10000);
        loop {
            if rd8(base + 5) & 0x40 != 0 || fn_5ad4c() >= deadline {
                break;
            }
            fn_045bc(200);
        }
        wr8(base + 3, 0x80);
        fn_045bc(200);
        // (baud * 8 + 0x6fe5d5) / (baud * 16) as a 32-bit signed divide that traps on a zero divisor,
        // as SGI's compiler emitted it.
        let q: i64;
        core::arch::asm!(
            "sll {d}, {b}, 4",
            "sll {n}, {b}, 3",
            "addu {n}, {n}, {c}",
            "div $0, {n}, {d}",
            "teq {d}, $0, 7",
            "mflo {q}",
            b = in(reg) core::ptr::read_volatile(slot), c = in(reg) 0x6f_e5d5_i64, n = out(reg) _, d = out(reg) _, q = lateout(reg) q,
            options(nomem, nostack)
        );
        wr8(base + 1, (q >> 8) as u8);
        fn_045bc(200);
        wr8(base, q as u8);
        fn_045bc(200);
        wr8(base + 7, 6);
        fn_045bc(200);
        wr8(base + 3, 3);
        fn_045bc(200);
        wr8(base + 1, 0);
        fn_045bc(200);
        wr8(base + 2, 1);
        fn_045bc(200);
        wr8(base + 2, 7);
        wr8(base + 4, 3);
    }
}

/// 0x26d3c: 1 when `rate` is one of the six console baud rates.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26d3c")]
#[unsafe(link_section = ".text.fn_26d3c")]
pub unsafe extern "C" fn baud_rate_supported(rate: i64) -> u64 {
    unsafe {
        let mut p = tables!(0x57050);
        let end = p + 6 * 4;
        while p != end {
            if lw(p) == rate {
                return 1;
            }
            p += 4;
        }
        0
    }
}

/// 0x27054: writes `byte` to the transmit register of the IOC3 serial port B (`port` nonzero) or A.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27054")]
#[unsafe(link_section = ".text.fn_27054")]
pub unsafe extern "C" fn ioc3_uart_write(base: u64, byte: u64, port: u64) {
    unsafe {
        if port != 0 {
            wr8(base + 0x20000 + 368, byte as u8);
        } else {
            wr8(base + 0x20000 + 376, byte as u8);
        }
    }
}

/// 0x27074: waits for data ready on IOC3 serial port B (`port` nonzero) or A, 1000 polls with a 10 us
/// delay each, reports a timeout through the caller's `who`, and returns the receive byte either way.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27074")]
#[unsafe(link_section = ".text.fn_27074")]
pub unsafe extern "C" fn ioc3_uart_read(base: u64, port: u64, who: u64) -> u64 {
    unsafe {
        let mut pad = MaybeUninit::<[u8; 16]>::uninit();
        frame_pad(&mut pad);
        let regs = base + 0x20000;
        let mut v: i32 = 0;
        let timed_out;
        loop {
            let prev = v;
            let lsr = if port != 0 { lbu::<373>(regs) } else { lbu::<381>(regs) };
            fn_5ad88(10);
            v = prev + 1;
            if lsr & 1 != 0 {
                timed_out = prev == 1000;
                break;
            }
            if v == 1000 {
                timed_out = true;
                break;
            }
        }
        if timed_out {
            let letter: u64;
            core::arch::asm!("addiu {l}, {p}, 65", l = out(reg) letter, p = in(reg) port, options(pure, nomem, nostack));
            fn_57844(pool_c!(8776), who, letter);
        }
        if port != 0 { lbu64::<368>(regs) } else { lbu64::<376>(regs) }
    }
}

/// Sends one character to the console UART, waiting up to 10000 counter units for the transmit
/// register. A newline is sent as CR LF; values from 256 up are sent as the value less 256 with no
/// translation. Returns 0, or -1 on a timeout.
#[unsafe(export_name = "fn_327f8")]
#[unsafe(link_section = ".text.fn_327f8")]
#[inline(never)]
pub unsafe extern "C" fn uart_putc(c: u64) -> i64 {
    unsafe {
        let mut ch = c;
        if (c as i64) < 256 {
            if c == 10 && uart_putc(13) < 0 {
                return -1;
            }
        } else {
            ch = c.wrapping_sub(256);
        }
        let uart = fn_03fec();
        let deadline = fn_5ad4c().wrapping_add(UART_WAIT);
        while rd8(uart + UART_LSR) & UART_THRE == 0 {
            if deadline < fn_5ad4c() {
                return -1;
            }
        }
        wr8(uart, ch as u8);
        0
    }
}

/// Reads one character-timeout-free byte from the junk-bus UART: waits for the bus-free code
/// pair of the node's I2C master; returns -11 (no L1), -4 (timeout), or 0/1 for the code seen.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3978c")]
#[unsafe(link_section = ".text.ovf.fn_3978c")]
pub unsafe extern "C" fn read_junk_uart_byte(node: u64, allow: u64, out: u64) -> i64 {
    unsafe {
        let start = fn_5ad4c();
        if fn_05ea8(node) == 0 {
            return -11;
        }
        let nshift = node << 32;
        let x1 = fn_5485c(node) & 0xf;
        let e1 = rd64(gp_ptr::<GP_HUB_PI>() + PI_CPU_NUM + nshift).wrapping_add((x1 + x1) as u32 as u64).wrapping_add(222);
        let x2 = fn_5485c(node) & 0xf;
        let e2 = rd64(gp_ptr::<GP_HUB_PI>() + PI_CPU_NUM + nshift).wrapping_add((x2 + x2) as u32 as u64).wrapping_add(230);
        let deadline = start.wrapping_add(allow);
        let uart = gp_ptr::<GP_HUB_JUNK_UART>() + nshift;
        loop {
            if rd64(uart + JUNK_UART_STATUS) & 1 != 0 {
                let d = rd64(uart) & 0xff;
                if d != e1 && d != e2 {
                    break;
                }
            }
            if deadline < fn_5ad4c() {
                return -4;
            }
        }
        loop {
            if out != 0 {
                wr64(out, fn_5ad4c());
            }
            let seen = loop {
                if rd64(uart + JUNK_UART_STATUS) & 1 != 0 {
                    let d = rd64(uart) & 0xff;
                    if d == e1 {
                        break e1;
                    }
                    if d == e2 {
                        break e2;
                    }
                }
                if deadline < fn_5ad4c() {
                    return -4;
                }
            };
            let stable_until = fn_5ad4c().wrapping_add(250);
            loop {
                if rd64(uart + JUNK_UART_STATUS) & 1 == 0 {
                    break;
                }
                if rd64(uart) & 0xff != seen {
                    break;
                }
                let t = fn_5ad4c();
                if deadline < t {
                    return -4;
                }
                if stable_until < t {
                    return (seen & 8 != 0) as i64;
                }
            }
        }
    }
}

/// 0x3e7cc: programs the IOC3 UART at `base` + 0x20178: divisor latch on, divisor 0x5f, 8 data bits, modem control 3
/// and the FIFOs reset then on; reads status, data and status back and returns the data byte.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e7cc")]
#[unsafe(link_section = ".text.ovf.fn_3e7cc")]
pub unsafe extern "C" fn program_ioc3_uart(base: u64) -> u64 {
    unsafe {
        let mut u = base + 0x20000;
        // Keeps the base in one register so each store is a single instruction, as in SGI's.
        asm!("# {0}", inout(reg) u, options(nomem, nostack, preserves_flags));
        wr8(u + 0x17e, 0);
        wr8(u + 0x17b, 0x80);
        wr8(u + 0x179, 0);
        wr8(u + 0x178, 0x5f);
        wr8(u + 0x17f, 6);
        wr8(u + 0x17b, 3);
        wr8(u + 0x179, 0);
        wr8(u + 0x17c, 3);
        wr8(u + 0x17a, 7);
        wr8(u + 0x17a, 1);
        rd8(u + 0x17d);
        let data = rd8(u + 0x178);
        rd8(u + 0x17d);
        data as u64
    }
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
        crate::console::console_printf_locked((pool + 31544) as *const u8, regs + 40);
        fn_26d78(ctx);
        wr32(rd64(ctx + 16) + 40, 0x2_2e5e);
        crate::console::console_printf_locked((slot!(S_POOL_A) + 31576) as *const u8, rd32(rd64(ctx + 16) + 40));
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
            crate::console::console_printf((slot!(S_POOL_C) + 19472) as *const u8, rd64(ctx));
        }
        if rd64(ctx) == 0 { -1 } else { 0 }
    }
}
