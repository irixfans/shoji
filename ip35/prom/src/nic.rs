//! The Dallas 1-wire part ("NIC") subsystem (see subsystems.tsv): the bit and byte transfers over the bus operation, the
//! CRC16, the Match ROM and page reads, and the text and board record helpers. Scenarios are in
//! tools/promdiff/scenarios_ip35_nic1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd8, rd16, rd32, rd64, wr8, wr16, wr32, wr64};
use crate::c64;

/// The bus operation a port record holds at +0 (its context is at +8): `(context, low time, wait, recovery)` in
/// microseconds, giving the sampled bit or a negative status.
type BusOp = unsafe extern "C" fn(ctx: u64, a: u64, b: u64, c: u64) -> i64;

/// The hexadecimal digit table inside the string pool, as the PROM forms its address.
const HEX_DIGITS: u64 = 0xC000_0000_1FC8_41C8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

// The count is a byte here: as a doubleword the compiler spends two shifts on its zero extension.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn fn_03ad4() -> u64;
    fn fn_1ad48(addr: u64, out: u64, a2: u64) -> i64;
    fn fn_1b4d8(code: i64) -> u64;
    fn fn_3d28c(dev: u64) -> u64;
    fn fn_500a8(tbl: u64, entry: u64, mode: u64, arg: u64) -> u64;
    fn fn_502d8(tbl: u64, entry: u64, mode: u64, arg: u64) -> u64;
    fn fn_63e18(tbl: u64, entry: u64) -> u64;
    fn fn_640f4(tbl: u64, address: i32) -> i64;
    fn fn_65f14(node: u64, out: u64) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_503d8(handle: u64, rec: u64, flags: u64) -> u64;
    fn fn_509b8(index: u64, out: u64);
    fn fn_50934(node: u64, size: u64) -> u64;
    fn fn_50b14(restart: u64) -> u64;
    fn fn_50ec8(tbl: u64, key: u64, first: *mut u64, second: *mut u64, id: u64, flag: u64) -> u64;
    fn fn_52188(tbl: u64, rec: u64, flag: u64) -> u64;
    fn fn_675a0(s: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_50758(rec: u64, src: u64, arg: u64, flags: u64) -> u64;
    fn fn_64be8(dst: u64, src: u64, n: u8);
    fn fn_6b73c() -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_29f44(byte: u64, crc: u64);
    fn fn_29fb8(port: u64) -> i64;
    fn fn_2a024(port: u64, family: u64, serial: u64, crc: u64) -> i64;
    fn fn_2a164(port: u64, family: u64, serial: u64, crc: u64, first: u64, map: u64, out: u64) -> i64;
    fn fn_2a2ec(port: u64, bit: u64) -> i64;
    fn fn_2a32c(port: u64) -> i64;
    fn fn_2a358(port: u64, byte: u64) -> i64;
    fn fn_2ab6c(port: u64) -> i64;
    fn fn_1d408(fallback: u64) -> u64;
}

/// 0x1c9d4: Copies ten length-prefixed fields (length in the low six bits) from the bytes at `*pp` into `rec`, each length
/// byte at +97, +104, +112, +120, +128, +136, +144, +152, +161 and +170 and its text 3 bytes on (4 for the second to
/// the eighth, 1 for the ninth and tenth), with 0x64be8, and advances `*pp` past them.
#[unsafe(export_name = "rb_fn_1c9d4")]
#[unsafe(link_section = ".text.fn_1c9d4")]
#[inline(never)]
pub unsafe extern "C" fn copy_ten_fields(pp: u64, rec: u64) {
    unsafe {
        let mut p = rd64(pp);
        macro_rules! field {
            ($len:expr, $data:expr, $at:expr) => {{
                let n = rd8(p + $at);
                wr8(rec + $len, n);
                fn_64be8(rec + $data, p + $at + 1, n & 0x3F);
                p += $at;
                p += (rd8(rec + $len) & 0x3F) as u64;
            }};
        }
        field!(97, 100, 0);
        field!(104, 108, 1);
        field!(112, 116, 1);
        field!(120, 124, 1);
        field!(128, 132, 1);
        field!(136, 140, 1);
        field!(144, 148, 1);
        field!(152, 153, 1);
        field!(161, 162, 1);
        field!(170, 171, 1);
        wr64(pp, p + 1);
    }
}

