//! The system controller (L1) subsystem (see subsystems.tsv): the console input rings, the controller UART set-up and
//! the revision and table reports. Scenarios are in tools/ip27prom-diff/scenarios_ip35_l11.py and scenarios_ip35_l1_h1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// The address of a word of the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_03a38() -> u64;
    fn fn_03a14(value: u64) -> u64;
    fn fn_03a20() -> u64;
    fn fn_03ad4() -> u64;
    fn fn_28d04(tbl: u64, a: *mut u8, b: *mut u8) -> i64;
    fn fn_0d88c(tbl: u64) -> u64;
    fn fn_0d90c(tbl: u64) -> u64;
    fn fn_0d9dc(tbl: u64) -> u64;
    fn fn_0eefc(microseconds: u64);
    fn fn_0f2e8() -> u64;
    fn fn_4e2c8(number: i32, field: i32, letter: i32) -> i64;
    fn fn_4e6cc(tbl: u64, number: u64, field: u64, out: u64) -> i64;
    fn fn_63b24(buf: u64, n: u64, ...) -> i64;
    fn fn_63d38(tbl: u64, entry: u64, req: u64, resp: u64, len: *mut u32) -> i64;
    fn fn_63e18(tbl: u64, entry: u64) -> u64;
    fn fn_63e78(tbl: u64, entry: u64, buf: u64, len: u64, kind: u64, code: u64, count: u64, ...) -> i64;
    fn fn_640f4(tbl: u64, address: i32) -> i64;
    fn fn_64198(dst: u64, n: u64) -> u64;
    fn fn_68ba0(node: u64) -> u64;
    fn fn_163a4(handle: u64, id: u64, a2: u64, reg: u64, value: u64) -> u64;
    fn fn_1663c(handle: u64, id: u64, a2: u64, reg: u64, out: u64) -> u64;
    fn fn_293f4(node: u64, buf: u64) -> i64;
    fn fn_29450(node: u64) -> u64;
    fn fn_41b7c(code: u64, out: u64);
    fn fn_62ca4(node: u64) -> u64;
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_675a0(s: u64) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_42e30(s: u64, n: i32) -> u64;
    fn fn_534b0(tbl: u64, entry: u64, buf: u64, len: u64, flag: u64) -> i64;
    fn fn_58948(dst: u64, c: u64, n: u64) -> u64;
    fn fn_68724(node: u64) -> i64;
    fn fn_6b73c() -> u64;
    fn fn_6b79c(microseconds: u64);
    fn fn_6b5d0() -> u64;
    fn fn_503bc(rec: u64, node: u64, arg: u64);
    fn fn_500a8(tbl: u64, entry: u64, mode: u64, arg: u64) -> u64;
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

/// 0xd88c: Waits until 0xd9dc has an entry for `tbl`, then takes the next console input byte (0xd90c) when the entry
/// is not negative; a negative entry value is returned as it is.
#[unsafe(export_name = "rb_fn_0d88c")]
#[unsafe(link_section = ".text.fn_0d88c")]
#[inline(never)]
pub unsafe extern "C" fn wait_console_byte(tbl: u64) -> u64 {
    unsafe {
        let mut v = fn_0d9dc(tbl);
        while v == 0 {
            v = fn_0d9dc(tbl);
        }
        if (v as i64) >= 0 {
            v = fn_0d90c(tbl);
        }
        v
    }
}

/// 0xd8e8: 0xd88c on the table `$f5` holds.
#[unsafe(export_name = "rb_fn_0d8e8")]
#[unsafe(link_section = ".text.fn_0d8e8")]
#[inline(never)]
pub unsafe extern "C" fn wait_console_byte_current() -> u64 {
    unsafe { fn_0d88c(fn_03ad4()) }
}

/// 0xd90c: Takes the next console input byte for `tbl`: from the ring at +440 when the word at +320 is set and the ring
/// has one (clearing +432 when that empties it), else from the ring of the running processor's slot (24-byte slots from
/// +336, ring at +8, ready word at +0). -1 when there is none.
#[unsafe(export_name = "rb_fn_0d90c")]
#[unsafe(link_section = ".text.fn_0d90c")]
#[inline(never)]
pub unsafe extern "C" fn take_console_byte(tbl: u64) -> u64 {
    unsafe {
        let mut ring = rd64(tbl + 440);
        let mut flag = tbl + 432;
        if rd32(tbl + 320) == 0 || lw(ring + 128) == lw(ring + 132) {
            let slot = tbl.wrapping_add(fn_0f2e8().wrapping_mul(24));
            ring = rd64(slot + 344);
            flag = slot + 336;
        }
        let w = lw(ring + 128);
        let r = lw(ring + 132);
        if w == r {
            return u64::MAX;
        }
        let b = rd8(ring.wrapping_add(r as u64)) as u64;
        let n = (r + 1) & 0x7F;
        wr32(ring + 132, n as u32);
        if n == w {
            wr32(flag, 0);
        }
        b
    }
}

