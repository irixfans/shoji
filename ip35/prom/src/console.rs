//! The console subsystem (see subsystems.tsv): text output to the console ports, the monitor's value and
//! controller NVRAM commands and the --More-- pager. Scenarios are in tools/promdiff/scenarios_ip35_console1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr32, wr8, SgiPtr as _, SgiPtrMut as _, SgiPlain as _, SgiPlainMut as _};
use crate::c64;

/// The two text pools the PROM forms addresses in: flash `0x76fa8` and `0x6efa8` in the mapped window.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
const POOL_NAMES: u64 = 0xC000_0000_1FC6_EFA8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_03ad4() -> u64;
    fn fn_0d650(port: u64, s: u64) -> i64;
    fn fn_0d3b4(port: u64, c: u64) -> i64;
    fn fn_18ac0(addr: u64, offset: *mut u64) -> u64;
    fn fn_1a684(rec: *mut u64) -> i64;
    fn fn_1b4bc(node: u64, addr: u64, buf: *mut u8, n: u64) -> i64;
    fn fn_1b4d8(code: i64) -> u64;
    fn fn_1b714(node: u64, addr: u64, buf: *mut u8, n: u64) -> i64;
    fn fn_3c9ac(c: u64) -> u64;
    fn fn_3ca6c(c: u64) -> i64;
    fn fn_3ccb0(c: u64) -> i64;
    fn fn_3cefc(c: u64) -> i64;
    fn fn_3d28c(dev: u64) -> u64;
    fn fn_43968(buf: *mut u8, n: u64) -> u64;
    fn fn_43c78() -> u64;
    fn fn_5358c(node: u64, id: u64) -> u64;
    fn fn_5e784(node: u64) -> u64;
    fn fn_675f4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_683b8(s: *mut u8, rest: u64, base: u64) -> u64;
    fn fn_697bc(rec: u64) -> u64;
    fn fn_29474() -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_144b8(wait: u64) -> i64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
}

/// 0x63dc: Formats `addr` into the buffer `out` as `name+0xoffset`, `name` or `0xaddress`, by the name 0x18ac0
/// finds for it: an address in the boot PROM's window (0xbfc00000 to 0xbfcfffff) is first folded to its mapped alias.
#[unsafe(export_name = "rb_fn_063dc")]
#[unsafe(link_section = ".text.fn_063dc")]
#[inline(never)]
pub unsafe extern "C" fn format_address(addr: u64, out: u64) -> u64 {
    unsafe {
        let mut a = addr;
        if (0xFFFF_FFFF_BFC0_0000..0xFFFF_FFFF_BFD0_0000).contains(&addr) {
            a = (addr & 0x1FFF_FFFF) | 0xC000_0000_0000_0000;
        }
        let mut offset = c64!(0u64);
        let name = fn_18ac0(a, &mut offset);
        if name == 0 {
            fn_675f4(out, POOL_NAMES + 17840, a)
        } else if c64!(offset) != 0 {
            fn_675f4(out, POOL_NAMES + 17816, name, c64!(offset))
        } else {
            fn_675f4(out, POOL_NAMES + 17832, name)
        }
    }
}

/// 0xd650: Sends the text `s` (`<NULL>` when null) to the port `port` a character at a time through 0xd3b4. 0, or -1
/// when a character is refused.
#[unsafe(export_name = "rb_fn_0d650")]
#[unsafe(link_section = ".text.fn_0d650")]
#[inline(never)]
pub unsafe extern "C" fn put_string_to_port(port: u64, s: u64) -> i64 {
    unsafe {
        let mut p = if s == 0 { g!(-31376) + 23752 } else { s };
        loop {
            let c = rd8(p) as u64;
            if c == 0 {
                return 0;
            }
            if fn_0d3b4(port, c) < 0 {
                return -1;
            }
            p += 1;
        }
    }
}

