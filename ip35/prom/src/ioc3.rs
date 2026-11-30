//! The IOC3 keyboard and mouse port (see subsystems.tsv): the byte exchange with the two PS/2 devices and their
//! self-tests. Scenarios are in tools/ip27prom-diff/scenarios_ip35_unknown_r5.py.
//!
//! `base` is the IOC3 register block; the port's registers are the control and status word at +156, then a read and a
//! write word per device (keyboard +160 and +168, mouse +164 and +172). `mouse` selects the mouse.

use crate::hw::{rd32, wr32};

/// The mapped flash window at the data after the string pool (flash `0x86fa8`).
const POOL: u64 = 0xC000_0000_1FC8_6FA8;

unsafe extern "C" {
    fn fn_0677c(base: u64, mouse: u64);
    fn fn_067e0(base: u64, mouse: u64) -> u64;
    fn fn_068c8(code: u64, word: u64) -> u64;
    fn fn_0695c(base: u64, mouse: u64) -> i64;
    fn fn_06978(base: u64, mouse: u64, value: u64) -> i64;
    fn fn_0c2b4(base: u64, mouse: u64);
    fn fn_0c2d0(base: u64, mouse: u64, command: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b79c(microseconds: u64);
}

/// 0x677c: Waits until the device's write-pending bit (1 for the keyboard, 2 for the mouse) of the control word is
/// clear: twenty reads, 10 ms apart, the last one with nothing after it.
#[unsafe(export_name = "rb_fn_0677c")]
#[unsafe(link_section = ".text.fn_0677c")]
#[inline(never)]
pub unsafe extern "C" fn wait_write_ready(base: u64, mouse: u64) {
    unsafe {
        let bit = if mouse != 0 { 2 } else { 1 };
        for _ in 0..19 {
            if rd32(base + 156) & bit == 0 {
                return;
            }
            fn_6b79c(10000);
        }
        rd32(base + 156);
    }
}

/// 0x695c: The device's read word, sign-extended.
#[unsafe(export_name = "rb_fn_0695c")]
#[unsafe(link_section = ".text.fn_0695c")]
#[inline(never)]
pub unsafe extern "C" fn read_data(base: u64, mouse: u64) -> i64 {
    unsafe { rd32(base + if mouse != 0 { 164 } else { 160 }) as i32 as i64 }
}

/// 0x6978: Waits for the device to take a byte (0x677c), writes `value` to its write word and polls its read word up to
/// twenty times, 10 ms apart, until one of the top three bits is set. Returns the last read word, sign-extended.
#[unsafe(export_name = "rb_fn_06978")]
#[unsafe(link_section = ".text.fn_06978")]
#[inline(never)]
pub unsafe extern "C" fn send_byte(base: u64, mouse: u64, value: u64) -> i64 {
    unsafe {
        fn_0677c(base, mouse);
        let (write, read) = if mouse != 0 { (172, 164) } else { (168, 160) };
        wr32(base + write, value as u32);
        let mut left = 20;
        loop {
            fn_6b79c(10000);
            let v = rd32(base + read);
            left -= 1;
            if v & 0xE000_0000 != 0 || left == 0 {
                return v as i32 as i64;
            }
        }
    }
}

/// 0x68c8: 1 when one of the table's rows (four words from the pool, ending at a row whose first word is 0) fits `word`:
/// its first-word bit is set, its fourth-word bits are clear and the field its second word masks, shifted down by the third,
/// equals `code`. The rows are the three data bytes of a read word with their valid and error bits.
#[unsafe(export_name = "rb_fn_068c8")]
#[unsafe(link_section = ".text.fn_068c8")]
#[inline(never)]
pub unsafe extern "C" fn byte_matches(code: u64, word: u64) -> u64 {
    unsafe {
        let mut row = POOL + 1464;
        while rd32(row) != 0 {
            let valid = rd32(row) as i32 as i64 as u64;
            let mask = rd32(row + 4) as i32 as i64 as u64;
            let shift = rd32(row + 8);
            let bad = rd32(row + 12) as i32 as i64 as u64;
            if valid & word != 0 && bad & word == 0 && code == ((((mask & word) as u32) >> (shift & 31)) as i32 as i64 as u64) {
                return 1;
            }
            row += 16;
        }
        0
    }
}

/// 0x67e0: The keyboard LED test: five times over, for each of the bytes 2, 4, 1 and 0 sends 0xed, waits 20 ms and sends
/// the byte, each answered by 0xfa in the 0x6978 exchange. 1 when all are, else 0.
#[unsafe(export_name = "rb_fn_067e0")]
#[unsafe(link_section = ".text.fn_067e0")]
#[inline(never)]
pub unsafe extern "C" fn test_leds(base: u64, mouse: u64) -> u64 {
    unsafe {
        let mut outer = 5;
        while outer != 0 {
            // The data bytes 2, 4, 1, 0, packed so the high byte goes first.
            let mut bytes: u32 = 0x0204_0100;
            let mut left = 4;
            while left != 0 {
                if fn_068c8(250, fn_06978(base, mouse, 237) as u64) == 0 {
                    return 0;
                }
                fn_6b79c(20000);
                if fn_068c8(250, fn_06978(base, mouse, (bytes >> 24) as u64) as u64) == 0 {
                    return 0;
                }
                bytes <<= 8;
                left -= 1;
            }
            outer -= 1;
        }
        1
    }
}

/// 0xbdd4: The mouse self-test. Flushes the port (0xc2b4), sends the reset command 0xff (0xc2d0) and polls its read word
/// up to 21 times, 10 ms apart, until it holds 0xfc (failed) or 0xaa (passed). Prints the timeout or failure text and
/// returns 0, else returns 1, printing the pass text when bit 0 of `verbose` is set.
#[unsafe(export_name = "rb_fn_0bdd4")]
#[unsafe(link_section = ".text.fn_0bdd4")]
#[inline(never)]
pub unsafe extern "C" fn test_mouse(base: u64, mouse: u64, verbose: u64) -> u64 {
    unsafe {
        let keep = core::ptr::read_volatile(&verbose);
        fn_0c2b4(base, mouse);
        fn_0c2d0(base, mouse, 255);
        let mut left: i32 = 20;
        let v;
        loop {
            fn_6b79c(10000);
            let w = fn_0695c(base, mouse) as u64;
            if fn_068c8(252, w) != 0 || fn_068c8(170, w) != 0 {
                v = w;
                break;
            }
            left -= 1;
            if left == -1 {
                v = w;
                break;
            }
        }
        if left == 0 {
            fn_680cc(POOL + 2504);
            return 0;
        }
        if fn_068c8(252, v) != 0 {
            fn_680cc(POOL + 2536);
            return 0;
        }
        if keep & 1 != 0 {
            fn_680cc(POOL + 2560);
        }
        1
    }
}

/// 0xbf10: The keyboard self-test: as the mouse's (0xbdd4), and when it passes, runs the LED test (0x67e0). Prints the
/// timeout, failure or LED text and returns 0, else returns 1, printing the pass text when bit 0 of `verbose` is set.
#[unsafe(export_name = "rb_fn_0bf10")]
#[unsafe(link_section = ".text.fn_0bf10")]
#[inline(never)]
pub unsafe extern "C" fn test_keyboard(base: u64, mouse: u64, verbose: u64) -> u64 {
    unsafe {
        let keep = core::ptr::read_volatile(&verbose);
        fn_0c2b4(base, mouse);
        fn_0c2d0(base, mouse, 255);
        let mut left: i32 = 20;
        let v;
        loop {
            fn_6b79c(10000);
            let w = fn_0695c(base, mouse) as u64;
            if fn_068c8(252, w) != 0 || fn_068c8(170, w) != 0 {
                v = w;
                break;
            }
            left -= 1;
            if left == -1 {
                v = w;
                break;
            }
        }
        if left == 0 {
            fn_680cc(POOL + 2360);
            return 0;
        }
        if fn_068c8(252, v) != 0 {
            fn_680cc(POOL + 2400);
            return 0;
        }
        if fn_067e0(base, mouse) == 0 {
            fn_680cc(POOL + 2432);
            return 0;
        }
        if keep & 1 != 0 {
            fn_680cc(POOL + 2472);
        }
        1
    }
}
