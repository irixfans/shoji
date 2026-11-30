//! The flash subsystem (see subsystems.tsv): the chip write, blank check and sector erase routines, the erase command prefix, the
//! cooperative task list that carries a remote node's PROM update, and the remote processor slot store. Scenarios are in
//! tools/promdiff/scenarios_ip35_flash_1.py, scenarios_ip35_flash_h1.py, scenarios_ip35_error_report_h2.py and scenarios_ip35_misc_h5.py.

use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8, SgiPtr as _, SgiPlain as _, SgiPlainMut as _};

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

unsafe extern "C" {
    fn fn_12e8c(obj: u64, off: u64, len: u64) -> i64;
    fn fn_12f1c(obj: u64, off: u64, want: u64) -> i64;
    fn fn_12fc8(obj: u64);
    fn fn_128f4(obj: u64, index: u64, value: u64);
    fn fn_13034(obj: u64, sector: u64) -> i64;
    fn fn_132b8(obj: u64, index: u64, value: u64);
    fn fn_6b73c() -> u64;
    fn fn_20864(list: u64, delay: u64);
    fn fn_6b8c0(buf: u64) -> u64;
    fn fn_6b9d0(list: u64, entry: u64, stack: u64, arg: u64) -> u64;
    fn fn_1edec(ctx: u64, id_a: u64, id_b: u64) -> i64;
    fn fn_1edd0(code: u64) -> u64;
    fn fn_1ed30(ctx: u64, off: u64, buf: u64, n: u64) -> i64;
    fn fn_3336c(ctx: u64, node: u64, mode: u64) -> i64;
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_6b54c(value: u64);
    fn fn_6b5d0() -> u64;
    fn fn_6b594(nasid: u64, cpu: u64, value: u64);
    fn fn_1ed4c(obj: u64, mask: u64) -> i64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_3d28c(args: u64) -> u64;
    fn fn_201ec(node: u64) -> u64;
    fn fn_1f528(node: u64, rec: u64) -> i64;
    fn fn_1f4dc(node: u64, rec: u64) -> u64;
    fn fn_1f32c(cur: u64, rec: u64);
    fn fn_1f3a0(node: u64, rec: u64);
    fn fn_43968(buf: u64, n: u64) -> u64;
    fn fn_1ef08(list: u64);
    fn fn_1ee7c(list: u64, entry: u64, stack: u64, arg: u64) -> u64;
    fn fn_1ee3c(list: u64);
    fn fn_03b18() -> u64;
    fn fn_1ef10(owner: u64, args: u64) -> u64;
}