/// 0xd6d0: 0xd650 on the port `$f5` holds.
#[unsafe(export_name = "rb_fn_0d6d0")]
#[unsafe(link_section = ".text.fn_0d6d0")]
#[inline(never)]
pub unsafe extern "C" fn put_string_to_current_port(s: u64) -> i64 {
    unsafe { fn_0d650(fn_03ad4(), s) }
}

/// 0x16354: Prints the PROM's banner line, with the text the doubleword at +8 of the PROM's data table points to.
#[unsafe(export_name = "rb_fn_16354")]
#[unsafe(link_section = ".text.fn_16354")]
#[inline(never)]
pub unsafe extern "C" fn print_banner() -> u64 {
    unsafe { fn_680cc(POOL + 12464, rd64(0xC000_0000_1FC8_A958 + 8)) }
}

/// 0x18ac0: The name of the symbol that covers `addr` (0x1a684 finds it), with `*offset` set to how far in `addr` lies;
/// 0 when there is none or `addr` is more than 8192 bytes past its start.
#[unsafe(export_name = "rb_fn_18ac0")]
#[unsafe(link_section = ".text.fn_18ac0")]
#[inline(never)]
pub unsafe extern "C" fn symbol_for_address(addr: u64, offset: *mut u64) -> u64 {
    unsafe {
        // SGI keeps `addr` and `offset` on the stack across the call; volatile slots do the same, which is the
        // two instructions that make the compiler's version fit.
        let mut rec = MaybeUninit::<[u64; 2]>::uninit();
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let r = rec.as_mut_ptr() as *mut u64;
        let k = keep.as_mut_ptr() as *mut u64;
        k.sgi_write(addr);
        k.add(1).sgi_write(offset as u64);
        r.add(1).sgi_wr(addr);
        if fn_1a684(r) == -1 {
            return 0;
        }
        let off = k.sgi_read().wrapping_sub(crate::hw::sgi_get(r.add(1)));
        crate::hw::sgi_put(k.add(1).sgi_read() as *mut u64, off);
        if off >= 8193 {
            return 0;
        }
        crate::hw::sgi_get(r)
    }
}

/// 0x1adec: The monitor's partition id command: with `set`, takes a value off the monitor's stack (0x3d28c) and makes it
/// the partition id of the node `$f5` holds (0x5358c); else prints the node's partition id (0x5e784).
#[unsafe(export_name = "rb_fn_1adec")]
#[unsafe(link_section = ".text.fn_1adec")]
#[inline(never)]
pub unsafe extern "C" fn partition_id_command(dev: u64, set: u64) -> u64 {
    unsafe {
        if set != 0 {
            let v = fn_3d28c(dev);
            fn_5358c(fn_03ad4(), v as i32 as i64 as u64)
        } else {
            fn_680cc(POOL + 11448, fn_5e784(fn_03ad4()))
        }
    }
}