/// 0xd9b8: 0xd90c on the table `$f5` holds.
#[unsafe(export_name = "rb_fn_0d9b8")]
#[unsafe(link_section = ".text.fn_0d9b8")]
#[inline(never)]
pub unsafe extern "C" fn take_console_byte_current() -> u64 {
    unsafe { fn_0d90c(fn_03ad4()) }
}

/// 0xeefc: Waits `microseconds` on the timer (0x6b79c).
#[unsafe(export_name = "rb_fn_0eefc")]
#[unsafe(link_section = ".text.fn_0eefc")]
#[inline(never)]
pub unsafe extern "C" fn wait_microseconds(microseconds: u64) {
    unsafe { fn_6b79c(microseconds) }
}

/// 16550 divisor for `baud` from the 12 MHz clock: the clock over sixteen bit times, in 32-bit signed arithmetic. Zero
/// traps with code 7, as SGI's divide does.
#[inline(always)]
fn uart_divisor(baud: u64) -> u64 {
    let d = ((baud as u32) << 4) as i32;
    if d == 0 {
        unsafe { asm!("teq $zero, $zero, 7", options(noreturn)) }
    }
    (12_000_000i32 / d) as i64 as u64
}

/// 0xef18: Sets up the UART of the record `rec` (halfword +0 the device id, doubleword +8 the bridge handle) at `baud`
/// through the checked register accessors 0x1663c and 0x163a4: waits up to a second for line status bit 6, then
/// writes the divisor, 8 data bits, modem control 0x22, no interrupts and the FIFO enable, resetting the FIFO last,
/// with 10 microseconds between writes. 0 when done, -4 when an accessor fails.
#[unsafe(export_name = "rb_fn_0ef18")]
#[unsafe(link_section = ".text.fn_0ef18")]
#[inline(never)]
pub unsafe extern "C" fn init_uart_checked(rec: u64, baud: u64) -> i64 {
    unsafe {
        let deadline = fn_6b73c() + 1_000_000;
        let handle = rd64(rec + 8);
        let id = rd16(rec) as i16 as i64 as u64;
        let mut status: u64 = 0;
        loop {
            if fn_1663c(handle, id, 0, 616, &mut status as *mut u64 as u64) != 0 {
                return -4;
            }
            if status & 0x40 != 0 || deadline < fn_6b73c() {
                break;
            }
            fn_0eefc(10);
        }
        if fn_163a4(handle, id, 0, 600, 128) != 0 {
            return -4;
        }
        fn_0eefc(10);
        let div = uart_divisor(baud);
        if fn_163a4(handle, id, 0, 584, (div >> 8) & 0xFF) != 0 {
            return -4;
        }
        for (reg, value) in [(576, div & 0xFF), (600, 3), (608, 34), (584, 0), (592, 1)] {
            fn_0eefc(10);
            if fn_163a4(handle, id, 0, reg, value) != 0 {
                return -4;
            }
        }
        fn_0eefc(10);
        if fn_163a4(handle, id, 0, 592, 7) != 0 {
            return -4;
        }
        0
    }
}

/// 0xf160: The same UART set-up as 0xef18 by direct doubleword accesses to the registers at `0x9000000030000080 +
/// (id << 33)` (registers 8 bytes apart), waiting up to 100 ms for line status bit 6 and going on when it runs out.
#[unsafe(export_name = "rb_fn_0f160")]
#[unsafe(link_section = ".text.fn_0f160")]
#[inline(never)]
pub unsafe extern "C" fn init_uart_direct(rec: u64, baud: u64) {
    unsafe {
        let start = fn_6b73c();
        let base = 0x9000_0000_3000_0080u64.wrapping_add((rd16(rec) as i16 as i64 as u64) << 33);
        if rd64(base | 0x28) & 0x40 == 0 {
            let deadline = start + 100_000;
            loop {
                fn_0eefc(10);
                if deadline < fn_6b73c() || rd64(base | 0x28) & 0x40 != 0 {
                    break;
                }
            }
        }
        wr64(base | 0x18, 128);
        fn_0eefc(10);
        let div = uart_divisor(baud);
        wr64(base | 0x8, (div >> 8) & 0xFF);
        fn_0eefc(10);
        wr64(base, div & 0xFF);
        fn_0eefc(10);
        wr64(base | 0x18, 3);
        fn_0eefc(10);
        wr64(base | 0x20, 34);
        fn_0eefc(10);
        wr64(base | 0x8, 0);
        fn_0eefc(10);
        wr64(base | 0x10, 1);
        fn_0eefc(10);
        wr64(base | 0x10, 7);
    }
}