/// 0x12b10: Programs `len` bytes from `src` at offset `addr` of the flash object `obj` through the chip's write buffer (the
/// buffer holds the smaller of the word at +88 and 32 halfwords). A buffer is sent as the unlock pair (0xaa at 0x555, 0x55 at 0x2aa),
/// 0x25 and the halfword count less one at the buffer's base, the halfwords, then 0x29, and 0x12f1c waits for the last byte to
/// read back. A leading or trailing odd byte is joined with the byte next to it that the chip already holds. Returns 0, or the
/// wait's negative error.
#[unsafe(export_name = "rb_fn_12b10")]
#[unsafe(link_section = ".text.fn_12b10")]
#[inline(never)]
pub unsafe extern "C" fn program_bytes(obj: u64, addr: u64, src: u64, len: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u16; 32]>::uninit();
        let b = buf.as_mut_ptr() as *mut u16;
        let words = (rd32(obj + 88) as i32).min(32) as i64;
        let mask = (words * 2 - 1) as u64;
        let limit = (words - 1) as i32;
        let mut a = addr;
        let mut src = src;
        let mut len = len as i32;
        let mut last = ((a & mask) >> 1) as u32 as i32;
        let mut base = (a & !mask) as u32 as i32 as i64 as u64;
        let mut a8 = a & !1;
        let mut count: i32 = 0;
        if len > 0 && a & 1 != 0 {
            let prev = rd8(a.wrapping_add(rd64(obj)).wrapping_sub(1)) as u16;
            let first = rd8(src) as u16;
            b.add(last as usize).sgi_wr(prev << 8 | first);
            src += 1;
            len -= 1;
            a = addi::<1>(a);
            count = 1;
        }
        loop {
            if last != limit && len != 0 {
                let idx = (((a & mask) >> 1) as u32 as i32) as usize;
                last = idx as i32;
                if len < 2 {
                    let keep = rd8(a.wrapping_add(rd64(obj)).wrapping_add(1)) as u16;
                    b.add(idx).sgi_wr(keep | (rd8(src) as u16) << 8);
                    src += 1;
                    len = 0;
                    a = addi::<2>(a);
                    count += 1;
                } else {
                    b.add(idx).sgi_wr((rd8(src) as u16) << 8 | rd8(src + 1) as u16);
                    src += 2;
                    len -= 2;
                    a = addi::<2>(a);
                    count += 1;
                    continue;
                }
            }
            fn_132b8(obj, 0x555, 0xaa);
            fn_132b8(obj, 0x2aa, 0x55);
            let sector = base & 0xFFFF_FFFF_FFFF_0000;
            fn_128f4(obj, sector, 0x25);
            fn_128f4(obj, sector, (count.wrapping_sub(1) as u16) as u64);
            let mut written: i32 = 0;
            if (a8 as i64) < (a as i64) {
                let mut s0 = a8;
                loop {
                    fn_128f4(obj, s0, b.add(((s0 & mask) >> 1) as u32 as i32 as usize).sgi_rd() as u64);
                    s0 = addi::<2>(s0);
                    written += 1;
                    if (s0 as i64) >= (a as i64) {
                        break;
                    }
                }
            }
            fn_128f4(obj, sector, 0x29);
            let want = b.add(last as usize).cast::<u8>().add(1).sgi_rd() as u64;
            let off = (a8 as i32).wrapping_add(written.wrapping_mul(2)).wrapping_sub(2) as i64 as u64;
            let r = fn_12f1c(obj, off, want);
            if r < 0 {
                return r;
            }
            a8 = a & !1;
            last = ((a & mask) >> 1) as u32 as i32;
            base = (a & !mask) as u32 as i32 as i64 as u64;
            if len == 0 {
                return 0;
            }
            count = 0;
        }
    }
}

/// `addu`: a 32-bit sum sign-extended, which the compiler writes as two instructions.
#[inline(always)]
unsafe fn add32(a: u64, b: u64) -> i64 {
    unsafe {
        let v: i64;
        asm!("addu {v}, {a}, {b}", v = out(reg) v, a = in(reg) a, b = in(reg) b, options(pure, nomem, nostack));
        v
    }
}

/// `addiu`: a 32-bit sum with a constant, sign-extended, which the compiler writes as three instructions.
#[inline(always)]
unsafe fn addi<const K: i32>(a: u64) -> u64 {
    unsafe {
        let v: u64;
        asm!("addiu {v}, {a}, {k}", v = out(reg) v, a = in(reg) a, k = const K, options(pure, nomem, nostack));
        v
    }
}

/// 0x12e8c: Checks that `len` bytes of the flash object `obj` from offset `off` read all ones, as doublewords. A callback
/// the object holds at +16, when it returns nonzero, ends the check with -5; the first doubleword that is not all ones gives -4.
#[unsafe(export_name = "rb_fn_12e8c")]
#[unsafe(link_section = ".text.fn_12e8c")]
#[inline(never)]
pub unsafe extern "C" fn check_blank(obj: u64, off: u64, len: u64) -> i64 {
    unsafe {
        let mut keep = [obj, len];
        let k = keep.as_mut_ptr();
        crate::hw::sgi_write(k, obj);
        crate::hw::sgi_write(k.add(1), len);
        let cb = rd64(obj + 16);
        if cb != 0 {
            let f: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(cb);
            if f(obj, off, len) != 0 {
                core::hint::cold_path();
                return -5;
            }
        }
        let end = add32(off, crate::hw::sgi_read(k.add(1)));
        if (off as i64) < end {
            let base = rd64(crate::hw::sgi_read(k));
            let mut p = off.wrapping_add(base);
            let stop = (end as u64).wrapping_add(base);
            loop {
                let v = rd64(p);
                p = p.wrapping_add(8);
                if v != u64::MAX {
                    core::hint::cold_path();
                    return -4;
                }
                if (p as i64) >= (stop as i64) {
                    break;
                }
            }
        }
        0
    }
}