/// 0x1b71c: The monitor's system controller NVRAM command, on the 2 KiB the controller keeps. Values come off the monitor's
/// stack: the address, under it a byte (`mode` 2 or more) and under that a count (`mode` 3 or more, else 1). `mode` below 2
/// shows each byte as `address: value ` and reads a line: empty goes on to the next byte, a hexadecimal number replaces it
/// and goes on, anything else ends. `mode` 2 or more writes the byte to that many addresses. An address of 0x800 or more
/// is reported out of range; a controller error ends the command with its text.
#[unsafe(export_name = "rb_fn_1b71c")]
#[unsafe(link_section = ".text.fn_1b71c")]
#[inline(never)]
pub unsafe extern "C" fn modify_controller_nvram(dev: u64, mode: u64) {
    unsafe {
        let count = if mode >= 3 { fn_3d28c(dev) } else { 1 };
        let value = if mode >= 2 { fn_3d28c(dev) as u8 } else { 0 };
        let mut addr = fn_3d28c(dev);
        let node = fn_03ad4();
        let mut scratch = MaybeUninit::<[u8; 88]>::uninit();
        let buf = scratch.as_mut_ptr() as *mut u8;
        if mode < 2 {
            loop {
                if addr >= 2048 {
                    fn_680cc(POOL + 10784, addr);
                    return;
                }
                let rc = fn_1b714(node, addr, buf, 1);
                if rc < 0 {
                    fn_680cc(POOL + 10840, fn_1b4d8(rc));
                    return;
                }
                fn_680cc(POOL + 10888, addr, *buf as u64);
                if fn_43968(buf.add(8), 80) == 0 {
                    return;
                }
                let c = *buf.add(8);
                if c != 0 {
                    if !c.is_ascii_hexdigit() {
                        return;
                    }
                    *buf = fn_683b8(buf.add(8), 0, 16) as u8;
                    let rc = fn_1b4bc(node, addr, buf, 1);
                    if rc < 0 {
                        fn_680cc(POOL + 10904, fn_1b4d8(rc));
                        return;
                    }
                }
                addr += 1;
            }
        }
        if count == 0 {
            return;
        }
        let end = count.wrapping_add(addr);
        *buf = value;
        loop {
            if addr >= 2048 {
                fn_680cc(POOL + 10784, addr);
                return;
            }
            let rc = fn_1b4bc(node, addr, buf, 1);
            if rc < 0 {
                fn_680cc(POOL + 10904, fn_1b4d8(rc));
                return;
            }
            addr += 1;
            if addr == end {
                return;
            }
        }
    }
}

/// 0x23368: Prints a route error message: `route: error: <msg>!`.
#[unsafe(export_name = "rb_fn_23368")]
#[unsafe(link_section = ".text.fn_23368")]
#[inline(never)]
pub unsafe extern "C" fn print_route_error(msg: u64) -> u64 {
    unsafe { fn_680cc(g!(-31608) + 21704, msg) }
}

/// 0x289a4: Prints the 15 rows of the crosstalk request buffer registers (four doublewords from +0x400400 on, 32 bytes
/// apart) under a heading, with the row number: of the node whose number is the low halfword of a value taken off the
/// monitor's stack (0x3d28c) when `remote` is set, else of this node.
#[unsafe(export_name = "rb_fn_289a4")]
#[unsafe(link_section = ".text.fn_289a4")]
#[inline(never)]
pub unsafe extern "C" fn print_crb_table(dev: u64, remote: u64) -> u64 {
    unsafe {
        let base = if remote != 0 {
            let node = fn_3d28c(dev) as i16 as i64 as u64;
            (node << 33).wrapping_add(g!(-32680))
        } else {
            g!(-32424)
        };
        let mut r = fn_680cc(g!(-31496) + 7152);
        let mut p = base + 0x40_0000;
        for i in 0..15u64 {
            let a = rd64(p + 1024);
            let b = rd64(p + 1032);
            let c = rd64(p + 1040);
            let d = rd64(p + 1048);
            r = fn_680cc(g!(-31496) + 7224, i, a, b, c, d);
            p += 32;
        }
        r
    }
}

/// 0x29498: When the controller revision is readable (0x29474), prints that it is switching to the ELSC UART, makes the
/// record at +496 of the PROM's data table the console port (0x697bc) and ends the line; else prints that the ELSC is
/// not responding.
#[unsafe(export_name = "rb_fn_29498")]
#[unsafe(link_section = ".text.fn_29498")]
#[inline(never)]
pub unsafe extern "C" fn switch_console_to_elsc() -> u64 {
    unsafe {
        if fn_29474() != 0 {
            fn_680cc(g!(-31496) + 6560);
            fn_697bc(g!(-31480) + 496);
            fn_3c9ac(10)
        } else {
            fn_680cc(g!(-31496) + 6584)
        }
    }
}