/// 0x1ae60: Reports the controller's revision code: with `unreadable` set one fixed text; else the code from 0x68724
/// on the node `$f5` holds, as a text with the code (and its low halfword) when it is not negative, or as a text with the
/// error when it is.
#[unsafe(export_name = "rb_fn_1ae60")]
#[unsafe(link_section = ".text.fn_1ae60")]
#[inline(never)]
pub unsafe extern "C" fn report_revision_code(_unused: u64, unreadable: u64) {
    unsafe {
        if unreadable != 0 {
            fn_680cc(POOL + 11368);
            return;
        }
        let v = fn_68724(fn_03ad4());
        if v < 0 {
            fn_680cc(POOL + 11312, v as u64);
        } else {
            fn_680cc(POOL + 11344, v as i16 as i64 as u64, v as u64);
        }
    }
}

/// 0x1da84: Runs the NIC transfer 0x500a8 for `node` when bit 11 of `flags` is set, else gives 6. The table is the one
/// `$f5` holds when `node` is this node, else one 0x503bc builds for it. Mode 3 when bits 15:12 of the platform ID
/// register are 4; else 2, or the word after the table's stack space when 0x68ba0 says 0 for `node`. The argument is
/// the doubleword at +8 of `rec`. 1 when no entry is free, else 0x500a8's result.
#[unsafe(export_name = "rb_fn_1da84")]
#[unsafe(link_section = ".text.fn_1da84")]
#[inline(never)]
pub unsafe extern "C" fn run_nic_transfer_for_node(rec: u64, node: u64, flags: u64) -> u64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.write_volatile(rec);
        k.add(1).write_volatile(fn_68ba0(node));
        let local = fn_6b5d0();
        if flags & 0x800 == 0 {
            return 6;
        }
        let mut buf = MaybeUninit::<[u64; 184]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let tbl = if node == local {
            fn_03ad4()
        } else {
            fn_503bc(b, node, 15);
            b
        };
        let e = fn_640f4(tbl, ANY_CONTROLLER);
        let stale = rd32(b + 1464) as i32 as u64;
        if e < 0 {
            return 1;
        }
        let mode = if rd64(PLATFORM_ID) & 0xF000 == 0x4000 {
            3
        } else if k.add(1).read_volatile() == 0 {
            stale
        } else {
            2
        };
        let r = fn_500a8(tbl, e as u64, mode, rd64(k.read_volatile() + 8));
        fn_63e18(tbl, e as u64);
        r
    }
}

/// 0x24ef0: Reads the table of code 4 from any controller of `node`'s table (built by 0x503bc from `node` and `arg`),
/// hashes the string of its answer (0x42e30) and stores the hash at `out`. 1 when any step fails, else 0.
#[unsafe(export_name = "rb_fn_24ef0")]
#[unsafe(link_section = ".text.fn_24ef0")]
#[inline(never)]
pub unsafe extern "C" fn read_any_name_hash(node: u64, arg: u64, out: u64) -> u64 {
    unsafe {
        let mut keep = MaybeUninit::<u64>::uninit();
        keep.as_mut_ptr().write_volatile(out);
        let mut tbl = MaybeUninit::<[u64; 183]>::uninit();
        let t = tbl.as_mut_ptr() as u64;
        fn_503bc(t, node, arg);
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let e = fn_640f4(t, ANY_CONTROLLER);
        if e < 0 {
            return 1;
        }
        let n = fn_63e78(t, e as u64, b, 128, 6, 4, 0);
        let mut len = 0u32;
        (&mut len as *mut u32).write_volatile(n as u32);
        if n < 0 {
            fn_63e18(t, e as u64);
            return 1;
        }
        if fn_63d38(t, e as u64, b, b, &mut len) != 0 {
            asm!("", options(nomem, nostack, preserves_flags));
            fn_63e18(t, e as u64);
            return 1;
        }
        fn_63e18(t, e as u64);
        let mut text = MaybeUninit::<[u8; 32]>::uninit();
        let s = text.as_mut_ptr() as u64;
        if fn_63b24(b, 2, 1u64, s) < 0 {
            return 1;
        }
        let hash = fn_42e30(s, fn_675a0(s) as i32);
        (keep.as_mut_ptr().read_volatile() as *mut u64).write(hash);
        0
    }
}

/// 0x29450: 1 when 0x293f4 can format the revision of `node` into a scratch buffer, else 0.
#[unsafe(export_name = "rb_fn_29450")]
#[unsafe(link_section = ".text.fn_29450")]
#[inline(never)]
pub unsafe extern "C" fn revision_readable(node: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let r = fn_293f4(node, buf.as_mut_ptr() as u64);
        let negative: u64;
        // `slti` and `xori`: left to itself the compiler needs a third instruction for the same answer.
        asm!("slti {n}, {r}, 0", n = out(reg) negative, r = in(reg) r, options(pure, nomem, nostack));
        negative ^ 1
    }
}

