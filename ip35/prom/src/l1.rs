//! The system controller (L1) subsystem (see subsystems.tsv): the console input rings, the controller UART set-up and
//! the revision and table reports. Scenarios are in tools/promdiff/scenarios_ip35_l11.py, scenarios_ip35_l1_h1.py, scenarios_ip35_l1_h2.py, scenarios_ip35_l1_h3.py and scenarios_ip35_l1_h4.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _, SgiPlain as _, SgiPlainMut as _};
use crate::c64;
use crate::c32;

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

/// The address `off` bytes above the stack pointer, formed fresh at each use. Valid for a frame the compiler puts at the stack
/// pointer: check the listing.
macro_rules! sp_at {
    ($frame:expr, $off:expr) => {{
        #[cfg(target_endian = "big")]
        {
            let v: u64;
            asm!("daddiu {v}, $sp, {o}", v = out(reg) v, o = const $off, options(nomem, nostack));
            v
        }
        // The little-endian build's frame need not sit at the stack pointer.
        #[cfg(target_endian = "little")]
        {
            ($frame as u64) + $off
        }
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
    fn fn_63008(node: u64, a: *mut i32, b: *mut i32, c: *mut i32) -> i64;
    fn fn_675f4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_68f48(tbl: u64, node: u64);
    fn fn_4d2f4(tbl: u64, number: *mut i32, field: *mut i32, value: *mut i32) -> i64;
    fn fn_500a8(tbl: u64, entry: u64, mode: u64, arg: u64) -> u64;
    fn fn_533e4(tbl: u64, entry: u64, buf: u64, len: u64, timeout: u64) -> i64;
    fn fn_5354c(src: u64, dst: u64) -> u64;
    fn fn_53688(tbl: u64, number: u64, field: u64, id: u64) -> i64;
    fn fn_53798(state: u64, unused: u64, io: u64, cursor: u64) -> i64;
    fn fn_53968(state: u64, unused: u64, io: u64, node: u64) -> i64;
    fn fn_53ae0(state: u64, word: u64, tag: u64, byte: u64, count: i64, items: u64) -> u64;
    fn fn_53ddc(state: u64, unused: u64, flag: u64) -> u64;
    fn fn_53df0(tbl: u64, number: u64, field: u64) -> i64;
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
        let mut status = c64!(0u64);
        loop {
            if fn_1663c(handle, id, 0, 616, &mut status as *mut u64 as u64) != 0 {
                return -4;
            }
            if c64!(status) & 0x40 != 0 || deadline < fn_6b73c() {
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
        k.sgi_write(rec);
        k.add(1).sgi_write(fn_68ba0(node));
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
        } else if k.add(1).sgi_read() == 0 {
            stale
        } else {
            2
        };
        let r = fn_500a8(tbl, e as u64, mode, rd64(k.sgi_read() + 8));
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
        keep.as_mut_ptr().sgi_write(out);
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
        (&mut len as *mut u32).sgi_write(n as u32);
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
        (keep.as_mut_ptr().sgi_read() as *mut u64).sgi_wr(hash);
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
        k.sgi_write(name);
        k.add(1).sgi_write(n);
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
        let code = k.add(1).sgi_read().wrapping_add(0x1004) as i16 as i64 as u64;
        let r = fn_63e78(tbl, e as u64, b, 128, 6, code, 2, 1u64, c64!(k.sgi_read()));
        let mut len = c32!(r as u32);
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

/// `controller_address` for arguments that stay live afterwards: the two shifts go to scratch registers, so the compiler need not copy them.
#[inline(always)]
fn controller_address_keep(number: u64, field: u64) -> i32 {
    let r: i32;
    unsafe {
        asm!("sll {a}, {n}, 18", "sll {b}, {f}, 12", "or {r}, {a}, {b}", n = in(reg) number, f = in(reg) field,
            a = out(reg) _, b = out(reg) _, r = lateout(reg) r, options(pure, nomem, nostack));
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
        k.sgi_write(number as u64);
        k.add(1).sgi_write(field as u64);
        k.add(2).sgi_write(value as u64);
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
        (&mut len as *mut u32).sgi_write(n as u32);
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
        let (np, fp, vp) = (k.sgi_read() as *mut i32, k.add(1).sgi_read() as *mut i32, k.add(2).sgi_read() as *mut i32);
        let q = p as u64;
        let r = fn_63b24(
            b, 16, 0u64, q, 0u64, vp as u64, 0u64, q + 4, c64!(0u64), c64!(vp.add(1) as u64), c64!(0u64), c64!(q + 8), c64!(0u64), c64!(vp.add(2) as u64), c64!(0u64),
            c64!(q + 12), c64!(0u64), c64!(vp.add(3) as u64));
        if r < 0 {
            return -112;
        }
        for i in 0..4 {
            let x = crate::hw::sgi_get(p.add(i));
            crate::hw::sgi_put(fp.add(i), (x & 0x3F) as i32);
            crate::hw::sgi_put(np.add(i), ((x >> 6) & 0x3FF) as i32);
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
        k.sgi_write(number);
        k.add(1).sgi_write(field);
        k.add(2).sgi_write(out);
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
        let mut len = c32!(n as u32);
        if fn_63d38(tbl, e as u64, b, b, &mut len) != 0 {
            // Keeps the compiler from merging the two releases, which costs a saved register.
            asm!("", options(nomem, nostack, preserves_flags));
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        let mut first = MaybeUninit::<i32>::uninit();
        if fn_63b24(b, 4, 0u64, first.as_mut_ptr() as u64, 0u64, k.add(2).sgi_read()) < 0 {
            return -112;
        }
        let first = crate::hw::sgi_get(first.as_ptr()) as i64 as u64;
        if k.sgi_read() != (first >> 6) & 0x3FF || k.add(1).sgi_read() != first & 0x3F {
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
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 0x1006, 2, 0u64, c64!(id));
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        let mut len = c32!(n as u32);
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
        k.sgi_write(number);
        k.add(1).sgi_write(field);
        let mut w = MaybeUninit::<i32>::uninit();
        let r = fn_4e6cc(tbl, number, field, w.as_mut_ptr() as u64);
        if r < 0 {
            return r;
        }
        fn_4e2c8(k.sgi_read() as i32, k.add(1).sgi_read() as i32, crate::hw::sgi_get(w.as_ptr()))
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
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 0x1006, 2, 0u64, c64!(id));
        len.sgi_write(n as u32);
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
        (&mut len as *mut u32).sgi_write(n as u32);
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
        crate::hw::sgi_get(word.as_ptr()) as i64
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
        keep.as_mut_ptr().sgi_write(out);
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
        len.sgi_write(n as u32);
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
        wr64(keep.as_mut_ptr().sgi_read(), fn_42e30(name, l as i32));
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
        let built = fn_63e78(tbl, entry, b, 128, 6, 0x1009, 4, 0u64, c64!((req >> 8) & 0xf), c64!(0u64), c64!(req & 0xff));
        let mut len = c32!(built as u32);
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

/// 0x293f4: Reads the three numbers of the controller revision of `node` (0x63008) and formats them as "a.b.c" into `buf`;
/// an empty string and the negative error when the read fails, else 0. Overflow code: the Rust is 4 bytes over SGI's.
#[unsafe(export_name = "rb_fn_293f4")]
#[unsafe(link_section = ".text.ovf.fn_293f4")]
#[inline(never)]
pub unsafe extern "C" fn format_controller_version(node: u64, buf: *mut u8) -> i64 {
    unsafe {
        let mut n = MaybeUninit::<[i32; 3]>::uninit();
        let p = n.as_mut_ptr() as *mut i32;
        let mut r = fn_63008(node, p, p.add(1), p.add(2));
        if r < 0 {
            *buf = 0;
        } else {
            fn_675f4(buf as u64, g!(-31496) + 27648, crate::hw::sgi_get(p) as i64, crate::hw::sgi_get(p.add(1)) as i64, crate::hw::sgi_get(p.add(2)) as i64);
            r = 0;
        }
        r
    }
}

/// 0x44ba4: Builds the request table for `node` (0x68f48), asks any controller for its table of code 3 and unpacks the answer, storing
/// its second word at `out`. 0, or -100 (no controller or a failed exchange), -103 (the request fails) or -112 (the answer does not unpack).
#[unsafe(export_name = "rb_fn_44ba4")]
#[unsafe(link_section = ".text.fn_44ba4")]
#[inline(never)]
pub unsafe extern "C" fn read_any_controller_id(node: u64, out: u64) -> i64 {
    unsafe {
        // `out` waits in a stack slot across the calls, as in SGI's; a register would cost a save and restore.
        let mut keep = MaybeUninit::<u64>::uninit();
        keep.as_mut_ptr().sgi_write(out);
        let mut tbl = MaybeUninit::<[u8; 1464]>::uninit();
        let t = tbl.as_mut_ptr() as u64;
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut len = MaybeUninit::<u32>::uninit();
        fn_68f48(t, node);
        fn_64198(b, 128);
        let e = fn_640f4(t, ANY_CONTROLLER);
        if e < 0 {
            return -100;
        }
        let n = fn_63e78(t, e as u64, b, 128, 6, 3, 0);
        len.as_mut_ptr().sgi_write(n as u32);
        if n < 0 {
            fn_63e18(t, e as u64);
            return -103;
        }
        if fn_63d38(t, e as u64, b, b, len.as_mut_ptr()) != 0 {
            fn_63e18(t, e as u64);
            return -100;
        }
        // The barriers keep the compiler from merging the exits, which costs a saved register for the result.
        asm!("", options(nomem, nostack, preserves_flags));
        fn_63e18(t, e as u64);
        let mut word = MaybeUninit::<u32>::uninit();
        let r = fn_63b24(b, 4, 0u64, word.as_mut_ptr() as u64, 0u64, keep.as_ptr().sgi_read());
        asm!("", options(nomem, nostack, preserves_flags));
        if r < 0 { -112 } else { 0 }
    }
}

/// 0x4d4ec: Reads four number, field and value triples (0x4d2f4); a value 38 becomes 78 and 54 becomes 67, and each triple is packed
/// into a halfword (0x4e2c8) stored through one of the four pointers. 0, or the error of 0x4d2f4.
#[unsafe(export_name = "rb_fn_4d4ec")]
#[unsafe(link_section = ".text.fn_4d4ec")]
#[inline(never)]
pub unsafe extern "C" fn read_four_revisions(tbl: u64, a: *mut u16, b: *mut u16, c: *mut u16, d: *mut u16) -> i64 {
    unsafe {
        // The four output pointers wait in stack slots across the calls, as in SGI's.
        let mut keep = MaybeUninit::<[u64; 4]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        k.sgi_write(a as u64);
        k.add(1).sgi_write(b as u64);
        k.add(2).sgi_write(c as u64);
        k.add(3).sgi_write(d as u64);
        let mut number = MaybeUninit::<[i32; 4]>::uninit();
        let mut field = MaybeUninit::<[i32; 4]>::uninit();
        let mut value = MaybeUninit::<[i32; 4]>::uninit();
        let (n, f, v) = (number.as_mut_ptr() as *mut i32, field.as_mut_ptr() as *mut i32, value.as_mut_ptr() as *mut i32);
        let r = fn_4d2f4(tbl, n, f, v);
        if r < 0 {
            return r;
        }
        for i in 0..4 {
            let x = crate::hw::sgi_get(v.add(i));
            if x == 38 {
                crate::hw::sgi_put(v.add(i), 78);
            } else if x == 54 {
                crate::hw::sgi_put(v.add(i), 67);
            }
        }
        for i in 0..4 {
            let text = fn_4e2c8(crate::hw::sgi_get(n.add(i)), crate::hw::sgi_get(f.add(i)), crate::hw::sgi_get(v.add(i))) as u16;
            crate::hw::sgi_put(k.add(i).sgi_read() as *mut u16, text);
        }
        0
    }
}

/// 0x4e1b0: Asks the controller at (`number` << 18 | `field` << 12) of the table `tbl` for its table of code 10: 400 when the first word of
/// the answer is zero, else 600. -100, -103 or -112 as 0x44ba4.
#[unsafe(export_name = "rb_fn_4e1b0")]
#[unsafe(link_section = ".text.fn_4e1b0")]
#[inline(never)]
pub unsafe extern "C" fn read_rate_code(tbl: u64, number: u64, field: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let mut len = MaybeUninit::<u32>::uninit();
        let mut word = MaybeUninit::<[u32; 2]>::uninit();
        fn_64198(b, 128);
        let e = fn_640f4(tbl, controller_address(number, field));
        if e < 0 {
            return -100;
        }
        let n = fn_63e78(tbl, e as u64, b, 128, 6, 10, 0);
        len.as_mut_ptr().sgi_wr(n as u32);
        if n < 0 {
            fn_63e18(tbl, e as u64);
            return -103;
        }
        if fn_63d38(tbl, e as u64, b, b, len.as_mut_ptr()) < 0 {
            fn_63e18(tbl, e as u64);
            return -100;
        }
        fn_63e18(tbl, e as u64);
        let w = word.as_mut_ptr() as *mut u32;
        if fn_63b24(b, 4, 0u64, w as u64, 0u64, w.add(1) as u64) < 0 {
            return -112;
        }
        if crate::hw::sgi_get(w) == 0 { 400 } else { 600 }
    }
}

/// 0x53798: Reads the reply to a request, a chain of packets from the entry the pair at `io` names (table at +0, entry at +8,
/// 4 seconds each), into the node list at `*cursor`. A packet has a nine-byte header (0x30 and kind in bytes 4 and 5, count in
/// 6, payload length in 7 and 8): kind 0x3001 gives the number of records and the start of the first, 0x3002 the start of
/// another and 0x3003 continues one. The payload goes at 32 bytes past a node and each finished record starts the next
/// node, 16 aligned bytes after it; the last node's link is zeroed. 0, or -1 with a message when a packet fails or is out
/// of order.
#[unsafe(export_name = "rb_fn_53798")]
#[unsafe(link_section = ".text.fn_53798")]
#[inline(never)]
pub unsafe extern "C" fn receive_reply_chain(_state: u64, _unused: u64, io: u64, cursor: u64) -> i64 {
    unsafe {
        // The frame holds the packet length (0), the packet (8) and the node being filled (136), which waits there across the
        // calls as in SGI's; it sits at the stack pointer, so `sp_at!` forms each address where it is used.
        let mut frame = MaybeUninit::<[u64; 20]>::uninit();
        let f = frame.as_mut_ptr() as *mut u64;
        let pkt = f as *mut u8;
        f.add(17).sgi_wr(rd64(cursor));
        pkt.cast::<u32>().sgi_wr(0);
        let mut dst = 0u64;
        let mut left = 0i32;
        let mut done = 0i32;
        let mut want = 0i32;
        loop {
            let r = fn_533e4(rd64(io), rd32(io + 8) as i32 as i64 as u64, sp_at!(f, 8), f as u64, 4_000_000);
            if r != 0 {
                fn_680cc(g!(-28920i32) + 22904, r);
                return -1;
            }
            let kind = (pkt.add(12).sgi_rd() as u32) << 8 | pkt.add(13).sgi_rd() as u32;
            let n = pkt.cast::<u32>().sgi_rd() as i32 - 9;
            pkt.cast::<u32>().sgi_wr(n as u32);
            if kind == 0x3001 {
                want = pkt.add(14).sgi_rd() as i32;
                dst = f.add(17).sgi_rd() + 32;
            } else if kind != 0x3002 && kind != 0x3003 {
                fn_680cc(g!(-28920i32) + 23032);
                return -1;
            }
            if kind != 0x3003 {
                if left != 0 {
                    fn_680cc(g!(-28920i32) + 22952);
                    return -1;
                }
                left = (pkt.add(15).sgi_rd() as i32) << 8 | pkt.add(16).sgi_rd() as i32;
            }
            if left < n {
                fn_680cc(g!(-28920i32) + 22984, n as i64, left as i64);
                return -1;
            }
            fn_64be8(dst, sp_at!(f, 17), n as u64);
            left -= n;
            dst += n as i64 as u64;
            if left == 0 {
                done += 1;
                if dst & 7 != 0 {
                    dst = (dst + 8) & !7;
                }
                let next = dst + 16;
                wr64(f.add(17).sgi_rd(), next);
                f.add(17).sgi_wr(next);
                dst += 48;
            }
            if done >= want {
                wr64(f.add(17).sgi_rd(), 0);
                return 0;
            }
        }
    }
}

/// 0x53ae0: Builds the request for the state `state` (0x53ddc): a list of nodes of 1,000 payload bytes behind a 52-byte header
/// (0x5354c makes each next one), from `count` items of 16 bytes at `items` (type byte at +0, length at +2, address at +8;
/// types 0, 1, 2, 9 and 10 only, else a message and 0). The header holds the state's id (+4, +6), `byte`, `tag`, the word
/// `*word`, and one entry per item (type, record number, offset) at +52 and on; each item's bytes are copied into the
/// payload, going on in a new node when one fills. Returns the first node, whose item count and chain numbers are set.
#[unsafe(export_name = "rb_fn_53ae0")]
#[unsafe(link_section = ".text.fn_53ae0")]
#[inline(never)]
pub unsafe extern "C" fn build_request_chain(state: u64, word: u64, tag: u64, byte: u64, count: i64, items: u64) -> u64 {
    unsafe {
        let node = fn_6b5d0() << 33;
        if count > 0 {
            let mut it = items;
            while it != items + (count as u64) * 16 {
                let t = rd8(it);
                it += 16;
                if t != 0 && t != 1 && t != 9 && t != 2 && t != 10 {
                    fn_680cc(g!(-28920i32) + 23064, t as u64);
                    return 0;
                }
            }
        }
        let head = node | g!(-32032i32);
        fn_58948(head, 0, 64);
        // The node being filled waits in a stack slot across the calls, as in SGI's.
        let mut keep = MaybeUninit::<u64>::uninit();
        let k = keep.as_mut_ptr();
        k.sgi_write(head);
        wr16(head + 10, 1);
        let id = rd16(state + 6);
        wr8(head + 36, id as u8);
        wr8(head + 49, (id >> 8) as u8);
        wr8(head + 38, byte as u8);
        wr16(head + 50, tag as u16);
        wr8(head + 39, rd8(state + 4));
        let mut room = (1000 - count * 8) as i32;
        let mut used = (count * 8 + 24) as i32;
        wr16(head + 32, used as u16);
        let mut p = head + (count as u64) * 8 + 52;
        wr32(head + 40, rd32(word));
        let mut chain = 1i32;
        if count > 0 {
            let mut it = items;
            let mut h = head;
            loop {
                let t = rd8(it);
                let mut off = 0u64;
                wr8(h + 52, t);
                if t == 0 {
                    wr32(h + 56, rd64(it + 8) as u32);
                } else {
                    let mut rem = 0;
                    if room == 0 {
                        wr32(h + 56, 0);
                    } else {
                        wr8(h + 53, chain as u8);
                        wr32(h + 56, (p as i32).wrapping_sub(k.sgi_read() as i32).wrapping_sub(16) as u32);
                        rem = rd16(it + 2) as i32;
                        wr16(h + 54, rem as u16);
                    }
                    while rem != 0 {
                        if room == 0 {
                            wr16(k.sgi_read() + 32, (used - 4) as u16);
                            let next = fn_5354c(head, k.sgi_read());
                            k.sgi_write(next);
                            p = next + 52;
                            used = 24;
                            room = 1000;
                            chain += 1;
                        }
                        let n = if (room as i64) < rem as i64 { room } else { rem };
                        fn_64be8(p, off + rd64(it + 8), n as u64);
                        p += n as u64;
                        off += n as u64;
                        room -= n;
                        used += n;
                        rem -= n;
                    }
                }
                it += 16;
                h += 8;
                if it == items + (count as u64) * 16 {
                    break;
                }
            }
        }
        wr16(k.sgi_read() + 32, (used - 4) as u16);
        let mut n = head;
        loop {
            if n != 0 {
                wr8(n + 37, chain as u8 | (rd8(n + 37) & 0x80));
                n = rd64(n);
            }
            chain -= 1;
            if chain == 0 {
                break;
            }
        }
        wr16(head + 8, 1);
        wr8(head + 48, count as u8);
        wr8(head + 37, (rd8(head + 37) & 0x7F) | 0x80);
        head
    }
}

/// 0x57398: Reads the packed revision (0x53df0) of the controller (`number`, `field`), takes an entry for it, asks for its table of
/// code 11 and, when that unpacks to a non-zero count, sends it a request of one item, the packed revision, with parameter word
/// 0x1ffff00a (0x53ae0, 0x53968), reads the reply (0x53798) and, when its byte at +35 is zero and its word at +64 is not -1, releases
/// the entry and sets that word as the controller's partition id (0x53688). Any failure releases the entry and gives up.
#[unsafe(export_name = "rb_fn_57398")]
#[unsafe(link_section = ".text.fn_57398")]
#[inline(never)]
pub unsafe extern "C" fn assign_controller_partition_id(tbl: u64, number: u64, field: u64) {
    unsafe {
        // The frame (reply 0, length 128, count 132, entry pair 136, state 152, item 160, word 224, chain 232, revision 240) sits at
        // the stack pointer; `sp_at!` forms each address where used, as SGI does, so no register holds one.
        let mut frame = MaybeUninit::<[u64; 31]>::uninit();
        let f = frame.as_mut_ptr() as *mut u8;
        f.add(240).cast::<u64>().sgi_wr(fn_53df0(tbl, number, field) as u64);
        let e = fn_640f4(tbl, controller_address_keep(number, field));
        if e >= 0 {
            let n = fn_63e78(tbl, e as u64, f as u64, 128, 6, 11, 0);
            f.add(128).cast::<u32>().sgi_wr(n as u32);
            if n >= 0
                && fn_63d38(tbl, e as u64, sp_at!(f, 0), sp_at!(f, 0), sp_at!(f, 128) as *mut u32) == 0
                && fn_63b24(sp_at!(f, 0), 2, 0u64, sp_at!(f, 132)) >= 0
                && f.add(132).cast::<u32>().sgi_rd() != 0
            {
                f.add(144).cast::<u32>().sgi_wr(e as u32);
                f.add(136).cast::<u64>().sgi_wr(tbl);
                fn_53ddc(sp_at!(f, 152), 10, 0);
                f.add(162).cast::<u16>().sgi_wr(0);
                f.add(161).sgi_wr(0);
                f.add(160).sgi_wr(0);
                f.add(168).cast::<u64>().sgi_wr(f.add(240).cast::<u64>().sgi_rd());
                f.add(224).cast::<u32>().sgi_wr(0x1fff_f00a);
                let chain = fn_53ae0(sp_at!(f, 152), sp_at!(f, 224), 1, 0, 1, sp_at!(f, 160));
                f.add(232).cast::<u64>().sgi_wr(chain);
                if chain != 0
                    && fn_53968(sp_at!(f, 152), 0, sp_at!(f, 136), chain) == 0
                    && fn_53798(sp_at!(f, 152), 0, sp_at!(f, 136), sp_at!(f, 232)) == 0
                    && rd8(f.add(232).cast::<u64>().sgi_rd() + 35) == 0
                    && rd32(f.add(232).cast::<u64>().sgi_rd() + 64) as i32 != -1
                {
                    fn_63e18(tbl, e as u64);
                    fn_53688(tbl, number, field, rd32(f.add(232).cast::<u64>().sgi_rd() + 64) as i32 as i64 as u64);
                    return;
                }
            }
            fn_63e18(tbl, e as u64);
        }
    }
}

unsafe extern "C" {
    fn fn_05764(buf: u64);
    fn fn_438c8(p: u64, off: i32, n: i32, s: u64) -> u64;
    fn fn_4382c(cmd: u64, line: u64, len: u64) -> u64;
    fn fn_43968(buf: *mut u8, n: u64) -> u64;
    fn fn_43988(text: u64);
    fn fn_439b8(node: u64, out: u64) -> u64;
    fn fn_43b78() -> u64;
    fn fn_43b98(addr: u64, flags: i32, value: u64);
    fn fn_43c78() -> u64;
    fn fn_43c94(id: u64) -> u64;
    fn fn_43ce4(session: u64);
    fn fn_43d1c(print: u64);
    fn fn_43d44(node: u64, print: u64);
    fn fn_57264(s: u64, c: u64) -> u64;
    fn fn_62f48(hay: u64, needle: u64) -> u64;
    fn fn_667f0(a: u64, b: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_6813c(buf: u64, text: u64, flag: u64, one: u64);
    fn fn_68e30(dev: u64, v: u64);
    fn fn_697bc(flag: u64) -> u64;
    fn fn_697ec(node: u64, name: u64, out: u64, default: u64, a4: u64) -> u64;
    fn fn_6b530() -> u64;
    fn fn_6b54c(code: u64);
}

/// The frame of `run_monitor_prompt`, at SGI's offsets (the stop session record, the previous line, the line being edited and
/// the command record sit where the callees expect them).
#[repr(C)]
struct Prompt {
    env: [u8; 32],
    banner: [u8; 56],
    regs: [u64; 39],
    arg0: u32,
    code: u32,
    one: u32,
    _p0: u8,
    slice: u8,
    mark: u8,
    zero: u8,
    limit: u32,
    _p1: u32,
    third: u64,
    ring: u64,
    prev: [u8; 192],
    line: [u8; 192],
    count: u32,
    _p2: u32,
    prefix: [u8; 16],
    text: [u8; 32],
    cmd: [u64; 2],
    _gap: [u8; 1192],
    tail: u64,
}

/// 0x43d70: The monitor's prompt, entered with `code` (0xf7 to 0xfd, 0xd1, 0xd2 or 0 for a plain stop) after the processor
/// parked its registers: shows who stopped and why, then reads command lines forever. A line is edited before it is run: the
/// previous line replaces each `!!`, its last word each `!$`, `^old^new` replaces text in the previous line and a name
/// between backquotes is replaced by its environment value; an edited line is shown again.
#[unsafe(export_name = "rb_fn_43d70")]
#[unsafe(link_section = ".text.fn_43d70")]
#[inline(never)]
pub unsafe extern "C" fn run_monitor_prompt(arg0: u32, code: u64, third: u64, fourth: u64) -> ! {
    unsafe {
        fn_6b54c(0x21);
        let node = fn_6b5d0() as i16 as i64;
        let slice = fn_6b530();
        let (window, mask): (u64, u64);
        asm!("daddiu {w}, $zero, -53", "dsll32 {w}, {w}, 25", "daddiu {m}, $zero, -1", "dsrl {m}, {m}, 24",
            w = out(reg) window, m = out(reg) mask, options(pure, nomem, nostack));
        let nb = window.wrapping_add((node << 33) as u64);
        let regs = (nb | 0x2000) as u64;
        let stride = rd64(regs + 0xa8);
        let rec = nb | (rd64(regs + 0x88).wrapping_add(slice.wrapping_mul(stride)) & mask);
        let mut f = MaybeUninit::<Prompt>::uninit();
        let fp = f.as_mut_ptr();
        let base = fp as u64;
        let at = |o: u64| base + o;
        let (multi, shows) = if code == 0xfc && rd64(rec + 0x20) != 0 {
            (false, false)
        } else {
            (!matches!(code, 0 | 0xd1 | 0xd2 | 0xfd), matches!(code, 0xf7..=0xfc))
        };
        let print: u64 = g!(-28984i32);
        if code == 0xd1 {
            fn_43d44(fn_6b5d0(), print);
        }
        if code == 0xd2 {
            fn_43d1c(print);
        }
        let s = g!(-29056i32);
        fn_697ec(fn_6b5d0(), s + 4760, at(0), s + 4776, 0);
        let mut mode = s + 4808;
        if fn_667f0(s + 4784, at(0)) == 0 || fn_667f0(s + 4792, at(0)) == 0 {
            mode = s + 4800;
        }
        fn_6813c(at(32), mode, (fn_03a20() >> 58) & 1, 1);
        let here = fn_697bc(0);
        let alt = g!(-29000i32) + 496;
        if here == alt {
            let t = fn_03ad4();
            fn_63e18(t, 4);
            wr8(t + 4, 1);
        }
        fn_68e30(fn_03ad4(), 0x46);
        fn_05764(at(88));
        wr8(at(415), 0);
        wr8(at(414), 0xff);
        wr32(at(404), code as u32);
        wr32(at(400), arg0);
        wr8(at(413), fn_6b530() as u8);
        wr64(at(432), 0);
        wr64(at(424), fourth);
        wr32(at(416), 0x20);
        fn_03a14(fn_03a20() & 0xffff_ffff_ffff_9fff);
        if (fn_03a20() >> 18) & 1 != 0 {
            fn_43ce4(at(400));
        }
        fn_680cc(s + 1092);
        let fmt = s + 11024;
        if code != 0xfc || rd64(rec + 0x20) == 0 {
            if here != alt {
                fn_680cc(fmt, fn_6b5d0());
            }
            fn_680cc(s + 11040, third, fn_6b5d0());
            if multi {
                if here != alt {
                    fn_680cc(fmt, fn_6b5d0());
                }
                if code == 0xf7 {
                    fn_680cc(s + 11064, rd64(at(384)));
                }
                if shows {
                    fn_680cc(s + 11096, rd64(at(376)));
                } else {
                    fn_680cc(s + 11128, rd64(at(360)));
                }
            }
            fn_43c94(code & 0xff);
            wr32(at(408), 1);
            if multi {
                if here != alt {
                    fn_680cc(fmt, fn_6b5d0());
                }
                fn_680cc(s + 11152);
                fn_43c78();
            }
        }
        let owner = rd64(rec + 0x20);
        if owner != 0 {
            let shift = (rd64(g!(-32480i32)) >> 46) & 3;
            let a = ((node as i32) >> shift) as i32;
            fn_43b98(owner, a, 0xff);
            wr16(rd64(rec + 0x20), node as u16);
            fn_43b98(rd64(rec + 0x20), a, 0xf);
        }
        wr8(at(440), 0);
        fn_6b54c(0x22);
        let mut len = rd32(at(824));
        loop {
            if (code == 0xfc && rd64(rec + 0x20) != 0) || fn_697bc(0) != alt {
                fn_675f4(at(832), fmt, fn_6b5d0());
            } else {
                wr8(at(832), 0);
            }
            if code != 0xfc || rd64(rec + 0x20) == 0 {
                fn_675f4(at(848), s + 11184, rd64(at(432)));
                let word = fn_43b78();
                let errs = fn_439b8(fn_6b5d0(), 0);
                let a5 = if errs == 0 { s + 11232 } else { s + 11224 };
                let a6 = if rd64(at(432)) != 0 { at(848) } else { s + 11232 };
                let row = g!(-29000i32) + (u64::from(rd32(at(400)) & 3) << 2) + 0xa1838;
                fn_675f4(at(632), s + 11200, at(832), word, row, a5, a6);
                len = fn_675a0(at(632)) as u32;
                fn_43988(at(632));
            }
            if fn_43968(at(632) as *mut u8, 192) == 0 {
                continue;
            }
            let mut edited = false;
            loop {
                let hit = fn_62f48(at(632), s + 11236);
                if hit == 0 || fn_675a0(at(440)).wrapping_add(fn_675a0(at(632))).wrapping_sub(2) >= 192 {
                    break;
                }
                fn_438c8(at(632), (hit - at(632)) as i32, 2, at(440));
                edited = true;
            }
            let end = at(440) + fn_675a0(at(440));
            let mut word = end;
            while at(440) < word && rd8(word - 1) != b' ' && rd8(word - 1) != b'\t' {
                word -= 1;
            }
            loop {
                let hit = fn_62f48(at(632), s + 11240);
                if hit == 0 || fn_675a0(word).wrapping_add(fn_675a0(at(632))).wrapping_sub(2) >= 192 {
                    break;
                }
                fn_438c8(at(632), (hit - at(632)) as i32, 2, word);
                edited = true;
            }
            if rd8(at(632)) == b'^' {
                let mid = fn_57264(at(633), 0x5e);
                if mid != 0 {
                    wr8(mid, 0);
                    let hit = fn_62f48(at(440), at(633));
                    if hit != 0 {
                        let new = fn_675a0(mid + 1);
                        if new.wrapping_add(fn_675a0(at(440))).wrapping_sub(fn_675a0(at(633))) < 192 {
                            fn_438c8(at(440), (hit - at(440)) as i32, fn_675a0(at(633)) as i32, mid + 1);
                            fn_675c8(at(632), at(440));
                            edited = true;
                        }
                    }
                }
            }
            loop {
                let open = fn_57264(at(632), 0x60);
                if open == 0 {
                    break;
                }
                let close = fn_57264(open + 1, 0x60);
                if close == 0 {
                    break;
                }
                wr8(close, 0);
                let span = close - open;
                if (fn_697ec(fn_6b5d0(), open + 1, at(440), 0, 4) as i64) < 0
                    || fn_675a0(at(440)).wrapping_add(fn_675a0(at(632))).wrapping_sub(span).wrapping_sub(1) >= 192
                {
                    wr8(at(440), 0);
                }
                fn_438c8(at(632), (open - at(632)) as i32, (span + 1) as i32, at(440));
                edited = true;
            }
            if edited {
                fn_680cc(s + 11244, at(632));
                len = 0;
            }
            if rd8(at(632)) != 0 {
                fn_675c8(at(440), at(632));
            }
            let ring = rd64(at(432));
            wr64(at(880), if ring != 0 { ring } else { at(88) });
            wr64(at(888), at(400));
            wr64(at(2088), 0);
            fn_4382c(at(880), at(632), len as u64);
        }
    }
}
