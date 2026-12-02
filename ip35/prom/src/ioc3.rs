//! The IOC3 keyboard and mouse port (see subsystems.tsv): the byte exchange with the two PS/2 devices and their
//! self-tests, then the serial port's set-up and receive routines. Scenarios are in
//! tools/ip27prom-diff/scenarios_ip35_unknown_r5.py and scenarios_ip35_ioc3_r7.py.
//!
//! `base` is the IOC3 register block; the port's registers are the control and status word at +156, then a read and a
//! write word per device (keyboard +160 and +168, mouse +164 and +172). `mouse` selects the mouse.

use core::arch::asm;
use core::hint::assert_unchecked;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr8};

/// The mapped flash window at the data after the string pool (flash `0x86fa8`).
const POOL: u64 = 0xC000_0000_1FC8_6FA8;

/// The string pool at flash `0x6efa8`.
const TEXTS: u64 = 0xC000_0000_1FC6_EFA8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_0677c(base: u64, mouse: u64);
    fn fn_067e0(base: u64, mouse: u64) -> u64;
    fn fn_03aa4(value: u64);
    fn fn_040e0(count: u64);
    fn fn_068c8(code: u64, word: u64) -> u64;
    fn fn_0695c(base: u64, mouse: u64) -> i64;
    fn fn_06978(base: u64, mouse: u64, value: u64) -> i64;
    fn fn_0c2b4(base: u64, mouse: u64);
    fn fn_0c2d0(base: u64, mouse: u64, command: u64);
    fn fn_29c4c(rate: u64) -> u64;
    fn fn_29c88(uart: u64, rec: u64);
    fn fn_29dd4(rec: u64);
    fn fn_66d3c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b73c() -> u64;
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

/// 0xc2b4: Reads the device's read word and drops it, to empty what the port holds. SGI's keyboard path leaves the word in
/// `$v0`; no caller looks at it.
#[unsafe(export_name = "rb_fn_0c2b4")]
#[unsafe(link_section = ".text.fn_0c2b4")]
#[inline(never)]
pub unsafe extern "C" fn flush_read_word(base: u64, mouse: u64) {
    unsafe {
        rd32(base + if mouse != 0 { 164 } else { 160 });
    }
}

/// 0xc2d0: Writes `value` to the device's write word, with no wait for the port (0x6978 waits).
#[unsafe(export_name = "rb_fn_0c2d0")]
#[unsafe(link_section = ".text.fn_0c2d0")]
#[inline(never)]
pub unsafe extern "C" fn write_data(base: u64, mouse: u64, value: u64) {
    unsafe { wr32(base + if mouse != 0 { 172 } else { 168 }, value as u32) }
}

/// 0xc2ec: The control and status word's register test: writes each of eight patterns (`0x5a5a5a5a`, `0xa5a5a5a5`,
/// `0xcccccccc`, `0x33333333`, `0xf0f0f0f0`, `0x0f0f0f0f`, all ones, zero) to the word at +156 and reads it back, comparing
/// only the bits `0xfc3cc0`. 1 when all read back, else prints the failure and, when bit 0 of `verbose` is set, the
/// expected and read values, and returns 0. Bit 0 of `verbose` also prints the heading first.
#[unsafe(export_name = "rb_fn_0c2ec")]
#[unsafe(link_section = ".text.fn_0c2ec")]
#[inline(never)]
pub unsafe extern "C" fn test_control_register(base: u64, verbose: u64) -> u64 {
    unsafe {
        // Stored one by one as SGI does; as a constant array the compiler builds each pair of words in registers.
        let mut patterns = MaybeUninit::<[u32; 8]>::uninit();
        let pat = patterns.as_mut_ptr() as *mut u32;
        pat.add(0).write_volatile(0x5A5A5A5A);
        pat.add(1).write_volatile(0xA5A5A5A5);
        pat.add(2).write_volatile(0xCCCCCCCC);
        pat.add(3).write_volatile(0x33333333);
        pat.add(4).write_volatile(0xF0F0F0F0);
        pat.add(5).write_volatile(0x0F0F0F0F);
        pat.add(6).write_volatile(0xFFFFFFFF);
        pat.add(7).write_volatile(0x0);
        let verbose = verbose & 1;
        if verbose != 0 {
            fn_680cc(POOL + 2224);
        }
        for i in 0..8 {
            let wrote = (pat.add(i).read_volatile() & 0xFC_3CC0) as u64;
            wr32(base + 156, wrote as u32);
            let read = (rd32(base + 156) & 0xFC_3CC0) as u64;
            if read != wrote {
                fn_680cc(POOL + 2272);
                if verbose != 0 {
                    fn_680cc(POOL + 2304, wrote, read);
                }
                return 0;
            }
        }
        1
    }
}