/// 0x13034: Erases sector `sector` (a 64 KiB block at `sector` << 16) of the flash object `obj`, one erase block of the
/// layout entry that holds it at a time (12-byte entries from +96: start, length, block size; count at +92): the erase
/// command (0x12fc8, then 0x30 at half the address), a wait for 0xff (0x12f1c) and a blank check (0x12e8c). The first failure
/// is returned; an address no entry covers is reported through the printer the object holds at +144 and gives -7.
#[unsafe(export_name = "rb_fn_13034")]
#[unsafe(link_section = ".text.fn_13034")]
#[inline(never)]
pub unsafe extern "C" fn erase_sector(obj: u64, sector: u64) -> i64 {
    unsafe {
        let mut addr = ((sector as u32) << 16) as i32 as i64;
        let mut left: i32 = 0x10000;
        let mut e = obj;
        loop {
            let start = rd32(e + 96) as i32;
            let len = rd32(e + 100) as i32;
            let step = rd32(e + 104) as i32;
            if addr >= start as i64 && addr < start.wrapping_add(len) as i64 {
                fn_12fc8(obj);
                fn_132b8(obj, (addr as i32 / 2) as i64 as u64, 0x30);
                let r = fn_12f1c(obj, addr as u64, 0xff);
                if r != 0 {
                    return r;
                }
                let r = fn_12e8c(obj, addr as u64, step as i64 as u64);
                if r != 0 {
                    return r;
                }
                left = left.wrapping_sub(step);
                addr = (addr as i32).wrapping_add(step) as i64;
                if left <= 0 {
                    return 0;
                }
                continue;
            }
            if e == obj.wrapping_add(12 * ((rd32(obj + 92) as i32).wrapping_sub(1) as i64 as u64)) {
                let f: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(obj + 144));
                f(FLASH + 0x7EFA8 + 29856);
                return -7;
            }
            e += 12;
        }
    }
}

/// 0x12fc8: Sends the first five writes of an erase command to the chip: 0xaa at 0x555, 0x55 at 0x2aa, 0x80 at 0x555,
/// 0xaa at 0x555 and 0x55 at 0x2aa, through 0x132b8. The sector or chip erase byte follows.
#[unsafe(export_name = "rb_fn_12fc8")]
#[unsafe(link_section = ".text.fn_12fc8")]
#[inline(never)]
pub unsafe extern "C" fn send_erase_prefix(obj: u64) {
    unsafe {
        fn_132b8(obj, 1365, 170);
        fn_132b8(obj, 682, 85);
        fn_132b8(obj, 1365, 128);
        fn_132b8(obj, 1365, 170);
        fn_132b8(obj, 682, 85);
    }
}

/// 0x1ee7c: Adds a task to the list (count word at +0, 112-byte entries from +8): stamps the next free entry with the
/// counter (0x6b73c), takes the new count and saves the context at +16 of the following entry (0x6b8c0). The first
/// time through (0) it runs `entry(list, arg)` on the stack `stack` through 0x6b9d0; a nonzero return, the task
/// resumed, is returned as it is.
#[unsafe(export_name = "rb_fn_1ee7c")]
#[unsafe(link_section = ".text.fn_1ee7c")]
#[inline(never)]
pub unsafe extern "C" fn start_task(list: u64, entry: u64, stack: u64, arg: u64) -> u64 {
    unsafe {
        // The volatile spill keeps the three arguments in the frame, as SGI's code does; in callee-saved registers the function is longer than SGI's.
        let mut keep = [entry, stack, arg];
        let k = keep.as_mut_ptr();
        crate::hw::sgi_write(k, entry);
        crate::hw::sgi_write(k.add(1), stack);
        crate::hw::sgi_write(k.add(2), arg);
        let now = fn_6b73c();
        let n = rd32(list) as i32 as i64 as u64;
        wr64(list.wrapping_add(n.wrapping_mul(112)) + 8, now);
        let n = (rd32(list) as i32).wrapping_add(1);
        wr32(list, n as u32);
        let r = fn_6b8c0(list.wrapping_add((n as i64 as u64).wrapping_mul(112)).wrapping_sub(96));
        if r == 0 {
            return fn_6b9d0(list, crate::hw::sgi_read(k), crate::hw::sgi_read(k.add(1)), crate::hw::sgi_read(k.add(2)));
        }
        r
    }
}

