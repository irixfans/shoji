//! The UART subsystem (see subsystems.tsv): text to the console UART, receive-ready and error reports, character waits and the
//! presence test. Scenarios are in tools/promdiff/scenarios_ip35_uart_1.py.

use core::arch::{asm, naked_asm};

use crate::hw::{rd32, rd64, rd8, wr64};

/// The text pool the global pointer table's `-31376` slot holds.
const POOL: u64 = 0xC000_0000_1FC6_EFA8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_03a8c() -> u64;
    fn fn_03ab0() -> u64;
    fn fn_3cb90() -> u64;
    fn fn_3cbb4() -> u64;
    fn fn_3cd74(s: u64) -> i64;
    fn fn_3cdd8() -> u64;
    fn fn_3cdfc() -> u64;
    fn fn_3cb2c(s: u64) -> i64;
    fn fn_05e94(c: i64) -> i64;
    fn fn_05f4c(s: u64) -> i64;
    fn fn_294ec() -> u64;
    fn fn_0d110() -> u64;
    fn fn_0d0c0(rate: u64) -> u64;
    fn fn_0cfa8(uart: u64, baud: u64);
    fn fn_040e0(count: u64);
    fn fn_6b73c() -> u64;
    fn fn_6b54c(code: u64);
}

/// 0x294ec: The address of the console UART's register block (registers 8 bytes apart), from the global pointer table.
#[unsafe(export_name = "rb_fn_294ec")]
#[unsafe(link_section = ".text.fn_294ec")]
#[unsafe(naked)]
pub unsafe extern "C" fn console_uart_base() -> u64 {
    // The load sits in the return's delay slot, which the compiler does not fill around an inline `ld`.
    naked_asm!(".set noreorder", "jr $ra", "ld $v0, -32352($gp)")
}

/// 0x5e94: Sends one character to the console UART, waiting up to 50000 counter units for the transmit register (line
/// status bit 5). A newline is sent as CR LF; values from 256 up are sent as the value less 256 with no translation.
/// 0, or -1 on a timeout.
#[unsafe(export_name = "rb_fn_05e94")]
#[unsafe(link_section = ".text.fn_05e94")]
#[inline(never)]
pub unsafe extern "C" fn uart_putc(c: i64) -> i64 {
    unsafe {
        let mut ch = c;
        if c < 256 {
            if c == 10 && uart_putc(13) < 0 {
                core::hint::cold_path();
                return -1;
            }
        } else {
            // `addiu`: the compiler's 32-bit subtract is a shift sequence, 16 bytes over SGI's size.
            asm!("addiu {0}, {0}, -256", inout(reg) ch, options(pure, nomem, nostack));
        }
        let uart = fn_294ec();
        let start = fn_6b73c();
        let mut sent = true;
        if rd64(uart + 40) & 0x20 == 0 {
            let deadline = start + 50_000;
            loop {
                if deadline < fn_6b73c() {
                    core::hint::cold_path();
                    sent = false;
                    break;
                }
                if rd64(uart + 40) & 0x20 != 0 {
                    break;
                }
            }
        }
        if sent {
            wr64(uart, ch as u64);
            return 0;
        }
        -1
    }
}

/// 0x5f4c: Sends the text `s` (`<NULL>` when null) to the console UART a character at a time (0x5e94). 0, or -1 when a
/// character is refused.
#[unsafe(export_name = "rb_fn_05f4c")]
#[unsafe(link_section = ".text.fn_05f4c")]
#[inline(never)]
pub unsafe extern "C" fn put_string(s: u64) -> i64 {
    unsafe {
        let mut p = if s == 0 { POOL + 23752 } else { s };
        loop {
            let c = rd8(p) as u64;
            if c == 0 {
                return 0;
            }
            if fn_05e94(c as i64) < 0 {
                return -1;
            }
            p += 1;
        }
    }
}

/// 0x6024: 1 when the console UART has a received character. A line status error (overrun, framing or parity, tested in
/// that order) is reported on the console (0x5f4c) and gives 0.
#[unsafe(export_name = "rb_fn_06024")]
#[unsafe(link_section = ".text.fn_06024")]
#[inline(never)]
pub unsafe extern "C" fn uart_receive_ready() -> u64 {
    unsafe {
        let lsr = rd64(fn_294ec() + 40) & 0xFF;
        if lsr & 0xE == 0 {
            return lsr & 1;
        }
        let text = if lsr & 2 != 0 {
            23840
        } else if lsr & 8 != 0 {
            23864
        } else {
            23888
        };
        fn_05f4c(POOL + text);
        0
    }
}