/// 0xc084: Finds out what is on the port by asking it to identify itself. Flushes the port (0xc2b4), sends the read-ID
/// command 0xf2 (0x6978) and sorts the bytes of the reply (the three byte positions of the 0x68c8 table) by value: 0xfa, 0xab
/// and 0x47 are counted; 0x83 after an 0xfa and an 0xab, or 0x53 after an 0xfa and a 0x47, make it a keyboard (0); any
/// other byte with the value 0 after an 0xfa makes it a mouse (1). Up to three tries, when nothing is recognised: with an
/// 0xfa seen it waits 300 ms and reads the port again, else it flushes and asks again. 13 when nothing is recognised.
#[unsafe(export_name = "rb_fn_0c084")]
#[unsafe(link_section = ".text.fn_0c084")]
#[inline(never)]
pub unsafe extern "C" fn identify_device(base: u64, mouse: u64) -> u64 {
    unsafe {
        fn_0c2b4(base, mouse);
        let mut reply = fn_06978(base, mouse, 242) as u32;
        let (mut acks, mut ab, mut b47) = (0u32, 0u32, 0u32);
        let mut kind = 13u64;
        let mut tries = 0;
        loop {
            let mut row = POOL + 1464;
            while rd32(row) != 0 {
                let (valid, mask, shift, bad) = (rd32(row), rd32(row + 4), rd32(row + 8), rd32(row + 12));
                row += 16;
                if reply & valid == 0 || reply & bad != 0 {
                    continue;
                }
                match (reply & mask) >> (shift & 31) {
                    250 => acks += 1,
                    171 => ab += 1,
                    131 => {
                        if acks != 0 && ab != 0 {
                            kind = 0;
                        }
                    }
                    71 => b47 += 1,
                    83 => {
                        if acks != 0 && b47 != 0 {
                            kind = 0;
                        }
                    }
                    0 => {
                        if acks != 0 {
                            kind = 1;
                        }
                    }
                    _ => {}
                }
            }
            if kind == 13 {
                if acks == 0 {
                    fn_0c2b4(base, mouse);
                    reply = fn_06978(base, mouse, 242) as u32;
                } else {
                    fn_6b79c(300_000);
                    reply = fn_0695c(base, mouse) as u32;
                }
            }
            tries += 1;
            if tries == 3 || kind != 13 {
                return kind;
            }
        }
    }
}

/// 0x29c88: Sets up the 16550-style serial port at `uart` from the port record `rec` (baud rate, a halfword at +24, 9600 when it
/// is not one of the supported rates; a pointer at +48 to the register block whose word at +36 selects a 66.67 or 33.33 MHz
/// clock by bits 0x30). Prints the base address, waits up to 10 ms for the transmitter to empty, then loads the divisor
/// (8 * baud + clock) / (16 * baud) with the divisor latch open, 8 data bits, and the FIFO and modem controls, each write
/// followed by a 200-count wait.
#[unsafe(export_name = "rb_fn_29c88")]
#[unsafe(link_section = ".text.fn_29c88")]
#[inline(never)]
pub unsafe extern "C" fn init_uart_port(uart: u64, rec: u64) {
    unsafe {
        let rate = rd16(rec + 24) as i16 as i64;
        let regs = rd64(rec + 48);
        let baud = if fn_29c4c(rate as u64) != 0 { rate } else { 9600 };
        let clock: i64 = if rd32(regs + 36) & 0x30 != 0 { 66_666_667 } else { 33_333_333 };
        fn_66d3c(g!(-31512) + 23760, uart);
        let deadline = fn_6b73c() + 10000;
        while rd8(uart + 5) & 0x40 == 0 && fn_6b73c() < deadline {
            fn_040e0(200);
        }
        wr8(uart + 3, 0x80);
        fn_040e0(200);
        // SGI's division traps on a zero divisor; the supported rates are all non-zero.
        assert_unchecked(baud > 0);
        let divisor = (baud * 8 + clock) / (baud * 16);
        wr8(uart + 1, (divisor >> 8) as u8);
        fn_040e0(200);
        wr8(uart, divisor as u8);
        fn_040e0(200);
        wr8(uart + 3, 3);
        fn_040e0(200);
        wr8(uart + 1, 0);
        fn_040e0(200);
        wr8(uart + 2, 1);
        fn_040e0(200);
        wr8(uart + 2, 7);
        wr8(uart + 4, 3);
    }
}

