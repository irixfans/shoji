//! Routines whose subsystem is a module another change was working on (see subsystems.tsv): table callbacks that do nothing,
//! the CPU clock report, the error dump with the print routine, the router counters and serial number commands, the bridge
//! error dump, the symbol lookup and dump command, the processor setting decoder, the remote scratch register test, the sleeper
//! list, the controller revision read, the node ID, vector read, slave restart and zero memory commands and the BIST
//! failure collector, a pool address with its high word from the caller's `$v0`, a word read, the second UART switch command,
//! the status cases of the diagnostic code routine, the two UART receive-byte reads, nop padding and a flag-free variant of the
//! `$f1` swap, the cache dump commands, the console key and text routines, the error walks with a print record of the
//! second kind and the node reset of the `hell` command, the number formatter, the byte-register UART character send and
//! set-up, the slice interrupt test, wait and take, the exception register print, the last module read, the router neighbour
//! list, the directory range clear, the link test table entry, the command field collector, the character send of the second
//! byte-register UART, the gigabit Ethernet record, the board information request filler, the node record and slot finder,
//! the register write and wait and the first name piece send, the number reader with size suffixes, the number formatter with
//! a radix prefix, the slice console character send, the router board text copier and neighbour agreement and the stop code
//! poster. Scenarios are in tools/promdiff/scenarios_ip35_unknown_r6.py, scenarios_ip35_unknown_r9.py,
//! scenarios_ip35_unknown_r10.py, scenarios_ip35_unknown_h1.py, scenarios_ip35_unknown_h2.py, scenarios_ip35_unknown_h3.py,
//! scenarios_ip35_unknown_h4.py, scenarios_ip35_unknown_h5.py and scenarios_ip35_unknown_h6.py.

use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _, SgiPlain as _, SgiPlainMut as _};
use crate::c64;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// Calls the routine whose address the global pointer table holds at `slot`.
macro_rules! gp_call {
    ($slot:expr, ($($t:ty),*) $(-> $r:ty)?, $($a:expr),*) => {{
        let f: unsafe extern "C" fn($($t),*) $(-> $r)? = core::mem::transmute(g!($slot));
        f($($a),*)
    }};
}

const POOL: u64 = 0xC000_0000_1FC7_6FA8;

unsafe extern "C" {
    fn fn_03c40(n: u64) -> u64;
    fn fn_34b70(mode: u64) -> u64;
    fn fn_4fd80(rec: u64, buf: u64, flags: u64) -> u64;
    fn fn_500a8(tbl: u64, entry: u64, mode: u64, arg: u64) -> u64;
    fn fn_502d8(tbl: u64, entry: u64, mode: u64, arg: u64) -> u64;
    fn fn_63e18(tbl: u64, entry: u64) -> u64;
    fn fn_640f4(tbl: u64, address: i32) -> i64;
    fn fn_44a10(dev: u64, name: u64, n: u64) -> i64;
    fn fn_45208(dst: u64, src: u64, n: u64) -> u64;
    fn fn_54494(node: u64, parent: u64) -> u64;
    fn fn_53fb0(node: u64, pool: u64, size: u64) -> u64;
    fn fn_50cec(rec: u64, key: u64) -> u64;
    fn fn_5442c(head: u64, kind: u64) -> u64;
    fn fn_58a88(rec: u64, ptr: u64, kind: u64) -> u64;
    fn fn_675a0(s: u64) -> u64;
    fn fn_03d68(n: u64, value: u64);
    fn fn_062c8(rec: u64, table: u64, base: u64, count: i32) -> i32;
    fn fn_119cc(heading: u64, trailer: u64, out: u64);
    fn fn_168d4(route: u64);
    fn fn_18008(node: u64);
    fn fn_18250();
    fn fn_1a664(addr: u64) -> u64;
    fn fn_1a684(rec: u64) -> i64;
    fn fn_24ef0(node: u64, arg: u64, out: u64) -> u64;
    fn fn_27b70(code: u64) -> u64;
    fn fn_03a20() -> u64;
    fn fn_3d28c(dev: u64) -> u64;
    fn fn_5c3c4(deadline: u64) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_11c08(rec: u64) -> u64;
    fn fn_18d5c(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_46268(heading: u64, trailer: u64) -> u64;
    fn fn_46298();
    fn fn_6b73c() -> u64;
    fn fn_6b8c0(buf: u64) -> u64;
    fn fn_1ec20(list: u64) -> u64;
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
    fn fn_503bc(rec: u64, a: u64, b: u64);
    fn fn_24ed0(rec: u64, a: u64, b: u64) -> i64;
    fn fn_4e2c8(number: i32, field: i32, letter: i32) -> i64;
    fn fn_29054(route: u64, reg: u64, write: u64, buf: u64) -> i64;
    fn fn_5c328(a: u64, b: u64);
    fn fn_6b54c(code: u64);
    fn fn_3a4c0(dev: u64, addr: u64);
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_3c9ac(c: u64) -> u64;
    fn fn_437c4() -> u64;
    fn fn_697bc(rec: u64) -> u64;
    fn fn_03a38() -> u64;
    fn fn_040e0(n: u64);
    fn fn_05850(start: u64, end: u64, a: u64, b: u64, c: u64);
    fn fn_67518(s: u64) -> i32;
    fn fn_697ec(node: u64, name: u64, out: u64, default: u64, opts: u64) -> u64;
    fn fn_6b79c(us: u64);
    fn fn_6b860() -> u64;
    fn fn_6b86c() -> u64;
    fn fn_6b878() -> u64;
    fn fn_50b14(restart: u64) -> u64;
    fn fn_509b8(index: u64, out: u64);
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_51a98(node: u64, key: u64, rec_out: u64, slot_out: u64) -> i64;
    fn fn_50934(node: u64, size: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_53364(base: u64, index: u64, ports: u64, out: u64) -> i64;
    fn fn_53314(count: i32, words: u64) -> u64;
}


/// 0xdacc: Does nothing; a slot of a table of callbacks.
#[unsafe(export_name = "rb_fn_0dacc")]
#[unsafe(link_section = ".text.fn_0dacc")]
#[inline(never)]
pub unsafe extern "C" fn noop_hook_a() {}

/// 0xdad4: Does nothing; a slot of a table of callbacks.
#[unsafe(export_name = "rb_fn_0dad4")]
#[unsafe(link_section = ".text.fn_0dad4")]
#[inline(never)]
pub unsafe extern "C" fn noop_hook_b() {}

/// 0xdadc: Does nothing.
#[unsafe(export_name = "rb_fn_0dadc")]
#[unsafe(link_section = ".text.fn_0dadc")]
#[inline(never)]
pub unsafe extern "C" fn noop_hook_c() {}

/// 0xdd0c: Zeroes Count, waits on the real-time counter for a time the divider field sets, then prints twice Count
/// over a million as MHz.
#[unsafe(export_name = "rb_fn_0dd0c")]
#[unsafe(link_section = ".text.fn_0dd0c")]
#[inline(never)]
pub unsafe extern "C" fn print_cpu_clock() {
    unsafe {
        fn_03d68(9, 0);
        let clock = 0x9200_0000_0103_0100u64;
        let start = rd64(clock);
        let field = (rd64(0x9200_0000_0160_4200) >> 4) & 0x3FF;
        let end = start.wrapping_add((1_000_000_000i64 / (field as i64 * 10 + 10)) as u64);
        while rd64(clock) < end {}
        let count = fn_03c40(9) as u32;
        fn_680cc(POOL + 13584, (count.wrapping_add(count) / 1_000_000) as i32 as i64 as u64);
    }
}

/// 0x11dc8: 0x119cc on its two arguments with a record of the print routine 0x680cc, a zero word and a one word.
#[unsafe(export_name = "rb_fn_11dc8")]
#[unsafe(link_section = ".text.fn_11dc8")]
#[inline(never)]
pub unsafe extern "C" fn walk_error_nodes_printing(node: u64, level: u64) {
    unsafe {
        let mut rec = MaybeUninit::<[u64; 2]>::uninit();
        let r = rec.as_mut_ptr() as *mut u64;
        r.sgi_wr(fn_680cc as usize as u64);
        (r.add(1) as *mut u32).sgi_wr(0);
        (r.add(1) as *mut u32).add(1).sgi_wr(1);
        fn_119cc(node, level, r as u64);
    }
}

/// 0x11e0c: Walks the error nodes with a print record of the print routine 0x680cc, a zero word and a five.
#[unsafe(export_name = "rb_fn_11e0c")]
#[unsafe(link_section = ".text.fn_11e0c")]
#[inline(never)]
pub unsafe extern "C" fn walk_error_nodes_with_print_record() -> u64 {
    unsafe {
        let mut rec = MaybeUninit::<[u64; 2]>::uninit();
        let r = rec.as_mut_ptr() as *mut u64;
        r.sgi_wr(fn_680cc as usize as u64);
        (r.add(1) as *mut u32).sgi_wr(0);
        (r.add(1) as *mut u32).add(1).sgi_wr(5);
        fn_11c08(r as u64)
    }
}

/// 0x1265c: The address of a table in the string pool (flash 0x74f88).
#[unsafe(export_name = "rb_fn_1265c")]
#[unsafe(link_section = ".text.fn_1265c")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_a() -> u64 {
    0xC000_0000_1FC7_4F88
}

/// 0x1267c: The address of a table in the string pool (flash 0x86478).
#[unsafe(export_name = "rb_fn_1267c")]
#[unsafe(link_section = ".text.fn_1267c")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_b() -> u64 {
    0xC000_0000_1FC8_6478
}

/// 0x1269c: The address of a table in the string pool (flash 0x86490).
#[unsafe(export_name = "rb_fn_1269c")]
#[unsafe(link_section = ".text.fn_1269c")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_c() -> u64 {
    0xC000_0000_1FC8_6490
}

/// 0x126bc: The address of a table in the string pool (flash 0x864b0).
#[unsafe(export_name = "rb_fn_126bc")]
#[unsafe(link_section = ".text.fn_126bc")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_d() -> u64 {
    0xC000_0000_1FC8_64B0
}

/// 0x126dc: The address of a table in the string pool (flash 0x864d0).
#[unsafe(export_name = "rb_fn_126dc")]
#[unsafe(link_section = ".text.fn_126dc")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_e() -> u64 {
    0xC000_0000_1FC8_64D0
}

/// 0x126fc: The address of a table in the string pool (flash 0x864e8).
#[unsafe(export_name = "rb_fn_126fc")]
#[unsafe(link_section = ".text.fn_126fc")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_f() -> u64 {
    0xC000_0000_1FC8_64E8
}

/// 0x1271c: The address of a table in the string pool (flash 0x86508).
#[unsafe(export_name = "rb_fn_1271c")]
#[unsafe(link_section = ".text.fn_1271c")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_g() -> u64 {
    0xC000_0000_1FC8_6508
}

/// 0x1844c: Runs 0x46298, then passes 0x46268 the 48-byte string pool span at offset 11888.
#[unsafe(export_name = "rb_fn_1844c")]
#[unsafe(link_section = ".text.fn_1844c")]
#[inline(never)]
pub unsafe extern "C" fn call_then_pass_pool_span() -> u64 {
    unsafe {
        fn_46298();
        fn_46268(POOL + 11888, POOL + 11936)
    }
}

/// 0x18250: Zeroes the word at 0x20d0000 of the local node's register block.
#[unsafe(export_name = "rb_fn_18250")]
#[unsafe(link_section = ".text.fn_18250")]
#[inline(never)]
pub unsafe extern "C" fn clear_local_node_register() {
    unsafe {
        let node = fn_6b5d0();
        wr32((node << 33) | 0x9600_0000_020D_0000, 0);
    }
}