/// 0x29c4c: 1 when `rate` is one of the six words at `*(gp - 31480) + 0xb0000 - 3080`, the console baud rates.
#[unsafe(export_name = "rb_fn_29c4c")]
#[unsafe(link_section = ".text.fn_29c4c")]
#[inline(never)]
pub unsafe extern "C" fn baud_rate_supported(rate: u64) -> u64 {
    unsafe {
        let mut p = g!(-31480) + 0xB0000;
        let end = p + 24;
        while p != end {
            // `lw` keeps the displacement and its sign-extended result compares without a `sll`.
            let w: u64;
            #[cfg(target_endian = "big")]
            asm!("lw {w}, -3080({p})", w = out(reg) w, p = in(reg) p, options(readonly, nostack, preserves_flags));
            #[cfg(target_endian = "little")]
            {
                w = crate::hw::lw_at(p.wrapping_sub(3080));
            }
            if w == rate {
                return 1;
            }
            p += 4;
        }
        0
    }
}

/// Reports a line status error of a byte-register UART at `base`, or whether a character is waiting: the checks of
/// 0x6024, with line status the byte at `base + 5` and the text sent through `put`.
#[inline(always)]
unsafe fn receive_ready_bytes(base: u64, put: unsafe extern "C" fn(u64) -> i64) -> u64 {
    unsafe {
        let lsr = rd8(base + 5) as u64;
        if lsr & 0xE == 0 {
            return lsr & 1;
        }
        let text = if lsr & 2 != 0 {
            23840
        } else if lsr & 8 != 0 {
            23864
        } else {
            23888
        };
        put(g!(-31376) + text);
        0
    }
}

/// 0x3cbb4: 0x6024's report for the byte-register UART whose base 0x3ab0 gives: line status is the byte at +5 and the
/// text goes through 0x3cb2c. 1 when a character is waiting, 0 after a reported error or with none.
#[unsafe(export_name = "rb_fn_3cbb4")]
#[unsafe(link_section = ".text.fn_3cbb4")]
#[inline(never)]
pub unsafe extern "C" fn report_uart_errors() -> u64 {
    unsafe { receive_ready_bytes(fn_03ab0(), fn_3cb2c) }
}

/// 0x3cdfc: 0x3cbb4 for the second port, whose base 0x3a8c gives, reporting through 0x3cd74.
#[unsafe(export_name = "rb_fn_3cdfc")]
#[unsafe(link_section = ".text.fn_3cdfc")]
#[inline(never)]
pub unsafe extern "C" fn report_uart_errors_b() -> u64 {
    unsafe { receive_ready_bytes(fn_03a8c(), fn_3cd74) }
}

/// Polls `ready` up to 2000 times, then writes the next progress code (0xc0, 0xcc, 0xc0, ...) through 0x6b54c and
/// polls again, until it gives non-zero; returns what `get` reads.
#[inline(always)]
unsafe fn wait_for_character(ready: unsafe extern "C" fn() -> u64, get: unsafe extern "C" fn() -> u64) -> u64 {
    unsafe {
        let mut code = 0xC0;
        loop {
            for _ in 0..2000 {
                if ready() != 0 {
                    return get();
                }
            }
            fn_6b54c(code);
            code ^= 0xC;
        }
    }
}

/// 0x3cc40: Waits for a character on the byte-register UART of 0x3ab0 (0x3cbb4 polled, progress codes written between
/// rounds) and returns the byte 0x3cb90 reads.
#[unsafe(export_name = "rb_fn_3cc40")]
#[unsafe(link_section = ".text.fn_3cc40")]
#[inline(never)]
pub unsafe extern "C" fn wait_for_uart_character() -> u64 {
    unsafe { wait_for_character(fn_3cbb4, fn_3cb90) }
}

/// 0x3ce88: 0x3cc40 for the second port: 0x3cdfc polled, the byte 0x3cdd8 reads.
#[unsafe(export_name = "rb_fn_3ce88")]
#[unsafe(link_section = ".text.fn_3ce88")]
#[inline(never)]
pub unsafe extern "C" fn wait_for_uart_character_b() -> u64 {
    unsafe { wait_for_character(fn_3cdfc, fn_3cdd8) }
}

