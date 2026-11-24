//! Work package f: flash 0x25c88 to 0x2716c. The formatted-output core and its console wrapper, the
//! console UART setup and loopback helpers, the IOC3 reset, and a few small device and string helpers.

use crate::hw::{rd8, rd32, rd64, wr8, wr32};
use core::mem::MaybeUninit;

/// A pointer-table slot SGI's code loads relative to $gp (the register holds the table's middle).
macro_rules! gp_ld {
    ($off:literal) => {{
        let v: u64;
        core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(readonly, nostack));
        v
    }};
}
// Slots used below, each a base address into SGI's flash string pool or tables.
macro_rules! pool_a { ($o:expr) => { gp_ld!(-32552) + $o }; } // 0x65fe8: "rsw" at +26144, "ver" at +26040
macro_rules! pool_b { ($o:expr) => { gp_ld!(-32544) + $o }; } // 0x5dfe8: path words around +31712..+31752, "About to read" at +31520
macro_rules! pool_c { ($o:expr) => { gp_ld!(-32512) + $o }; } // 0x6dfe8: path parser strings, UART timeout message
macro_rules! tables { ($o:expr) => { gp_ld!(-32536) + $o }; } // 0x74cc8: the baud table sits 0x57050 above
macro_rules! console_putc { () => { gp_ld!(-32520) }; } // address of the console putc, flash 0x32740

/// `lw`: a 32-bit load whose result stays sign-extended in the 64-bit register, with no re-extension.
#[inline(always)]
unsafe fn lw(addr: u64) -> i64 {
    let v: i64;
    unsafe { core::arch::asm!("lw {v}, 0({a})", v = out(reg) v, a = in(reg) addr, options(readonly, nostack)) };
    v
}

/// Hides a pointer's origin from the optimiser so a later step is not re-derived from an earlier one.
#[inline(always)]
fn opaque(mut v: *const u8) -> *const u8 {
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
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

/// A byte constant the optimiser cannot see through, so a chain of comparisons stays a chain and
/// does not become a jump table in a data section the flash image has no room for.
#[inline(always)]
fn k(c: u8) -> u8 {
    let mut v = c as u32;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
    v as u8
}

/// A formatted-output sink: the character, then the caller's cookie.
type Putc = unsafe extern "C" fn(u64, u64);

unsafe extern "C" {
    fn fn_045bc(ticks: u64);
    fn fn_06124(v: u64, buf: *mut u8);
    fn fn_06220(putc: Putc, arg: u64, s: *const u8, width: i64, prec: i64, pad: u64);
    fn fn_063ac(buf: *mut u8, v: u64, base: u64, flag: u64);
    fn fn_06430(buf: *mut u8, v: i64, base: u64, flag: u64);
    fn fn_26d94(s: *const u8) -> i32;
    fn fn_3726c(a: *const u8, b: u64, n: i64) -> i64;
    fn fn_3aaf0(dst: *mut u8, src: u64);
    fn fn_3da24(dst: *mut u8, src: *const u8, n: i64);
    fn fn_4791c(a: *const u8, b: u64) -> i64;
    fn fn_4cf50(dst: *mut u8, src: u64);
    fn fn_53f34(dev: u64, buf: *mut u8, a: u64, b: u64) -> i64;
    fn fn_541c0(dev: u64, flags: u64) -> i64;
    fn fn_54e20(s: u64) -> i64;
    fn fn_55590(s: *const u8) -> i32;
    fn fn_5566c(s: *const u8, c: u64) -> u64;
    fn fn_56610(fmt: u64, a1: u64);
    fn fn_57844(fmt: u64, a1: u64, a2: u64);
    fn fn_57afc(s: *const u8, end: u64, base: u64) -> i64;
    fn fn_581b4(dst: u64, src: u64);
    fn fn_5aa80() -> i64;
    fn fn_5ad4c() -> u64;
    fn fn_5ad88(us: u64);
}

/// 0x25c88: reads the "rsw" attribute of the device record `dev` as a hex number and returns it with
/// its low byte complemented; a negative status from the open or read comes back unchanged.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25c88")]
#[unsafe(link_section = ".text.fn_25c88")]
pub unsafe extern "C" fn read_rsw(dev: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 96]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        fn_581b4(dev + 440, pool_a!(26144));
        let r = fn_541c0(dev, 0);
        if r < 0 {
            return r;
        }
        let r = fn_53f34(dev, b, 0, 0);
        if r < 0 {
            return r;
        }
        (fn_57afc(b, 0, 16) as i32 as i64) ^ 0xff
    }
}