/// 0x18b20: The doubleword at index a0 of table A (flash 0x139698), eight bytes an entry; the index is 32 bits.
#[unsafe(export_name = "rb_fn_18b20")]
#[unsafe(link_section = ".text.fn_18b20")]
#[inline(never)]
pub unsafe extern "C" fn read_table_entry_a(index: u64) -> u64 {
    unsafe { rd64(0xC000_0000_1FD3_9698 + ((index as u32 as u64) << 3)) }
}

/// 0x18b58: The doubleword at index a0 of table B (flash 0x139c18), eight bytes an entry; the index is 32 bits.
#[unsafe(export_name = "rb_fn_18b58")]
#[unsafe(link_section = ".text.fn_18b58")]
#[inline(never)]
pub unsafe extern "C" fn read_table_entry_b(index: u64) -> u64 {
    unsafe { rd64(0xC000_0000_1FD3_9C18 + ((index as u32 as u64) << 3)) }
}

/// 0x1a664: Calls 0x18d5c with a0 and two zero arguments, and returns what it returns.
#[unsafe(export_name = "rb_fn_1a664")]
#[unsafe(link_section = ".text.fn_1a664")]
#[inline(never)]
pub unsafe extern "C" fn disassemble_instruction_default(a0: u64) -> u64 {
    unsafe { fn_18d5c(a0, 0, 0) }
}

/// 0x1b4bc: The absolute value of the fourth argument; a negative one is negated as 32 bits.
#[unsafe(export_name = "rb_fn_1b4bc")]
#[unsafe(link_section = ".text.fn_1b4bc")]
#[inline(never)]
pub unsafe extern "C" fn absolute_value(_: u64, _: u64, _: u64, a3: u64) -> u64 {
    if (a3 as i64) < 0 { 0u32.wrapping_sub(a3 as u32) as i32 as i64 as u64 } else { a3 }
}

/// 0x1b538: The address of a table in the string pool (flash 0x7d9f0).
#[unsafe(export_name = "rb_fn_1b538")]
#[unsafe(link_section = ".text.fn_1b538")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_h() -> u64 {
    0xC000_0000_1FC7_D9F0
}

/// 0x1b558: The address of a table in the string pool (flash 0x7da08).
#[unsafe(export_name = "rb_fn_1b558")]
#[unsafe(link_section = ".text.fn_1b558")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_i() -> u64 {
    0xC000_0000_1FC7_DA08
}

/// 0x1b578: The address of a table in the string pool (flash 0x7da28).
#[unsafe(export_name = "rb_fn_1b578")]
#[unsafe(link_section = ".text.fn_1b578")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_j() -> u64 {
    0xC000_0000_1FC7_DA28
}

/// 0x1b598: The address of a table in the string pool (flash 0x7da38).
#[unsafe(export_name = "rb_fn_1b598")]
#[unsafe(link_section = ".text.fn_1b598")]
#[inline(never)]
pub unsafe extern "C" fn pool_address_k() -> u64 {
    0xC000_0000_1FC7_DA38
}

/// `ld` of `a + OFF`: an asm load, so the reads of one register keep their order and are not made early.
#[inline(always)]
unsafe fn ld<const OFF: i32>(a: u64) -> u64 {
    unsafe {
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("ld {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::rd64(a.wrapping_add(OFF as i64 as u64));
        }
        v
    }
}

/// `lw` of `a + OFF`, sign-extended.
#[inline(always)]
unsafe fn lw<const OFF: i32>(a: u64) -> i32 {
    unsafe {
        let v: i64;
        #[cfg(target_endian = "big")]
        asm!("lw {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lw_at(a.wrapping_add(OFF as i64 as u64)) as i64;
        }
        v as i32
    }
}

/// `lwu` of `a + OFF`: the zero-extending word load the compiler otherwise builds from `lw` and two shifts.
#[inline(always)]
unsafe fn lwu<const OFF: i32>(a: u64) -> u64 {
    unsafe {
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("lwu {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lwu_at(a.wrapping_add(OFF as i64 as u64));
        }
        v
    }
}

