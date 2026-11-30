//! The environment subsystem (see subsystems.tsv): the PROM log and its flash windows, the flash and log error texts and
//! the lookup of fields in a variable record. Scenarios are in tools/ip27prom-diff/scenarios_ip35_environment1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr32, wr8};

/// The mapped flash window; an offset into the PROM payload added to it is the address the PROM uses.
const FLASH: u64 = 0xC000_0000_1FC0_0000;

unsafe extern "C" {
    fn fn_125fc(code: u64) -> u64;
    fn fn_1ed30(obj: u64, addr: u64, buf: u64, n: u64) -> i64;
    fn fn_1edd0(code: u64) -> u64;
    fn fn_1320c(obj: u64, n: u64, buf: u64) -> i64;
    fn fn_131d4(obj: u64);
    fn fn_13280(obj: u64);
    fn fn_14108(obj: u64) -> i64;
    fn fn_13160(obj: u64, index: u64, buf: u64) -> i64;
    fn fn_13ac0(obj: u64, kind: u64) -> i64;
    fn fn_13d8c(obj: u64, a: u64, b: u64) -> i64;
    fn fn_142d8(obj: u64) -> i64;
    fn fn_1ed4c(obj: u64, mask: u64) -> i64;
    fn fn_33190(code: u64) -> u64;
    fn fn_3336c(buf: u64, id: u64, mode: u64) -> i64;
    fn fn_3d28c(arg: u64) -> u64;
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_67dc8(buf: u64, n: u64, timeout: u64, default: u64) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_62f48(hay: u64, needle: u64) -> u64;
    fn fn_667f0(a: u64, b: u64) -> u64;
    fn fn_675a0(s: u64) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
}

/// 0x125fc: The text for a flash chip error `code` (-7 to 0, as 32 bits): the code's entry in the table at flash 0x6bec8 is code that returns the
/// text's address, and it runs in place of this; any other code gets the text for an undefined code.
#[unsafe(export_name = "rb_fn_125fc")]
#[unsafe(link_section = ".text.fn_125fc")]
#[inline(never)]
pub unsafe extern "C" fn flash_error_text(code: u64) -> u64 {
    unsafe {
        let i = (code as i32).wrapping_add(7) as i64 as u64;
        if i < 8 {
            // A jump, not a call: the entry answers to our caller, as in SGI's.
            asm!("jr {t}", t = in(reg) rd64(FLASH + 0x6BEC8 + i * 8), options(noreturn));
        }
        FLASH + 0x76FA8 + 28120
    }
}

/// 0x13160: Writes the 28 bytes at `buf` as header `index` of the log record `obj` (0x1ed30, at the address the word at +152 plus
/// `index`, shifted left 16, names); a failure is printed with its flash error text and gives -1, else 0.
#[unsafe(export_name = "rb_fn_13160")]
#[unsafe(link_section = ".text.fn_13160")]
#[inline(never)]
pub unsafe extern "C" fn write_log_header(obj: u64, index: u64, buf: u64) -> i64 {
    unsafe {
        let addr = (rd32(obj + 152).wrapping_add(index as u32) << 16) as i32 as i64 as u64;
        let r = fn_1ed30(obj, addr, buf, 28);
        if r >= 0 {
            return 0;
        }
        fn_680cc(FLASH + 0x7EFA8 + 22176, index, fn_1edd0(r as u64));
        -1
    }
}

/// 0x131d4: Rotates the log record's four window words at +164 to +176 and the word at +180 (the first window moves to +172, the
/// one at +172 to +164 and +180, the one at +168 to +176 and the one at +176 to +168) and flips the word at +160 between 0 and 1.
#[unsafe(export_name = "rb_fn_131d4")]
#[unsafe(link_section = ".text.fn_131d4")]
#[inline(never)]
pub unsafe extern "C" fn swap_log_windows(obj: u64) {
    unsafe {
        let w164 = rd32(obj + 164);
        let w176 = rd32(obj + 176);
        let w168 = rd32(obj + 168);
        let w172 = rd32(obj + 172);
        wr32(obj + 180, w172);
        wr32(obj + 176, w168);
        wr32(obj + 168, w176);
        wr32(obj + 172, w164);
        let side = rd32(obj + 160);
        wr32(obj + 164, w172);
        wr32(obj + 160, 1u32.wrapping_sub(side));
    }
}