/// 0x3bd7c: Takes a value off the monitor's stack (0x3d28c) and prints it on a line in `base` 16, 10, 8 or 2 (hexadecimal
/// with its symbol, decimal, and octal and binary with their prefixes). SGI's code prints any other base with a format
/// word it never set; this prints it as base 16.
#[unsafe(export_name = "rb_fn_3bd7c")]
#[unsafe(link_section = ".text.fn_3bd7c")]
#[inline(never)]
pub unsafe extern "C" fn print_popped_value(dev: u64, base: u64) -> u64 {
    unsafe {
        let pool = g!(-31400);
        let fmt = match base {
            10 => pool + 1000,
            8 => pool + 1008,
            2 => pool + 1016,
            _ => pool + 992,
        };
        fn_680cc(fmt, fn_3d28c(dev))
    }
}

/// Defines a routine that sends the text `s` (`<NULL>` when null) to a character routine a character at a time: 0, or -1
/// when it refuses one.
macro_rules! put_string {
    ($doc:literal, $sym:literal, $sec:literal, $fn:ident, $putc:ident) => {
        #[doc = $doc]
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[inline(never)]
        pub unsafe extern "C" fn $fn(s: u64) -> i64 {
            unsafe {
                let mut p = if s == 0 { g!(-31376) + 23752 } else { s } as *const u8;
                loop {
                    let c = *p;
                    p = p.add(1);
                    if c == 0 {
                        return 0;
                    }
                    if $putc(c as u64) < 0 {
                        return -1;
                    }
                }
            }
        }
    };
}

put_string!("0x3cb2c: Sends the text `s` (`<NULL>` when null) to the console UART a character at a time (0x3ca6c). 0, or -1 when a character is refused.",
    "rb_fn_3cb2c", ".text.fn_3cb2c", put_string_uart, fn_3ca6c);
put_string!("0x3cd74: 0x3cb2c through 0x3ccb0, the second copy of the UART character routine.",
    "rb_fn_3cd74", ".text.fn_3cd74", put_string_uart_b, fn_3ccb0);
put_string!("0x3d080: 0x3cb2c through 0x3cefc, the character routine that starts from this processor's slice number.",
    "rb_fn_3d080", ".text.fn_3d080", put_string_slice_console, fn_3cefc);

/// 0x3d304: Counts a line of output in the word at `count`; when the count reaches `limit` prints `--More--` and waits
/// for a key (0x43c78), then blanks the line. q, Q or Control-C gives 0 and leaves the count; Return or Line feed sets it to
/// `limit - 1` (one more line); space clears it. 1 to go on.
#[unsafe(export_name = "rb_fn_3d304")]
#[unsafe(link_section = ".text.fn_3d304")]
#[inline(never)]
pub unsafe extern "C" fn page_output(count: u64, limit: u64) -> u64 {
    unsafe {
        let n = (rd32(count) as i32).wrapping_add(1);
        wr32(count, n as u32);
        if n as i64 as u64 != limit {
            return 1;
        }
        fn_680cc(g!(-30376) + 23976);
        let mut c;
        loop {
            c = fn_43c78();
            if matches!(c, 13 | 10 | 113 | 81 | 32 | 3) {
                break;
            }
        }
        fn_3c9ac(13);
        for _ in 0..10 {
            fn_3c9ac(32);
        }
        fn_3c9ac(13);
        if matches!(c, 113 | 81 | 3) {
            return 0;
        }
        let next = if c == 13 || c == 10 { (limit as u32).wrapping_sub(1) } else { 0 };
        wr32(count, next);
        1
    }
}