/// `lbu` of `a + OFF`.
#[inline(always)]
unsafe fn lbu<const OFF: i32>(a: u64) -> u64 {
    unsafe {
        let v: u64;
        asm!("lbu {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        v
    }
}

/// The widget ID register the platform checks read: its bits 15:12 name the platform.
const PLATFORM_ID: u64 = 0x9000_0000_1400_0000;

/// 0x16b64: The router counters command. Pops a route (0x3d28c) and reports the router's port counters (0x168d4), unless
/// bits 15:12 of the platform ID register are 4, when it says the command is not implemented on the platform (its name
/// chosen by the register read again: 4, 8 or neither).
#[unsafe(export_name = "rb_fn_16b64")]
#[unsafe(link_section = ".text.fn_16b64")]
#[inline(never)]
pub unsafe extern "C" fn router_counters_command(dev: u64) {
    unsafe {
        let route = fn_3d28c(dev);
        if rd64(PLATFORM_ID) & 0xF000 != 0x4000 {
            fn_168d4(route);
            return;
        }
        let name = if rd64(PLATFORM_ID) & 0xF000 == 0x4000 {
            POOL + 4416
        } else if rd64(PLATFORM_ID) & 0xF000 == 0x8000 {
            POOL + 4424
        } else {
            POOL + 4432
        };
        fn_680cc(POOL + 4384, name);
    }
}

/// 0x18288: Reports a bridge error state on a forced dump. Prints a heading after clearing the local node's register at
/// 0x20d0000 (0x18250). With bit 0 of `flags`, reports the widget errors (0x18008) of the node popped from `dev`; else
/// walks the configuration record of the local node (0x5043 4647 at +0, a count at +8, 1,024-byte entries from +0) and
/// reports each entry of type 1 that has a node. A record without the magic prints two lines saying the state is unknown.
#[unsafe(export_name = "rb_fn_18288")]
#[unsafe(link_section = ".text.fn_18288")]
#[inline(never)]
pub unsafe extern "C" fn dump_bridge_error_state(dev: u64, flags: u64) {
    unsafe {
        let local = fn_6b5d0();
        fn_18250();
        fn_680cc(POOL + 12080);
        if flags & 1 != 0 {
            let node = fn_3d28c(dev);
            fn_18008(node as i16 as i64 as u64);
            fn_680cc(POOL + 12128);
            return;
        }
        let rec = (local << 33) | 0xA800_0000_0200_0000;
        if rd32(rec) != 0x5043_4647 {
            fn_680cc(POOL + 12176);
            fn_680cc(POOL + 12256);
            return;
        }
        let mut count = rd32(rec + 8) as i32;
        let mut i = 0i32;
        let mut e = rec;
        while i < count {
            if rd8(e + 32) == 1 {
                let node = rd16(e + 34) as i16;
                if node != -1 {
                    fn_18008(node as i64 as u64);
                    count = rd32(rec + 8) as i32;
                }
            }
            i += 1;
            e += 1024;
        }
        fn_680cc(POOL + 12128);
    }
}

/// 0x18b90: Looks `value` up in the `*count` words at `list`; when it is not there, appends it and bumps `*count`.
/// Returns the doubleword at index `value` + 32 * `group` of a table of doublewords in flash (0x139a18).
#[unsafe(export_name = "rb_fn_18b90")]
#[unsafe(link_section = ".text.fn_18b90")]
#[inline(never)]
pub unsafe extern "C" fn note_value_and_read_entry(value: u64, group: u64, count: u64, list: u64) -> u64 {
    unsafe {
        let n = rd32(count) as i32;
        let mut found = false;
        let mut p = list;
        let end = list.wrapping_add((n as i64 as u64) << 2);
        if n > 0 {
            loop {
                let w = rd32(p) as i32 as i64 as u64;
                p += 4;
                if w == value {
                    found = true;
                    break;
                }
                if p >= end {
                    break;
                }
            }
        }
        if !found {
            wr32(count, (n + 1) as u32);
            wr32(end, value as u32);
        }
        rd64(0xC000_0000_1FD3_9A18 + (((value as u32 as u64) + (group << 5)) << 3))
    }
}

/// 0x1a684: Finds the symbol that covers the address in `rec` + 8 for 0x18ac0 and the dump command. When the floating-point
/// status has bit 13 set and the local block's pointer at +0x20d0 names a table (its +0x30, with a base at +0x38 and a
/// count at +0x2c), looks it up with 0x62c8; else, or when that finds nothing, looks it up in the PROM's own table. Returns
/// the entry index, or -1.
#[unsafe(export_name = "rb_fn_1a684")]
#[unsafe(link_section = ".text.fn_1a684")]
#[inline(never)]
pub unsafe extern "C" fn find_symbol_for_record(rec: u64) -> i32 {
    unsafe {
        let block = |n: u64| ((n << 33).wrapping_add(0x9600_0000_0000_0000)) | 0x2000;
        if fn_03a20() & 0x2000 != 0 {
            let loaded = rd64(block(fn_6b5d0()) + 0xD0);
            if loaded != 0 && rd64(rd64(block(fn_6b5d0()) + 0xD0) + 0x30) != 0 {
                let x1 = fn_6b5d0();
                let x2 = fn_6b5d0();
                let x3 = fn_6b5d0();
                let count = rd32(rd64(block(x3) + 0xD0) + 0x2C) as i32;
                let base = rd64(rd64(block(x2) + 0xD0) + 0x38);
                let table = rd64(rd64(block(x1) + 0xD0) + 0x30);
                let r = fn_062c8(rec, table, base, count);
                if r != -1 {
                    return r;
                }
            }
        }
        fn_062c8(rec, 0xC000_0000_1FD2_C5B0, 0xC000_0000_1FD3_3630, rd32(0xC000_0000_1FD3_8A90) as i32)
    }
}

/// 0x1a7c8: The dump command: prints a run of words from an address with 0x1a664. `args` says whether a count was given
/// (2 or more: popped first, else none); the address is popped next. With no count the symbol that covers the address
/// (0x1a684) sets it, as the words from the address to the end of the symbol, and 12 when that is none or less than one.
/// The run stops when the count is spent or the console key check (0x5c3c4 on the deadline at `dev` + 1208) says to.
#[unsafe(export_name = "rb_fn_1a7c8")]
#[unsafe(link_section = ".text.fn_1a7c8")]
#[inline(never)]
pub unsafe extern "C" fn dump_words_command(dev: u64, args: u64) {
    unsafe {
        let given = if args < 2 { u64::MAX } else { fn_3d28c(dev) };
        let mut count = given as i32;
        let mut addr = fn_3d28c(dev);
        if count < 0 {
            let mut rec = MaybeUninit::<[u64; 3]>::uninit();
            let r = rec.as_mut_ptr() as *mut u64;
            r.add(1).sgi_wr(addr);
            if fn_1a684(r as u64) >= 0 {
                let end = r.add(1).sgi_rd();
                let len = (r.add(2) as *const u32).sgi_rd() as i32 as i64 as u64;
                count = (len.wrapping_sub(addr.wrapping_sub(end)) >> 2) as i32;
            }
            if count < 1 {
                count = 12;
            }
        }
        while count > 0 {
            if fn_5c3c4(dev + 1208) != 0 {
                break;
            }
            let n = fn_1a664(addr);
            count = count.wrapping_sub((n as i32) >> 2);
            addr = addr.wrapping_add(n);
        }
    }
}

/// 0x1e200: The router serial number command: pops a node when `flag` is set (else 0) and, unless bits 15:12 of the
/// platform ID register are 4 (the not-implemented text of 0x16b64), reads the router's serial number of the local
/// node (0x24ef0) and prints it, or the text of the failure (0x27b70).
#[unsafe(export_name = "rb_fn_1e200")]
#[unsafe(link_section = ".text.fn_1e200")]
#[inline(never)]
pub unsafe extern "C" fn router_serial_command(dev: u64, flag: u64) {
    unsafe {
        let arg = if flag != 0 { fn_3d28c(dev) } else { 0 };
        if rd64(PLATFORM_ID) & 0xF000 != 0x4000 {
            let mut out = MaybeUninit::<u64>::uninit();
            let node = fn_6b5d0();
            let r = fn_24ef0(node, arg, out.as_mut_ptr() as u64);
            if r != 0 {
                let text = fn_27b70(r);
                fn_680cc(POOL + 10208, text);
            } else {
                fn_680cc(POOL + 992, crate::hw::sgi_get(out.as_ptr()));
            }
            return;
        }
        let name = if rd64(PLATFORM_ID) & 0xF000 == 0x4000 {
            POOL + 4416
        } else if rd64(PLATFORM_ID) & 0xF000 == 0x8000 {
            POOL + 4424
        } else {
            POOL + 4432
        };
        fn_680cc(POOL + 4384, name);
    }
}

/// 0x1f3a0: Fills the 64-byte record `rec` with the processor setting a node's identification word names; returns 1, or 0
/// when there is none. The word is read from the node's slot of the table at gp-32648: bits 15:12 of 2, 4 or 8 give the
/// code 0x30 + bits 3:0, 0x20 + bits 3:0 or 0x10 + bits 7:0, else the code is the low nibble, or the next one when that is
/// 15. A table of words indexed by code (flash 0x1375c8 on the table at gp-31576) gives the row, or -1, of a table of
/// 16-byte rows (0x1376c8): its two words, a word and three bytes go to the record with the type 21 and a count of 1.
#[unsafe(export_name = "rb_fn_1f3a0")]
#[unsafe(link_section = ".text.fn_1f3a0")]
#[inline(never)]
pub unsafe extern "C" fn describe_processor_setting(node: u64, rec: u64) -> u64 {
    unsafe {
        let reg = (node << 33).wrapping_add(g!(-32648));
        let mut shift = 0u32;
        let code = loop {
            let c = if ld::<0>(reg) & 0xF000 == 0x2000 {
                (ld::<0>(reg) & 0xF) + 0x30
            } else if ld::<0>(reg) & 0xF000 == 0x4000 {
                (ld::<0>(reg) & 0xF) + 0x20
            } else if ld::<0>(reg) & 0xF000 == 0x8000 {
                (ld::<0>(reg) & 0xFF) + 0x10
            } else {
                (ld::<0>(reg) & (0xF << shift)) >> shift
            };
            if c != 0xF || shift == 4 {
                break c;
            }
            shift = 4;
        };
        let base = g!(-31576);
        let entry = lw::<0x75C8>(0xC0000 + base + (code << 2));
        if entry == -1 {
            return 0;
        }
        let row = 0xC0000 + base + ((entry as i64 as u64) << 4);
        wr32(rec + 0x34, 0);
        wr32(rec + 0x28, 1);
        wr32(rec, 21);
        let w8 = lwu::<0x76D0>(row);
        let b0 = lbu::<0x76D4>(row);
        let b1 = lbu::<0x76D5>(row);
        let b2 = lbu::<0x76D6>(row);
        wr32(rec + 0x3C, b2 as u32);
        wr32(rec + 0x30, b1 as u32);
        wr32(rec + 0x2C, b0 as u32);
        wr64(rec + 0x18, w8);
        wr64(rec + 0x20, 0x1312D0);
        wr64(rec + 8, g!(-32640));
        let w4 = lwu::<0x76CC>(row);
        wr64(rec + 0x10, w4);
        wr32(rec + 4, lw::<0x76C8>(row) as u32);
        1
    }
}

/// 0x201ec: Tests the scratch register at +0x18 of the block at 0x1f90000 of `node`, under the exception guard 0x6b934:
/// writes 0x5555 and then 0xaaaa and compares the low 16 bits read back. An exception, or a mismatch, prints a line with the
/// node and gives 0; else 1.
#[unsafe(export_name = "rb_fn_201ec")]
#[unsafe(link_section = ".text.fn_201ec")]
#[inline(never)]
pub unsafe extern "C" fn test_remote_scratch_register(node: u64) -> u64 {
    unsafe {
        let mut c = MaybeUninit::<[u64; 14]>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let ok = if fn_6b934(cp as u64, cp.add(13) as u64) != 0 {
            fn_680cc(g!(-31608) + 7568, node);
            0
        } else {
            let reg = (node << 33).wrapping_add(g!(-32608));
            wr64(reg + 0x18, 0x5555);
            if rd64(reg + 0x18) & 0xFFFF != 0x5555 {
                fn_680cc(g!(-31608) + 7616, node);
                0
            } else {
                wr64(reg + 0x18, 0xAAAA);
                if rd64(reg + 0x18) & 0xFFFF != 0xAAAA {
                    fn_680cc(g!(-31608) + 7672, node);
                    0
                } else {
                    1
                }
            }
        };
        fn_6b99c(crate::hw::sgi_read(cp.add(13)));
        ok
    }
}

/// 0x20864: Adds an entry that wakes `delay` timer units from now to the sleeper list (a count word, then 112-byte entries of a
/// wake time and a saved context) and saves the caller's context in it (0x6b8c0), then resumes the earliest sleeper (0x1ec20).
/// A resumed context returns the value it was resumed with.
#[unsafe(export_name = "rb_fn_20864")]
#[unsafe(link_section = ".text.fn_20864")]
#[inline(never)]
pub unsafe extern "C" fn sleep_on_list(list: u64, delay: u64) -> u64 {
    unsafe {
        let wake = fn_6b73c().wrapping_add(delay);
        let n = rd32(list) as i32;
        wr64(list.wrapping_add((n as i64 * 112) as u64).wrapping_add(8), wake);
        let n = n.wrapping_add(1);
        wr32(list, n as u32);
        let r = fn_6b8c0(list.wrapping_add((n as i64 * 112 - 96) as u64));
        if r == 0 { fn_1ec20(list) } else { r }
    }
}

/// The scratch of a controller query: the access record 0x503bc fills and the two words 0x24ed0 returns.
#[repr(C)]
struct ControllerQuery {
    rec: [u64; 183],
    words: [i32; 2],
}

/// 0x25018: Reads two words of the controller reached through (`node`, `route`): builds the access record (0x503bc) and
/// reads (0x24ed0). A negative result is returned; two zero words give 0; else the words packed with the letter R (0x4e2c8).
#[unsafe(export_name = "rb_fn_25018")]
#[unsafe(link_section = ".text.fn_25018")]
#[inline(never)]
pub unsafe extern "C" fn read_controller_revision(node: u64, route: u64) -> i64 {
    unsafe {
        let mut q = MaybeUninit::<ControllerQuery>::uninit();
        let p = q.as_mut_ptr();
        let rec = p as u64;
        let words = core::ptr::addr_of_mut!((*p).words) as *mut i32;
        fn_503bc(rec, node, route);
        let r = fn_24ed0(rec, words as u64, words.add(1) as u64);
        if r < 0 {
            return r;
        }
        let (a, b) = (words.sgi_rd(), words.add(1).sgi_rd());
        if a == 0 && b == 0 {
            return 0;
        }
        fn_4e2c8(a, b, 82)
    }
}

/// The refusal of the platform-limited commands is "Not implemented on %s platform" (pool offset 4384), the platform named by
/// bits 15:12 of the ID register read again: 4 and 8 name the first two (offsets 4416 and 4424), else the third (4432).
#[inline(always)]
unsafe fn platform_name_offset(plat: u64) -> u64 {
    unsafe {
        if rd64(plat) & 0xF000 == 0x4000 {
            4416
        } else if rd64(plat) & 0xF000 == 0x8000 {
            4424
        } else {
            4432
        }
    }
}

/// 0x28a54: The node ID command: pops a route (with two or more arguments) and a new ID. Unless the platform refuses, it warns
/// the change is dangerous, then sets the local node's ID (0x5c328; one argument) or rewrites bits 39:32 of vector register
/// 0x600000 at the route (0x29054).
#[unsafe(export_name = "rb_fn_28a54")]
#[unsafe(link_section = ".text.fn_28a54")]
#[inline(never)]
pub unsafe extern "C" fn node_id_command(dev: u64, args: u64) {
    unsafe {
        let route = if args >= 2 { fn_3d28c(dev) } else { 0 };
        let id = if args != 0 { fn_3d28c(dev) } else { 0 };
        let plat = g!(-32624);
        if rd64(plat) & 0xF000 == 0x4000 {
            let pool = g!(-31496);
            fn_680cc(pool + 4384, pool + platform_name_offset(plat));
            return;
        }
        fn_680cc(g!(-31496) + 6992);
        if args == 1 {
            fn_680cc(g!(-31496) + 7048, fn_6b5d0());
            fn_5c328(id as i32 as i64 as u64, u64::MAX);
            return;
        }
        fn_680cc(g!(-31496) + 7112);
        let mut v = MaybeUninit::<u64>::uninit();
        if fn_29054(route, 0x60_0000, 0, v.as_mut_ptr() as u64) < 0 {
            return;
        }
        let mask = g!(-32448);
        crate::hw::sgi_write(v.as_mut_ptr(), (crate::hw::sgi_get(v.as_ptr()) & mask) | (id << 32));
        fn_29054(route, 0x60_0000, 1, v.as_mut_ptr() as u64);
    }
}

/// 0x29300: The vector register read command: pops a register and then a route and, unless bits 15:12 of the platform ID
/// register are 4 (the refusal text), reads that vector register of the router (0x29054) and prints the value as `RdData`.
#[unsafe(export_name = "rb_fn_29300")]
#[unsafe(link_section = ".text.fn_29300")]
#[inline(never)]
pub unsafe extern "C" fn vector_read_command(dev: u64) {
    unsafe {
        let reg = fn_3d28c(dev);
        let route = fn_3d28c(dev);
        let plat = g!(-32624);
        let pool = g!(-31496);
        let (fmt, arg) = if rd64(plat) & 0xF000 != 0x4000 {
            let mut v = MaybeUninit::<u64>::uninit();
            if fn_29054(route, reg, 0, v.as_mut_ptr() as u64) != 0 {
                return;
            }
            (pool + 6944, crate::hw::sgi_get(v.as_ptr()))
        } else {
            (pool + 4384, pool + platform_name_offset(plat))
        };
        fn_680cc(fmt, arg);
    }
}

/// 0x3030c: The slave restart command: unless bits 15:12 of the platform ID register are 4 (the refusal text), calls the
/// reset-vector slot at 0xbfc00010, which jumps to the slave restart entry 0x14b4.
#[unsafe(export_name = "rb_fn_3030c")]
#[unsafe(link_section = ".text.fn_3030c")]
#[inline(never)]
pub unsafe extern "C" fn slave_restart_command() {
    unsafe {
        let plat = g!(-32624);
        if rd64(plat) & 0xF000 != 0x4000 {
            let slot: unsafe extern "C" fn() = core::mem::transmute(0xFFFF_FFFF_BFC0_0010u64);
            slot();
        } else {
            let pool = g!(-31496);
            fn_680cc(pool + 4384, pool + platform_name_offset(plat));
        }
    }
}

/// `v` as a value the compiler cannot see through, so base-plus-offset accesses keep one register for the base.
macro_rules! opaque {
    ($v:expr) => {{
        let mut v: u64 = $v;
        asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack));
        v
    }};
}

