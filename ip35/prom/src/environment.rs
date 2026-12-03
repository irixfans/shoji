//! The environment subsystem (see subsystems.tsv): the PROM log and its flash windows, the flash and log error texts and
//! the lookup of fields in a variable record. Scenarios are in tools/promdiff/scenarios_ip35_environment1.py and scenarios_ip35_flash_h1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8, SgiPlain as _, SgiPlainMut as _};
use crate::c32;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The mapped flash window; an offset into the PROM payload added to it is the address the PROM uses.
const FLASH: u64 = 0xC000_0000_1FC0_0000;

/// `sp + off`: where the compiler puts a frame's one local buffer, written out so the address is rebuilt from `sp` after a call as
/// SGI's code does, where the compiler would keep it in a saved register (two instructions more). The scenarios read through both.
macro_rules! buf_addr {
    ($buf:expr, $off:expr) => {{
        #[cfg(target_endian = "big")]
        {
            let v: u64;
            asm!("daddiu {v}, $sp, {o}", v = out(reg) v, o = const $off, options(nomem, nostack, preserves_flags));
            v
        }
        // The little-endian build's frame need not put the buffer at `$sp + off`.
        #[cfg(target_endian = "little")]
        {
            $buf.as_mut_ptr() as u64
        }
    }};
}

/// `addiu` of one: a 32-bit increment sign-extended, which the compiler writes as four instructions.
#[inline(always)]
unsafe fn next_count(n: u64) -> u64 {
    unsafe {
        let v: u64;
        asm!("addiu {v}, {n}, 1", v = out(reg) v, n = in(reg) n, options(pure, nomem, nostack));
        v
    }
}

unsafe extern "C" {
    fn fn_125fc(code: u64) -> u64;
    fn fn_1ed30(obj: u64, addr: u64, buf: u64, n: u64) -> i64;
    fn fn_1edd0(code: u64) -> u64;
    fn fn_1320c(obj: u64, n: u64, buf: u64) -> i64;
    fn fn_131d4(obj: u64);
    fn fn_13280(obj: u64);
    fn fn_14108(obj: u64) -> i64;
    fn fn_1dc54(buf: u64, node: u64, limit: u64, flag: u64) -> u64;
    fn fn_1db94(text: u64, rec: u64) -> u64;
    fn fn_13738(obj: u64, kind: u64) -> i64;
    fn fn_186d8(obj: u64, kind: u64) -> i64;
    fn fn_18558(obj: u64, name: u64, value: u64) -> i64;
    fn fn_3d304(state: u64, rows: u64) -> u64;
    fn fn_41fb8(a: u64, b: u64, n: u64) -> i64;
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
    fn fn_67518(s: u64) -> u64;
    fn fn_1c410(hay: u64, name: u64, out: u64) -> u64;
    fn fn_1c498(text: u64, out: u64) -> u64;
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_1edec(rec: u64, manufacturer: u64, device: u64) -> i64;
    fn fn_03ad4() -> u64;
    fn fn_040e0(count: u64);
    fn fn_6b530() -> u64;
    fn fn_6b54c(code: u64);
    fn fn_647c8() -> u64;
    fn fn_68fe0();
    fn fn_62ca4(table: u64) -> u64;
    fn fn_64f90(node: u64, name: u64, value: u64, flags: u64) -> u64;
    fn fn_65670(code: u64) -> u64;
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    fn fn_68ad8(table: u64, text: u64);
    fn fn_68ba0(node: u64) -> u64;
    fn fn_68d20(table: u64, code: u64);
    fn fn_683b8(s: u64, rest: u64, base: u64) -> u64;
    fn fn_697ec(id: u64, name: u64, dst: u64, dflt: u64, opts: u64) -> u64;
    fn fn_64198(dst: u64, len: u64);
    fn fn_56e2c(node: u64, out: u64) -> u64;
    fn fn_57264(s: u64, c: u64) -> u64;
    fn fn_64300(node: u64, name: u64, value: u64, scratch: u64, a4: u64, flag: u64) -> u64;
    fn fn_65108(node: u64, name: u64, flags: u64) -> u64;
}