/// 0x29474: 0x29450 on the node `$f5` holds.
#[unsafe(export_name = "rb_fn_29474")]
#[unsafe(link_section = ".text.fn_29474")]
#[inline(never)]
pub unsafe extern "C" fn revision_readable_current() -> u64 {
    unsafe {
        fn_29450(fn_03ad4())
    }
}

/// 0x35af0: Prints a heading, then the status of the controller table read on the node `$f5` holds (0x62ca4: its
/// error code in a second text when not zero), then a closing text.
#[unsafe(export_name = "rb_fn_35af0")]
#[unsafe(link_section = ".text.fn_35af0")]
#[inline(never)]
pub unsafe extern "C" fn print_table_status() {
    unsafe {
        let node = fn_03ad4();
        fn_680cc(POOL + 5072);
        let r = fn_62ca4(node);
        if r != 0 {
            fn_680cc(POOL + 5096, r);
        }
        fn_680cc(POOL + 5152);
    }
}

/// 0x438c8: Replaces `n` bytes of the string at `p + off` with the string `s` and returns `p`: the tail is moved to
/// make room first (with its terminator), then `s` is copied in.
#[unsafe(export_name = "rb_fn_438c8")]
#[unsafe(link_section = ".text.fn_438c8")]
#[inline(never)]
pub unsafe extern "C" fn splice_string(p: u64, off: u64, n: u64, s: u64) -> u64 {
    unsafe {
        let at = off.wrapping_add(p);
        let tail = n.wrapping_add(at);
        let slen = fn_675a0(s);
        let tlen = fn_675a0(tail);
        fn_64be8(slen.wrapping_add(at), tail, tlen + 1);
        let slen = fn_675a0(s);
        fn_64be8(at, s, slen);
        p
    }
}

/// 0x43b78: The doubleword at +64 of the record `$f3` holds.
#[unsafe(export_name = "rb_fn_43b78")]
#[unsafe(link_section = ".text.fn_43b78")]
#[inline(never)]
pub unsafe extern "C" fn read_f3_record_word() -> u64 {
    unsafe { rd64(fn_03a38() + 64) }
}

/// 0x43b98: Read-modify-writes one doubleword of the node window `addr` names (node number in bits 39:33) and
/// stores the result to it and to the three doublewords 16, 32 and 48 bytes on. `flags` bit 0 and bit 5 and the node's
/// register word (bit 0 of the global pointer table's `-32272` entry, per node) pick the mask and the shift of `value`;
/// bits 4:1 of `flags` and the bits of `addr >> 3` pick the register.
#[unsafe(export_name = "rb_fn_43b98")]
#[unsafe(link_section = ".text.fn_43b98")]
#[inline(never)]
pub unsafe extern "C" fn write_masked_register_quad(addr: u64, flags: u64, value: u64) {
    unsafe {
        let node = (addr >> 33) & 0x7F;
        let in_mode = rd64((node << 33).wrapping_add(g!(-32272))) & 1 != 0;
        let word = addr >> 3;
        let mut shifted = value;
        let mut mask;
        if in_mode {
            if flags & 1 != 0 {
                shifted <<= 32;
                mask = 0xFFFF_FFFF;
            } else {
                mask = 0xFFFF_FFFF_0000_0000;
            }
            if flags & 0x20 == 0 {
                mask |= g!(-32088);
            } else {
                shifted <<= 16;
                mask |= g!(-32096);
            }
        } else if flags & 1 == 0 {
            mask = 0xFFFF_FFFF_FFFF_0000;
        } else {
            mask = g!(-32080);
            shifted <<= 16;
        }
        let reg = ((((flags & 0x1E) << 5) as u32) as u64) | (word & 0x30) | (addr & (127 << 33)) | (word & 0x3FFF_F800) | g!(-32200);
        let v = (rd64(reg) & mask) | shifted;
        wr64(reg + 48, v);
        wr64(reg + 32, v);
        wr64(reg + 16, v);
        wr64(reg, v);
    }
}

/// 0x43c94: 1 when the byte `id` is the byte at +6664 of one of the 24 entries (24 bytes each) at `*(gp - 29000) +
/// 0xa0000`; else asks 0x41b7c to report it and gives 0.
#[unsafe(export_name = "rb_fn_43c94")]
#[unsafe(link_section = ".text.fn_43c94")]
#[inline(never)]
pub unsafe extern "C" fn id_in_table(id: u64) -> u64 {
    unsafe {
        let mut p = g!(-29000).wrapping_add(0xA0000);
        let end = p.wrapping_add(576);
        loop {
            // The displacement stays in the load, as in SGI's: folded into the pointer it costs a second instruction.
            let b: u64;
            asm!("lbu {b}, 6664({p})", b = out(reg) b, p = in(reg) p, options(readonly, nostack, preserves_flags));
            if b == id {
                return 1;
            }
            p = p.wrapping_add(24);
            if p == end {
                break;
            }
        }
        let mut scratch = MaybeUninit::<[u64; 3]>::uninit();
        fn_41b7c(id, scratch.as_mut_ptr() as u64);
        0
    }
}