/// 0x18c8c: Writes the text of `addr` at `buf`: the symbol that covers it (0x18ac0) and its offset as `name+0xNNNN`, the
/// bare name when the offset is 0 and `omit_zero` is set, and plain hexadecimal when there is no symbol. Returns `buf`.
#[unsafe(export_name = "rb_fn_18c8c")]
#[unsafe(link_section = ".text.fn_18c8c")]
#[inline(never)]
pub unsafe extern "C" fn format_symbol_address(addr: u64, buf: u64, omit_zero: u64) -> u64 {
    unsafe {
        let mut offset = MaybeUninit::<u64>::uninit();
        let name = fn_18ac0(addr, offset.as_mut_ptr());
        if name == 0 {
            fn_675f4(buf, POOL_NAMES + 17840, addr);
        } else if crate::hw::sgi_get(offset.as_ptr()) == 0 && omit_zero != 0 {
            fn_675f4(buf, POOL_NAMES + 17832, name);
        } else {
            fn_675f4(buf, POOL_NAMES + 17848, name, crate::hw::sgi_get(offset.as_ptr()));
        }
        buf
    }
}

/// 0x67dc8: `(buf, size, wait, default)`: reads a line of at most `size - 1` characters from the console into `buf`, echoing it.
/// Backspace and delete rub out one character, ^U the line, ^R reprints it, tab pads with blanks to a multiple of 8, a backslash
/// before return continues the line and ^C gives 0 with `buf` emptied; anything else unprintable, or a full line, rings the bell.
/// A `wait` that runs out before the first key, or an empty line with a default whose first byte is non-zero, prints and copies
/// the default (null is the text at a fixed pool offset) and gives `buf`.
#[unsafe(export_name = "rb_fn_67dc8")]
#[unsafe(link_section = ".text.fn_67dc8")]
#[inline(never)]
pub unsafe extern "C" fn read_edited_line(buf: u64, size: u64, wait: u64, default: u64) -> u64 {
    unsafe {
        let default = if default == 0 { POOL_NAMES + 11232 } else { default };
        let end = buf.wrapping_add(size).wrapping_sub(1);
        let mut p = buf;
        let mut c = fn_144b8(wait);
        loop {
            if c < 0 {
                break;
            }
            match c {
                3 => {
                    fn_3c9ac(94);
                    fn_3c9ac(67);
                    fn_3c9ac(10);
                    wr8(buf, 0);
                    return 0;
                }
                8 | 127 => {
                    asm!("/* {0} */", inout(reg) p, options(nomem, nostack, preserves_flags));
                    if buf < p {
                        p -= 1;
                        fn_3c9ac(8);
                        fn_3c9ac(32);
                        fn_3c9ac(8);
                    } else {
                        fn_3c9ac(7);
                    }
                }
                9 => loop {
                    if p >= end {
                        fn_3c9ac(7);
                        break;
                    }
                    wr8(p, b' ');
                    p += 1;
                    fn_3c9ac(32);
                    if (p - buf) & 7 == 0 {
                        break;
                    }
                },
                10 | 13 => {
                    asm!("/* {0} */", inout(reg) p, options(nomem, nostack, preserves_flags));
                    if buf < p && rd8(p - 1) == b'\\' {
                        wr8(p - 1, b'\n');
                        fn_3c9ac(10);
                        c = fn_144b8(0);
                        continue;
                    }
                    wr8(p, 0);
                    if rd8(buf) != 0 || rd8(default) == 0 {
                        fn_3c9ac(10);
                        return buf;
                    }
                    break;
                }
                18 => {
                    fn_3c9ac(10);
                    let mut q = buf;
                    while q != p {
                        fn_3c9ac(rd8(q) as u64);
                        q += 1;
                    }
                }
                21 => {
                    let n = p.wrapping_sub(buf);
                    for _ in 0..n {
                        fn_3c9ac(8);
                        fn_3c9ac(32);
                        fn_3c9ac(8);
                    }
                    p = buf;
                }
                32..=126 if p < end => {
                    wr8(p, c as u8);
                    p += 1;
                    fn_3c9ac(c as u64);
                }
                _ => {
                    fn_3c9ac(7);
                }
            }
            c = fn_144b8(0);
        }
        fn_680cc(POOL_NAMES + 11244, default);
        fn_675c8(buf, default);
        buf
    }
}