/// 0x14108: Compacts the log record `obj`. It erases the sectors the two windows use (0x1ed4c), then copies the entries of kind 1 and 2
/// (bits 31:28 of the word at +184) from the cursor window to the other, 64 bytes at a time (0x1ed30), reading the next entry with
/// 0x13d8c and stepping back with 0x13ac0 (-5 and -11 end the walk). Then it reads the new window's header (0x1320c), writes a
/// `PLOI` header with the old count plus one (0x13160), swaps the windows (0x131d4) and rescans (0x142d8). Any failure prints the
/// flash and log error texts; the result is the first failure's code (-1 after a failed copy), else the rescan's result.
/// Overflow code: the Rust is 24 bytes over SGI's.
#[unsafe(export_name = "rb_fn_14108")]
#[unsafe(link_section = ".text.ovf.fn_14108")]
#[inline(never)]
pub unsafe extern "C" fn compact_log(obj: u64) -> i64 {
    unsafe {
        let mut hdr = MaybeUninit::<[u32; 8]>::uninit();
        let mut new_hdr = MaybeUninit::<[u32; 8]>::uninit();
        let (hdr, new_hdr) = (hdr.as_mut_ptr() as u64, new_hdr.as_mut_ptr() as u64);
        let entry = obj + 184;
        let span = (rd32(obj + 152) as i32).wrapping_sub(rd32(obj + 160) as i32).wrapping_add(1);
        let mut status = fn_1ed4c(obj, (1i32 << (span & 31)) as i64 as u64);
        'done: {
            if status < 0 {
                break 'done;
            }
            let mut dst = rd32(obj + 172) as i32;
            wr32(obj + 180, rd32(obj + 164));
            while rd32(obj + 168) != rd32(obj + 180) {
                status = fn_13d8c(obj, 64, 0);
                if status < 0 {
                    break 'done;
                }
                let kind = rd32(entry) >> 28;
                if kind == 1 || kind == 2 {
                    status = fn_1ed30(obj, dst as i64 as u64, entry, 64);
                    dst = dst.wrapping_add(64);
                    if status < 0 {
                        fn_680cc(FLASH + 0x7EFA8 + 22320, fn_1edd0(status as u64));
                        status = -1;
                        break 'done;
                    }
                }
                status = fn_13ac0(obj, 98);
                if status < 0 {
                    if status == -5 || status == -11 {
                        break;
                    }
                    break 'done;
                }
            }
            status = fn_1320c(obj, rd32(obj + 160) as u64, hdr);
            if status < 0 {
                break 'done;
            }
            fn_58948(new_hdr, 255, 28);
            wr32(new_hdr + 20, 1);
            wr32(new_hdr + 16, 0x504C_4F49);
            wr32(new_hdr + 24, rd32(hdr + 24).wrapping_add(1));
            status = fn_13160(obj, 1u32.wrapping_sub(rd32(obj + 160)) as i32 as i64 as u64, new_hdr);
            if status < 0 {
                break 'done;
            }
            fn_131d4(obj);
            status = fn_142d8(obj);
        }
        if status < 0 {
            fn_680cc(FLASH + 0x7EFA8 + 22368, fn_33190(status as u64));
        }
        status
    }
}

