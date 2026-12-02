//! Routines whose subsystem is a module another change was working on (see subsystems.tsv): table callbacks that do nothing,
//! the CPU clock report, the error dump with the print routine, the router counters and serial number commands, the bridge
//! error dump, the symbol lookup and dump command, the processor setting decoder, the remote scratch register test, the sleeper
//! list, the controller revision read, the node ID, vector read, slave restart and zero memory commands and the BIST
//! failure collector. Scenarios are in
//! tools/ip27prom-diff/scenarios_ip35_unknown_r6.py, scenarios_ip35_unknown_r9.py and scenarios_ip35_unknown_r10.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64};

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

const POOL: u64 = 0xC000_0000_1FC7_6FA8;

unsafe extern "C" {
    fn fn_03c40(n: u64) -> u64;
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
    fn fn_46268(start: u64, end: u64) -> u64;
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
        r.write(0xC000_0000_1FC6_80CC);
        (r.add(1) as *mut u32).write(0);
        (r.add(1) as *mut u32).add(1).write(1);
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
        r.write(0xC000_0000_1FC6_80CC);
        (r.add(1) as *mut u32).write(0);
        (r.add(1) as *mut u32).add(1).write(5);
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
pub unsafe extern "C" fn dump_hardware_state_default(a0: u64) -> u64 {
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
        asm!("ld {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        v
    }
}

/// `lw` of `a + OFF`, sign-extended.
#[inline(always)]
unsafe fn lw<const OFF: i32>(a: u64) -> i32 {
    unsafe {
        let v: i64;
        asm!("lw {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        v as i32
    }
}

/// `lwu` of `a + OFF`: the zero-extending word load the compiler otherwise builds from `lw` and two shifts.
#[inline(always)]
unsafe fn lwu<const OFF: i32>(a: u64) -> u64 {
    unsafe {
        let v: u64;
        asm!("lwu {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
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
            r.add(1).write(addr);
            if fn_1a684(r as u64) >= 0 {
                let end = r.add(1).read();
                let len = (r.add(2) as *const u32).read() as i32 as i64 as u64;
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
                fn_680cc(POOL + 992, out.assume_init());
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
        fn_6b99c(core::ptr::read_volatile(cp.add(13)));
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
        let (a, b) = (words.read(), words.add(1).read());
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
        core::ptr::write_volatile(v.as_mut_ptr(), (v.assume_init() & mask) | (id << 32));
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
            (pool + 6944, v.assume_init())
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