/// 0x1edd0: 0x125fc on `code`.
#[unsafe(export_name = "rb_fn_1edd0")]
#[unsafe(link_section = ".text.fn_1edd0")]
#[inline(never)]
pub unsafe extern "C" fn flash_error_text_of(code: u64) -> u64 {
    unsafe { fn_125fc(code) }
}

/// 0x1c410: Finds `name` in the text `hay` (0x62f48) and copies the field after it to `out`, skipping one separator
/// byte and stopping at a `;` or the end of the text; 1 when `name` is found, else 0 and `out` is left alone.
#[unsafe(export_name = "rb_fn_1c410")]
#[unsafe(link_section = ".text.fn_1c410")]
#[inline(never)]
pub unsafe extern "C" fn copy_field_value(hay: u64, name: u64, out: u64) -> u64 {
    unsafe {
        let hit = fn_62f48(hay, name);
        let mut o = out;
        if hit != 0 {
            let mut p = hit + fn_675a0(name) + 1;
            let mut c = rd8(p);
            while c != 0 && c != b';' {
                wr8(o, c);
                o += 1;
                p += 1;
                c = rd8(p);
            }
            wr8(o, 0);
        }
        (hit != 0) as u64
    }
}

/// 0x33190: The text for a PROM log error `code` (-11 to 0), done as 0x125fc does through the table at flash 0x6d0e0; any other
/// code gets the text for an unknown code.
#[unsafe(export_name = "rb_fn_33190")]
#[unsafe(link_section = ".text.fn_33190")]
#[inline(never)]
pub unsafe extern "C" fn promlog_error_text(code: u64) -> u64 {
    unsafe {
        let i = (code as i32).wrapping_add(11) as i64 as u64;
        if i < 12 {
            asm!("jr {t}", t = in(reg) rd64(FLASH + 0x6D0E0 + i * 8), options(noreturn));
        }
        FLASH + 0x7EFA8 + 22880
    }
}

/// 0x6dac: Copies the text after `Serial:` out of the variable record at `addr` in the memory of the node that `node` names (bits
/// 39:33) into `out`, up to the next `;`. A non-empty `name` first narrows the search to what follows `name` in the record. 0
/// when copied, 1 when `addr` is zero or `name` or `Serial:` is not found.
#[unsafe(export_name = "rb_fn_06dac")]
#[unsafe(link_section = ".text.fn_06dac")]
#[inline(never)]
pub unsafe extern "C" fn read_serial_field(node: u64, addr: u64, out: u64, name: u64) -> u64 {
    unsafe {
        if addr == 0 {
            return 1;
        }
        let key = FLASH + 0x76FA8 + 28512;
        let mut rec = 0x9600_0000_0000_0000 | (((node >> 33) & 0x7F) << 33).wrapping_add(addr) & 0xFF_FFFF_FFFF;
        if fn_667f0(name, FLASH + 0x76FA8 + 28520) != 0 {
            rec = fn_62f48(rec, name);
            if rec == 0 {
                return 1;
            }
        }
        let hit = fn_62f48(rec, key);
        if hit == 0 {
            return 1;
        }
        let mut p = hit + fn_675a0(key);
        let mut n = 0;
        while rd8(p) != b';' {
            wr8(out + n, rd8(p));
            p += 1;
            n += 1;
        }
        wr8(out + n, 0);
        0
    }
}

/// 0x13738: Steps the log record `obj`'s cursor (the word at +180) back one 64-byte entry at a time, reading each (0x13d8c), until
/// an entry's kind (bits 31:28 of the word at +184) is `kind`; kind 98 stops after one step. A cursor in the window at +172
/// goes back to the start of the window at +164 first unless `kind` is 3 or 98. 0 on a stop, -4 at the beginning of a window
/// and a negative read result as it is.
#[unsafe(export_name = "rb_fn_13738")]
#[unsafe(link_section = ".text.fn_13738")]
#[inline(never)]
pub unsafe extern "C" fn find_previous_log_entry(obj: u64, kind: u64) -> i64 {
    unsafe {
        let lo = rd32(obj + 172);
        let mut cur = rd32(obj + 180);
        let mut upper = cur >= lo && cur < rd32(obj + 176);
        if upper && kind != 3 && kind != 98 {
            upper = false;
            cur = rd32(obj + 164);
            wr32(obj + 180, cur);
        }
        loop {
            let start = if upper { rd32(obj + 172) } else { rd32(obj + 164) };
            if start == cur {
                return -4;
            }
            let prev = (cur as i32 as i64 - 64) as u64;
            wr32(obj + 180, prev as u32);
            let r = fn_13d8c(obj, 1, prev);
            if r < 0 {
                return r;
            }
            if kind == 98 || (rd32(obj + 184) >> 28) as u64 == kind {
                return 0;
            }
            cur = rd32(obj + 180);
        }
    }
}