/// 0x44a10: Sends any controller the command 0x1004 + `n` (as a halfword) with the string `name` as its one argument and
/// unpacks the answer, which has no items. -103 for a name over 12 characters or when the request cannot be built.
/// 0, or -100, -103, -112 as 0x44ba4.
#[unsafe(export_name = "rb_fn_44a10")]
#[unsafe(link_section = ".text.fn_44a10")]
#[inline(never)]
pub unsafe extern "C" fn send_name_command(tbl: u64, name: u64, n: u64) -> i64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.write_volatile(name);
        k.add(1).write_volatile(n);
        if fn_675a0(name) >= 13 {
            return -103;
        }
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let e = fn_640f4(tbl, ANY_CONTROLLER);
        if e < 0 {
            return -100;
        }
        let code = k.add(1).read_volatile().wrapping_add(0x1004) as i16 as i64 as u64;
        let r = fn_63e78(tbl, e as u64, b, 128, 6, code, 2, 1u64, k.read_volatile());
        let mut len = r as u32;
        if r < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        if fn_63d38(tbl, e as u64, b, b, &mut len) < 0 {
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        if fn_63b24(b, 0) < 0 {
            return -112;
        }
        0
    }
}

/// The 32-bit address word of the controller (`number`, `field`): `sll`, `sll`, `or`, as SGI's. Plain Rust adds an
/// instruction to make the sign extension.
#[inline(always)]
fn controller_address(number: u64, field: u64) -> i32 {
    let r: i32;
    unsafe {
        asm!("sll {n}, {n}, 18", "sll {f}, {f}, 12", "or {r}, {n}, {f}", n = inout(reg) number => _, f = inout(reg) field => _,
            r = lateout(reg) r, options(pure, nomem, nostack));
    }
    r
}

/// `controller_address` without the `pure` flag: kept ahead of the calls after it, so only its result needs a saved register.
#[inline(always)]
fn controller_address_here(number: u64, field: u64) -> i32 {
    let r: i32;
    unsafe {
        asm!("sll {n}, {n}, 18", "sll {f}, {f}, 12", "or {r}, {n}, {f}", n = inout(reg) number => _, f = inout(reg) field => _,
            r = lateout(reg) r, options(nomem, nostack));
    }
    r
}

/// Address word of a controller exchange: any controller.
const ANY_CONTROLLER: i32 = 0x0FFF_F000;

/// The platform ID register of the node-local block.
const PLATFORM_ID: u64 = 0x9000_0000_1400_0000;

/// 0x4d2f4: Reads the table of code 12 from the node `tbl` names (its halfword at +0; address 0x4fff f000 instead of
/// 0x0fff f000 when the node's register at 0x9000000034000000 + (id << 33) shows neither type 0x8000 nor 0x4000 in
/// bits 15:12 and 0x68ba0 says 0): four pairs of words, the first of each split into number (bits 15:6) and field
/// (bits 5:0) stored to `number[i]` and `field[i]`, the second to `value[i]`. 0 or -100, -103, -112 as 0x44ba4.
#[unsafe(export_name = "rb_fn_4d2f4")]
#[unsafe(link_section = ".text.fn_4d2f4")]
#[inline(never)]
pub unsafe extern "C" fn read_four_id_triples(tbl: u64, number: *mut i32, field: *mut i32, value: *mut i32) -> i64 {
    unsafe {
        // SGI keeps the three output pointers on the stack across the calls; volatile slots do too.
        let mut keep = MaybeUninit::<[u64; 3]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.write_volatile(number as u64);
        k.add(1).write_volatile(field as u64);
        k.add(2).write_volatile(value as u64);
        let id = rd16(tbl) as i16 as i64 as u64;
        let reg = 0x9000_0000_3400_0000u64.wrapping_add(id << 33);
        let mut address = ANY_CONTROLLER;
        if rd64(reg) & 0xF000 != 0x8000 && rd64(reg) & 0xF000 != 0x4000 && fn_68ba0(id) == 0 {
            address = 0x4FFF_F000;
        }
        let e = fn_640f4(tbl, address);
        if e < 0 {
            return -100;
        }
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 12, 0);
        let mut len = 0u32;
        // Stored before the test, as SGI's is, so the branch's delay slot can take the store.
        (&mut len as *mut u32).write_volatile(n as u32);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        if fn_63d38(tbl, e as u64, b, b, &mut len) != 0 {
            asm!("", options(nomem, nostack, preserves_flags));
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        let mut w = MaybeUninit::<[u32; 4]>::uninit();
        let p = w.as_mut_ptr() as *mut u32;
        let (np, fp, vp) = (k.read_volatile() as *mut i32, k.add(1).read_volatile() as *mut i32, k.add(2).read_volatile() as *mut i32);
        let q = p as u64;
        let r = fn_63b24(
            b, 16, 0u64, q, 0u64, vp as u64, 0u64, q + 4, 0u64, vp.add(1) as u64, 0u64, q + 8, 0u64, vp.add(2) as u64, 0u64,
            q + 12, 0u64, vp.add(3) as u64,
        );
        if r < 0 {
            return -112;
        }
        for i in 0..4 {
            let x = *p.add(i);
            *fp.add(i) = (x & 0x3F) as i32;
            *np.add(i) = ((x >> 6) & 0x3FF) as i32;
        }
        0
    }
}