/// Waits for bit 1 of the BIST status word at `status` until `deadline` (timer units) has passed; the word as last read.
#[inline(always)]
unsafe fn wait_bist_done(status: u64, deadline: u64, mut word: u64) -> u64 {
    unsafe {
        if word & 2 == 0 {
            while deadline >= fn_6b73c() {
                word = rd64(status);
                if word & 2 != 0 {
                    break;
                }
            }
        }
        word
    }
}

/// 0x309cc: Runs the memory BIST command of `node` (control, data and status words at +0x1fa0030, +0x1fa0038 and +0x1fa0048)
/// and collects up to 4 failure records of 56 bytes at `out` (6 for mode 1, 8 for mode 3; mode 2 runs one command only).
/// A command not done in 625,000 timer units aborts the BIST, prints the hang line and gives -2; else the record count.
#[unsafe(export_name = "rb_fn_309cc")]
#[unsafe(link_section = ".text.fn_309cc")]
#[inline(never)]
pub unsafe extern "C" fn collect_bist_failures(node: u64, pair: u64, bank: u64, data: u64, mode: u64, out: u64) -> i64 {
    unsafe {
        fn_6b54c(0x70 | (bank & 1) | ((pair & 3) << 1));
        let regs = (node << 33).wrapping_add(0x9200_0000_0000_0000);
        let (b0, b1, b2) = (opaque!(regs + 0x1FA_0000), opaque!(regs + 0x1FC_0000), opaque!(regs + 0x1FE_0000));
        wr64(b0 + 0x30, 4);
        let mode = mode & 0xF;
        let max: i32 = if mode == 1 { 6 } else if mode == 3 { 8 } else { 4 };
        let start = (((pair as u32) << 5) & 0x60 | ((bank as u32) << 4) & 0x10 | 1) as u64;
        let mut n = 0i32;
        let mut rec = out;
        let done = loop {
            let now = fn_6b73c();
            wr64(b0 + 0x38, data | 0x80);
            wr64(b0 + 0x30, start);
            let word = wait_bist_done(b0 + 0x48, 625_000 + now, rd64(b0 + 0x48));
            if word & 2 == 0 {
                break false;
            }
            if mode == 2 {
                break true;
            }
            let now = fn_6b73c();
            wr64(b0 + 0x38, data);
            wr64(b0 + 0x30, start);
            let word = wait_bist_done(b0 + 0x48, 625_000 + now, rd64(b0 + 0x48));
            if word & 2 == 0 {
                break false;
            }
            if word & 1 != 0 {
                break true;
            }
            wr32(rec + 48, data as u32);
            wr64(rec, rd64(b0 + 0x40));
            let (w1, w2, w3, w4, w5) = (rd64(b1 + 0x58), rd64(b2 + 0x20), rd64(b2 + 0x28), rd64(b2 + 0x30), rd64(b2 + 0x38));
            wr64(rec + 8, w1);
            wr64(rec + 40, w5);
            wr64(rec + 32, w4);
            wr64(rec + 24, w3);
            wr64(rec + 16, w2);
            rec += 56;
            n = n.wrapping_add(1);
            if n == max {
                break true;
            }
        };
        if done {
            return n as i64;
        }
        wr64(b0 + 0x30, 2);
        let lo = (pair as u32).wrapping_shl(1) as i32;
        fn_680cc(POOL + 18360, node, lo as i64 as u64, lo.wrapping_add(1) as i64 as u64, bank);
        -2
    }
}

/// 0x32fc0: The zero memory command: pops a length and then a start address, warns when the address is in cached space
/// (0x3a4c0) and zeroes the range (0x58948) with bit 0 of the register at +0x1fe0000 of the address's node (bits 39:33)
/// set around it, and put back as it was.
#[unsafe(export_name = "rb_fn_32fc0")]
#[unsafe(link_section = ".text.fn_32fc0")]
#[inline(never)]
pub unsafe extern "C" fn zero_memory_command(dev: u64) {
    unsafe {
        let len = fn_3d28c(dev);
        let start = fn_3d28c(dev);
        fn_3a4c0(dev, start);
        let reg = 0x9200_0000_01FE_0000u64.wrapping_add(((start >> 33) & 0x7F) << 33);
        let old = rd64(reg);
        if old & 1 == 0 {
            wr64(reg, old | 1);
        }
        fn_58948(start, 0, len);
        if old & 1 == 0 {
            wr64(reg, old);
        }
    }
}

/// 0x1273c: The address of a table in the string pool (flash 0x86528), the next after `pool_address_g` in the table of
/// pointers to them. It never loads the high word: it shifts the `$v0` it is entered with up by 32 and adds the low part.
#[unsafe(export_name = "rb_fn_1273c")]
#[unsafe(link_section = ".text.fn_1273c")]
#[unsafe(naked)]
pub unsafe extern "C" fn pool_address_with_caller_high() -> u64 {
    naked_asm!(
        ".set noreorder",
        "lui $v1, 0x1fc8",
        "daddiu $v0, $v0, 0",
        "daddiu $v1, $v1, -4184",
        "dsll32 $v0, $v0, 0",
        "dadd $v0, $v0, $v1",
        "jr $ra",
        "daddiu $v0, $v0, 30080",
    )
}

/// 0x18c84: The 32-bit word at `addr`, sign-extended. Assembly: Rust keeps the load out of the return's delay slot and
/// comes out 12 bytes.
#[unsafe(export_name = "rb_fn_18c84")]
#[unsafe(link_section = ".text.fn_18c84")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_word(_addr: u64) -> i32 {
    naked_asm!(
        ".set noreorder",
        "jr $ra",
        "lw $v0, 0($a0)",
    )
}

/// 0x294f4: The command that moves the console to the second UART: when its scratch register test (0x437c4) passes it
/// prints that it is switching, calls 0x697bc with a record at +280 of the table at gp-31480 and writes a newline; otherwise
/// prints that the UART did not answer.
#[unsafe(export_name = "rb_fn_294f4")]
#[unsafe(link_section = ".text.fn_294f4")]
#[inline(never)]
pub unsafe extern "C" fn switch_to_second_uart_command() -> u64 {
    unsafe {
        if fn_437c4() == 0 {
            return fn_680cc(g!(-31496) + 6528);
        }
        fn_680cc(g!(-31496) + 6504);
        fn_697bc(g!(-31480) + 280);
        fn_3c9ac(10)
    }
}

/// 0x34b18: The status 0 case of 0x34abc: sets the diagnostic code in `$a1` to 0 and rejoins that routine, which is running on
/// its own frame; it is not a routine to call. Assembly because the branch lands inside another function.
#[unsafe(export_name = "rb_fn_34b18")]
#[unsafe(link_section = ".text.fn_34b18")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_zero_case() {
    naked_asm!(
        ".set noreorder",
        "b fn_34b04",
        "move $a1, $zero",
    )
}

/// 0x34b20: The status -1 case of 0x34abc: sets the diagnostic code in `$a1` to 202 and rejoins that routine, as 0x34b18 does for 0.
/// Assembly because the branch lands inside another function; not a routine to call.
#[unsafe(export_name = "rb_fn_34b20")]
#[unsafe(link_section = ".text.fn_34b20")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_202_case() {
    naked_asm!(".set noreorder", "b fn_34b04", "li $a1, 202")
}

/// 0x34b28: The status -2 and -3 case of 0x34abc: sets the diagnostic code in `$a1` to 201 and rejoins that routine, as 0x34b18 does for 0.
/// Assembly because the branch lands inside another function; not a routine to call.
#[unsafe(export_name = "rb_fn_34b28")]
#[unsafe(link_section = ".text.fn_34b28")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_201_case() {
    naked_asm!(".set noreorder", "b fn_34b04", "li $a1, 201")
}

/// 0x34b30: The status -4 and -5 case of 0x34abc: sets the diagnostic code in `$a1` to 150 and rejoins that routine, as 0x34b18 does for 0.
/// Assembly because the branch lands inside another function; not a routine to call.
#[unsafe(export_name = "rb_fn_34b30")]
#[unsafe(link_section = ".text.fn_34b30")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_150_case() {
    naked_asm!(".set noreorder", "b fn_34b04", "li $a1, 150")
}

/// 0x34b38: The status -6 case of 0x34abc: sets the diagnostic code in `$a1` to 203 and rejoins that routine, as 0x34b18 does for 0.
/// Assembly because the branch lands inside another function; not a routine to call.
#[unsafe(export_name = "rb_fn_34b38")]
#[unsafe(link_section = ".text.fn_34b38")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_203_case() {
    naked_asm!(".set noreorder", "b fn_34b04", "li $a1, 203")
}

/// 0x34b40: The status -8 case of 0x34abc: sets the diagnostic code in `$a1` to 204 and rejoins that routine, as 0x34b18 does for 0.
/// Assembly because the branch lands inside another function; not a routine to call.
#[unsafe(export_name = "rb_fn_34b40")]
#[unsafe(link_section = ".text.fn_34b40")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_204_case() {
    naked_asm!(".set noreorder", "b fn_34b04", "li $a1, 204")
}

/// 0x34b48: The status -7 and -9 case of 0x34abc: rejoins it with the code 200 that 0x34abc's jump left in `$a1`. Not a
/// routine to call.
#[unsafe(export_name = "rb_fn_34b48")]
#[unsafe(link_section = ".text.fn_34b48")]
#[unsafe(naked)]
pub unsafe extern "C" fn diag_code_200_case() {
    naked_asm!(".set noreorder", "b fn_34b04", "nop")
}

/// 0x3cb90: The byte at the address the callback in the global pointer table at -30488 gives (the byte-register UART's
/// receive register).
#[unsafe(export_name = "rb_fn_3cb90")]
#[unsafe(link_section = ".text.fn_3cb90")]
#[inline(never)]
pub unsafe extern "C" fn read_uart_byte() -> u64 {
    unsafe {
        let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30488));
        rd8(f()) as u64
    }
}

/// 0x3cdd8: 0x3cb90 for the second port, with the callback at -30432.
#[unsafe(export_name = "rb_fn_3cdd8")]
#[unsafe(link_section = ".text.fn_3cdd8")]
#[inline(never)]
pub unsafe extern "C" fn read_uart_byte_b() -> u64 {
    unsafe {
        let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30432));
        rd8(f()) as u64
    }
}

/// 0x6b5f8: Two nops of padding that run on into 0x6b600.
#[used]
#[unsafe(export_name = "rb_fn_6b5f8")]
#[unsafe(link_section = ".text.fn_6b5f8")]
pub static PAD_6B5F8: [u32; 2] = [0; 2];

/// 0x6b85c: One nop of padding that runs on into 0x6b860.
#[used]
#[unsafe(export_name = "rb_fn_6b85c")]
#[unsafe(link_section = ".text.fn_6b85c")]
pub static PAD_6B85C: [u32; 1] = [0; 1];

/// 0x6b8b4: Three nops of padding that run on into 0x6b8c0.
#[used]
#[unsafe(export_name = "rb_fn_6b8b4")]
#[unsafe(link_section = ".text.fn_6b8b4")]
pub static PAD_6B8B4: [u32; 3] = [0; 3];

/// 0x6b97c: 0x6b934 with no flag test and the new value 1: stores `$f1` at `*old` when `old` is non-null, sets `$f1` to 1 and
/// goes on in 0x6b8c0 with `$a0` = 1, so a save buffer at address 1. Nothing refers to it. Assembly: Rust has no tail jump, and
/// a `noreturn` asm ends in a `break` that makes it four bytes over SGI's span.
#[unsafe(export_name = "rb_fn_6b97c")]
#[unsafe(link_section = ".text.fn_6b97c")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_f1_to_one(_new: u64, _old: u64) -> u64 {
    naked_asm!(
        "# leasm: outline",
        ".set noreorder",
        "beqz $a1, 1f",
        "nop",
        "dmfc1 $t0, $f1",
        "sd $t0, 0($a1)",
        "1:",
        "li $a0, 1",
        "dmtc1 $a0, $f1",
        "b fn_6b8c0",
        "nop",
    )
}