/// 0x1d408: One pseudo-random character from the microsecond timer modulo 37 (36 when `fallback` is 0): a digit, an
/// upper-case letter or, for the 37th value, `fallback` itself.
#[unsafe(export_name = "rb_fn_1d408")]
#[unsafe(link_section = ".text.fn_1d408")]
#[inline(never)]
pub unsafe extern "C" fn random_text_char(fallback: u64) -> u64 {
    unsafe {
        let modulus = if fallback == 0 { 36 } else { 37 };
        let r = (fn_6b73c() % modulus) & 0xFF;
        if r < 10 {
            (r + 48) & 0xFF
        } else if r < 36 {
            (r + 55) & 0xFF
        } else {
            fallback
        }
    }
}

/// 0x1d478: Writes six characters at `dst`: the six low hexadecimal digits of `value`, most significant first, or six
/// random characters (0x1d408) when `value` is 0.
#[unsafe(export_name = "rb_fn_1d478")]
#[unsafe(link_section = ".text.fn_1d478")]
#[inline(never)]
pub unsafe extern "C" fn write_id_text(dst: u64, value: u64) {
    unsafe {
        if value == 0 {
            for i in 0..6 {
                wr8(dst + i, fn_1d408(0) as u8);
            }
            return;
        }
        let mut v = value;
        let mut p = dst + 6;
        while p != dst {
            p -= 1;
            wr8(p, rd8(HEX_DIGITS + (v & 0xF)));
            v >>= 4;
        }
    }
}

/// 0x29f44: Adds `byte` to the Dallas CRC16 (polynomial 0xa001) in the halfword at `crc`; the parity of the byte mixed
/// with the low byte comes from a table of 16 words at `gp[-31480] + 889696`, one lookup per nibble. The halfword is
/// stored after each step, as SGI's does.
#[unsafe(export_name = "rb_fn_29f44")]
#[unsafe(link_section = ".text.fn_29f44")]
#[inline(never)]
pub unsafe extern "C" fn crc16_add_byte(byte: u64, crc: u64) {
    unsafe {
        let c = rd16(crc) as u64;
        let x = (byte ^ c) & 0xFF;
        let table = g!(-31480) + 889696;
        let odd = rd32(table + (x >> 4) * 4) != rd32(table + (x & 0xF) * 4);
        let mut r = c >> 8;
        wr16(crc, r as u16);
        if odd {
            r ^= 0xC001;
            wr16(crc, r as u16);
        }
        wr16(crc, (r ^ (x << 6) ^ (x << 7)) as u16);
    }
}

/// 0x29fb8: Reads eight bits from the port (0x2a32c), least significant first; a negative bit read is returned at once.
#[unsafe(export_name = "rb_fn_29fb8")]
#[unsafe(link_section = ".text.fn_29fb8")]
#[inline(never)]
pub unsafe extern "C" fn onewire_read_byte(port: u64) -> i64 {
    unsafe {
        let mut v: i64 = 0;
        for i in 0..8 {
            let bit = fn_2a32c(port);
            if bit < 0 {
                return bit;
            }
            v |= ((bit as u32) << i) as i32 as i64;
        }
        v
    }
}

/// 0x2a2ec: Sends one bit through the port's bus operation: a 1 is a low time of 6 and a wait of 110, a 0 is 80 and 30.
#[unsafe(export_name = "rb_fn_2a2ec")]
#[unsafe(link_section = ".text.fn_2a2ec")]
#[inline(never)]
pub unsafe extern "C" fn nic_write_bit(port: u64, bit: u64) -> i64 {
    unsafe {
        let op: BusOp = core::mem::transmute(rd64(port));
        let one = bit != 0;
        op(rd64(port + 8), if one { 6 } else { 80 }, if one { 110 } else { 30 }, 0)
    }
}

/// 0x2a32c: Reads one bit through the port's bus operation (a low time of 6, a wait of 13, a recovery of 100).
#[unsafe(export_name = "rb_fn_2a32c")]
#[unsafe(link_section = ".text.fn_2a32c")]
#[inline(never)]
pub unsafe extern "C" fn nic_read_bit(port: u64) -> i64 {
    unsafe {
        let op: BusOp = core::mem::transmute(rd64(port));
        op(rd64(port + 8), 6, 13, 100)
    }
}

/// 0x2a358: Writes the eight bits of `byte` to the port (0x2a2ec), least significant first; stops at a negative status.
#[unsafe(export_name = "rb_fn_2a358")]
#[unsafe(link_section = ".text.fn_2a358")]
#[inline(never)]
pub unsafe extern "C" fn onewire_write_byte(port: u64, byte: u64) -> i64 {
    unsafe {
        for i in 0..8 {
            let r = fn_2a2ec(port, (byte & (1 << i)) & 0xFF);
            if r < 0 {
                return r;
            }
        }
        0
    }
}