/// 0x4e6cc: Asks the controller at (`number` << 18 | `field` << 12) for its table of code 3, stores the second word of
/// the answer at `out` and prints a warning when the number (bits 15:6) or field (bits 5:0) of the first differs from
/// the ones asked. 0, or -100, -103, -112 as 0x44ba4.
#[unsafe(export_name = "rb_fn_4e6cc")]
#[unsafe(link_section = ".text.fn_4e6cc")]
#[inline(never)]
pub unsafe extern "C" fn read_id_checked(tbl: u64, number: u64, field: u64, out: u64) -> i64 {
    unsafe {
        // SGI keeps the arguments on the stack across the calls; volatile slots do too and save registers.
        let mut keep = MaybeUninit::<[u64; 3]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.write_volatile(number);
        k.add(1).write_volatile(field);
        k.add(2).write_volatile(out);
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let e = fn_640f4(tbl, controller_address(number, field));
        if e < 0 {
            return -100;
        }
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 3, 0);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        let mut len = n as u32;
        if fn_63d38(tbl, e as u64, b, b, &mut len) != 0 {
            // Keeps the compiler from merging the two releases, which costs a saved register.
            asm!("", options(nomem, nostack, preserves_flags));
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        let mut first = MaybeUninit::<i32>::uninit();
        if fn_63b24(b, 4, 0u64, first.as_mut_ptr() as u64, 0u64, k.add(2).read_volatile()) < 0 {
            return -112;
        }
        let first = first.assume_init() as i64 as u64;
        if k.read_volatile() != (first >> 6) & 0x3FF || k.add(1).read_volatile() != first & 0x3F {
            fn_680cc(POOL + 27792);
        }
        0
    }
}

/// 0x5354c: Points the head at +0 of `dst` at a node at +1056 whose link (+1056) is zero, copies the 24 bytes at `src` + 32
/// into the node's data at +1088 and returns the node.
#[unsafe(export_name = "rb_fn_5354c")]
#[unsafe(link_section = ".text.fn_5354c")]
#[inline(never)]
pub unsafe extern "C" fn init_one_node_list(src: u64, dst: u64) -> u64 {
    unsafe {
        fn_64be8(dst + 1088, src + 32, 24);
        wr64(dst + 1056, 0);
        wr64(dst, dst + 1056);
        dst + 1056
    }
}

/// 0x5358c: Sends any controller (address 0x0fff f000) the command 0x1006 with `id` as its one word (the partition id
/// the monitor's command sets) and unpacks the answer, which has no items. 0, or -100, -103, -112 as 0x44ba4.
#[unsafe(export_name = "rb_fn_5358c")]
#[unsafe(link_section = ".text.fn_5358c")]
#[inline(never)]
pub unsafe extern "C" fn set_partition_id(tbl: u64, id: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let e = fn_640f4(tbl, ANY_CONTROLLER);
        if e < 0 {
            return -100;
        }
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 0x1006, 2, 0u64, id);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        let mut len = n as u32;
        if fn_63d38(tbl, e as u64, b, b, &mut len) != 0 {
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        if fn_63b24(b, 0) < 0 {
            return -112;
        }
        0
    }
}

/// 0x53ddc: Starts a request state at `state`: the word at +0 and the halfword at +6 zero, the byte at +4 `flag`
/// (the second argument is not used). Returns 0.
#[unsafe(export_name = "rb_fn_53ddc")]
#[unsafe(link_section = ".text.fn_53ddc")]
#[inline(never)]
pub unsafe extern "C" fn init_request_state(state: u64, _unused: u64, flag: u64) -> u64 {
    unsafe {
        wr16(state + 6, 0);
        wr8(state + 4, flag as u8);
        wr32(state, 0);
        0
    }
}