/// 0x37d3c: The dump command for the primary data cache line at an index popped from the monitor stack `dev` (0x3d28c),
/// sign-extended from 32 bits: prints way 0, then way 1, with the line data (0x37f30). The index waits in a stack slot, not
/// a saved register, which is what keeps SGI's 20 instructions; the four commands below do the same.
#[unsafe(export_name = "rb_fn_37d3c")]
#[unsafe(link_section = ".text.fn_37d3c")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_both_ways_with_data(dev: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<u64>::uninit();
        let slot = slot.as_mut_ptr();
        let pop: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31280));
        slot.sgi_write(pop(dev) as i32 as i64 as u64);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31136));
        print(slot.sgi_read(), 0, 1);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31136));
        print(slot.sgi_read(), 1, 1)
    }
}

/// 0x37e08: 0x37c0c without the line data: the secondary cache line at the popped index, way 0 then way 1 (0x37d8c).
#[unsafe(export_name = "rb_fn_37e08")]
#[unsafe(link_section = ".text.fn_37e08")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_both_ways_tags(dev: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<u64>::uninit();
        let slot = slot.as_mut_ptr();
        let pop: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31280));
        slot.sgi_write(pop(dev) as i32 as i64 as u64);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31168));
        print(slot.sgi_read(), 0, 0);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31168));
        print(slot.sgi_read(), 1, 0)
    }
}

/// 0x37fac: 0x37d3c without the line data: the primary data cache line at the popped index, way 0 then way 1 (0x37f30).
#[unsafe(export_name = "rb_fn_37fac")]
#[unsafe(link_section = ".text.fn_37fac")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_both_ways_tags(dev: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<u64>::uninit();
        let slot = slot.as_mut_ptr();
        let pop: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31280));
        slot.sgi_write(pop(dev) as i32 as i64 as u64);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31136));
        print(slot.sgi_read(), 0, 0);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31136));
        print(slot.sgi_read(), 1, 0)
    }
}

/// 0x380dc: The secondary cache tag dump command: the set popped from the monitor stack `dev`, sign-extended from 32 bits,
/// printed for way 0, then way 1, with the line data (0x38464).
#[unsafe(export_name = "rb_fn_380dc")]
#[unsafe(link_section = ".text.fn_380dc")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_set_both_ways(dev: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<u64>::uninit();
        let slot = slot.as_mut_ptr();
        let pop: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31280));
        slot.sgi_write(pop(dev) as i32 as i64 as u64);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31096));
        print(slot.sgi_read(), 0, 1);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31096));
        print(slot.sgi_read(), 1, 1)
    }
}

/// 0x38414: The primary data cache dump command by index: the index popped from the monitor stack `dev`, sign-extended from
/// 32 bits, printed with the second argument 0, then 1, with the line data (0x3868c).
#[unsafe(export_name = "rb_fn_38414")]
#[unsafe(link_section = ".text.fn_38414")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_index_both_bases(dev: u64) -> u64 {
    unsafe {
        let mut slot = MaybeUninit::<u64>::uninit();
        let slot = slot.as_mut_ptr();
        let pop: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31280));
        slot.sgi_write(pop(dev) as i32 as i64 as u64);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31080));
        print(slot.sgi_read(), 0, 1);
        let print: unsafe extern "C" fn(u64, u64, u64) -> u64 = core::mem::transmute(g!(-31080));
        print(slot.sgi_read(), 1, 1)
    }
}

/// 0x38a54: The monitor command that invalidates the secondary cache: gives what 0x38ba8 gives when it refuses the command in
/// mode 0, else runs 0x3084 and gives what that gives. One instruction off SGI's count (the branch slot stays a nop).
#[unsafe(export_name = "rb_fn_38a54")]
#[unsafe(link_section = ".text.fn_38a54")]
#[inline(never)]
pub unsafe extern "C" fn invalidate_scache_command(dev: u64) -> u64 {
    unsafe {
        let refuse: unsafe extern "C" fn(u64, u64) -> u64 = core::mem::transmute(g!(-31016));
        let r = refuse(dev, 0);
        if r == 0 {
            let inval: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-31008));
            return inval();
        }
        r
    }
}

/// 0x3d254: Lowers two of this processor slice's interrupt levels, 12 and 14 plus the low bit of the slice number (0x6b530
/// through the table), by two stores of the level to the processor interface's pending-modify register (bit 8 clear lowers).
#[unsafe(export_name = "rb_fn_3d254")]
#[unsafe(link_section = ".text.fn_3d254")]
#[inline(never)]
pub unsafe extern "C" fn lower_slice_interrupt_levels() {
    unsafe {
        let who: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-31424));
        let slice = who() & 1;
        let modify = g!(-32144);
        wr64(modify, slice + 12);
        wr64(modify, slice + 14);
    }
}

/// 0x43988: Writes the text at `text` through the function at +40 of the console object 0x3a38 returns.
#[unsafe(export_name = "rb_fn_43988")]
#[unsafe(link_section = ".text.fn_43988")]
#[inline(never)]
pub unsafe extern "C" fn console_write_text(text: u64) {
    unsafe {
        let obj = fn_03a38();
        let write: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(obj + 40));
        write(text);
    }
}

/// 0x46268: 0x119cc's walk of the error nodes with `heading` and `trailer`, printing each through 0x680cc (the pointer
/// at gp-28984), a zero word and a two.
#[unsafe(export_name = "rb_fn_46268")]
#[unsafe(link_section = ".text.fn_46268")]
#[inline(never)]
pub unsafe extern "C" fn walk_error_nodes_printing_mode_two(heading: u64, trailer: u64) {
    unsafe {
        let mut rec = MaybeUninit::<[u64; 2]>::uninit();
        let r = rec.as_mut_ptr() as *mut u64;
        r.sgi_wr(g!(-28984));
        (r.add(1) as *mut u32).sgi_write(0);
        (r.add(1) as *mut u32).add(1).sgi_write(2);
        fn_119cc(heading, trailer, r as u64);
    }
}

/// 0x46298: 0x11c08's quiet walk of the error nodes with a record of 0x680cc (gp-28984), a zero word and a two.
#[unsafe(export_name = "rb_fn_46298")]
#[unsafe(link_section = ".text.fn_46298")]
#[inline(never)]
pub unsafe extern "C" fn walk_error_nodes_quiet_mode_two() -> u64 {
    unsafe {
        let mut rec = MaybeUninit::<[u64; 2]>::uninit();
        let r = rec.as_mut_ptr() as *mut u64;
        r.sgi_wr(g!(-28984));
        (r.add(1) as *mut u32).sgi_write(0);
        (r.add(1) as *mut u32).add(1).sgi_write(2);
        fn_11c08(r as u64)
    }
}

/// 0x50c9c: Reads one key through the function at +16 of the console object 0x3a38 returns.
#[unsafe(export_name = "rb_fn_50c9c")]
#[unsafe(link_section = ".text.fn_50c9c")]
#[inline(never)]
pub unsafe extern "C" fn console_read_key() -> u64 {
    unsafe {
        let obj = fn_03a38();
        let read: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(obj + 16));
        read()
    }
}

/// 0x642b8: The reset of the `hell` go command: counts down 0x40000 (0x40e0), then stores 1 at +0x10 and 6 at +0x8 (the
/// port reset) of the network interface registers.
#[unsafe(export_name = "rb_fn_642b8")]
#[unsafe(link_section = ".text.fn_642b8")]
#[inline(never)]
pub unsafe extern "C" fn reset_node_for_hell() {
    unsafe {
        fn_040e0(0x40000);
        let mut hi = 0x9200_0000_0000_0000u64;
        asm!("/* {0} */", inout(reg) hi, options(pure, nomem, nostack));
        wr64(hi | 0x0168_0010, 1);
        wr64(hi | 0x0168_0008, 6);
    }
}

/// 0x38e3c: Writes `value` into `buf` as `width` digits (1 when 0) in `base`, zero-padded, lowercase letters from 10, and a
/// NUL after them; a width whose low 32 bits are not positive writes only the NUL. Returns `buf`.
#[unsafe(export_name = "rb_fn_38e3c")]
#[unsafe(link_section = ".text.fn_38e3c")]
#[inline(never)]
pub unsafe extern "C" fn format_number_padded(buf: u64, base: u64, value: u64, width: u64) -> u64 {
    unsafe {
        let width = if width == 0 { 1 } else { width };
        let base = core::num::NonZero::new_unchecked(base);
        let mut at = buf.wrapping_add(width);
        wr8(at, 0);
        if (width as i32).wrapping_sub(1) < 0 {
            return buf;
        }
        let mut rest = value;
        loop {
            let digit = ((rest % base) as u8).wrapping_add(48);
            rest /= base;
            at = at.wrapping_sub(1);
            wr8(at, digit);
            if (digit as i32) >= 58 {
                wr8(at, digit.wrapping_add(39));
            }
            if at == buf {
                return buf;
            }
        }
    }
}

/// 0x3ca6c: Sends the byte `c` to the byte-register UART at the base the callback at gp-30488 gives: a newline goes as 13
/// then 10 (through itself, the pointer at gp-30496), a value from 256 up is sent as itself less 256; waits up to 10,000
/// counter units (the callback at gp-30480) for line status bit 5. 0, or -1 when a send is refused.
#[unsafe(export_name = "rb_fn_3ca6c")]
#[unsafe(link_section = ".text.fn_3ca6c")]
#[inline(never)]
pub unsafe extern "C" fn uart_putc_byte_register(c: i64) -> i64 {
    unsafe {
        let mut low = c as u32;
        if c < 256 {
            if c == 10 {
                let this: unsafe extern "C" fn(i64) -> i64 = core::mem::transmute(g!(-30496));
                if this(13) < 0 {
                    return -1;
                }
            }
        } else {
            low = low.wrapping_sub(256);
            asm!("/* {0} */", inout(reg) low, options(pure, nomem, nostack));
        }
        let base: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30488));
        let base = base();
        let now: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30480));
        let deadline = now().wrapping_add(10000);
        while rd8(base + 5) & 0x20 == 0 {
            let now: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30480));
            if deadline < now() {
                return -1;
            }
        }
        wr8(base, low as u8);
        0
    }
}

/// 0x3d0e4: Reads the word at 0x20df210 + 4 * slice number of this node's register block (node from 0x6b5d0, slice from
/// 0x6b530), then lowers level 14 + the slice's low bit through the processor interface's pending-modify register. Returns
/// the word read.
#[unsafe(export_name = "rb_fn_3d0e4")]
#[unsafe(link_section = ".text.ovf.fn_3d0e4")]
#[inline(never)]
pub unsafe extern "C" fn take_slice_interrupt() -> i32 {
    unsafe {
        let mut slice = gp_call!(-31424, () -> i32,);
        let node = gp_call!(-30944, () -> u64,);
        asm!("/* {0} */", inout(reg) slice, options(pure, nomem, nostack));
        let at = (node << 33) | ((slice << 2) as i64 as u64).wrapping_add(g!(-32136));
        let word = crate::hw::sgi_read(at as *const i32);
        wr64(g!(-32144), (slice as i64 as u64 & 1) + 14);
        word
    }
}