/// 0x1f4dc: Reads the configuration text of node `node` into a 512-byte local buffer (0x1dc54, limit 256) and, when that gives 0,
/// builds the configuration record `rec` from it (0x1db94) and returns that result; any other read result gives 0. Overflow code:
/// the Rust is 4 bytes over SGI's.
#[unsafe(export_name = "rb_fn_1f4dc")]
#[unsafe(link_section = ".text.ovf.fn_1f4dc")]
#[inline(never)]
pub unsafe extern "C" fn read_config_record(node: u64, rec: u64) -> u64 {
    unsafe {
        // The 512-byte buffer and the spilled `rec` share one frame object, as in SGI's.
        let mut frame = MaybeUninit::<[u64; 65]>::uninit();
        let text = frame.as_mut_ptr() as u64;
        wr64(text + 512, rec);
        if fn_1dc54(text, node, 256, 0) == 0 {
            return fn_1db94(text, rd64(text + 512));
        }
        // Built here, not in a saved register for the whole call.
        let zero: u64;
        asm!("move {z}, $zero", z = out(reg) zero, options(nomem, nostack, preserves_flags));
        zero
    }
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
            asm!("jr {t}", t = in(reg) crate::hw::rd64_in(FLASH + 0x6BEC8 + i * 8), options(noreturn));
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

/// 0x1ad48: 0x65f14 on the signed halfword at `addr`, with the same `out` and third argument. Assembly: the compiler leaves the load
/// out of the call's delay slot, which makes the function four bytes longer than SGI's.
#[unsafe(export_name = "rb_fn_1ad48")]
#[unsafe(link_section = ".text.fn_1ad48")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_halfword_numeric_field(_addr: u64, _out: u64, _a2: u64) -> i64 {
    core::arch::naked_asm!(
        ".set noreorder",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_65f14",
        "lh $a0, 0($a0)",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
    )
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
            asm!("jr {t}", t = in(reg) crate::hw::rd64_in(FLASH + 0x6D0E0 + i * 8), options(noreturn));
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

/// 0x13878: Lists the log: `flags` bit 0 takes the entry count from 0x3d28c (else no limit), bit 1 the number of entries to skip
/// from the end and bit 2 the node (else the local block's, 0x6b5d0). Opens the node's log record (0x3336c, mode 4), steps to
/// the first entry, or back over the skip count from the end, and prints each entry's kind letter, name and value, a line
/// the pager (0x3d304) allows; an entry named as the text at 0x76fa8+13184 prints its value alone. A failure other than -5 and -11 is
/// printed. Gives the last callee's result.
#[unsafe(export_name = "rb_fn_13878")]
#[unsafe(link_section = ".text.fn_13878")]
#[inline(never)]
pub unsafe extern "C" fn list_log(arg: u64, flags: u64) -> i64 {
    unsafe {
        let mut pager = c32!(0u32);
        let mut rec = MaybeUninit::<[u64; 31]>::uninit();
        let mut name = MaybeUninit::<[u64; 2]>::uninit();
        let mut value = MaybeUninit::<[u64; 6]>::uninit();
        let r = rec.as_mut_ptr() as u64;
        let nm = name.as_mut_ptr() as u64;
        let vl = value.as_mut_ptr() as u64;
        let count = if flags & 1 != 0 { fn_3d28c(arg) as i32 } else { 0x07ff_ffff };
        let skip = if flags & 2 != 0 { fn_3d28c(arg) as i32 } else { -1 };
        let node = if flags & 4 != 0 { fn_3d28c(arg) } else { fn_6b5d0() };
        let mut last = fn_3336c(r, node as i16 as i64 as u64, 4);
        if last < 0 {
            return last;
        }
        if skip < 0 {
            last = fn_186d8(r, 3);
        } else {
            last = fn_142d8(r);
            if last >= 0 {
                let mut n = 0;
                while n < skip {
                    last = fn_13738(r, 3);
                    if last < 0 {
                        break;
                    }
                    n += 1;
                }
            }
        }
        if last >= 0 {
            let mut n = 0;
            while n < count {
                last = fn_18558(r, nm, vl);
                if last < 0 {
                    break;
                }
                if fn_41fb8(nm, FLASH + 0x76FA8 + 13184, 14) == 0 {
                    fn_680cc(FLASH + 0x6EFA8 + 17832, vl);
                } else {
                    last = fn_3d304(&mut pager as *mut u32 as u64, 23) as i64;
                    if last == 0 {
                        break;
                    }
                    let kind = 0x41 + ((rd32(r + 184) >> 24) & 0xf) as u64;
                    fn_680cc(FLASH + 0x76FA8 + 13192, kind, nm, vl);
                }
                last = fn_13ac0(r, 3);
                if last < 0 {
                    break;
                }
                n += 1;
            }
            if last >= 0 {
                return last;
            }
        }
        if last != -5 && last != -11 {
            return fn_680cc(FLASH + 0x76FA8 + 13208, fn_33190(last as u64)) as i64;
        }
        last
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

/// 0x51ba8: Reads the variable `LastModule` of the node whose number is bits 39:33 of `rec` (0x697ec, default `0`, no report) as a
/// decimal number, stores its low 16 bits at `rec` + 14 and returns it.
#[unsafe(export_name = "rb_fn_51ba8")]
#[unsafe(link_section = ".text.fn_51ba8")]
#[inline(never)]
pub unsafe extern "C" fn read_last_module(rec: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 8]>::uninit();
        let pool = g!(-28952);
        fn_697ec((rec >> 33) & 0x7F, pool + 1936, buf.as_mut_ptr() as u64, pool + 3488, 0);
        let n = fn_67518(buf_addr!(buf, 8));
        wr16(rec + 14, n as u16);
        n
    }
}

/// 0x1c498: Reads the variables of the configuration text `text` that the IP27 configuration record is made from. 0 unless
/// `DataValid` is `Yes` and `HubModeBits`, `CpuCfg0Reg` to `CpuCfg3Reg`, `HubSpeed`, `CpuSpeed`, `MinIrixVer`, `MinPromVer` and
/// `MinL1Ver` are all present; else 1 with `CpuCfg0Reg` (hexadecimal) at `out` + 4, `CpuSpeed` times 1,000,000 at +16 and
/// `HubSpeed` times 1,000,000 at +24 (decimal numbers).
#[unsafe(export_name = "rb_fn_1c498")]
#[unsafe(link_section = ".text.fn_1c498")]
#[inline(never)]
pub unsafe extern "C" fn read_cpu_variables(text: u64, out: u64) -> u64 {
    unsafe {
        const NAMES: u64 = FLASH + 0x86FA8 + 9360;
        let mut buf = MaybeUninit::<[u8; 24]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if fn_1c410(text, NAMES, b) == 0 || fn_667f0(b, NAMES + 16) != 0 {
            return 0;
        }
        if fn_1c410(text, NAMES + 24, b) == 0 || fn_1c410(text, NAMES + 40, b) == 0 {
            return 0;
        }
        wr32(out + 4, fn_683b8(b, 0, 16) as u32);
        if fn_1c410(text, NAMES + 56, b) == 0 || fn_1c410(text, NAMES + 72, b) == 0 || fn_1c410(text, NAMES + 88, b) == 0 || fn_1c410(text, NAMES + 104, b) == 0 {
            return 0;
        }
        wr64(out + 24, fn_683b8(b, 0, 10).wrapping_mul(1_000_000));
        if fn_1c410(text, NAMES + 120, b) == 0 {
            return 0;
        }
        wr64(out + 16, fn_683b8(b, 0, 10).wrapping_mul(1_000_000));
        (fn_1c410(text, NAMES + 136, b) != 0 && fn_1c410(text, NAMES + 152, b) != 0 && fn_1c410(text, NAMES + 168, b) != 0) as u64
    }
}

/// 0x1db94: Fills in the configuration record `rec` from the configuration text `text`: 0 when 0x1c498 finds the variables
/// incomplete, else the record gets the numbers 21, 16, 1250000, 1 and 16, the signature `ip27conf`, a kind (2 when bits 15:12 of the
/// doubleword at 0x9000000014000000 are 4, 1 when they are 8, else 0) and 1 is returned.
#[unsafe(export_name = "rb_fn_1db94")]
#[unsafe(link_section = ".text.fn_1db94")]
#[inline(never)]
pub unsafe extern "C" fn build_config_record(text: u64, rec: u64) -> u64 {
    unsafe {
        if fn_1c498(text, rec) == 0 {
            return 0;
        }
        const PORT: u64 = 0x9000_0000_1400_0000;
        wr32(rec, 21);
        wr32(rec + 44, 16);
        wr64(rec + 32, 1_250_000);
        wr64(rec + 8, u64::from_be_bytes(*b"ip27conf"));
        wr32(rec + 40, 1);
        let mut kind = 2;
        if rd64(PORT) & 0xF000 != 0x4000 {
            kind = (rd64(PORT) & 0xF000 == 0x8000) as u32;
        }
        wr32(rec + 60, 16);
        wr32(rec + 52, 0);
        wr32(rec + 48, kind);
        1
    }
}

/// 0x6481c: Reads the local node's variable `SCACHEWARCnt`; below 3 it stores the count plus one, prints the attempt, runs 0x62ca4 on the
/// table `$f5` holds (a power cycle), waits 30000 and prints that the request failed. Then reports a port kind of 4 (0x68d20 with 1058)
/// and a node class of 3 (258 and `Scache Err`), resets the variable to `0` and returns what 0x65670 gives for 133.
#[unsafe(export_name = "rb_fn_6481c")]
#[unsafe(link_section = ".text.fn_6481c")]
#[inline(never)]
pub unsafe extern "C" fn count_scache_failures() -> u64 {
    unsafe {
        // Opaque, so the compiler keeps the base in a saved register as SGI does instead of rebuilding it for each text.
        let mut pool = FLASH + 0x6EFA8;
        asm!("/* {0} */", inout(reg) pool);
        let name = pool + 6784;
        let zero = pool + 3488;
        let mut buf = MaybeUninit::<[u8; 1024]>::uninit();
        fn_697ec(fn_6b5d0(), name, buf.as_mut_ptr() as u64, zero, 0);
        let count = fn_67518(buf_addr!(buf, 8));
        if (count as i64) < 3 {
            let next = next_count(count);
            fn_675f4(buf_addr!(buf, 8), pool + 1928, next);
            fn_64f90(fn_6b5d0(), name, buf_addr!(buf, 8), 0);
            fn_680cc(pool + 9816, next);
            fn_62ca4(fn_03ad4());
            fn_040e0(30000);
            fn_680cc(pool + 9776);
        }
        if rd64(0x9000_0000_1400_0000) & 0xF000 == 0x4000 {
            fn_68d20(fn_03ad4(), 1058);
        }
        if fn_68ba0(fn_6b5d0()) == 3 {
            fn_68d20(fn_03ad4(), 258);
            fn_68ad8(fn_03ad4(), pool + 9880);
        }
        fn_64f90(fn_6b5d0(), name, zero, 0);
        fn_65670(133)
    }
}

/// 0x1e624: Rewrites the first 64 KiB of the flash of the node `rec` names (the halfword at `rec`): `buf` gets the flash's contents and
/// the 80 bytes at `rec` + 8 at +96, then a flash session (0x1edec) erases sector 0 (0x1ed4c) and writes `buf` (0x1ed30). For another
/// node than the running one it first sets that node's flash register from three global words. With `quiet` zero it reports each step.
/// 0 when done, 1 when the session cannot start (-6, an unknown device code, is not a failure), 2 when the erase or write fails.
#[unsafe(export_name = "rb_fn_1e624")]
#[unsafe(link_section = ".text.fn_1e624")]
#[inline(never)]
pub unsafe extern "C" fn rewrite_remote_config_sector(rec: u64, buf: u64, quiet: u64) -> u64 {
    unsafe {
        let mut session = MaybeUninit::<[u32; 40]>::uninit();
        let node = rd16(rec) as i16 as i64 as u64;
        if fn_6b5d0() != node {
            let reg = g!(-32752) + (node << 33);
            let old = rd64(reg + 8);
            let high = rd32(g!(-32736)) as u64;
            let low = rd32(g!(-32744)) as u64;
            wr64(reg + 8, old & 0xFFFF_0000_0000_0000 | low | high << 8 | g!(-32728));
        }
        let node = rd16(rec) as i16 as i64 as u64;
        fn_64be8(buf, g!(-32720) + (node << 33), 0x10000);
        fn_64be8(buf + 96, rec + 8, 80);
        let s = session.as_mut_ptr() as u64;
        let node = rd16(rec) as i16 as i64 as u64;
        wr64(s + 32, 0);
        wr64(s + 24, 0);
        wr32(s + 12, 3);
        wr64(s + 16, g!(-31616));
        wr64(s, g!(-32720) + (node << 33));
        let r = fn_1edec(s, s + 152, s + 156);
        let pool = g!(-31608);
        let node = rd16(rec) as i16 as i64 as u64;
        if r < 0 && r != -6 {
            if quiet == 0 {
                fn_680cc(pool + 8968, node, fn_1edd0(r as u64));
            }
            return 1;
        }
        if quiet == 0 {
            fn_680cc(pool + 9016, node, rd32(s + 152) as i32 as i64 as u64, rd32(s + 156) as i32 as i64 as u64);
            if r == -6 {
                fn_680cc(pool + 9856, node);
            }
            fn_680cc(pool + 9912, node, 0);
        }
        let r = fn_1ed4c(s, 1);
        if r < 0 {
            if quiet == 0 {
                fn_680cc(pool + 9168, node, fn_1edd0(r as u64));
            }
            return 2;
        }
        if quiet == 0 {
            fn_680cc(pool + 9944, node, 0x10000);
        }
        let r = fn_1ed30(s, 0, buf, 0x10000);
        if r < 0 {
            if quiet == 0 {
                fn_680cc(pool + 9256, node, fn_1edd0(r as u64));
            }
            return 2;
        }
        if quiet == 0 {
            fn_680cc(pool + 9976, node);
        }
        0
    }
}

/// 0x14698: Asks `Clear all logs%s? [n] ` (bit 0 of `flags` leaves the extra words out) after three lines saying it needs NUMAlink
/// discovery done; for y or Y it opens every entry of type 1 in the running node's log header (1,024 bytes each, the count at +8, a `.`
/// printed for each) that has the header's tag byte and a node not reading 0xc in bits 15:12 of its register, in mode 20 (bit 0 set) or
/// 5, printing a failure, then `DONE` and `All PROM logs cleared!`. Any other answer prints `Aborted`.
#[unsafe(export_name = "rb_fn_14698")]
#[unsafe(link_section = ".text.fn_14698")]
#[inline(never)]
pub unsafe extern "C" fn check_prom_logs(_arg: u64, flags: u64) {
    unsafe {
        let local = fn_6b5d0();
        let mut pool = FLASH + 0x76FA8;
        asm!("/* {0} */", inout(reg) pool);
        fn_680cc(pool + 12840);
        fn_680cc(pool + 12912);
        fn_680cc(pool + 12976);
        let quiet = flags & 1 != 0;
        let extra = if quiet { FLASH + 0x6EFA8 + 11232 } else { pool + 12800 };
        fn_680cc(pool + 12776, extra);
        let mut answer = MaybeUninit::<[u8; 8]>::uninit();
        let got = fn_67dc8(answer.as_mut_ptr() as u64, 4, 10_000_000, FLASH + 0x6EFA8 + 11536);
        let c = rd8(answer.as_ptr() as u64);
        if got == 0 || (c != b'y' && c != b'Y') {
            fn_680cc(pool + 4152);
            return;
        }
        let head = (local << 33) | 0xA800_0000_0200_0000;
        let tag = rd8(head + 40) as i8 as i64 as u64;
        fn_680cc(pool + 13024, rd32(head + 8) as i32 as i64 as u64, tag);
        if (rd32(head + 8) as i32) > 0 {
            let mode = if quiet { 20 } else { 5 };
            let mut rec = MaybeUninit::<[u64; 32]>::uninit();
            let mut i = 0i32;
            let mut e = head;
            loop {
                fn_680cc(pool + 13064);
                if rd8(e + 32) == 1 && tag == rd8(e + 40) as u64 {
                    let node = rd16(e + 34) as i16 as i64 as u64;
                    if rd64(0x9000_0000_3400_0000 + (node << 33)) & 0xF000 != 0xC000 && fn_3336c(rec.as_mut_ptr() as u64, node, mode) < 0 {
                        fn_680cc(pool + 13072, rd16(e + 46) as i16 as i64 as u64);
                    }
                }
                i += 1;
                if i >= rd32(head + 8) as i32 {
                    break;
                }
                e += 1024;
            }
        }
        fn_680cc(FLASH + 0x6EFA8 + 2064);
        fn_680cc(pool + 13104);
    }
}

/// 0x68784: Reads the four processor disable variables (DisableA to DisableD) of this node with 0x697ec, then 0x68fe0. When the
/// variable of this processor's slice (0x6b530, 0 to 3) reads as not negative, counts down 100 times the slice number (0x40e0),
/// stores 0x9a in the local register pair's doubleword picked by bit 0 of the register at 0x9200000001000020 and as the slot
/// value (0x6b54c), clears the slice's bit in the register at 0x9200000001400150, and when no processor is left enabled
/// (0x647c8) zeroes the register at 0x9200000001608000. Then it zeroes the doubleword at +0x50 or +0x58 of the local
/// registers (slice parity). Ends with a count of 800.
#[unsafe(export_name = "rb_fn_68784")]
#[unsafe(link_section = ".text.fn_68784")]
#[inline(never)]
pub unsafe extern "C" fn read_disable_variables() {
    unsafe {
        const NAMES: u64 = 0xC000_0000_1FC6_EFA8 + 1736;
        let slice = fn_6b530();
        let mut bufs = MaybeUninit::<[u64; 32]>::uninit();
        // Each variable's buffer address is formed from `sp` afresh, as SGI's, so no register holds it across the calls.
        macro_rules! at {
            ($k:expr) => {{
                let mut p = bufs.as_mut_ptr() as u64;
                asm!("/* {0} */", inout(reg) p, options(nomem, nostack));
                p + $k
            }};
        }
        let mut vars = MaybeUninit::<[i64; 4]>::uninit();
        let vars = vars.as_mut_ptr() as *mut i64;
        for i in 0..4 {
            vars.add(i).sgi_wr(fn_697ec(fn_6b5d0(), NAMES + 16 * i as u64, at!(64 * i as u64), 0, 0) as i64);
        }
        fn_68fe0();
        if slice < 4 && vars.add(slice as usize).sgi_rd() >= 0 {
            // slice * 100 as a 32-bit number, in SGI's five shifts and adds.
            let wait: u64;
            asm!("sll {t}, {s}, 2", "subu {t}, {t}, {s}", "sll {t}, {t}, 3", "addu {t}, {t}, {s}", "sll {w}, {t}, 2",
                s = in(reg) slice, t = out(reg) _, w = out(reg) wait, options(pure, nomem, nostack));
            fn_040e0(wait);
            let pair = 0x9200_0000_0100_0000u64 + ((rd64(0x9200_0000_0100_0020) & 1) << 3);
            wr64(pair + 264, 0x9a);
            fn_6b54c(0x9a);
            let keep: u64;
            asm!("li {k}, 16", "sllv {k}, {k}, {s}", "nor {k}, {k}, $zero", k = out(reg) keep, s = in(reg) slice, options(pure, nomem, nostack));
            wr64(0x9200_0000_0140_0150, rd64(0x9200_0000_0140_0150) & keep);
            if fn_647c8() == 0 {
                wr64(0x9200_0000_0160_8000, 0);
            }
            wr64(0x9200_0000_0100_0000 | if slice & 1 == 0 { 0x50 } else { 0x58 }, 0);
        }
        fn_040e0(800);
    }
}

/// The frame of 0x336dc: the bank list, the two size and reason texts, the bank sizes, the answer and the description text.
#[repr(C)]
struct BankText {
    mask: [u8; 16],
    sizes: [u8; 16],
    reasons: [u8; 16],
    lanes: [u8; 8],
    answer: [u8; 8],
    note: [u8; 64],
}

/// 0x336dc: `(node, banks, enable)`: records the memory banks named by the digits 0 to 7 of `banks` (at most 8) as disabled in the
/// node's `DisableMemMask`, `DisableMemSz` and `MemDisReason` variables, or with `enable` set takes them out of the mask (dropping
/// `SwapBank` when bank 0 ends up enabled). A disable that leaves banks 0 to 3 all out of use (a bank counts when it is in the mask or
/// has no size) asks first and an answer of n stops with "No bank(s) disabled". Gives the variable writer's result.
#[unsafe(export_name = "rb_fn_336dc")]
#[unsafe(link_section = ".text.fn_336dc")]
#[inline(never)]
pub unsafe extern "C" fn set_disabled_memory_banks(node: u64, banks: u64, enable: u64) -> u64 {
    unsafe {
        let mut pool = 0xC000_0000_1FC6_EFA8u64;
        asm!("/* {0} */", inout(reg) pool, options(nomem, nostack, preserves_flags));
        let mut f = MaybeUninit::<BankText>::uninit();
        let b = f.as_mut_ptr() as u64;
        let (mask, sizes, reasons, lanes, answer, note) = (b, b + 16, b + 32, b + 48, b + 56, b + 64);
        fn_64198(b, 9);
        fn_697ec(node, pool + 11384, sizes, pool + 11400, 0);
        fn_697ec(node, pool + 11416, reasons, pool + 11400, 0);
        let have = fn_697ec(node, pool + 1704, mask, 0, 0) as i64;
        fn_56e2c(node, lanes);
        let n = fn_675a0(banks).min(8);
        if have >= 0 {
            if enable != 0 {
                for i in 0..n {
                    let mut p = fn_57264(mask, rd8(banks + i) as u64);
                    if p != 0 {
                        while rd8(p) != 0 {
                            wr8(p, rd8(p + 1));
                            p += 1;
                        }
                    }
                }
            } else {
                for i in 0..n {
                    let c = rd8(banks + i);
                    if (b'0'..=b'7').contains(&c) && fn_57264(mask, c as u64) == 0 {
                        let d = (c - b'0') as u64;
                        let at = mask + fn_675a0(mask);
                        wr8(reasons + d, b'2');
                        wr8(at, c);
                        wr8(sizes + d, rd8(lanes + d) + b'0');
                    }
                }
            }
        } else if enable == 0 {
            let mut at = mask;
            for i in 0..n {
                let c = rd8(banks + i);
                if (b'0'..=b'7').contains(&c) {
                    let d = (c - b'0') as u64;
                    wr8(at, c);
                    at += 1;
                    wr8(reasons + d, b'2');
                    wr8(sizes + d, rd8(lanes + d) + b'0');
                }
            }
        }
        if enable != 0 {
            if fn_57264(mask, 48) == 0 {
                fn_65108(node, pool + 11432, 0);
            }
        } else if fn_57264(mask, 48) != 0
            && (fn_57264(mask, 49) != 0 || rd8(lanes + 1) == 0)
            && (fn_57264(mask, 50) != 0 || rd8(lanes + 2) == 0)
            && (fn_57264(mask, 51) != 0 || rd8(lanes + 3) == 0)
        {
            fn_680cc(pool + 11448);
            fn_67dc8(answer, 8, 5_000_000, pool + 11536);
            let a = rd8(answer);
            if a == b'n' || a == b'N' {
                fn_680cc(pool + 11544);
                return 0;
            }
        }
        fn_64f90(node, pool + 11384, sizes, 0);
        fn_64f90(node, pool + 11416, reasons, 0);
        let word = if enable != 0 { pool + 11344 } else { pool + 11348 };
        fn_675f4(note, pool + 11320, word);
        let rc = fn_64300(node, pool + 1704, mask, note, 0, enable);
        let word = if enable != 0 { pool + 11312 } else { pool + 11316 };
        fn_680cc(pool + 11568, mask, word);
        rc
    }
}