/// 0x53df0: Reads the id word of the controller (`number`, `field`) with 0x4e6cc and packs the three into a 16-bit value
/// with 0x4e2c8; 0x4e6cc's error when it fails.
#[unsafe(export_name = "rb_fn_53df0")]
#[unsafe(link_section = ".text.fn_53df0")]
#[inline(never)]
pub unsafe extern "C" fn read_packed_revision(tbl: u64, number: u64, field: u64) -> i64 {
    unsafe {
        // SGI keeps `number` and `field` on the stack across the call; volatile slots do too and avoid saved registers.
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.write_volatile(number);
        k.add(1).write_volatile(field);
        let mut w = MaybeUninit::<i32>::uninit();
        let r = fn_4e6cc(tbl, number, field, w.as_mut_ptr() as u64);
        if r < 0 {
            return r;
        }
        fn_4e2c8(k.read_volatile() as i32, k.add(1).read_volatile() as i32, w.assume_init())
    }
}

/// 0x53688: As 0x5358c on the controller (`number`, `field`) rather than any controller, with the word `id`.
#[unsafe(export_name = "rb_fn_53688")]
#[unsafe(link_section = ".text.fn_53688")]
#[inline(never)]
pub unsafe extern "C" fn set_controller_partition_id(tbl: u64, number: u64, field: u64, id: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut len = 0u32;
        let len = &mut len as *mut u32;
        fn_64198(b, 128);
        let e = fn_640f4(tbl, controller_address(number, field));
        if e < 0 {
            return -100;
        }
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 0x1006, 2, 0u64, id);
        len.write_volatile(n as u32);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        if fn_63d38(tbl, e as u64, b, b, len) != 0 {
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        if fn_63b24(b, 0) < 0 {
            return -112;
        }
        0
    }
}

/// 0x57290: Reads the table of code 9 from the controller (`number`, `field`) and gives the one word of its answer.
/// Failures as 0x44ba4: -100, -103, -112.
#[unsafe(export_name = "rb_fn_57290")]
#[unsafe(link_section = ".text.fn_57290")]
#[inline(never)]
pub unsafe extern "C" fn read_table_9_word(tbl: u64, number: u64, field: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut len = 0u32;
        let mut word = MaybeUninit::<i32>::uninit();
        let address = controller_address_here(number, field);
        fn_64198(b, 128);
        let e = fn_640f4(tbl, address);
        if e < 0 {
            return -100;
        }
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 9, 0);
        (&mut len as *mut u32).write_volatile(n as u32);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        if fn_63d38(tbl, e as u64, b, b, &mut len) != 0 {
            asm!("", options(nomem, nostack, preserves_flags));
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        let r = fn_63b24(b, 2, 0u64, word.as_mut_ptr() as u64);
        if r < 0 {
            return -112;
        }
        word.assume_init() as i64
    }
}

/// 0x57700: Reads the table of code 4 from the controller (`number`, `field`) of the node `$f5` holds, hashes the
/// string of its answer (0x42e30) and stores the hash at `out`. 1 when any step fails, else 0.
#[unsafe(export_name = "rb_fn_57700")]
#[unsafe(link_section = ".text.fn_57700")]
#[inline(never)]
pub unsafe extern "C" fn read_name_hash(number: u64, field: u64, out: u64) -> u64 {
    unsafe {
        let mut keep = MaybeUninit::<u64>::uninit();
        keep.as_mut_ptr().write_volatile(out);
        let tbl = fn_03ad4();
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut len = 0u32;
        let len = &mut len as *mut u32;
        let mut text = MaybeUninit::<[u8; 64]>::uninit();
        let name = text.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let e = fn_640f4(tbl, controller_address(number, field));
        if e < 0 {
            return 1;
        }
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 4, 0);
        len.write_volatile(n as u32);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return 1;
        }
        if fn_63d38(tbl, e as u64, b, b, len) != 0 {
            fn_63e18(tbl, e as u64);
            return 1;
        }
        fn_63e18(tbl, e as u64);
        if fn_63b24(b, 2, 1u64, name) < 0 {
            return 1;
        }
        let l = fn_675a0(name);
        wr64(keep.as_mut_ptr().read_volatile(), fn_42e30(name, l as i32));
        0
    }
}