/// 0x3d140: 1 when levels 16 and 14 plus the slice's low bit (slice from 0x6b530) are both set in the processor interface's
/// pending registers (levels from 64 are in the second), else 0.
#[unsafe(export_name = "rb_fn_3d140")]
#[unsafe(link_section = ".text.fn_3d140")]
#[inline(never)]
pub unsafe extern "C" fn slice_interrupt_pending() -> u64 {
    unsafe {
        let mut slice = gp_call!(-31424, () -> u64,) & 1;
        asm!("/* {0} */", inout(reg) slice, options(pure, nomem, nostack));
        let up = if slice < 48 { rd64(g!(-32168)) >> (slice + 16) } else { rd64(g!(-32160)) >> (slice - 48) };
        if up & 1 == 0 {
            return 0;
        }
        let down = if slice < 50 { rd64(g!(-32168)) >> (slice + 14) } else { rd64(g!(-32160)) >> (slice - 50) };
        (down & 1 != 0) as u64
    }
}

/// 0x3d1e4: Waits for this slice's interrupt (0x3d140 polled 2,000 times, then a progress code of 0xc0 and 0xff alternately
/// through 0x6b54c, and again) and takes it with 0x3d0e4, returning its word.
#[unsafe(export_name = "rb_fn_3d1e4")]
#[unsafe(link_section = ".text.fn_3d1e4")]
#[inline(never)]
pub unsafe extern "C" fn wait_slice_interrupt() -> u64 {
    unsafe {
        let mut code = 0xC0;
        loop {
            let mut polls = 0u32;
            loop {
                let pending = gp_call!(-30392, () -> u64,);
                let take: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30384));
                if pending != 0 {
                    return take();
                }
                polls += 1;
                if polls == 2000 {
                    break;
                }
            }
            gp_call!(-30448, (u64), code);
            code ^= 0x3F;
        }
    }
}

/// 0x45624: Sets up the byte-register UART at `base`: divisor 429, 8 data bits and 2 stop bits, modem control 3, FIFOs
/// enabled and cleared, a 100 microsecond wait, FIFOs enabled, then reads line status, the receive byte, line status and
/// modem status.
#[unsafe(export_name = "rb_fn_45624")]
#[unsafe(link_section = ".text.ovf.fn_45624")]
#[inline(never)]
pub unsafe extern "C" fn init_byte_register_uart(base: u64) {
    unsafe {
        wr8(base + 6, 0);
        wr8(base + 3, 0x80);
        wr8(base + 1, 1);
        wr8(base, 0xAD);
        wr8(base + 7, 6);
        wr8(base + 3, 7);
        wr8(base + 1, 0);
        wr8(base + 4, 3);
        wr8(base + 2, 7);
        fn_6b79c(100);
        wr8(base + 2, 1);
        rd8(base + 5);
        rd8(base);
        rd8(base + 5);
        rd8(base + 6);
    }
}

/// 0x462c8: Prints the exception program counter, the bad virtual address and the Cause register (0x6b860, 0x6b86c, 0x6b878),
/// each through the print routine 0x680cc.
#[unsafe(export_name = "rb_fn_462c8")]
#[unsafe(link_section = ".text.fn_462c8")]
#[inline(never)]
pub unsafe extern "C" fn print_exception_registers() {
    unsafe {
        let v = fn_6b860();
        fn_680cc(g!(-29016i32) + 976, v);
        let v = fn_6b86c();
        fn_680cc(g!(-29016i32) + 1000, v);
        let v = fn_6b878();
        fn_680cc(g!(-29016i32) + 1024, v);
    }
}

/// The text pool the PROM's `lui 0x1fc7; daddiu -4184` forms, 0x8000 below `POOL`.
const TEXT: u64 = 0xC000_0000_1FC6_EFA8;

/// 0x4ca14: Reads the variable `LastModule` of the node in bits 39:33 of `word` (0x697ec, default "0"), stores its number
/// as a halfword at `*module` and bits 31:24 of `word` at `*field`.
#[unsafe(export_name = "rb_fn_4ca14")]
#[unsafe(link_section = ".text.fn_4ca14")]
#[inline(never)]
pub unsafe extern "C" fn read_last_module(word: u64, module: u64, field: u64) {
    unsafe {
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        let t = text.as_mut_ptr() as u64;
        let mut keep = [field, module];
        let keep = &mut keep as *mut [u64; 2] as *mut u64;
        keep.sgi_write(field);
        keep.add(1).sgi_write(module);
        fn_697ec((((word >> 33) & 0x7F) as i16) as i64 as u64, TEXT + 1936, t, TEXT + 3488, 0);
        let n = fn_67518(t);
        wr16(keep.add(1).sgi_read(), n as u16);
        wr32(keep.sgi_read(), ((word >> 24) & 0xFF) as u32);
    }
}

/// 0x53364: With the 1,024-byte records at `base` (type byte at +32), for a router record `index` (type 2) stores to `out`
/// the index of each neighbour of type 1 reached through the ports 1 to 8 the bits 1 to 8 of `ports` pick (the halfword of
/// port p at +64 + 16 * (p - 1), -1 for none) and returns how many; -1 when the record is not a router.
#[unsafe(export_name = "rb_fn_53364")]
#[unsafe(link_section = ".text.ovf.fn_53364")]
#[inline(never)]
pub unsafe extern "C" fn list_node_neighbours(base: u64, index: u64, ports: u64, out: u64) -> i64 {
    unsafe {
        let rec = base.wrapping_add(index << 10);
        if rd8(rec + 32) != 2 {
            return -1;
        }
        let mut out = out;
        let mut count = 0;
        let mut at = rec;
        for port in 1..9u32 {
            if ports & (1 << port) != 0 {
                let link = crate::hw::sgi_read((at + 64) as *const i16) as i64;
                if link != -1 && rd8(base.wrapping_add((link as u64) << 10) + 32) == 1 {
                    crate::hw::sgi_write(out as *mut i32, link as i32);
                    out += 4;
                    count += 1;
                }
            }
            at += 16;
        }
        count
    }
}

/// 0x5c2c0: Clears the directory memory of the range `[start, end)` (page-aligned, from 0x33080): the directory address of
/// an address has its node bits kept, the rest shifted down three, in the space at 0x90000001c0000000, and the end is that of
/// `end` less 16,384 plus 2,048. `flag` is not used.
#[unsafe(export_name = "rb_fn_5c2c0")]
#[unsafe(link_section = ".text.fn_5c2c0")]
#[inline(never)]
pub unsafe extern "C" fn clear_directory_range(_flag: u64, start: u64, end: u64) {
    unsafe {
        let space = g!(-32192i32);
        let last = end.wrapping_sub(0x4000);
        let dir = |a: u64| space | ((a >> 3) & 0x3FFF_FFF0) | (a & (0x7F << 33));
        fn_05850(dir(start), dir(last) + 2048, 0, 0, 0);
    }
}

/// 0x35160: The hub send data error test at 0x34b70 as a table entry: runs it with mode 1 unless bits 15:12 of the register at
/// 0x9000000014000000 are 4, when it says the test is not implemented on this platform instead (named IP34, IP45 for 8 or
/// IP35 for any other value, by two more reads) and gives that print's result.
#[unsafe(export_name = "rb_fn_35160")]
#[unsafe(link_section = ".text.fn_35160")]
#[inline(never)]
pub unsafe extern "C" fn run_link_test_unless_ip34() -> u64 {
    unsafe {
        if rd64(PLATFORM_ID) & 0xF000 != 0x4000 {
            return fn_34b70(1);
        }
        let platform = if rd64(PLATFORM_ID) & 0xF000 == 0x4000 {
            POOL + 4416
        } else if rd64(PLATFORM_ID) & 0xF000 == 0x8000 {
            POOL + 4424
        } else {
            POOL + 4432
        };
        fn_680cc(POOL + 4384, platform)
    }
}

/// 0x3ccb0: 0x3ca6c for the second port: the base comes from the callback at gp-30432 and a newline is sent as 13 then 10
/// through the pointer at gp-30440.
#[unsafe(export_name = "rb_fn_3ccb0")]
#[unsafe(link_section = ".text.fn_3ccb0")]
#[inline(never)]
pub unsafe extern "C" fn uart_putc_byte_register_b(c: i64) -> i64 {
    unsafe {
        let mut low = c as u32;
        if c < 256 {
            if c == 10 {
                let this: unsafe extern "C" fn(i64) -> i64 = core::mem::transmute(g!(-30440));
                if this(13) < 0 {
                    return -1;
                }
            }
        } else {
            low = low.wrapping_sub(256);
            asm!("/* {0} */", inout(reg) low, options(pure, nomem, nostack));
        }
        let base: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30432));
        let base = base();
        let now: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30480));
        let deadline = now().wrapping_add(10000);
        while rd8(base + 5) & 0x20 == 0 {
            let now: unsafe extern "C" fn() -> u64 = core::mem::transmute(g!(-30480));
            if deadline < now() {
                return -1;
            }
        }
        wr8(base, low as u8);
        0
    }
}

/// Byte at `a`, read as the doubleword around it.
#[inline(always)]
unsafe fn byte_in_doubleword(a: u64) -> u64 {
    unsafe { (rd64(a & !7) << ((a & 7) * 8)) >> 56 }
}

/// 0x39b1c: ORs the values of the selected fields of a command's register: `cmd` has a first index (halfword at +16) and a
/// count (byte at +18) into the 16-byte entries at the pointer `table` holds at +8. An entry whose byte at +7 is not zero
/// adds the doubleword at +8 shifted left by its byte at +5.
#[unsafe(export_name = "rb_fn_39b1c")]
#[unsafe(link_section = ".text.fn_39b1c")]
#[inline(never)]
pub unsafe extern "C" fn collect_command_fields(table: u64, cmd: u64) -> u64 {
    unsafe {
        let count = byte_in_doubleword(cmd + 18) as i32 as u64;
        let first = ((rd32((cmd + 16) & !3) << (((cmd + 16) & 3) * 8)) >> 16) as u64;
        let base = rd64(table + 8);
        let mut bits = 0;
        if count as i32 > 0 {
            let mut flag = base + first * 16 + 7;
            let end = base + (first + count) * 16 + 7;
            while flag != end {
                if byte_in_doubleword(flag) != 0 {
                    let shift = byte_in_doubleword(flag - 2);
                    bits |= rd64(flag + 1) << shift;
                }
                flag += 16;
            }
        }
        bits
    }
}

/// 0x4653c: Adds a gigabit Ethernet component record (type 53) for the widget at `base`, slot `slot`, under `parent` and
/// gives it `class`: the record takes the low byte of the word at 0x20008 of the slot's registers and 32 bytes from pool 2
/// (+48; -1 from 0x53fb0 prints a warning, the record is still returned). 0 with a warning when no record can be taken.
#[unsafe(export_name = "rb_fn_4653c")]
#[unsafe(link_section = ".text.fn_4653c")]
#[inline(never)]
pub unsafe extern "C" fn add_gige_record(base: u64, parent: u64, slot: u64, class: u64) -> u64 {
    unsafe {
        // Volatile stack slots: left to itself the compiler saves four more registers than SGI's three.
        let mut keep = MaybeUninit::<[u64; 3]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        crate::hw::sgi_write(k.add(1), slot);
        crate::hw::sgi_write(k.add(2), class);
        crate::hw::sgi_write(k, base);
        let node = rd16(parent + 32) as i16 as u64;
        let rec = fn_54494(node, parent);
        if rec == 0 {
            fn_680cc(g!(-29032i32).wrapping_add(29728), node);
            return 0;
        }
        wr16(rec + 34, node as u16);
        wr8(rec + 2, 53);
        wr8(rec, crate::hw::sgi_read(k.add(2)) as u8);
        wr64(rec + 16, !0);
        let slot = crate::hw::sgi_read(k.add(1));
        let base = crate::hw::sgi_read(k);
        wr8(rec + 24, slot as u8);
        wr32(rec + 28, 1);
        wr8(rec + 32, (base >> 24) as u8);
        let word = rd32(base.wrapping_add(((slot as u32) << 12) as i32 as u64).wrapping_add(0x20008));
        wr64(rec + 40, 0);
        wr8(rec + 3, word as u8);
        let heap = fn_53fb0(node, 2, 32) as i32;
        wr32(rec + 48, heap as u32);
        if heap == -1 {
            fn_680cc(g!(-29032i32).wrapping_add(29776), node);
        }
        rec
    }
}