/// 0x261d8: reads the "ver" attribute of `dev` into `buf`; 0 or a negative status.
#[unsafe(export_name = "rb_fn_261d8")]
#[unsafe(link_section = ".text.fn_261d8")]
#[inline(never)]
pub unsafe extern "C" fn read_ver(dev: u64, buf: *mut u8) -> i64 {
    unsafe {
        fn_581b4(dev + 440, pool_a!(26040));
        let r = fn_541c0(dev, 0);
        if r < 0 {
            return r;
        }
        let r = fn_53f34(dev, buf, 0, 0);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x26244: 1 when the "ver" attribute of `dev` can be read, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26244")]
#[unsafe(link_section = ".text.fn_26244")]
pub unsafe extern "C" fn ver_readable(dev: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 96]>::uninit();
        let r = read_ver(dev, buf.as_mut_ptr() as *mut u8);
        let neg: u64;
        core::arch::asm!("slti {n}, {r}, 0", n = out(reg) neg, r = in(reg) r, options(pure, nomem, nostack));
        neg ^ 1
    }
}

/// The caller's argument array: the next 8-byte slot after `*va`, which moves past it.
#[inline(always)]
unsafe fn arg_slot(va: &mut u64) -> u64 {
    let s = (*va + 7) & !7;
    *va = s + 8;
    s
}

/// 0x26310: the formatted-output core. Writes each output character through `putc(c, parg)`.
/// `va` points at the 8-byte argument slots. Understands `%` with the flags `#`, `-`, `0`, a width or
/// `*`, `.precision` or `.*`, the length letters `h`, `l`, `L`, and the conversions
/// `% C H M P S X b c d i o s u x y`; any other conversion character is swallowed.
#[unsafe(export_name = "rb_fn_26310")]
#[unsafe(link_section = ".text.fn_26310")]
#[inline(never)]
pub unsafe extern "C" fn doprnt(putc: Putc, parg: u64, fmt: *const u8, va: u64) {
    unsafe {
        let mut va = va;
        let mut f = fmt;
        let mut buf = MaybeUninit::<[u8; 72]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        macro_rules! next {
            () => {{
                let c = *f;
                f = f.add(1);
                c
            }};
        }
        loop {
            let mut c = next!();
            if c == 0 {
                return;
            }
            if c != b'%' {
                putc(c as u64, parg);
                continue;
            }
            c = next!();
            let mut alt = c == b'#';
            if alt {
                c = next!();
            }
            let left = c == b'-';
            if left {
                c = next!();
            }
            let mut pad = b' ';
            if c == b'0' {
                pad = b'0';
                c = next!();
            }
            let mut width: i32 = 0;
            if c == b'*' {
                width = *((arg_slot(&mut va) + 4) as *const i32);
                c = next!();
            } else {
                while c >= b'0' && c < b':' {
                    width = width.wrapping_mul(10).wrapping_add(c as i32).wrapping_sub(48);
                    c = next!();
                }
            }
            let mut prec: i32 = 0;
            if c == b'.' {
                c = next!();
                if c == b'*' {
                    prec = *((arg_slot(&mut va) + 4) as *const i32);
                    c = next!();
                } else {
                    while c >= b'0' && c < b':' {
                        prec = prec.wrapping_mul(10).wrapping_add(c as i32).wrapping_sub(48);
                        c = next!();
                    }
                }
            }
            if left {
                width = width.wrapping_neg();
            }
            let mut h = false;
            if c == b'l' || c == b'L' {
                c = next!();
                if c == b'l' || c == b'L' {
                    c = next!();
                }
            } else if c == b'h' {
                c = next!();
                h = true;
            }
            if c == b'y' {
                c = b'x';
                pad = b'0';
                width = 16;
                alt = true;
            }
            let s: *const u8 = match c {
                x if x == k(b'%') => {
                    putc(c as u64, parg);
                    continue;
                }
                x if x == k(b'C') => {
                    putc((fn_5aa80() as i32).wrapping_add(65) as i64 as u64, parg);
                    continue;
                }
                x if x == k(b'H') => {
                    fn_4cf50(b, pool_b!(31752));
                    let v = *(arg_slot(&mut va) as *const u64);
                    fn_06430(b.add(7), v as i64, 10, 0);
                    b
                }
                x if x == k(b'S') => {
                    fn_4cf50(b, pool_b!(31712));
                    let v = *(arg_slot(&mut va) as *const u64);
                    fn_06430(b.add(11), v as i64, 10, 0);
                    fn_3aaf0(b, pool_b!(31728));
                    if rd32(gp_ld!(-30880)) == 0 {
                        let n = fn_54e20(b as u64) as i32 as i64;
                        *b.offset(n as isize) = b'n';
                        let v = *(arg_slot(&mut va) as *const u64);
                        fn_06430(b.offset(n as isize + 1), v as i64, 10, 0);
                    } else {
                        fn_3aaf0(b, pool_b!(31736));
                    }
                    b
                }
                x if x == k(b'P') => {
                    fn_06124(*(arg_slot(&mut va) as *const u64), b);
                    b
                }
                x if x == k(b's') => *(arg_slot(&mut va) as *const *const u8),
                x if x == k(b'c') => {
                    *b.add(1) = 0;
                    *b = *((arg_slot(&mut va) + 4) as *const u32) as u8;
                    b
                }
                x if x == k(b'd') || x == k(b'i') => {
                    let slot = arg_slot(&mut va);
                    let v = if h { *((slot + 6) as *const i16) as i64 } else { *(slot as *const i64) };
                    fn_06430(b, v, 10, 0);
                    b
                }
                x if x == k(b'x') || x == k(b'X') || x == k(b'o') || x == k(b'u') || x == k(b'b') || x == k(b'M') => {
                    let base = if c == b'o' {
                        8
                    } else if c == b'u' || c == b'b' || c == b'M' {
                        10
                    } else {
                        16
                    };
                    if alt && c != b'u' && c != b'M' {
                        putc(48, parg);
                        if c != b'o' {
                            putc(c as u64, parg);
                        }
                    }
                    let slot = arg_slot(&mut va);
                    let v = if h { *((slot + 6) as *const u16) as u64 } else { *(slot as *const u64) };
                    fn_063ac(b, v, base, 0);
                    b
                }
                _ => continue,
            };
            fn_06220(putc, parg, s, width as i64, prec as i64, pad as u64);
        }
    }
}