/// 0x2a024: Resets the bus (0x2ab6c) and selects one part: Match ROM (0x55), the family code at `family`, the six serial
/// bytes at `serial` from the last to the first and the CRC byte at `crc`. 0 when done, 4 when no part answers the reset
/// (after a message), a negative status from the bus as it is.
#[unsafe(export_name = "rb_fn_2a024")]
#[unsafe(link_section = ".text.fn_2a024")]
#[inline(never)]
pub unsafe extern "C" fn nic_match_rom(port: u64, family: u64, serial: u64, crc: u64) -> i64 {
    unsafe {
        let r = fn_2ab6c(port);
        if r < 0 {
            return r;
        }
        if r != 0 {
            fn_680cc(g!(-31464) + 7520);
            return 4;
        }
        let r = fn_2a358(port, 0x55);
        if r < 0 {
            return r;
        }
        let r = fn_2a358(port, rd8(family) as u64);
        if r < 0 {
            return r;
        }
        for i in (0..6).rev() {
            let r = fn_2a358(port, rd8(serial + i) as u64);
            if r < 0 {
                return r;
            }
        }
        let r = fn_2a358(port, rd8(crc) as u64);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x2a164: Follows the redirection map (a byte per page, 0xff for none, else the complement of the next page) from
/// page `first`, selects the part (0x2a024), sends Read Memory (0xf0) and the page's address (page << 5), then reads 32
/// bytes into `out` (after a dummy byte for family 9) and checks their CRC16. 0 when done, 3 for a bad CRC, 5 for a
/// redirection loop of 63 hops (after a message), else the status of the part select or the bus.
#[unsafe(export_name = "rb_fn_2a164")]
#[unsafe(link_section = ".text.fn_2a164")]
#[inline(never)]
pub unsafe extern "C" fn nic_read_page(port: u64, family: u64, serial: u64, crc: u64, first: u64, map: u64, out: u64) -> i64 {
    unsafe {
        let mut page = first;
        let mut link = rd8(map + page);
        let mut hops = 0;
        while link != 0xFF {
            page = !(link as u64) & 0xFF;
            if hops == 63 {
                fn_680cc(g!(-31464) + 7592);
                return 5;
            }
            link = rd8(map + page);
            hops += 1;
        }
        let r = fn_2a024(port, family, serial, crc);
        if r != 0 {
            return r;
        }
        let r = fn_2a358(port, 0xF0);
        if r < 0 {
            return r;
        }
        let addr = (page << 5) as u32;
        let r = fn_2a358(port, (addr & 0xFF) as u64);
        if r < 0 {
            return r;
        }
        let r = fn_2a358(port, ((addr as i32 >> 8) & 0xFF) as u64);
        if r < 0 {
            return r;
        }
        if rd8(family) == 9 {
            let r = fn_29fb8(port);
            if r < 0 {
                return r;
            }
        }
        for i in 0..32 {
            let r = fn_29fb8(port);
            if r < 0 {
                return r;
            }
            wr8(out + i, r as u8);
        }
        let mut sum = MaybeUninit::<u16>::uninit();
        let sum = sum.as_mut_ptr() as u64;
        wr16(sum, 0);
        for i in 0..32 {
            fn_29f44(rd8(out + i) as u64, sum);
        }
        if rd16(sum) == 0xB001 { 0 } else { 3 }
    }
}

/// 0x2a734: Reads the part's two 32-byte data pages into `page_a` and `page_b` (0x2a164). A family 9 part has no
/// redirection map (all 0xff); any other part's eight 8-byte map pages are read first (Read Status 0xaa, address 0 and 1,
/// ten bytes a page with a CRC16 that starts with the command and address for page 0). 0 when done, 3 for a bad CRC (after
/// a message), else the status of the part select, the bus or the page reads.
#[unsafe(export_name = "rb_fn_2a734")]
#[unsafe(link_section = ".text.fn_2a734")]
#[inline(never)]
pub unsafe extern "C" fn nic_read_pages(port: u64, family: u64, serial: u64, crc: u64, page_a: u64, page_b: u64) -> i64 {
    unsafe {
        let mut map = MaybeUninit::<[u8; 64]>::uninit();
        let map = map.as_mut_ptr() as u64;
        if rd8(family) == 9 {
            for i in 0..64 {
                wr8(map + i, 0xFF);
            }
            let r = fn_2a164(port, family, serial, crc, 0, map, page_a);
            if r != 0 {
                return r;
            }
            return fn_2a164(port, family, serial, crc, 1, map, page_b);
        }
        let r = fn_2a024(port, family, serial, crc);
        if r != 0 {
            return r;
        }
        for byte in [0xAA, 0, 1] {
            let r = fn_2a358(port, byte);
            if r < 0 {
                return r;
            }
        }
        let mut data = MaybeUninit::<[u8; 10]>::uninit();
        let data = data.as_mut_ptr() as u64;
        let mut sum = MaybeUninit::<u16>::uninit();
        let sum = sum.as_mut_ptr() as u64;
        for page in 0..8u64 {
            for i in 0..10 {
                let r = fn_29fb8(port);
                if r < 0 {
                    return r;
                }
                wr8(data + i, r as u8);
            }
            wr16(sum, 0);
            if page == 0 {
                fn_29f44(0xAA, sum);
                fn_29f44(0, sum);
                fn_29f44(1, sum);
            }
            for i in 0..10 {
                fn_29f44(rd8(data + i) as u64, sum);
            }
            if rd16(sum) != 0xB001 {
                fn_680cc(g!(-31464) + 7640, page);
                return 3;
            }
            for i in 0..8 {
                wr8(map + page * 8 + i, rd8(data + i));
            }
        }
        let r = fn_2a164(port, family, serial, crc, 0, map, page_a);
        if r != 0 {
            return r;
        }
        fn_2a164(port, family, serial, crc, 1, map, page_b)
    }
}

/// 0x508a0: Reads the board information through a request record on the stack: 6 when `flags` has no bit of 0x300; else
/// 0x50758 fills the record from `src`, `arg` and `flags` (a 40-byte buffer is attached only when `flags` has no bit of
/// 0xf0) and a non-zero result is returned; when it is 0 the record goes to 0x503d8, which gives 0 when it reports a
/// result and 4 when it does not.
#[unsafe(export_name = "rb_fn_508a0")]
#[unsafe(link_section = ".text.fn_508a0")]
#[inline(never)]
pub unsafe extern "C" fn read_board_info_request(handle: u64, src: u64, flags: u64, arg: u64) -> u64 {
    unsafe {
        let mut tail = MaybeUninit::<[u8; 40]>::uninit();
        let mut body = MaybeUninit::<[u8; 232]>::uninit();
        let mut rec = [0u64, body.as_mut_ptr() as u64];
        if flags & 0xF0 == 0 {
            rec[0] = tail.as_mut_ptr() as u64;
        }
        if flags & 0x300 == 0 {
            return 6;
        }
        let r = fn_50758(rec.as_mut_ptr() as u64, src, arg, flags);
        if r != 0 {
            return r;
        }
        if fn_503d8(handle, rec.as_mut_ptr() as u64, flags) != 0 { 0 } else { 4 }
    }
}

const POOL: u64 = 0xC000_0000_1FC7_6FA8;

/// 0x1ad64: Prints the module NIC: reads the halfword the floating-point register 5 addresses as a numeric field
/// (0x1ad48) and prints it, or the text of the error code (0x1b4d8) when the read fails.
#[unsafe(export_name = "rb_fn_1ad64")]
#[unsafe(link_section = ".text.fn_1ad64")]
#[inline(never)]
pub unsafe extern "C" fn print_module_nic() {
    unsafe {
        let mut nic = MaybeUninit::<u64>::uninit();
        let addr = fn_03ad4();
        let r = fn_1ad48(addr, nic.as_mut_ptr() as u64, 1);
        if r < 0 {
            let text = fn_1b4d8(r);
            fn_680cc(POOL + 11472, text);
        } else {
            fn_680cc(POOL + 11504, crate::hw::sgi_get(nic.as_ptr()));
        }
    }
}

/// 0x1d2c8: Runs a transfer on the NIC bus entry address `a1` << 18 | `a2` << 12 of the table in floating-point register 5,
/// as `flags` says (bit 10 must be set, else 6): its bits 7:4 pick 0x400 (0x502d8 on the doubleword at +0 of `ids`, then
/// 0x500a8 with mode 1 on the one at +8), 0x410 (0x500a8 mode 0) or 0x420 (0x500a8 mode `flags` & 15 + 2); another value
/// returns 6. The entry (0x640f4) is released (0x63e18) after; a failed claim gives 1. Returns the first nonzero result.
#[unsafe(export_name = "rb_fn_1d2c8")]
#[unsafe(link_section = ".text.fn_1d2c8")]
#[inline(never)]
pub unsafe extern "C" fn run_bus_transfer(ids: u64, a1: u64, a2: u64, flags: u64) -> u64 {
    unsafe {
        let tbl = fn_03ad4();
        if flags & 0x400 == 0 {
            return 6;
        }
        let entry = fn_640f4(tbl, ((a1 as u32) << 18 | (a2 as u32) << 12) as i32);
        if entry < 0 {
            return 1;
        }
        let entry = entry as u64;
        let kind = flags & !0xF;
        let mut mode = 0u64;
        if kind == 0x400 {
            let r = fn_502d8(tbl, entry, 1, rd64(ids));
            if r != 0 {
                fn_63e18(tbl, entry);
                return r;
            }
            mode = 1;
        } else if kind == 0x410 {
        } else if kind == 0x420 {
            mode = (flags & 0xF) + 2;
        } else {
            fn_63e18(tbl, entry);
            return 6;
        }
        let r = fn_500a8(tbl, entry, mode, rd64(ids + 8));
        fn_63e18(tbl, entry);
        if r == 0 { 0 } else { r }
    }
}

/// 0x1e368: Prints a node's serial number: reads the numeric field (0x65f14) of the node popped from `dev` when `pop` is
/// set, else of the local one (0x6b5d0), and prints it, or says it could not be read.
#[unsafe(export_name = "rb_fn_1e368")]
#[unsafe(link_section = ".text.fn_1e368")]
#[inline(never)]
pub unsafe extern "C" fn print_serial_number(dev: u64, pop: u64) {
    unsafe {
        let mut serial = MaybeUninit::<u64>::uninit();
        let node = if pop != 0 { fn_3d28c(dev) } else { fn_6b5d0() };
        if fn_65f14(node as i16 as i64 as u64, serial.as_mut_ptr() as u64) == 0 {
            fn_680cc(POOL + 992, crate::hw::sgi_get(serial.as_ptr()));
        } else {
            fn_680cc(POOL + 10176);
        }
    }
}

/// The uncached window address of the low 40 bits of `a`, built in the instructions SGI uses so the compiler keeps no
/// constant in a register across the calls.
#[inline(always)]
unsafe fn window_address(a: u64) -> u64 {
    let r: u64;
    asm!(
        "addiu {m}, $zero, -1", "dsrl {m}, {m}, 24", "and {m}, {m}, {a}",
        "addiu {r}, $zero, -53", "dsll32 {r}, {r}, 25", "or {r}, {r}, {m}",
        a = in(reg) a, m = out(reg) _, r = out(reg) r, options(nomem, nostack)
    );
    r
}

/// 0x59aa8: For each meta router entry (kind 2) of table `tbl` whose id byte is `id` and that 0x52188 accepts, prints
/// its name (0x509b8) with the "M ROUTER MFG NIC" text, finds its manufacturing NIC record (0x50ec8), copies the node
/// halfword across and, when the heap has room for the name (0x50934), stores it there and records the address.
#[unsafe(export_name = "rb_fn_59aa8")]
#[unsafe(link_section = ".text.fn_59aa8")]
#[inline(never)]
pub unsafe extern "C" fn read_meta_router_nic(tbl: u64, id: u64) {
    unsafe {
        let mut text = MaybeUninit::<[u8; 512]>::uninit();
        let name = text.as_mut_ptr() as u64;
        wr8(name, 0);
        let mut i = 0i64;
        while i < crate::hw::sgi_read((tbl + 8) as *const i32) as i64 {
            let e = tbl + (i as u64) * 1024;
            if rd8(e + 32) == 2 && rd8(e + 193) as u64 == id && fn_52188(tbl, e + 32, 1) != 0 {
                fn_509b8(i as u64, name);
                fn_67d4c(g!(-28872i32).wrapping_add(3408), name);
                let mut first = c64!(0u64);
                let mut second = c64!(0u64);
                if fn_50ec8(tbl, rd64(e + 40), &mut first, &mut second, id, 0) == 0 {
                    if c64!(first) != 0 {
                        wr16(c64!(second) + 34, rd16(c64!(first) + 32));
                        let len = fn_675a0(name) as i32 as i64 as u64;
                        let node = rd16(c64!(first) + 32) as i16 as i64 as u64;
                        let at = fn_50934(node, len);
                        wr32(c64!(second) + 144, at as u32);
                        if at != 0 {
                            let dst = at.wrapping_add(rd16(c64!(first) + 32) as i16 as i64 as u64 * 2u64.pow(33));
                            fn_675c8(window_address(dst), name);
                        }
                    }
                    fn_50b14(0);
                }
            }
            i += 1;
        }
    }
}