/// 0x1ef08: Empties the task list: its count word is zeroed.
#[unsafe(export_name = "rb_fn_1ef08")]
#[unsafe(link_section = ".text.fn_1ef08")]
#[inline(never)]
pub unsafe extern "C" fn clear_task_list(list: u64) {
    unsafe { wr32(list, 0) }
}

/// 0x6b594: Stores `value` to the slot of processor `cpu` on node `nasid`: `0x9000_0000_3000_00c0 + (nasid << 33) + 8 * cpu`.
#[unsafe(export_name = "rb_fn_6b594")]
#[unsafe(link_section = ".text.fn_6b594")]
#[inline(never)]
pub unsafe extern "C" fn set_remote_cpu_slot(nasid: u64, cpu: u64, value: u64) {
    unsafe { crate::hw::wr64_in(0x9000_0000_3000_00C0u64.wrapping_add(nasid << 33).wrapping_add(cpu << 3), value) }
}

/// 0x6b9d0: Switches to the stack `stack`, runs `entry(list, arg)` in a 16-byte frame there, then calls 0x1ec20 on `list`
/// and falls off the end: the routine is not expected to come back. Assembly: the stack pointer has no Rust form.
#[unsafe(export_name = "rb_fn_6b9d0")]
#[unsafe(link_section = ".text.fn_6b9d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn run_task_on_stack(_list: u64, _entry: u64, _stack: u64, _arg: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        "move $sp, $a2",
        "move $v0, $a1",
        "daddiu $sp, $sp, -16",
        "move $a1, $a3",
        "jalr $v0",
        "sd $a0, 0($sp)",
        "ld $a0, 0($sp)",
        "jal fn_1ec20",
        "daddiu $sp, $sp, 16",
    )
}

/// 0x1ed4c: Erases the sectors of the flash object `obj` whose bits are set in `mask` (bit 0 is sector 0) with 0x13034, in
/// order, and returns the first nonzero result, else 0.
#[unsafe(export_name = "rb_fn_1ed4c")]
#[unsafe(link_section = ".text.fn_1ed4c")]
#[inline(never)]
pub unsafe extern "C" fn erase_sectors_in_mask(obj: u64, mask: u64) -> i64 {
    unsafe {
        let mut m = mask as u32;
        let mut sector = 0u64;
        while m != 0 {
            if m & 1 != 0 {
                let r = fn_13034(obj, sector);
                if r != 0 {
                    return r;
                }
            }
            m >>= 1;
            sector += 1;
        }
        0
    }
}

/// 0x1ee3c: Waits until the count word of the task list `list` is zero, sleeping on the list (0x20864, no delay) each time it
/// is not.
#[unsafe(export_name = "rb_fn_1ee3c")]
#[unsafe(link_section = ".text.fn_1ee3c")]
#[inline(never)]
pub unsafe extern "C" fn wait_for_task_list_empty(list: u64) {
    unsafe {
        while rd32(list) != 0 {
            fn_20864(list, 0);
        }
    }
}

/// 0xcc5c: The byte callback that checks `value` against the byte at `addr`: 0 when the byte has no bit set outside `value`
/// (programming only clears bits), else -3.
#[unsafe(export_name = "rb_fn_0cc5c")]
#[unsafe(link_section = ".text.fn_0cc5c")]
#[inline(never)]
pub unsafe extern "C" fn check_byte_within(value: u64, addr: u64) -> i64 {
    unsafe { if rd8(addr) as u64 & !value != 0 { -3 } else { 0 } }
}

/// 0xcc7c: The byte callback that stores `value` at `addr`. Returns 0.
#[unsafe(export_name = "rb_fn_0cc7c")]
#[unsafe(link_section = ".text.fn_0cc7c")]
#[inline(never)]
pub unsafe extern "C" fn store_byte(value: u64, addr: u64) -> i64 {
    unsafe { wr8(addr, value as u8) };
    0
}