/// 0x53968: Sends the chain of requests at `node` (link at +0, length at +32, 16-bit, and the bytes from +32 on;
/// bit 7 of the byte at +37 marks the first of a chain) through the entry the pair at `io` names (table at +0, entry at
/// +8), in packets of at most 118 bytes behind a nine-byte header: kind 1 or 2 for the first, 3 for the rest. 0, or -1
/// when 0x534b0 refuses a packet.
#[unsafe(export_name = "rb_fn_53968")]
#[unsafe(link_section = ".text.fn_53968")]
#[inline(never)]
pub unsafe extern "C" fn send_request_chain(_state: u64, _unused: u64, io: u64, mut node: u64) -> i64 {
    unsafe {
        let mut x = MaybeUninit::<[u8; 128]>::uninit();
        let sp = x.as_mut_ptr() as u64;
        fn_58948(sp, 0, 128);
        while node != 0 {
            let flags = rd8(node + 37);
            if flags & 0x80 != 0 {
                wr8(sp + 6, 1);
                wr8(sp + 7, flags & 0x7F);
            } else {
                wr8(sp + 7, 0);
                wr8(sp + 6, 2);
            }
            wr8(sp + 5, 48);
            let mut left = rd16(node + 32) as u64;
            wr8(sp + 9, left as u8);
            wr8(sp + 8, (left >> 8) as u8);
            let mut src = node + 32;
            while left != 0 {
                let n = if left < 119 { left } else { 118 };
                fn_64be8(sp + 10, src, n);
                left -= n;
                src += n;
                wr8(sp + 5, 48);
                if fn_534b0(rd64(io), lw(io + 8) as u64, sp + 1, n + 9, 1) < 0 {
                    return -1;
                }
                wr8(sp + 9, 0);
                wr8(sp + 8, 0);
                wr8(sp + 7, 0);
                wr8(sp + 6, 3);
            }
            node = rd64(node);
        }
        0
    }
}

/// 0x68964: For the node in `$f5`, takes the pair of bytes 0x28d04 reads (a negative result is returned as it is) and
/// puts them in bits 63:48 of `$f0` as bytes 7 and 6, with bit 17 set and bit 23 set when either byte is non-zero.
/// Returns the old `$f0`.
#[unsafe(export_name = "rb_fn_68964")]
#[unsafe(link_section = ".text.fn_68964")]
#[inline(never)]
pub unsafe extern "C" fn record_pair_in_f0() -> u64 {
    unsafe {
        let mut pair = MaybeUninit::<[u8; 2]>::uninit();
        let p = pair.as_mut_ptr() as *mut u8;
        let rc = fn_28d04(fn_03ad4(), p, p.add(1));
        if rc < 0 {
            return rc as u64;
        }
        let flag = if rd8(p as u64) as u64 | rd8(p as u64 + 1) as u64 != 0 { 0x82_0000u64 } else { 0x2_0000 };
        let old = fn_03a20();
        // The mask as SGI's two instructions: the compiler would build it in four.
        let mut mask: u64;
        asm!("addiu {v}, $zero, -1", "dsrl {v}, {v}, 16", v = out(reg) mask, options(nomem, nostack));
        let hi = flag | (old & mask) | (rd8(p as u64) as u64) << 56;
        let lo = (rd8(p as u64 + 1) as u64) << 48;
        // 0x3a14 leaves $v0 alone, which is how the old value comes back. $ra cannot be named as a clobber: this function saves it.
        let ret: u64;
        asm!(
            ".set push", ".set noreorder", "jal {f}", "or $4, {hi}, {lo}", ".set pop",
            f = sym fn_03a14, hi = in(reg) hi, lo = in(reg) lo, inout("$2") old => ret,
            out("$3") _, out("$4") _, out("$5") _, out("$6") _, out("$7") _, out("$8") _, out("$9") _, out("$10") _,
            out("$11") _, out("$12") _, out("$13") _, out("$14") _, out("$15") _, out("$24") _, out("$25") _,
        );
        ret
    }
}

/// 0x68d20: Sends request code 0x1009 (kind 6, four items, the low byte of `req` and bits 11:8 as its two fields) over
/// controller table `tbl`: claims an entry at address 0xfff000, waits for the reply, releases the entry and unpacks the
/// reply (0x63b24). Returns 0, or -100 (no entry or no reply), -103 (request not built) or -112 (unpack failed).
#[unsafe(export_name = "rb_fn_68d20")]
#[unsafe(link_section = ".text.fn_68d20")]
#[inline(never)]
pub unsafe extern "C" fn query_l1_code_1009(tbl: u64, req: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_64198(b, 128);
        let entry = fn_640f4(tbl, 0x0fff_f000);
        if entry < 0 {
            return -100;
        }
        let entry = entry as u64;
        let built = fn_63e78(tbl, entry, b, 128, 6, 0x1009, 4, 0u64, (req >> 8) & 0xf, 0u64, req & 0xff);
        let mut len = built as u32;
        if built < 0 {
            fn_63e18(tbl, entry);
            return -103;
        }
        if fn_63d38(tbl, entry, b, b, &mut len) != 0 {
            fn_63e18(tbl, entry);
            return -100;
        }
        fn_63e18(tbl, entry);
        if fn_63b24(b, 0) < 0 {
            return -112;
        }
        0
    }
}