/// 0x26bf0: formatted output of `fmt` with argument array `va` to the console.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26bf0")]
#[unsafe(link_section = ".text.fn_26bf0")]
pub unsafe extern "C" fn vprintf(fmt: *const u8, va: u64) -> u64 {
    unsafe {
        doprnt(core::mem::transmute::<u64, Putc>(console_putc!()), 0, fmt, va);
        0
    }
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

/// 0x26d78: turns on memory space and bus mastering and sets the latency timer of the PCI function
/// whose configuration window the device record `dev` points at; returns that window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26d78")]
#[unsafe(link_section = ".text.fn_26d78")]
pub unsafe extern "C" fn pci_enable_master(dev: u64) -> u64 {
    unsafe {
        let cfg = rd64(dev + 8);
        wr32(cfg + 4, rd32(cfg + 4) | 6);
        wr32(cfg + 12, 0xff00);
        cfg
    }
}

/// 0x26e34: parses a hardware path of the form "/hw/module/N/slot/io<M>" or ".../slot/MotherBoard"
/// into `N << 16 | slot` (25 for the motherboard); 0 for an empty or "default" path, -1 for anything
/// else.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26e34")]
#[unsafe(link_section = ".text.fn_26e34")]
pub unsafe extern "C" fn parse_slot_path(path: *const u8) -> i64 {
    unsafe {
        if path.is_null() {
            return -1;
        }
        if *path == 0 {
            return 0;
        }
        if fn_4791c(path, pool_c!(17440)) == 0 {
            return 0;
        }
        let mut buf = MaybeUninit::<[u8; 48]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        *b = 0;
        let prefix = pool_c!(17384);
        if fn_3726c(path, prefix, fn_54e20(prefix)) != 0 {
            return -1;
        }
        let p = opaque(path.offset(fn_54e20(prefix) as isize));
        let slash = fn_5566c(p, b'/' as u64);
        if slash == 0 || slash == p as u64 {
            return -1;
        }
        let n = (slash - p as u64) as i32 as i64;
        fn_3da24(b, p, n);
        *b.offset(n as isize) = 0;
        let module = fn_26d94(b);
        if module < 0 {
            return -1;
        }
        *b = 0;
        let p = opaque(p.offset(n as isize));
        let slot_io = pool_c!(17400);
        if fn_3726c(p, slot_io, fn_54e20(slot_io)) != 0 {
            let slot_mb = pool_c!(17416);
            let mb = fn_3726c(p, slot_mb, fn_54e20(slot_mb));
            return if mb == 0 { (module << 16).wrapping_add(25) as i64 } else { -1 };
        }
        let p = opaque(p.offset(fn_54e20(slot_io) as isize));
        if *p == 0 {
            return -1;
        }
        let mut digits: i64 = 0;
        while *p.offset(digits as isize) >= b'0' && *p.offset(digits as isize) < b':' {
            digits += 1;
        }
        if digits == 0 {
            return -1;
        }
        fn_3da24(b, p, digits);
        *b.offset(digits as isize) = 0;
        let slot = fn_55590(b) as u16;
        if slot >= 13 {
            return -1;
        }
        (slot as i32).wrapping_add(module << 16) as i64
    }
}

/// 0x27024: always 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27024")]
#[unsafe(link_section = ".text.fn_27024")]
pub unsafe extern "C" fn always_true() -> u64 {
    1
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

/// 0x2712c: resets the IOC3 at `base` and sets its serial control and general-purpose registers.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2712c")]
#[unsafe(link_section = ".text.fn_2712c")]
pub unsafe extern "C" fn ioc3_reset(base: u64) {
    unsafe {
        wr32(base + 0x28, 1);
        wr32(base + 0x28, 0);
        wr32(base + 0x2c, rd32(base + 0x2c) & 0xbfff_ffff);
        wr32(base + 0x28, 0x7_ae5e);
        wr32(base + 0x3c, 0);
        wr32(base + 0x34, 0x30_00c0);
    }
}