/// 0xcc88: The byte callback that checks the byte at `addr` equals `value`: 0 when it does, else -4. SGI's instructions: the
/// branch-free Rust retired one fewer on the equal path, which moved the second processor's timing against the first's.
#[unsafe(export_name = "rb_fn_0cc88")]
#[unsafe(link_section = ".text.fn_0cc88")]
#[unsafe(naked)]
pub unsafe extern "C" fn check_byte_equal(value: u64, addr: u64) -> i64 {
    naked_asm!(
        ".set noreorder",
        "lbu $at, 0($a1)",
        "bne $at, $a0, 1f",
        "addiu $v0, $zero, -4",
        "move $v0, $zero",
        "1:",
        "jr $ra",
        "nop",
    )
}

/// The update's stack: the flash context, the two chip ids and the chunk being programmed.
#[repr(C)]
struct UpdateFrame {
    ctx: [u64; 19],
    id_a: u32,
    id_b: u32,
    chunk: [u8; 256],
}

/// 0x1ef10: `(owner, args)`: erases and reprograms the PROM of the node numbered by the halfword at `args`, 256 bytes
/// at a time; the 80 bytes at `args + 8` replace bytes 96-175 of the first chunk. Prints each step's progress and the failing
/// step's error text. Returns the last call's result.
#[unsafe(export_name = "rb_fn_1ef10")]
#[unsafe(link_section = ".text.fn_1ef10")]
#[inline(never)]
pub unsafe extern "C" fn update_remote_prom(owner: u64, args: u64) -> u64 {
    unsafe {
        let mut f = MaybeUninit::<UpdateFrame>::uninit();
        let ctx = f.as_mut_ptr() as u64;
        let node = rd16(args) as i16 as i64 as u64;
        let win = (node << 33).wrapping_add(g!(-32752));
        let low = rd32(g!(-32744)) as u64 | (rd32(g!(-32736)) as u64) << 8;
        wr64(win + 8, (rd64(win + 8) & 0xFFFF_0000_0000_0000) | low | g!(-32728));
        wr64(ctx + 32, 0);
        wr32(ctx + 12, 3);
        wr64(ctx, (node << 33).wrapping_add(g!(-32720)));
        wr64(ctx + 24, owner);
        wr64(ctx + 16, g!(-31616));
        let chip = fn_1edec(ctx, ctx + 152, ctx + 156);
        if chip < 0 && chip != -6 {
            let why = fn_1edd0(chip as u64);
            return fn_680cc(g!(-31608) + 8968, node, why);
        }
        fn_680cc(g!(-31608) + 9016, node, rd32(ctx + 152) as u64, rd32(ctx + 156) as u64);
        if chip == -6 {
            fn_680cc(g!(-31608) + 9064, node);
        }
        fn_680cc(g!(-31608) + 9120, node);
        fn_6b54c(u64::MAX);
        fn_6b594(node, 0, u64::MAX);
        fn_6b594(node, 1, u64::MAX);
        fn_6b594(node, 2, u64::MAX);
        fn_6b594(node, 3, u64::MAX);
        let erased = fn_1ed4c(ctx, u64::MAX);
        if erased < 0 {
            let why = fn_1edd0(erased as u64);
            return fn_680cc(g!(-31608) + 9168, node, why);
        }
        fn_680cc(g!(-31608) + 9208, node);
        fn_680cc(g!(-31608) + 9232, node);
        let mut src = g!(-32672);
        let total = g!(-31592).wrapping_sub(g!(-31584));
        let mut off = 0u64;
        let mut left = total as u32 as i32 as i64;
        let chunk = ctx + 160;
        while left > 0 {
            // `left` is positive here, so `total` is not zero; the check would pull in a panic routine.
            core::hint::assert_unchecked(total != 0);
            let sh = (off << 3) / total & 31;
            fn_6b54c(!(127 >> sh));
            fn_6b594(node, 0, ((254u32 << sh) as i32) as i64 as u64);
            fn_6b594(node, 1, !(1u64 << ((fn_6b73c() >> 16) & 7)));
            let n = if 256 < left as u64 { 256 } else { left as u64 };
            fn_64be8(chunk, src, n);
            if off == 0 {
                fn_64be8(chunk + 96, args + 8, 80);
            }
            let wrote = fn_1ed30(ctx, off as u32 as i32 as i64 as u64, chunk, n);
            if wrote < 0 {
                let why = fn_1edd0(wrote as u64);
                return fn_680cc(g!(-31608) + 9256, node, why);
            }
            off += n;
            src += n;
            if off & 0xffff == 0 || off == total {
                fn_680cc(g!(-31608) + 9304, node, off);
            }
            left = total.wrapping_sub(off) as u32 as i32 as i64;
        }
        fn_680cc(g!(-31608) + 9336, node);
        let mut copy = MaybeUninit::<[u64; 19]>::uninit();
        let dst = copy.as_mut_ptr() as u64;
        let mut i = 0;
        while i < 19 {
            wr64(dst + i * 8, rd64(ctx + i * 8));
            i += 1;
        }
        let local = (node as i64) < 0 || node == fn_6b5d0();
        let base = if local { g!(-32664) } else { (node << 33).wrapping_add(g!(-32656)) };
        wr64(dst, base);
        let mut r = fn_3336c(dst, node, 8);
        if r == -2 {
            fn_680cc(g!(-31608) + 9368, node);
            r = fn_3336c(dst, node, 13);
        }
        r as u64
    }
}