/// 0x50758: Starts the request record of the board information reader (0x508a0, or a caller of the same shape) in a 1,472-byte
/// stack buffer (0x503bc from `src` and `arg`): 6 unless `flags` has a bit of 0x300. With 0x100 it hands the buffer to
/// 0x4fd80 and gives its result. With 0x200 it claims an entry of the buffer (0x640f4) and, for `flags` 0x200 and 0x210 only,
/// runs 0x502d8 (0x200 only, on the doubleword at +0 of `rec`) and 0x500a8 (on the one at +8) on it, releases it (0x63e18)
/// and gives the first non-zero result. 1 when no entry can be claimed; 6 for any other `flags`.
#[unsafe(export_name = "rb_fn_50758")]
#[unsafe(link_section = ".text.fn_50758")]
#[inline(never)]
pub unsafe extern "C" fn fill_board_info_request(rec: u64, src: u64, arg: u64, flags: u64) -> u64 {
    unsafe {
        if flags & 0x300 == 0 {
            return 6;
        }
        let mut buf = MaybeUninit::<[u64; 184]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        match flags & 0xF00 {
            0x100 => {
                fn_503bc(buf, src, arg);
                fn_4fd80(rec, buf, flags)
            }
            0x200 => {
                fn_503bc(buf, src, arg);
                let entry = fn_640f4(buf, 0x0FFF_F000);
                if entry < 0 {
                    return 1;
                }
                let mut mode = 0;
                if flags == 0x200 {
                    let r = fn_502d8(buf, entry as u64, 1, rd64(rec));
                    if r != 0 {
                        fn_63e18(buf, entry as u64);
                        return r;
                    }
                    mode = 1;
                } else if flags != 0x210 {
                    fn_63e18(buf, entry as u64);
                    return 6;
                }
                let r = fn_500a8(buf, entry as u64, mode, rd64(rec + 8));
                fn_63e18(buf, entry as u64);
                r
            }
            _ => 6,
        }
    }
}

/// 0x51a98: Finds a record in the chain at the head the node's block holds at +20 (the block's pointer is at 0x2048 of its
/// register space, the node in bits 39:33): the one whose key at +24 is `key` (0x50cec), or for -1 the first of kind 49
/// (0x5442c), then its first slot of kind 9 (0x58a88). Stores the record through `rec_out` and the slot through `slot_out`
/// when they are not zero and gives 0; -1 when either is missing.
#[unsafe(export_name = "rb_fn_51a98")]
#[unsafe(link_section = ".text.fn_51a98")]
#[inline(never)]
pub unsafe extern "C" fn find_node_record_and_slot(node: u64, key: u64, rec_out: u64, slot_out: u64) -> i64 {
    unsafe {
        const SPACE: u64 = 0x9600_0000_0000_0000;
        const MASK: u64 = 0xFF_FFFF_FFFF;
        let shifted = node << 33;
        let block = SPACE.wrapping_add(shifted);
        let head = rd32((block | (rd64((block | 0x2000) + 72) & MASK)) + 20) as i32;
        let at = if head == 0 { 0 } else { SPACE | (MASK & (head as i64 as u64).wrapping_add(shifted)) };
        let rec = if key == !0 { fn_5442c(at, 49) } else { fn_50cec(at, key) };
        if rec == 0 {
            return -1;
        }
        let slot = fn_58a88(rec, 0, 9);
        if slot == 0 {
            return -1;
        }
        if rec_out != 0 {
            wr64(rec_out, rec);
        }
        if slot_out != 0 {
            wr64(slot_out, slot);
        }
        0
    }
}

/// 0x5860c: Writes 1 to the register at the global pointer table's base plus 0x200000 + `index` * 16,384 of this node's block
/// (the node in bits 39:33) and waits for its bit 0 to differ from what it held before, up to `timeout` counter units
/// (0x6b73c), polling the console for an interrupt key (0x5c3c4) between reads. Each read goes to `*out`. 0 when the bit
/// changed, -1 on the key or the timeout.
#[unsafe(export_name = "rb_fn_5860c")]
#[unsafe(link_section = ".text.fn_5860c")]
#[inline(never)]
pub unsafe extern "C" fn write_one_and_wait_for_change(index: u64, timeout: u64, out: u64) -> i64 {
    unsafe {
        let base = g!(-32424);
        let mut key = c64!(0u64);
        let cell = &mut key as *mut u64 as u64;
        let offset = (((index as u32) << 14) | 0x20_0000) as u64;
        let before = rd64(base + (offset | (fn_6b5d0() << 33)));
        wr64(base + (offset | (fn_6b5d0() << 33)), 1);
        let deadline = timeout.wrapping_add(fn_6b73c());
        loop {
            let now = rd64(base + (offset | (fn_6b5d0() << 33)));
            wr64(out, now);
            if (now ^ before) & 1 != 0 {
                break;
            }
            if fn_5c3c4(cell) != 0 {
                asm!("/* key */", options(nomem, nostack));
                return -1;
            }
            if fn_6b73c() >= deadline {
                return -1;
            }
        }
        0
    }
}

/// 0x68ad8: Sends the controller `dev` the name `name` (0x44a10, number 1) in a 12-character piece copied to a stack buffer and
/// ended with a zero, for at most one piece however long the name is and none when it is empty; the first negative result is
/// returned, else 0.
#[unsafe(export_name = "rb_fn_68ad8")]
#[unsafe(link_section = ".text.fn_68ad8")]
#[inline(never)]
pub unsafe extern "C" fn send_name_first_piece(dev: u64, name: u64) -> i64 {
    unsafe {
        let pieces = ((fn_675a0(name) + 11) / 12) as i32;
        let count = if pieces > 1 { 1 } else { pieces };
        let mut buf = MaybeUninit::<[u8; 16]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        let mut from = name;
        for n in 1..=count {
            fn_45208(buf, from, 12);
            wr8(buf + 12, 0);
            let r = fn_44a10(dev, buf, n as u64);
            if r < 0 {
                return r;
            }
            from += 12;
        }
        0
    }
}

/// 0x3cefc: Sends the byte `c` through this slice's console channel: nothing (0) unless the slice's enable level is up in the
/// processor interface's pending registers; a newline goes as 13 then 10 through the pointer at gp-30400, 256 and up less 256.
/// It waits up to 100,000 microseconds for the slice's busy level to drop, then stores the byte in the slice's word at the
/// node's register block and raises the slice's request level. 0, or -1 when the carriage return is refused.
#[unsafe(export_name = "rb_fn_3cefc")]
#[unsafe(link_section = ".text.fn_3cefc")]
#[inline(never)]
pub unsafe extern "C" fn put_char_slice_console(c: i64) -> i64 {
    unsafe {
        let slice = gp_call!(-31424, () -> u64,);
        let mut which = slice & 1;
        asm!("/* {0} */", inout(reg) which, options(pure, nomem, nostack));
        let up = if which < 48 { rd64(g!(-32168)) >> (which + 16) } else { rd64(g!(-32160)) >> (which - 48) };
        if up & 1 == 0 {
            return 0;
        }
        let mut low = c as u32;
        if c < 256 {
            if c == 10 {
                let put: unsafe extern "C" fn(i64) -> i64 = core::mem::transmute(g!(-30400));
                if put(13) < 0 {
                    return -1;
                }
            }
        } else {
            low = low.wrapping_sub(256);
            asm!("/* {0} */", inout(reg) low, options(pure, nomem, nostack));
        }
        let deadline = gp_call!(-30480, () -> u64,).wrapping_add(100_000);
        let low_bank = g!(-32168);
        let high_bank = g!(-32160);
        loop {
            let busy = if which < 52 { rd64(low_bank) >> (which + 12) } else { rd64(high_bank) >> (which - 52) };
            if busy & 1 == 0 || gp_call!(-30480, () -> u64,) >= deadline {
                break;
            }
        }
        let node = gp_call!(-30944, () -> u64,);
        let at = (node << 33) | ((slice as i32) << 2) as i64 as u64 + g!(-32152);
        wr32(at, low);
        wr64(g!(-32144), which + 12 | 0x100);
        0
    }
}

/// 0x39244: Writes `value` as text at `buf` in base `radix` (2, 8, 10 or 16; anything else gives an empty string), with the
/// number-to-text routine at gp-30888: `bits` is the width of the value, which sets the digit count (base 2: one per bit; 8: a
/// third of it, rounded up; 16: a quarter), and a non-zero `prefix` puts `0b`, `0` or `0x` first. Base 10 prints 20 digits and
/// shifts the text down over its leading zeros, keeping one digit.
#[unsafe(export_name = "rb_fn_39244")]
#[unsafe(link_section = ".text.fn_39244")]
#[inline(never)]
pub unsafe extern "C" fn format_number_with_prefix(buf: u64, radix: u64, value: u64, bits: u64, prefix: u64) {
    unsafe {
        let digits: unsafe extern "C" fn(u64, u64, u64, u64) = core::mem::transmute(g!(-30888));
        let at = buf;
        let width = bits;
        let bits = bits as i32;
        match radix {
            2 => {
                let mut at = at;
                if prefix != 0 {
                    wr8(at + 1, b'b');
                    wr8(at, b'0');
                    at += 2;
                }
                digits(at, 2, value, width);
            }
            8 => {
                let mut at = at;
                if prefix != 0 {
                    wr8(at, b'0');
                    at += 1;
                }
                digits(at, 8, value, ((bits + 2) / 3) as u64);
            }
            10 => {
                digits(buf, 10, value, 20);
                let mut from = buf;
                if rd8(buf) == b'0' && rd8(buf + 1) != 0 {
                    loop {
                        let next = rd8(from + 1);
                        from += 1;
                        if next != b'0' || rd8(from + 1) == 0 {
                            break;
                        }
                    }
                }
                let mut to = buf;
                loop {
                    let ch = rd8(from);
                    from += 1;
                    wr8(to, ch);
                    to += 1;
                    if ch == 0 {
                        break;
                    }
                }
            }
            16 => {
                let mut at = at;
                if prefix != 0 {
                    wr8(at + 1, b'x');
                    wr8(at, b'0');
                    at += 2;
                }
                digits(at, 16, value, ((bits + 3) / 4) as u64);
            }
            _ => wr8(buf, 0),
        }
    }
}