/// 0x29dd4: Sets bits 1 and 2 of the word at +4 of the register block the record points to (at +8) and writes 0xff00 to
/// its word at +12.
#[unsafe(export_name = "rb_fn_29dd4")]
#[unsafe(link_section = ".text.fn_29dd4")]
#[inline(never)]
pub unsafe extern "C" fn set_port_block_bits(rec: u64) {
    unsafe {
        let block = rd64(rec + 8);
        wr32(block + 4, rd32(block + 4) | 6);
        wr32(block + 12, 0xFF00);
    }
}

/// 0x2aee0: Reads one byte from the serial port at `uart`: polls the line status byte (+5) for data ready, 20 us after each
/// read, up to 1000 times. When none comes, prints a timeout line naming `who` and port letter `'A' + port`. Waits 10 ms
/// more and returns the receive byte (+0).
#[unsafe(export_name = "rb_fn_2aee0")]
#[unsafe(link_section = ".text.fn_2aee0")]
#[inline(never)]
pub unsafe extern "C" fn receive_byte(uart: u64, port: u64, who: u64) -> u64 {
    unsafe {
        let mut tries = 0;
        let mut ready = false;
        while tries != 1000 {
            let status = rd8(uart + 5);
            fn_6b79c(20);
            tries += 1;
            if status & 1 != 0 {
                ready = true;
                break;
            }
        }
        if !ready {
            fn_680cc(g!(-31488) + 25872, who, port + 65);
        }
        fn_6b79c(10000);
        rd8(uart) as u64
    }
}

/// 0x2af7c: Writes the low byte of `value` to the byte at `addr`.
#[unsafe(export_name = "rb_fn_2af7c")]
#[unsafe(link_section = ".text.fn_2af7c")]
#[inline(never)]
pub unsafe extern "C" fn write_byte(addr: u64, value: u64) {
    unsafe { wr8(addr, value as u8) }
}

/// 0x2af84: Resets the port block at `base`: writes 1 then 0 to the word at +32, clears bit 30 of the word at +40, writes 0xf
/// to +32, 0 to +56 and 0x1000f0 to +48.
#[unsafe(export_name = "rb_fn_2af84")]
#[unsafe(link_section = ".text.fn_2af84")]
#[inline(never)]
pub unsafe extern "C" fn reset_port_block(base: u64) {
    unsafe {
        wr32(base + 32, 1);
        wr32(base + 32, 0);
        wr32(base + 40, rd32(base + 40) & !0x4000_0000);
        wr32(base + 32, 0xF);
        wr32(base + 56, 0);
        wr32(base + 48, 0x10_00F0);
    }
}

/// 0x66810: Prints the address and value of the control word at +32 of the block the record points to (at +16), sets that
/// block's bits (0x29dd4), clears its word at +56, writes 0x100030 to +48 and sets up the serial port the record's first word
/// holds (0x29c88). Also copies that port address into `$f4` (0x3aa4).
#[unsafe(export_name = "rb_fn_66810")]
#[unsafe(link_section = ".text.fn_66810")]
#[inline(never)]
pub unsafe extern "C" fn report_serial_control(rec: u64) {
    unsafe {
        let uart = rd64(rec);
        fn_03aa4(uart);
        let block = rd64(rec + 16);
        fn_66d3c(TEXTS + 23912, block + 32);
        fn_29dd4(rec);
        fn_66d3c(TEXTS + 23944, rd32(block + 32) as i32 as u64);
        wr32(block + 56, 0);
        wr32(block + 48, 0x10_0030);
        fn_29c88(uart, rec);
    }
}