/// The monitor-visible fields of the update command's table: 88-byte records, the node number as a halfword at +0 and the
/// 80-byte settings record at +8, for up to 32 nodes.
const REC: u64 = 88;

/// The update command's frame: the records, a line buffer, the task list and stack area words, and padding that keeps SGI's
/// 2944 bytes.
#[repr(C)]
struct UpdateCommandFrame {
    recs: [u8; 2816],
    line: [u8; 8],
    lists: [u64; 2],
    pad: [u64; 4],
}

/// `lh`: the node number of a record, sign-extended.
#[inline(always)]
unsafe fn node_of(rec: u64) -> u64 {
    unsafe { rd16(rec) as i16 as i64 as u64 }
}

/// A string in the PROM's pool, `off` bytes in.
#[inline(always)]
unsafe fn pool(off: u64) -> u64 {
    unsafe { g!(-31608) + off }
}

/// 0x202a8: `(args, flags)`: the command that updates the PROM of the nodes listed in `args` (words up to a terminator; the
/// first 32 are kept). It refuses a directory or other file type, an image over 2 MiB and (with no mode word) a stack that
/// is too low, and each node that does not answer. It takes each node's settings (prompted for when bit 0 of `flags` is set,
/// else the current ones with the node's own record read over them) and lists the nodes whose settings differ from the
/// current ones, asking for confirmation. Then it stops each node's processors (refusing the local node), updates one
/// node directly (0x1ef10) or several as tasks on their own stacks, and starts the processors again.
#[unsafe(export_name = "rb_fn_202a8")]
#[unsafe(link_section = ".text.fn_202a8")]
#[inline(never)]
pub unsafe extern "C" fn update_remote_proms_command(args: u64, flags: u64) {
    unsafe {
        let mut frame = MaybeUninit::<UpdateCommandFrame>::uninit();
        let f = frame.as_mut_ptr();
        let base = f as u64;
        let line = &raw mut (*f).line;
        let lists = &raw mut (*f).lists;
        let sentinel = g!(-32712);
        let mut count: i32 = 0;
        let mut end = base;
        let mut w = fn_3d28c(args);
        while w != sentinel {
            if count < 32 {
                wr16(end, w as u16);
                end += REC;
                count += 1;
            }
            w = fn_3d28c(args);
        }
        let mode_word = g!(-32624);
        if rd64(mode_word) & 0xF000 == 0x4000 {
            let kind = if rd64(mode_word) & 0xF000 == 0x4000 {
                4416
            } else if rd64(mode_word) & 0xF000 == 0x8000 {
                4424
            } else {
                4432
            };
            fn_680cc(pool(4384), pool(kind));
            return;
        }
        if g!(-31592).wrapping_sub(g!(-31584)) > 0x20_0000 {
            fn_680cc(pool(9408));
            return;
        }
        if rd32(rd64(args + 8)) == 0 {
            if fn_03b18() < g!(-32704) {
                fn_680cc(pool(9464));
                return;
            }
            fn_680cc(pool(9496));
        }
        if count > 0 {
            let mut rec = base;
            while rec != end {
                if fn_201ec(node_of(rec)) == 0 {
                    fn_680cc(pool(9576), node_of(rec));
                    return;
                }
                rec += REC;
            }
            let template = g!(-32696);
            let mut rec = base;
            while rec != end {
                if flags & 1 != 0 {
                    if fn_1f528(node_of(rec), rec + 8) < 0 {
                        return;
                    }
                } else {
                    fn_64be8(rec + 8, template, 80);
                    if fn_1f4dc(node_of(rec), rec + 8) == 0 {
                        fn_1f3a0(node_of(rec), rec + 8);
                    }
                    wr32(rec + 60, 0);
                    fn_1f32c(template, rec + 8);
                }
                rec += REC;
            }
        }
        if count > 0 {
            let mut changed = false;
            let mut rec = base;
            while rec != end {
                let same = rd32(g!(-32696)) == rd32(rec + 8)
                    && rd32(g!(-32600)) == rd32(rec + 12)
                    && rd64(g!(-32592)) == rd64(rec + 16)
                    && rd64(g!(-32584)) == rd64(rec + 24)
                    && rd64(g!(-32576)) == rd64(rec + 32)
                    && rd64(g!(-32568)) == rd64(rec + 40)
                    && rd32(g!(-32560)) == rd32(rec + 48)
                    && rd32(g!(-32744)) == rd32(rec + 52)
                    && rd32(g!(-32552)) == rd32(rec + 56)
                    && rd32(g!(-32736)) == rd32(rec + 68)
                    && rd32(g!(-32544)) == rd32(rec + 80);
                if !same {
                    fn_680cc(pool(9616), node_of(rec));
                    changed = true;
                }
                rec += REC;
            }
            if changed {
                fn_680cc(pool(9672));
                if fn_43968(line as u64, 8) == 0 {
                    return;
                }
                let c = line.cast::<u8>().sgi_rd();
                if c != b'y' && c != b'Y' {
                    return;
                }
            }
            let mut rec = base;
            while rec != end {
                let node = node_of(rec);
                if node == fn_6b5d0() {
                    fn_680cc(pool(9704), node);
                    return;
                }
                fn_680cc(pool(9736), node);
                let off = node << 33;
                wr64(g!(-32680).wrapping_add(off) + 80, 0);
                wr64(g!(-32680).wrapping_add(off) + 88, 0);
                wr64(g!(-32536).wrapping_add(off) + 80, 0);
                wr64(g!(-32536).wrapping_add(off) + 88, 0);
                rec += REC;
            }
        }
        if count == 1 {
            fn_1ef10(0, base);
        } else {
            let mode = rd32(rd64(args + 8)) as i32;
            if mode == 0 {
                fn_680cc(pool(9760));
                return;
            }
            let l = lists.cast::<u64>();
            let list;
            if mode == 1 || mode == 2 {
                list = (fn_6b5d0() << 33) | g!(-32520);
                l.add(1).sgi_wr((fn_6b5d0() << 33) | g!(-32512));
            } else {
                list = l.sgi_read();
            }
            fn_1ef08(list);
            if count > 0 {
                let mut stack = l.add(1).sgi_read() + 8192;
                let stop = stack + (count as u64) * 8192;
                let entry = g!(-31544);
                let mut rec = base;
                while stack != stop {
                    fn_1ee7c(list, entry, stack, rec);
                    stack += 8192;
                    rec += REC;
                }
            }
            fn_1ee3c(list);
            if count <= 0 {
                return;
            }
        }
        if count > 0 {
            let mut rec = base;
            while rec != end {
                let node = node_of(rec);
                fn_680cc(pool(9808), node);
                let off = node << 33;
                wr64(g!(-32680).wrapping_add(off) + 80, 1);
                wr64(g!(-32680).wrapping_add(off) + 88, 1);
                wr64(g!(-32536).wrapping_add(off) + 80, 1);
                wr64(g!(-32536).wrapping_add(off) + 88, 1);
                wr64(g!(-32680).wrapping_add(off) + 112, 1);
                wr64(g!(-32680).wrapping_add(off) + 120, 1);
                wr64(g!(-32536).wrapping_add(off) + 112, 1);
                wr64(g!(-32536).wrapping_add(off) + 120, 1);
                wr64(g!(-32528).wrapping_add(off) + 16408, 1);
                rec += REC;
            }
        }
    }
}