/// 0x437c4: Checks the console UART's scratch register (register 7) holds what is written: 0x55 and then 0xaa, each
/// followed by a zero to register 1, read back and compared on the low byte; leaves it zero. 1 when both read back, else 0.
#[unsafe(export_name = "rb_fn_437c4")]
#[unsafe(link_section = ".text.fn_437c4")]
#[inline(never)]
pub unsafe extern "C" fn uart_scratch_test() -> u64 {
    unsafe {
        let base = fn_294ec();
        wr64(base + 56, 0x55);
        wr64(base + 8, 0);
        if rd64(base + 56) & 0xFF != 0x55 {
            return 0;
        }
        wr64(base + 56, 0xAA);
        wr64(base + 8, 0);
        if rd64(base + 56) & 0xFF != 0xAA {
            return 0;
        }
        wr64(base + 56, 0);
        1
    }
}

/// 0xcfa8: Sets up the UART at `uart` (registers 8 bytes apart) at `baud`, as 0xf160 does for the node's own: waits up to 100 ms
/// for line status bit 6, then writes the divisor, 8 data bits, modem control 0x22, no interrupts and the FIFO enable, resetting
/// the FIFO last, with a two-count wait (0x40e0) between writes. A zero `baud` traps with code 7, as SGI's divide does.
#[unsafe(export_name = "rb_fn_0cfa8")]
#[unsafe(link_section = ".text.fn_0cfa8")]
#[inline(never)]
pub unsafe extern "C" fn init_uart_at(uart: u64, baud: u32) {
    unsafe {
        let start = fn_6b73c();
        if rd64(uart + 40) & 0x40 == 0 {
            let deadline = start + 100_000;
            loop {
                fn_040e0(2);
                if deadline < fn_6b73c() || rd64(uart + 40) & 0x40 != 0 {
                    break;
                }
            }
        }
        wr64(uart + 24, 128);
        fn_040e0(2);
        let d = (baud << 4) as i32;
        // The divide's own check (`teq`, code 7) is the trap, so the compiler's is told it cannot fire.
        core::hint::assert_unchecked(d != 0);
        let div = (12_000_000i32 / d) as u32;
        wr64(uart + 8, ((div >> 8) & 0xFF) as u64);
        fn_040e0(2);
        wr64(uart, (div & 0xFF) as u64);
        fn_040e0(2);
        wr64(uart + 24, 3);
        fn_040e0(2);
        wr64(uart + 32, 34);
        fn_040e0(2);
        wr64(uart + 8, 0);
        fn_040e0(2);
        wr64(uart + 16, 1);
        fn_040e0(2);
        wr64(uart + 16, 7);
    }
}

/// 0xd0c0: 1 when `rate` is one of the eight words at flash `0x151ef0` (300 to 115200 baud), else 0.
#[unsafe(export_name = "rb_fn_0d0c0")]
#[unsafe(link_section = ".text.fn_0d0c0")]
#[inline(never)]
pub unsafe extern "C" fn baud_rate_listed(rate: u64) -> u64 {
    unsafe {
        let mut p = 0xC000_0000_1FD5_1EF0u64;
        let end = p + 32;
        while p != end {
            if rd32(p) as i32 as i64 as u64 == rate {
                return 1;
            }
            p += 4;
        }
        0
    }
}

/// 0xd110: The default console baud rate, 57600.
#[unsafe(export_name = "rb_fn_0d110")]
#[unsafe(link_section = ".text.fn_0d110")]
#[inline(never)]
pub unsafe extern "C" fn default_baud_rate() -> u64 {
    57600
}

/// 0xd118: Sets up the console UART at the default rate (0xd110), or at 9600 baud when that is not one of the listed rates (0xd0c0).
#[unsafe(export_name = "rb_fn_0d118")]
#[unsafe(link_section = ".text.fn_0d118")]
#[inline(never)]
pub unsafe extern "C" fn init_console_uart() {
    unsafe {
        // Stack slots, as SGI keeps them: a saved register costs a word over its size, and the first store fills a call's delay slot.
        let mut uart_slot = 0u64;
        let mut rate_slot = 0u64;
        core::ptr::write_volatile(&mut rate_slot, 0);
        core::ptr::write_volatile(&mut uart_slot, 0);
        let uart = fn_294ec();
        core::ptr::write_volatile(&mut uart_slot, uart);
        let rate = fn_0d110();
        core::ptr::write_volatile(&mut rate_slot, rate);
        let listed = fn_0d0c0(rate) != 0;
        let kept = core::ptr::read_volatile(&rate_slot);
        let baud = if listed { kept } else { 9600 };
        fn_0cfa8(core::ptr::read_volatile(&uart_slot), baud);
    }
}