/// 0x14960: Asks `Clear all logs[ environment variables, and aliases]? [n] ` (bit 0 of `flags` leaves the extra words out) with a
/// ten second wait and, for an answer of y or Y, opens the log record of the node (the argument 0x3d28c pops with bit 2 of
/// `flags`, else the local block's node number) in mode 20 (bit 0 set) or 5 (0x3336c) and prints `Done`; any other answer
/// prints `Aborted`.
#[unsafe(export_name = "rb_fn_14960")]
#[unsafe(link_section = ".text.fn_14960")]
#[inline(never)]
pub unsafe extern "C" fn clear_logs(arg: u64, flags: u64) {
    unsafe {
        let node = if flags & 4 != 0 { fn_3d28c(arg) } else { fn_6b5d0() };
        let quiet = flags & 1 != 0;
        let extra = if quiet { FLASH + 0x6EFA8 + 11232 } else { FLASH + 0x76FA8 + 12800 };
        fn_680cc(FLASH + 0x76FA8 + 12776, extra);
        let mut answer = MaybeUninit::<[u8; 4]>::uninit();
        let got = fn_67dc8(answer.as_mut_ptr() as u64, 4, 10_000_000, FLASH + 0x6EFA8 + 11536);
        let c = rd8(answer.as_ptr() as u64);
        if got != 0 && (c == b'y' || c == b'Y') {
            let mut rec = MaybeUninit::<[u64; 32]>::uninit();
            let mode = if quiet { 20 } else { 5 };
            if fn_3336c(rec.as_mut_ptr() as u64, node as i16 as i64 as u64, mode) < 0 {
                return;
            }
            fn_680cc(FLASH + 0x76FA8 + 7560);
        } else {
            fn_680cc(FLASH + 0x76FA8 + 4152);
        }
    }
}

/// 0x134d8: Starts the log record `obj`. With `flag` zero it compacts the log (0x14108) twice and gives the first failure or the
/// second result. Otherwise it reads the two window headers (0x1320c), takes the larger entry count of those carrying the magic
/// `PLOI` (zero when none does), erases the two sectors the windows use (0x1ed4c), selects the first window and writes a header
/// holding the count plus one (0x13160). 0 when done, else the negative code; an erase failure is printed and gives -1.
#[unsafe(export_name = "rb_fn_134d8")]
#[unsafe(link_section = ".text.fn_134d8")]
#[inline(never)]
pub unsafe extern "C" fn promlog_start(obj: u64, flag: u64) -> i64 {
    unsafe {
        if flag == 0 {
            let r = fn_14108(obj);
            if r < 0 {
                return r;
            }
            return fn_14108(obj);
        }
        let mut h0 = MaybeUninit::<[u32; 8]>::uninit();
        let mut h1 = MaybeUninit::<[u32; 8]>::uninit();
        let (a, b) = (h0.as_mut_ptr() as u64, h1.as_mut_ptr() as u64);
        let r = fn_1320c(obj, 0, a);
        if r < 0 {
            return r;
        }
        let r = fn_1320c(obj, 1, b);
        if r < 0 {
            return r;
        }
        const MAGIC: u32 = 0x504C_4F49;
        let first = rd32(a + 16) == MAGIC;
        let second = rd32(b + 16) == MAGIC;
        let mut count = rd32(a + 24);
        if first {
            if second && rd32(b + 24) > count {
                count = rd32(b + 24);
            }
        } else {
            count = if second { rd32(b + 24) } else { 0 };
        }
        fn_58948(a, 255, 28);
        wr32(a + 24, count.wrapping_add(1));
        wr32(a + 20, 1);
        wr32(a + 16, MAGIC);
        let bits = rd32(obj + 152);
        let r = fn_1ed4c(obj, ((1u32 << (bits & 31)) | (1u32 << (bits.wrapping_add(1) & 31))) as i32 as i64 as u64);
        if r < 0 {
            fn_680cc(FLASH + 0x7EFA8 + 22216, fn_1edd0(r as u64));
            return -1;
        }
        wr32(obj + 160, 0);
        fn_13280(obj);
        let w = rd32(obj + 164);
        wr32(obj + 180, w);
        let r = fn_13160(obj, 0, a);
        if r < 0 {
            return r;
        }
        0
    }
}