/// 0x38eb0: Reads the number at `text`: an optional sign, then decimal, `0x` or `0X` hex (every letter and digit taken as a
/// digit), `0b` or `0B` binary, or a leading `0` for octal, ending at the first character that does not fit; a following `k`,
/// `m` or `g` (lowercase) multiplies by 2^10, 2^20 or 2^30 and is consumed. The address after the number goes to `*end` when
/// `end` is not null. A text that starts with no digit gives 0.
#[unsafe(export_name = "rb_fn_38eb0")]
#[unsafe(link_section = ".text.fn_38eb0")]
#[inline(never)]
pub unsafe extern "C" fn parse_size_number(text: u64, end: u64) -> i64 {
    unsafe {
        let mut at = text;
        let mut c = rd8(at);
        let mut negative = false;
        if c == b'-' {
            at += 1;
            negative = true;
            c = rd8(at);
        } else if c == b'+' {
            at += 1;
            c = rd8(at);
        }
        let mut v: i64 = 0;
        if (b'1'..=b'9').contains(&c) {
            loop {
                v = v * 10 + c as i64 - 48;
                at += 1;
                c = rd8(at);
                if !(b'0'..=b'9').contains(&c) {
                    break;
                }
            }
        } else if c == b'0' {
            c = rd8(at + 1);
            at += 1;
            if c == b'x' || c == b'X' {
                at += 1;
                c = rd8(at);
                while c.is_ascii_alphanumeric() {
                    let d = if c >= b'a' { c - 87 } else if c >= b'A' { c - 55 } else { c - 48 };
                    v = (v << 4) + d as i64;
                    at += 1;
                    c = rd8(at);
                }
            } else if c == b'b' || c == b'B' {
                at += 1;
                c = rd8(at);
                while c == b'0' || c == b'1' {
                    v = v * 2 + c as i64 - 48;
                    at += 1;
                    c = rd8(at);
                }
            } else {
                while (b'0'..=b'7').contains(&c) {
                    v = (v << 3) + c as i64 - 48;
                    at += 1;
                    c = rd8(at);
                }
            }
        }
        match c {
            b'g' => {
                v <<= 30;
                at += 1;
            }
            b'm' => {
                v <<= 20;
                at += 1;
            }
            b'k' => {
                v <<= 10;
                at += 1;
            }
            _ => {}
        }
        if end != 0 {
            wr64(end, at);
        }
        if negative { v.wrapping_neg() } else { v }
    }
}

/// 0x65670: Posts the code `code` and quiesces the node: stores it in both processors' mailbox words at 0x9200000001000108 and +8
/// (the running processor's first, then the other's, each followed by 0x6b54c), masks bits 4 to 6 of the register at
/// 0x9200000001400150, zeroes 0x9200000001608000, sets bit 35 of the register after it, and zeroes the two words at +0x50 and +0x58
/// of this node's block at 0x1800000 (bit 1 of the id register at 0x9200000001000020) or 0x1a00000 and of 0x1000000, which of the
/// pair by bit 0 of the id.
#[unsafe(export_name = "rb_fn_65670")]
#[unsafe(link_section = ".text.fn_65670")]
#[inline(never)]
pub unsafe extern "C" fn post_stop_code(code: u64) {
    unsafe {
        const NODE: u64 = 0x9200_0000_0100_0000;
        let id = rd64(NODE + 0x20) as i32;
        wr64(NODE + 0x108 + (rd64(NODE + 0x20) & 1) * 8, code);
        fn_6b54c(code);
        wr64(NODE + 0x108 + (rd64(NODE + 0x20) & 1 == 0) as u64 * 8, code);
        fn_6b54c(code);
        for bit in 0..3 {
            let mask = rd64(0x9200_0000_0140_0150);
            wr64(0x9200_0000_0140_0150, mask & !(0x10 << bit));
        }
        let (first, second) = if id & 1 != 0 { (0x50, 0x58) } else { (0x58, 0x50) };
        wr64(0x9200_0000_0160_8000, 0);
        let word = rd64(0x9200_0000_0160_8008);
        wr64(0x9200_0000_0160_8008, word | 1 << 35);
        let block = if id & 2 != 0 { 0x9200_0000_0180_0000u64 } else { 0x9200_0000_01A0_0000 };
        wr64(block + (fn_6b5d0() << 33) + 0x50, 0);
        wr64(block + (fn_6b5d0() << 33) + 0x58, 0);
        wr64(NODE + first, 0);
        wr64(NODE + second, 0);
    }
}

/// `x` cut to 40 bits under the heap segment tag 0x96 in the top byte; in assembly so the compiler leaves the constants
/// to each use instead of keeping them live across the calls.
#[inline(always)]
unsafe fn heap_address(x: u64) -> u64 {
    unsafe {
        let mut x = x;
        asm!("dsll {x}, {x}, 24", "dsrl {x}, {x}, 24", "li {t}, -53", "dsll32 {t}, {t}, 25", "or {x}, {x}, {t}",
            x = inout(reg) x, t = out(reg) _, options(pure, nomem, nostack));
        x
    }
}

/// 0x59c40: Finds the first router entry (type 1) in this node's table of 1,024-byte entries (count at +8, base at gp-32440) and
/// names the records around it with the router board's text: the entry's link must lead to a type 2 entry whose highest port
/// to a type 1 entry (1 to 8) is the entry's own number at +0x32. The board text (0x509b8, printed through 0x67d4c) is then copied
/// to the heap of this node for the record the type 2 entry's node holds, unless that record's flag 4 is set, and for the
/// record of each other node among the 8 links of the first record (a type 0x11 component of a node other than this one).
#[unsafe(export_name = "rb_fn_59c40")]
#[unsafe(link_section = ".text.fn_59c40")]
#[inline(never)]
pub unsafe extern "C" fn copy_router_board_text() {
    unsafe {
        let mut text = MaybeUninit::<[u8; 512]>::uninit();
        let text = text.as_mut_ptr() as *mut u8;
        let mut slot = 0u64;
        let mut slot2 = 0u64;
        let mut rec = MaybeUninit::<u64>::uninit();
        let mut rec2 = MaybeUninit::<u64>::uninit();
        *text = 0;
        let table = (fn_6b5d0() << 33) | g!(-32440);
        let mut entry = table;
        let mut n = 0;
        while n < rd32(table + 8) as i32 {
            if rd8(entry + 0x20) == 1 {
                let link = rd16(entry + 0x30) as i16 as i64;
                if link == -1 {
                    return;
                }
                let target = table.wrapping_add((link << 10) as u64);
                if rd8(target + 0x20) != 2 {
                    return;
                }
                let mut best = -1i32;
                let mut port = 1;
                let mut at = target + 0x20;
                loop {
                    let far = rd16(at + 0x20) as i16 as i64;
                    if far != -1 && rd8(table.wrapping_add((far << 10) as u64) + 0x20) == 1 {
                        best = port;
                    }
                    at += 16;
                    if at == target + 0xa0 {
                        break;
                    }
                    port += 1;
                }
                if best == -1 || best as i64 as u64 != rd8(entry + 0x32) as u64 {
                    return;
                }
                fn_509b8(link as u64, text as u64);
                fn_67d4c(g!(-28872) + 3384, text as u64);
                let node = fn_6b5d0();
                if fn_51a98(node, rd64(target + 0x28), rec.as_mut_ptr() as u64, &mut slot as *mut u64 as u64) != 0 {
                    return;
                }
                let slot_at = crate::hw::sgi_read(&slot);
                if slot_at == 0 {
                    return;
                }
                if rd8(rd64(rec.as_ptr() as u64) + 9) & 4 == 0 {
                    wr16(slot_at + 0x22, fn_6b5d0() as u16);
                    let home = fn_6b5d0();
                    let heap = fn_50934(home, fn_675a0(text as u64) as i32 as u64);
                    wr32(slot_at + 0x90, heap as u32);
                    if heap != 0 {
                        let dst = (rd32(slot_at + 0x90) as i32 as i64 as u64).wrapping_add(fn_6b5d0() << 33);
                        fn_675c8(heap_address(dst), text as u64);
                    }
                }
                let mut off = 0;
                while off != 64 {
                    let slot2_addr = &mut slot2 as *mut u64 as u64;
                    let rec2_addr = rec2.as_mut_ptr() as u64;
                    let mut text_addr = text as u64;
                    asm!("/* {0} */", inout(reg) text_addr, options(nomem, nostack));
                    if rd16(slot_at + off + 0x50) as i16 != -1 {
                        let me = fn_6b5d0();
                        let other = rd16(slot_at + off + 0x50) as i16 as i64 as u64;
                        if me != other {
                            let comp = heap_address((rd32(slot_at + off + 0x54) as i32 as i64 as u64).wrapping_add(other << 33));
                            if rd8(comp + 5) == 0x11 {
                                let unit = rd16(comp + 0x20) as i16 as i64 as u64;
                                let found = fn_51a98(unit, rd64(target + 0x28), rec2_addr, slot2_addr);
                                let slot2_at = crate::hw::sgi_read(&slot2);
                                if found == 0 && slot2_at != 0 {
                                    wr16(slot2_at + 0x22, rd16(comp + 0x20));
                                    let len = fn_675a0(text_addr) as i32 as u64;
                                    let heap = fn_50934(rd16(comp + 0x20) as i16 as i64 as u64, len);
                                    wr32(slot2_at + 0x90, heap as u32);
                                    if heap != 0 {
                                        let dst = heap.wrapping_add((rd16(comp + 0x20) as i16 as i64 as u64) << 33);
                                        fn_675c8(heap_address(dst), text_addr);
                                    }
                                }
                            }
                        }
                    }
                    off += 8;
                }
                return;
            }
            fn_50b14(0);
            n += 1;
            entry += 1024;
        }
    }
}

/// 0x5e4fc: Gives the byte at +0x28 that the neighbours of a router entry agree on, from the table of 1,024-byte entries at
/// `table`: the entry `index` links (halfword at +0x30) to an entry whose byte is the answer when that is type 1; when it is a router
/// its neighbours (0x53364, all 8 ports) without bit 16 of the word at +0x24 are listed, and the first one whose byte most of
/// those share (0x53314) gives it. -1 when there is no link or no such neighbour.
#[unsafe(export_name = "rb_fn_5e4fc")]
#[unsafe(link_section = ".text.ovf.fn_5e4fc")]
#[inline(never)]
pub unsafe extern "C" fn majority_neighbour_tag(table: u64, index: u64) -> i64 {
    unsafe {
        let link = rd16(table + (index << 10) + 0x30) as i16 as i64;
        if link == -1 {
            return -1;
        }
        let target = table.wrapping_add((link << 10) as u64);
        if rd8(target + 0x20) == 1 {
            return rd8(target + 0x28) as i8 as i64;
        }
        let mut near = MaybeUninit::<[i32; 8]>::uninit();
        let near = near.as_mut_ptr() as *mut i32;
        let mut kept = MaybeUninit::<[i32; 8]>::uninit();
        let kept = kept.as_mut_ptr() as *mut i32;
        let mut same = MaybeUninit::<[u32; 8]>::uninit();
        let same = same.as_mut_ptr() as *mut u32;
        for k in 0..8 {
            crate::hw::sgi_write(near.add(k), -1);
        }
        fn_53364(table, link as u64, 0xFF, near as u64);
        let mut put = kept;
        let mut read = near;
        loop {
            let n = crate::hw::sgi_read(read);
            read = read.add(1);
            if n != -1 && rd32(table.wrapping_add((n as i64 as u64) << 10) + 0x24) & 0x10000 == 0 {
                crate::hw::sgi_put(put, n);
                put = put.add(1);
            }
            if read == near.add(8) {
                break;
            }
        }
        let count = put.offset_from(kept) as i32;
        let mut pick = kept;
        while pick != put {
            let entry = table.wrapping_add((crate::hw::sgi_get(pick) as i64 as u64) << 10);
            pick = pick.add(1);
            let key = rd8(entry + 0x28);
            let mut from = kept;
            let mut to = same;
            loop {
                crate::hw::sgi_put(to, (rd8(table.wrapping_add((crate::hw::sgi_get(from) as i64 as u64) << 10) + 0x28) == key) as u32);
                from = from.add(1);
                to = to.add(1);
                if from == put {
                    break;
                }
            }
            if fn_53314(count, same as u64) != 0 {
                return rd8(entry + 0x28) as i8 as i64;
            }
        }
        -1
    }
}
