//! The debug monitor subsystem (see subsystems.tsv): command handlers, the help text and the node word accessors they
//! use. Scenarios are in tools/promdiff/scenarios_ip35_monitor1.py.

use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8, SgiPtr as _, SgiPtrMut as _, SgiPlain as _, SgiPlainMut as _};
use crate::{c32, c64};

/// The address of a word of the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
/// The mapped flash window at the data records after the string pool (`data_89a20`).
const RECORDS: u64 = 0xC000_0000_1FC8_A958;
/// The same window from the start of the data after the code, where the pointer words the monitor prints live.
const DATA: u64 = 0xC000_0000_1FD3_A958;
/// The node register block: a node's registers are at `NODE_BLOCK + (node << 33)`.
const NODE_BLOCK: u64 = 0x9200_0000_0180_0000;
/// The node's word window: `PORT_WORDS | (node << 33)` plus four bytes per port.
const PORT_WORDS: u64 = 0x9600_0000_020D_F200;
/// The local node's block at +0x2000 (node number in bits 39:33): its record pointer is the doubleword at +208.
const LOCAL_BLOCK: u64 = 0x9600_0000_0000_2000;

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

/// `lw`: a word read, sign-extended. The compiler cannot see that a volatile `i32` load already is, and adds a `sll`.
#[inline(always)]
unsafe fn lw<const OFFSET: i32>(address: u64) -> u64 {
    unsafe {
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("lw {v}, {o}({a})", v = out(reg) v, a = in(reg) address, o = const OFFSET, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lw_at(address.wrapping_add(OFFSET as i64 as u64));
        }
        v
    }
}

/// `lbu`: a byte read, zero-extended. The compiler tests a loaded byte after masking it again.
#[inline(always)]
unsafe fn lbu(address: u64) -> u64 {
    unsafe {
        let v: u64;
        asm!("lbu {v}, 0({a})", v = out(reg) v, a = in(reg) address, options(readonly, nostack, preserves_flags));
        v
    }
}

/// `lwu`: the zero-extended word at `$address + OFFSET`, as one instruction.
#[inline(always)]
unsafe fn lwu_at<const OFFSET: i32>(address: u64) -> u64 {
    unsafe {
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("lwu {v}, {o}({a})", v = out(reg) v, a = in(reg) address, o = const OFFSET, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lwu_at(address.wrapping_add(OFFSET as i64 as u64));
        }
        v
    }
}

/// `NODE_REGISTERS`, built where it is used: held across a call the constant costs a saved register.
#[inline(always)]
unsafe fn node_registers() -> u64 {
    unsafe {
        let v: u64;
        asm!("li {v}, -55", "dsll32 {v}, {v}, 25", v = out(reg) v, options(nomem, nostack));
        v
    }
}

/// The register at which bits 15:12 name the platform (4 for the IP34, 8 for the IP45, else the IP35).
const PLATFORM: u64 = 0x9000_0000_1400_0000;
/// A node's register block base; the node number goes in bits 39:33.
const NODE_REGISTERS: u64 = 0x9200_0000_0000_0000;
/// The string pool from its start; `POOL` is 0x8000 on from it.
const STRINGS: u64 = 0xC000_0000_1FC6_EFA8;

unsafe extern "C" {
    fn fn_58c34(name: u64, number: u64, flags: u64);
    fn fn_32e38(ctx: u64, start: u64, end: u64, mode: u64, buf: u64, n: u64) -> i64;
    fn fn_5c2c0(ctx: u64, start: u64, end: u64);
    fn fn_33b10(nasid: u64, cpu: u64, enable: u64, temporary: u64) -> i64;
    fn fn_336dc(nasid: u64, text: u64, enable: u64);
    fn fn_64198(dst: u64, len: u64);
    fn fn_667f0(a: u64, b: u64) -> u64;
    fn fn_67518(s: u64) -> u64;
    fn fn_2cf10() -> u64;
    fn fn_38ba8(args: u64, mode: u64) -> u64;
    fn fn_03a14(v: u64);
    fn fn_03a20() -> u64;
    fn fn_03a44(flag: u64) -> u64;
    fn fn_3c7a4(args: u64, buf: u64);
    fn fn_3d28c(args: u64) -> u64;
    fn fn_3d648(index: u64, offset: u64, table: u64) -> u64;
    fn fn_3d65c(index: u64, table: u64) -> u64;
    fn fn_3d66c(index: u64, table: u64) -> u64;
    fn fn_3d304(state: u64, rows: u64) -> u64;
    fn fn_41d8c(node: u64, a1: u64);
    fn fn_43968(buf: u64, n: u64) -> u64;
    fn fn_64f90(node: u64, name: u64, value: u64, flags: u64) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_6b73c() -> u64;
    fn fn_14b84();
    fn fn_28050(node: u64, table: u64);
    fn fn_14d9c(node: u64, which: u64, value: u64) -> u64;
    fn fn_14f58(node: u64, which: u64) -> i64;
    fn fn_3c9ac(c: u64);
    fn fn_43770(node: u64, which: u64, on: u64);
    fn fn_14ac8(top: u64);
    fn fn_41c18(query: u64) -> i64;
    fn fn_41d34(hook: u64);
    fn fn_41e58(a: u64);
    fn fn_50c9c() -> u64;
    fn fn_50cc4() -> i64;
    fn fn_64f48() -> u64;
    fn fn_697bc(record: u64) -> u64;
    fn fn_6b79c(microseconds: u64);
    fn fn_683b8(text: u64, end: u64, base: u64) -> u64;
    fn fn_03b28() -> u64;
    fn fn_03c40(n: u64) -> u64;
    fn fn_03d68(n: u64, value: u64);
    fn fn_04474();
    fn fn_05e70(address: u64) -> u64;
    #[cfg(free_link)]
    #[link_name = "rb_fn_01a24_at_1e8"]
    fn handler_1c0c();
    fn fn_156ec();
    fn fn_15218(want: u64, start: u64, bytes: u64) -> i64;
    fn fn_15480(want: u64, start: u64, bytes: u64) -> i64;
    fn fn_15b0c(buf: u64, premium: u64, entry: u64);
    fn fn_15fac(premium: u64, address: u64, entry: u64);
    fn fn_161d0(a: u64, b: u64, c: u64) -> u64;
    fn fn_2f744(address: u64, len: u64) -> u64;
    fn fn_3d2d4(c: u64);
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_5c3c4(deadline: u64) -> u64;
    fn fn_647c8() -> u64;
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_675a0(s: u64) -> u64;
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    #[link_name = "fn_680cc"]
    fn fn_680cc_one(fmt: u64, a: u64) -> u64;
    fn fn_03ad4() -> u64;
    fn fn_1af0c(node: u64, buf: u64) -> i64;
    fn fn_1af14(node: u64, buf: u64) -> i64;
    fn fn_1b014(node: u64, a: u64, b: u64) -> i64;
    fn fn_1b134(m: u64);
    fn fn_1b4d8(code: i64) -> u64;
    fn fn_1b714(node: u64, address: i32, out: u64, n: u64) -> i64;
    fn fn_1bd00(node: i64, cpu: u64, print: u64);
    fn fn_28d04(node: u64, first: u64, second: u64) -> i64;
    fn fn_2cdc0(i: u64) -> u64;
    fn fn_2cde4() -> u64;
    fn fn_57264(s: u64, c: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_6b934(old: u64, new: u64) -> u64;
    fn fn_6b99c(value: u64);
    fn fn_39c60(table: u64, cmd: u64, address: u64, value: u64, kind: u64) -> u64;
    fn fn_39b1c(table: u64, cmd: u64) -> u64;
    fn fn_3999c(offset: u64, node: u64, second: u64) -> u64;
    fn fn_3c688() -> u64;
    fn fn_39d54(name: u64) -> u64;
    fn fn_39fd0(address: u64, first: u64, second: u64, mode: u64) -> u64;
    fn fn_3a258(address: u64, size: u64, value: u64);
    fn fn_3a464(address: u64, size: u64) -> u64;
    fn fn_3a4c0(args: u64, address: u64);
    fn fn_3b6ac(table: u64, cmd: u64, a: u64, b: u64, digits: u64, value: u64, print: u64);
    fn fn_39244(buf: u64, digits: u64, value: u64, width: u64, flag: u64);
    fn fn_3915c(text: u64, out_a: u64, out_b: u64);
    fn fn_3d780(name: u64) -> u64;
    fn fn_3d948(args: u64, value: u64);
    fn fn_03e90(n: u64) -> u64;
    fn fn_03084();
    fn fn_041f8(buf: u64);
    fn fn_04224(buf: u64);
    #[link_name = "fn_0411c"]
    fn fn_0411c_call(entry: u64, first: u64, second: u64, flags: u64, stack: u64) -> u64;
    fn fn_05824(a: u64, b: u64, c: u64, d: u64, routine: u64, gp: u64) -> u64;
    fn fn_05468() -> !;
    fn fn_43988(text: u64);
    fn fn_3c9e0(value: u64);
    fn fn_43c78() -> u64;
    fn fn_2ce84(register: u64, value: u64) -> u64;
    fn fn_2cea8() -> u64;
    fn fn_03a38() -> u64;
    fn fn_67dc8(buf: u64, n: u64, c: u64, d: u64) -> u64;
    fn fn_3d47c(dst: u64, src: u64) -> u64;
    fn fn_41fb8(a: u64, b: u64, n: u64) -> u64;
    fn fn_3dea8(args: u64, push: u64, value: u64);
    fn fn_3dc94(ctx: u64, table: u64, name: u64, flag: u64) -> u64;
    fn fn_3d504(args: u64, name: u64, partial: u64) -> u64;
    fn fn_3d69c(cursor: u64, table: u64, strings: u64, count: u64) -> i64;
    fn fn_3ee40(token: u64, ctx: u64, nested: u64) -> u64;
    fn fn_41b60(rec: u64, start: u64) -> u64;
}

/// 0x1af0c: Does nothing and returns 0.
#[unsafe(export_name = "rb_fn_1af0c")]
#[unsafe(link_section = ".text.fn_1af0c")]
#[inline(never)]
pub unsafe extern "C" fn return_zero_a() -> u64 {
    0
}

/// 0x1af14: Does nothing and returns 0.
#[unsafe(export_name = "rb_fn_1af14")]
#[unsafe(link_section = ".text.fn_1af14")]
#[inline(never)]
pub unsafe extern "C" fn return_zero_b() -> u64 {
    0
}

/// 0x1b014: Does nothing and returns 0.
#[unsafe(export_name = "rb_fn_1b014")]
#[unsafe(link_section = ".text.fn_1b014")]
#[inline(never)]
pub unsafe extern "C" fn return_zero_c() -> u64 {
    0
}

/// 0x1b714: Does nothing and returns -1.
#[unsafe(export_name = "rb_fn_1b714")]
#[unsafe(link_section = ".text.fn_1b714")]
#[inline(never)]
pub unsafe extern "C" fn return_minus_one() -> i64 {
    -1
}

/// 0x3d648: The word at +8 of the 16-byte entry `index` of the table at `table`, plus `offset`.
#[unsafe(export_name = "rb_fn_3d648")]
#[unsafe(link_section = ".text.fn_3d648")]
#[inline(never)]
pub unsafe extern "C" fn table_entry_address(index: u64, offset: u64, table: u64) -> u64 {
    unsafe {
        let base: u64;
        // `lwu`: left to itself the compiler zero-extends the word in two more instructions.
        #[cfg(target_endian = "big")]
        asm!("lwu {b}, 8({e})", b = out(reg) base, e = in(reg) table.wrapping_add(index << 4), options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            base = crate::hw::lwu_at(table.wrapping_add(index << 4).wrapping_add(8));
        }
        base.wrapping_add(offset)
    }
}

/// 0x14b84: Toggles kernel symbol table lookup, bit 13 of `$f0`: when set, says lookup is off and clears it; else sets it
/// and says so when the local node's record (pointer at +208 of its block) has a table pointer at +48, and says the
/// information is not available when it has none.
#[unsafe(export_name = "rb_fn_14b84")]
#[unsafe(link_section = ".text.fn_14b84")]
#[inline(never)]
pub unsafe extern "C" fn toggle_symbol_lookup() {
    unsafe {
        if fn_03a20() & 0x2000 != 0 {
            fn_680cc(rd64(DATA + 23712));
            fn_03a14(fn_03a20() & !0x2000);
            return;
        }
        let rec = rd64((LOCAL_BLOCK | (fn_6b5d0() << 33)).wrapping_add(208));
        if rec != 0 {
            let rec = rd64((LOCAL_BLOCK | (fn_6b5d0() << 33)).wrapping_add(208));
            if rd64(rec + 48) != 0 {
                fn_680cc(rd64(DATA + 23720));
                fn_03a14(fn_03a20() | 0x2000);
                return;
            }
        }
        fn_680cc(rd64(DATA + 23728));
    }
}

/// 0x14c8c: 0x14b84.
#[unsafe(export_name = "rb_fn_14c8c")]
#[unsafe(link_section = ".text.fn_14c8c")]
#[inline(never)]
pub unsafe extern "C" fn toggle_symbol_lookup_command() {
    unsafe { fn_14b84() }
}

/// 0x14ca8: With `flag`, 0x41d8c on the node 0x3d28c pops from `args` and the word at +8 of `args`; without it zeroes
/// the doubleword at +32 of the block that word points to and clears bit 14 of `$f0`.
#[unsafe(export_name = "rb_fn_14ca8")]
#[unsafe(link_section = ".text.fn_14ca8")]
#[inline(never)]
pub unsafe extern "C" fn status_bit_command(args: u64, flag: u64) {
    unsafe {
        if flag != 0 {
            fn_41d8c(fn_3d28c(args), rd64(args + 8));
        } else {
            wr64(rd64(args + 8) + 32, 0);
            fn_03a14(fn_03a20() & !0x4000);
        }
    }
}

/// 0x14d00: With `flag`, sets or clears bit 16 of `$f0` (0x3a44) from the word 0x3d28c pops from `args`; without it
/// says whether that bit is set.
#[unsafe(export_name = "rb_fn_14d00")]
#[unsafe(link_section = ".text.fn_14d00")]
#[inline(never)]
pub unsafe extern "C" fn verbose_command(args: u64, flag: u64) {
    unsafe {
        if flag != 0 {
            fn_03a44(fn_3d28c(args) as i32 as i64 as u64);
        } else {
            let state = if fn_03a20() & 0x1_0000 != 0 { POOL + 11544 } else { POOL + 11548 };
            fn_680cc(POOL + 12760, state);
        }
    }
}

/// 0x145bc: Sets a named value on a node through 0x64f90. `flags` bit 0 takes the value text and bit 1 the name from
/// `args` (0x3c7a4); bit 2 takes the node from `args` (0x3d28c), else it is the local node. Without bit 0 it prompts
/// for the value (a line of up to 47 bytes) and does nothing when none comes.
#[unsafe(export_name = "rb_fn_145bc")]
#[unsafe(link_section = ".text.fn_145bc")]
#[inline(never)]
pub unsafe extern "C" fn set_named_value_command(args: u64, flags: u64) {
    unsafe {
        let mut value = MaybeUninit::<[u8; 48]>::uninit();
        let mut name = MaybeUninit::<[u8; 48]>::uninit();
        let (v, n) = (value.as_mut_ptr() as u64, name.as_mut_ptr() as u64);
        if flags & 1 != 0 {
            fn_3c7a4(args, v);
        }
        if flags & 2 != 0 {
            fn_3c7a4(args, n);
        }
        let node = if flags & 4 != 0 { fn_3d28c(args) } else { fn_6b5d0() };
        // Empty asm stops the successor-block delay-slot search copying this block's first instruction up (+4 bytes).
        core::arch::asm!("", options(nomem, nostack, preserves_flags));
        if flags & 1 == 0 {
            fn_680cc(POOL + 13128, n);
            if fn_43968(v, 47) == 0 {
                return;
            }
        }
        fn_64f90(node as i32 as i64 as u64, n, v, 4);
    }
}

/// 0x156ec: Prints the list of directory states and their numbers, one line each.
#[unsafe(export_name = "rb_fn_156ec")]
#[unsafe(link_section = ".text.fn_156ec")]
#[inline(never)]
pub unsafe extern "C" fn print_directory_states() {
    unsafe {
        for off in [17264, 17296, 17312, 17328, 17344, 17360, 17384, 17408, 17424] {
            fn_680cc(POOL + off);
        }
        fn_680cc(POOL - 0x8000 + 1092);
    }
}

/// 0x14f58: When bit 12 (bit 13 when `which` is odd) of the node register at +0x98 (+0x200098 when bit 1 of `which`
/// is set) is set, reads the word at `which` times 4 in the node's word window, writes the bit number to the register 8 bytes
/// before it and returns the word; else -1.
#[unsafe(export_name = "rb_fn_14f58")]
#[unsafe(link_section = ".text.fn_14f58")]
#[inline(never)]
pub unsafe extern "C" fn read_node_word_if_ready(node: u64, which: u64) -> i64 {
    unsafe {
        let n = node << 33;
        let alt = if which & 2 != 0 { 0x20_0000 } else { 0 };
        let bit = (which & 1) + 12;
        if (rd64(NODE_BLOCK + n + 0x98 + alt) >> bit) & 1 == 0 {
            return -1;
        }
        let word = rd32(n | (PORT_WORDS + ((which as u32) << 2) as i32 as i64 as u64)) as i32 as i64;
        wr64(NODE_BLOCK + n + 0x90 + alt, bit);
        word
    }
}

/// 0x14d9c: Waits up to 100 ms (0x6b73c) for bit 14 (bit 15 when `which` is odd) of the node register at +0x98 (+0x200098
/// when bit 1 of `which` is set) to clear, then writes `value` to the word at `which` times 4 plus 0x10 in the node's word
/// window and 0x100 plus the bit number to the register 8 bytes before the one it polled. Returns 0.
#[unsafe(export_name = "rb_fn_14d9c")]
#[unsafe(link_section = ".text.fn_14d9c")]
#[inline(never)]
pub unsafe extern "C" fn write_node_word_after_wait(node: u64, which: u64, value: u64) -> u64 {
    unsafe {
        let n = node << 33;
        let alt = if which & 2 != 0 { 0x20_0000 } else { 0 };
        let bit = (which & 1) + 14;
        let deadline = fn_6b73c() + 100_000;
        while (rd64(NODE_BLOCK + n + 0x98 + alt) >> bit) & 1 != 0 {
            if deadline < fn_6b73c() {
                break;
            }
        }
        wr32(n | (PORT_WORDS + 0x10 + ((which as u32) << 2) as i32 as i64 as u64), value as u32);
        wr64(NODE_BLOCK + n + 0x90 + alt, bit | 0x100);
        0
    }
}

/// 0x28960: Dumps a node's CRB table (0x28050): the node is the word 0x3d28c pops from `args` when `flag` is set, else
/// the local node, kept to 16 bits (sign-extended).
#[unsafe(export_name = "rb_fn_28960")]
#[unsafe(link_section = ".text.fn_28960")]
#[inline(never)]
pub unsafe extern "C" fn crb_table_command(args: u64, flag: u64) {
    unsafe {
        let node = if flag != 0 { fn_3d28c(args) } else { fn_6b5d0() };
        fn_28050(node as i16 as i64 as u64, g!(-31472));
    }
}

/// 0x1502c: Talks to one CPU's console through a node's word port. Without `flag` it makes the record at +208 of the
/// data records the console port (0x697bc). Else `args` gives a CPU letter A to D (either case, else it says to specify
/// one) and a node (16 bits, sign-extended). It opens the port (0x43770), then loops: echoes up to 20 words that
/// 0x14f58 has ready (2 ms apart), polls the console (0x50cc4) and sends each key (0x50c9c) with 0x14d9c, until the
/// key is Control-D, then closes the port.
#[unsafe(export_name = "rb_fn_1502c")]
#[unsafe(link_section = ".text.fn_1502c")]
#[inline(never)]
pub unsafe extern "C" fn talk_to_cpu_command(args: u64, flag: u64) {
    unsafe {
        if flag == 0 {
            fn_697bc(RECORDS + 208);
            return;
        }
        let mut text = MaybeUninit::<[u8; 32]>::uninit();
        fn_3c7a4(args, text.as_mut_ptr() as u64);
        let node = fn_3d28c(args) as i16 as i64 as u64;
        let port = match *(text.as_ptr() as *const u8) | 0x20 {
            b'a' => 0,
            b'b' => 1,
            b'c' => 2,
            b'd' => 3,
            _ => {
                fn_680cc(POOL + 12656);
                return;
            }
        };
        fn_680cc(POOL + 12688, node, port + 65);
        fn_43770(node, port, 1);
        loop {
            let mut shown = 0;
            while shown < 20 {
                let word = fn_14f58(node, port);
                if word < 0 {
                    break;
                }
                fn_3c9ac(word as u64);
                fn_6b79c(2000);
                shown += 1;
            }
            if shown != 0 {
                fn_64f48();
            }
            if fn_50cc4() > 0 {
                let key = fn_50c9c();
                if key == 4 {
                    break;
                }
                fn_14d9c(node, port, key);
            }
        }
        fn_43770(node, port, 0);
        fn_680cc(POOL + 12736);
    }
}

/// The memory directory's entry for the 128-byte line at `line`, in the node's directory window.
#[inline(always)]
unsafe fn directory_entry(line: u64) -> u64 {
    unsafe { rd64(0x9000_0001_C000_0000 | (line & (0x7F << 33)) | ((line >> 3) & 0x3FFF_FFF0)) }
}

/// The state a directory entry reports: the entry's bits 4:2 when its low bits are 1, 1 when they are 0, else 2.
#[inline(always)]
fn directory_state(entry: u64) -> u64 {
    match entry & 3 {
        1 => (entry >> 2) & 7,
        0 => 1,
        _ => 2,
    }
}

/// Walks `bytes` of memory lines from `start` (4096 at a time, 128 bytes a step), calling `row` with the node, the line
/// address and the entry of each line whose state is `want` (any when it is -1), after a pager check (0x3d304) that
/// returns -1 when it stops the listing.
#[inline(always)]
unsafe fn walk_directory(start: u64, bytes: u64, want: u64, row: impl Fn(u64, u64, u64, u64)) -> i64 {
    unsafe {
        if bytes == 0 {
            return 0;
        }
        let mut page_state: u32 = c32!(0);
        let mut seen = 0;
        let mut first = start & 0xFF_FFFF_FFFF;
        let mut limit = first.wrapping_add(4096) as i64;
        loop {
            let node = (first >> 33) & 0x7F;
            let mut line = first;
            loop {
                let entry = directory_entry(line);
                let state = directory_state(entry);
                if want == u64::MAX || want == state as i32 as i64 as u64 {
                    if fn_3d304(&mut page_state as *mut u32 as u64, 23) == 0 {
                        return -1;
                    }
                    row(node, line & 0x1_FFFF_FFFF, entry, state);
                }
                line = line.wrapping_add(128);
                if (line as i64) >= limit {
                    break;
                }
            }
            seen += 4096u64;
            limit = limit.wrapping_add(4096);
            first = first.wrapping_add(4096);
            if seen >= bytes {
                return 0;
            }
        }
    }
}

/// 0x15218: Lists the standard memory directory entries of `bytes` of memory from `start`, a 128-byte line at a time and
/// paged (0x3d304): node, line address, the entry's bits 15:11, the text for its bits 10:8 and for its state, and the
/// entry. `want` (a state 0 to 7, else all) picks the lines. Returns -1 when the pager stops it, else 0.
#[unsafe(export_name = "rb_fn_15218")]
#[unsafe(link_section = ".text.fn_15218")]
#[inline(never)]
pub unsafe extern "C" fn print_standard_directory_entries(want: i64, start: u64, bytes: u64) -> i64 {
    unsafe {
        let want = if want > 7 { u64::MAX } else { want as u64 };
        fn_680cc(POOL + 17152, want, start, bytes);
        walk_directory(start, bytes, want, |node, line, entry, state| {
            fn_680cc(
                POOL + 17216,
                node,
                line,
                (entry >> 11) & 0x1F,
                rd64(DATA + 23648 + ((entry >> 8) & 7) * 8),
                rd64(DATA + 23584 + state * 8),
                entry,
            );
        })
    }
}

/// 0x15480: As 0x15218 for the premium directory: its field is bits 24:22 and 15:8 joined, shown divided by 8 with the
/// low three bits as text; `want` is compared as it is.
#[unsafe(export_name = "rb_fn_15480")]
#[unsafe(link_section = ".text.fn_15480")]
#[inline(never)]
pub unsafe extern "C" fn print_premium_directory_entries(want: u64, start: u64, bytes: u64) -> i64 {
    unsafe {
        fn_680cc(POOL + 17048, want, start, bytes);
        walk_directory(start, bytes, want, |node, line, entry, state| {
            let field = (((entry >> 22) & 7) << 8) | ((entry >> 8) & 0xFF);
            fn_680cc(
                POOL + 17112,
                node,
                line,
                field >> 3,
                rd64(DATA + 23648 + (field & 7) * 8),
                rd64(DATA + 23584 + state * 8),
                entry,
            );
        })
    }
}

/// 0xfb58: Reads `count` option words from `args` (0x3c7a4), each a letter and its value, and stores what they say: `B`
/// a number below 7 to `bank`, `N` a 16-bit number below 256 to `slot`, `P` a number below 8 to `cpu`, `M` then one of
/// `H`, `M`, `N`, `X` the mode 1, 3, 0 or 4 to `mode`; letters in either case, and `bank` and `cpu` are skipped when
/// null. A number needs digits unless it is nonzero. A bad option or number prints why and returns 0, with the number
/// already stored; else 1.
#[unsafe(export_name = "rb_fn_0fb58")]
#[unsafe(link_section = ".text.fn_0fb58")]
#[inline(never)]
pub unsafe extern "C" fn slot_command(args: u64, count: u64, mode: u64, slot: u64, bank: u64, cpu: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u8; 32]>::uninit();
        let mut end = c64!(0u64);
        let (t, e) = (text.as_mut_ptr() as u64, &mut end as *mut u64 as u64);
        let arg = t + 1;
        // The message to print and the text it names; the print is shared to keep the function inside SGI's size.
        let (fmt, shown) = 'bad: {
            for _ in 0..count {
                fn_3c7a4(args, t);
                let letter = rd8(t) | 0x20;
                if letter == b'm' {
                    let word = match rd8(arg) | 0x20 {
                        b'h' => 1,
                        b'm' => 3,
                        b'n' => 0,
                        b'x' => 4,
                        _ => break 'bad (13328, arg),
                    };
                    wr32(mode, word);
                } else if letter == b'n' {
                    let v = fn_683b8(arg, e, 0);
                    wr16(slot, v as u16);
                    let n = v as i16;
                    if (n == 0 && c64!(end) == arg) || n >= 256 {
                        break 'bad (13352, arg);
                    }
                } else if (letter == b'b' && bank != 0) || (letter == b'p' && cpu != 0) {
                    let (dst, limit, fmt) = if letter == b'b' { (bank, 7, 13376) } else { (cpu, 8, 13400) };
                    let v = fn_683b8(arg, e, 0) as i32;
                    wr32(dst, v as u32);
                    if (v == 0 && c64!(end) == arg) || v >= limit {
                        break 'bad (fmt, arg);
                    }
                } else if letter != b'b' && letter != b'p' {
                    break 'bad (13432, arg);
                }
            }
            return 1;
        };
        fn_680cc(POOL + fmt, shown);
        0
    }
}

/// 1 when `v` is nonzero, else 0, in one `sltu`; the compiler adds a zero-extension of the flag.
#[inline(always)]
fn nonzero(v: u64) -> u64 {
    let r;
    unsafe { asm!("sltu {r}, $zero, {v}", r = out(reg) r, v = in(reg) v, options(pure, nomem, nostack)) };
    r
}

/// 0x293c8: Pops a value off the command (0x3d28c) and prints it with the `%P` line format.
#[unsafe(export_name = "rb_fn_293c8")]
#[unsafe(link_section = ".text.fn_293c8")]
#[inline(never)]
pub unsafe extern "C" fn print_popped_value_command(args: u64) -> u64 {
    unsafe {
        let v = fn_3d28c(args);
        fn_680cc_one(g!(-31496) + 6608, v)
    }
}

/// 0x18c28: Prints the low 32 bits of `value` as eight lowercase hex digits, high nibble first (0x3d2d4 a character).
#[unsafe(export_name = "rb_fn_18c28")]
#[unsafe(link_section = ".text.fn_18c28")]
#[inline(never)]
pub unsafe extern "C" fn print_hex_word(value: u32) {
    unsafe {
        let mut shift = 28;
        loop {
            // Hides the count from the loop rewrite, which would otherwise take a third saved register.
            asm!("/* {0} */", inout(reg) shift, options(nomem, nostack, preserves_flags));
            let nibble = (value >> shift) & 0xF;
            fn_3d2d4(if nibble < 10 { nibble + 48 } else { nibble + 87 } as u64);
            shift -= 4;
            if shift < 0 {
                break;
            }
        }
    }
}

/// 0x17204: With `set`, pops a value into the 32-bit field at +16 of the record `args` points to at +8; otherwise
/// prints that field as `maxerr`.
#[unsafe(export_name = "rb_fn_17204")]
#[unsafe(link_section = ".text.fn_17204")]
#[inline(never)]
pub unsafe extern "C" fn max_errors_command(args: u64, set: u64) {
    unsafe {
        if set != 0 {
            let v = fn_3d28c(args);
            wr32(rd64(args + 8) + 16, v as u32);
        } else {
            fn_680cc(POOL + 12336, rd32(rd64(args + 8) + 16) as i32 as i64);
        }
    }
}

/// 0x1848c: With `set`, pops a value into the interrupt mask (Status bits 15:8), with interrupts enabled (bit 0) when it is
/// nonzero; then prints the mask and bit 0.
#[unsafe(export_name = "rb_fn_1848c")]
#[unsafe(link_section = ".text.fn_1848c")]
#[inline(never)]
pub unsafe extern "C" fn interrupt_mask_command(args: u64, set: u64) {
    unsafe {
        if set != 0 {
            let mask = fn_3d28c(args);
            fn_03d68(12, (fn_03c40(12) & !0xFF00) | (mask << 8) | nonzero(mask));
        }
        let status = fn_03c40(12);
        fn_680cc(POOL + 11848, (status >> 8) & 0xFF, status & 1);
    }
}

/// 0x15fac: Prints `address` and a colon, then the text of the directory `entry` (0x15b0c, laid out as `premium` says), as a
/// line.
#[unsafe(export_name = "rb_fn_15fac")]
#[unsafe(link_section = ".text.fn_15fac")]
#[inline(never)]
pub unsafe extern "C" fn print_directory_line(premium: u64, address: u64, entry: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        // One base kept in a register: left alone the compiler builds each address and saves a shared piece.
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(nomem, nostack, preserves_flags));
        fn_675f4(b, pool + 12544, address);
        fn_15b0c(b + fn_675a0(b), premium, entry);
        fn_680cc(pool - 0x8000 + 11244, b);
    }
}

/// 0x1ab34: With `set`, pops a value: nonzero turns ECC checking on, zero off (bit 0 of the node register at 0x17e0000 and bit 1
/// of the one at 0x17c0000 set means off). Else says whether it is on.
#[unsafe(export_name = "rb_fn_1ab34")]
#[unsafe(link_section = ".text.fn_1ab34")]
#[inline(never)]
pub unsafe extern "C" fn ecc_checking_command(args: u64, set: u64) {
    unsafe {
        const IGNORE: u64 = 0x9200_0000_017E_0000;
        const OTHER: u64 = 0x9200_0000_017C_0000;
        if set != 0 {
            if fn_3d28c(args) == 0 {
                wr64(IGNORE, rd64(IGNORE) | 1);
                wr64(OTHER, rd64(OTHER) | 2);
            } else {
                wr64(IGNORE, rd64(IGNORE) & !1);
                wr64(OTHER, rd64(OTHER) & !2);
            }
            return;
        }
        let state = if rd64(IGNORE) & 1 == 0 { POOL + 11544 } else { POOL + 11548 };
        fn_680cc(POOL + 11552, state, (rd64(IGNORE) & 1 != 0) as u64);
    }
}

/// 0x16204: The memory commands by `which`: 0 fills (0x58948), 1 copies (0x64be8), 2 compares (0x161d0) and 3 sums (0x2f744),
/// with the operands popped from `args`: a length (not for 3), a second address, the first.
#[unsafe(export_name = "rb_fn_16204")]
#[unsafe(link_section = ".text.fn_16204")]
#[inline(never)]
pub unsafe extern "C" fn mem_cmd(args: u64, which: u64) {
    unsafe {
        let mut third = 0;
        if which != 3 {
            third = fn_3d28c(args);
        }
        let second = fn_3d28c(args);
        let first = fn_3d28c(args);
        match which {
            0 => fn_58948(first, second as i32 as i64 as u64, third),
            1 => fn_64be8(first, second, third),
            2 => {
                let at = fn_161d0(first, second, third);
                if at == u64::MAX {
                    fn_680cc(POOL + 12488);
                } else {
                    fn_680cc(POOL + 12496, at);
                }
            }
            3 => {
                fn_680cc(POOL + 12528, fn_2f744(first, second));
            }
            _ => {}
        }
    }
}

/// 0x16038: Lists the memory directory from an address, one line (0x15fac) for each run of 128-byte lines with the same entry,
/// over a popped byte count (128 when there is none) rounded up to 128; the pager check (0x5c3c4) can end it.
#[unsafe(export_name = "rb_fn_16038")]
#[unsafe(link_section = ".text.fn_16038")]
#[inline(never)]
pub unsafe extern "C" fn directory_runs_command(args: u64, n: u64) {
    unsafe {
        let count = if n < 2 { 1 } else { fn_3d28c(args) };
        let v = fn_3d28c(args);
        let mut line = v & !127;
        let end = line + ((count + 127) & !127);
        let premium = (rd64(0x9200_0000_01FC_0000 + (((v >> 33) & 0x7F) << 33)) & 1 != 0) as u64;
        let mut prev = directory_entry(v);
        let mut start = line;
        while line < end && fn_5c3c4(args + 1208) == 0 {
            let entry = directory_entry(line);
            if entry != prev {
                fn_15fac(premium, start, prev);
                start = line;
            }
            prev = entry;
            line += 128;
        }
        fn_15fac(premium, start, prev);
    }
}

/// 0x1a89c: With no word, says which node and CPU the console talks to. Else takes a CPU letter A to D (and a node), refuses
/// on a platform whose register at 0x14000000 says so or when the node has one CPU, and hands the console over through
/// the vector at 0x38 (then 0x4474).
#[unsafe(export_name = "rb_fn_1a89c")]
#[unsafe(link_section = ".text.fn_1a89c")]
#[inline(never)]
pub unsafe extern "C" fn switch_cpu_command(args: u64, n: u64) {
    unsafe {
        if n == 0 {
            fn_680cc(POOL + 11592, fn_6b5d0(), rd64(0x9200_0000_0100_0020) + 65);
            return;
        }
        let mut text = MaybeUninit::<[u8; 32]>::uninit();
        fn_3c7a4(args, text.as_mut_ptr() as u64);
        const PLATFORM: u64 = 0x9000_0000_1400_0000;
        if rd64(PLATFORM) & 0xF000 == 0x4000 {
            let name = if rd64(PLATFORM) & 0xF000 == 0x4000 {
                4416
            } else if rd64(PLATFORM) & 0xF000 == 0x8000 {
                4424
            } else {
                4432
            };
            fn_680cc(POOL + 4384, POOL + name);
            return;
        }
        let node = if n == 2 { fn_3d28c(args) } else { fn_6b5d0() };
        let c = rd8(text.as_ptr() as u64);
        let letter = if (97..123).contains(&c) { c - 32 } else { c } as u64;
        if fn_6b5d0() == node && fn_647c8() < 2 {
            fn_680cc(POOL + 11624);
            return;
        }
        if (65..69).contains(&letter) {
            fn_680cc(POOL + 11688, node, letter);
            let handler = fn_05e70(crate::code_at!(0x1C0C, handler_1c0c));
            let gp = fn_03b28();
            let vector: unsafe extern "C" fn(u64, u64, u64, u64, u64, u64) = core::mem::transmute(0xFFFF_FFFF_BFC0_0038u64);
            vector(node as i32 as i64 as u64, letter - 65, handler, 0, 0, gp);
            fn_04474();
        } else {
            fn_680cc(POOL + 11656);
        }
    }
}

/// 0x15840: Lists memory directory entries bank by bank (1 GiB each) from an address, else every bank of the local node, with
/// the optional byte count and state to match popped from `args`. A bank with size code 0 in the node register at
/// 0x1f80008 ends a span; each span, cut to the count, goes to the standard or premium lister (0x15218, 0x15480).
#[unsafe(export_name = "rb_fn_15840")]
#[unsafe(link_section = ".text.fn_15840")]
#[inline(never)]
pub unsafe extern "C" fn dir_dump_cmd(args: u64, n: u64) {
    unsafe {
        let local = fn_6b5d0() as i16 as i64 as u64;
        let want = if n >= 3 { fn_3d28c(args) } else { u64::MAX };
        let count = if n >= 2 { fn_3d28c(args) } else { 0 };
        let (node, mut start) = if n != 0 {
            let v = fn_3d28c(args);
            ((v >> 33) & 0x7F, v)
        } else {
            fn_680cc(POOL + 12560);
            fn_156ec();
            (local, 0)
        };
        let n33 = node << 33;
        let sizes = rd64(0x9200_0000_01F8_0000 + n33 + 8);
        let premium = rd64(0x9200_0000_01FC_0000 + n33) & 1 != 0;
        let mut bank = if start != 0 { ((start & 0x1_FFFF_FFFF) >> 30) as i32 } else { 0 };
        let end_bank = if count as i32 != 0 { (((count as u32 as u64) >> 30) as i32) + bank + 1 } else { 8 };
        fn_680cc(POOL + 12600);
        if bank >= end_bank {
            return;
        }
        let want = want as i32 as i64 as u64;
        let end = (end_bank as i64 as u64) << 30;
        let mut at = (bank as i64 as u64) << 30;
        let mut bytes = count as i32;
        loop {
            let shift = ((((bank >> 1) & 3) << 3) + 4) as u32;
            let size_code = ((sizes & (15 << shift)) >> shift) as u32;
            let address = n33 | at;
            if start == 0 {
                start = address;
            }
            let limit = if size_code == 0 {
                address.wrapping_sub(start)
            } else {
                (((32i32 << size_code) << 20) as i64 as u64).wrapping_sub(start.wrapping_sub(address))
            } as i32;
            if bytes == 0 || (limit as u32) < (bytes as u32) {
                bytes = limit;
            }
            if bytes != 0 {
                let r = if premium { fn_15480(want, start, bytes as i64 as u64) } else { fn_15218(want, start, bytes as i64 as u64) };
                if r != 0 {
                    return;
                }
            }
            bytes = 0;
            at += 1 << 30;
            start = 0;
            bank += 1;
            if at == end {
                return;
            }
        }
    }
}

/// 0x62c8: Finds the entry of the table at `table` (`count` 16-byte entries, ascending by address in the first doubleword)
/// that covers the address in the doubleword at `rec` + 8: the last entry at or below it, by bisection. Entries more than
/// 8192 bytes below it do not cover it (-1). Else stores the entry's address in `rec` + 8, its name (0x3d648 with `base`) in
/// `rec` and the word 0x3d66c gives at `rec` + 16, and returns the entry's index.
#[unsafe(export_name = "rb_fn_062c8")]
#[unsafe(link_section = ".text.fn_062c8")]
#[inline(never)]
pub unsafe extern "C" fn find_symbol_entry(rec: u64, table: u64, base: u64, count: i32) -> i32 {
    unsafe {
        let key = rd64(rec + 8);
        let entry = |i: i64| rd64(table.wrapping_add((i as u64) << 4));
        let mut hi = count as i64 - 1;
        let mut lo = 0;
        let mut mid = hi / 2;
        if mid != 0 {
            loop {
                if key < entry(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
                mid = (hi + lo) / 2;
                if mid == lo {
                    break;
                }
            }
        }
        let index = if key < entry(hi) { lo } else { hi };
        if key.wrapping_sub(entry(index)) >= 8193 {
            return -1;
        }
        wr64(rec + 8, fn_3d65c(index as u64, table));
        wr64(rec, fn_3d648(index as u64, base, table));
        wr32(rec + 16, fn_3d66c(index as u64, table) as u32);
        index as i32
    }
}

/// 0x2cdc0: Prints the text `Sum = %y` (with no value) and returns 0; the sum routine 0x2cde4 calls it for each number.
#[unsafe(export_name = "rb_fn_2cdc0")]
#[unsafe(link_section = ".text.fn_2cdc0")]
#[inline(never)]
pub unsafe extern "C" fn print_sum_text() -> u64 {
    unsafe {
        fn_680cc(g!(-31512) + 12528);
        0
    }
}

/// 0x2ce84: Prints one space and returns 0.
#[unsafe(export_name = "rb_fn_2ce84")]
#[unsafe(link_section = ".text.fn_2ce84")]
#[inline(never)]
pub unsafe extern "C" fn print_space() -> u64 {
    unsafe {
        fn_680cc(g!(-31512) + 12552);
        0
    }
}

/// 0x2cea8: Between the register-context swap 0x6b934 and its undo 0x6b99c: 1 when the sum 0x2cde4 gives equals what
/// 0x2cdc0 returns for 1212, else 0. 0 at once when the swap is refused.
#[unsafe(export_name = "rb_fn_2cea8")]
#[unsafe(link_section = ".text.fn_2cea8")]
#[inline(never)]
pub unsafe extern "C" fn sum_self_test() -> u64 {
    unsafe {
        let mut area = MaybeUninit::<[u64; 16]>::uninit();
        let p = area.as_mut_ptr() as *mut u64;
        p.add(15).sgi_write(0);
        if fn_6b934(p as u64, p.add(13) as u64) == 0 {
            let sum = fn_2cde4();
            let want = fn_2cdc0(1212);
            // One `sltiu`: a bool result costs two more shifts to zero-extend.
            let r: u64;
            asm!("sltiu {r}, {x}, 1", r = out(reg) r, x = in(reg) sum ^ want, options(pure, nomem, nostack));
            p.add(15).sgi_write(r);
        }
        fn_6b99c(p.add(13).sgi_read());
        p.add(15).sgi_read()
    }
}

/// 0x1ac38: With `set`, writes 63 (the popped word nonzero) or 0 to the register at +0x490 of the node block; else says
/// whether quality checking is on, which is when that register is not zero.
#[unsafe(export_name = "rb_fn_1ac38")]
#[unsafe(link_section = ".text.fn_1ac38")]
#[inline(never)]
pub unsafe extern "C" fn quality_checking_command(args: u64, set: u64) {
    unsafe {
        const REG: u64 = 0x9200_0000_0100_0490;
        if set != 0 {
            wr64(REG, if fn_3d28c(args) != 0 { 63 } else { 0 });
        } else {
            let state = if rd64(REG) != 0 { POOL + 11544 } else { POOL + 11548 };
            fn_680cc(POOL + 11520, state);
        }
    }
}

/// 0x1af1c: Sets (`set`: the bytes 0x3c7a4 pops from `args`, through 0x1af14) or prints (0x1af0c) the system controller
/// password of the local node, or the error text 0x1b4d8 gives.
#[unsafe(export_name = "rb_fn_1af1c")]
#[unsafe(link_section = ".text.fn_1af1c")]
#[inline(never)]
pub unsafe extern "C" fn password_command(args: u64, set: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let node = fn_03ad4();
        if set != 0 {
            fn_3c7a4(args, b);
            let rc = fn_1af14(node, b);
            if rc < 0 {
                fn_680cc(POOL + 11224, fn_1b4d8(rc));
            }
        } else {
            let rc = fn_1af0c(node, b);
            if rc < 0 {
                fn_680cc(POOL + 11256, fn_1b4d8(rc));
            } else {
                fn_680cc(POOL + 11288, b);
            }
        }
    }
}

/// 0x1b01c: Sets (`set`: two bytes popped from `args`, through 0x1b014) or prints (0x28d04) the controller's two debug
/// switch bytes as `0x` and four hex digits; on failure says so with the error text 0x1b4d8 gives.
#[unsafe(export_name = "rb_fn_1b01c")]
#[unsafe(link_section = ".text.fn_1b01c")]
#[inline(never)]
pub unsafe extern "C" fn debug_switches_command(args: u64, set: u64) {
    unsafe {
        let mut v = MaybeUninit::<[u8; 2]>::uninit();
        let p = v.as_mut_ptr() as *mut u8;
        let node = fn_03ad4();
        if set != 0 {
            p.sgi_wr(fn_3d28c(args) as u8);
            p.add(1).sgi_wr(fn_3d28c(args) as u8);
            let rc = fn_1b014(node, p.add(1).sgi_rd() as u64, p.sgi_rd() as u64);
            if rc < 0 {
                fn_680cc(POOL + 11128, fn_1b4d8(rc));
            }
        } else {
            let rc = fn_28d04(node, p.add(1) as u64, p as u64);
            if rc < 0 {
                fn_680cc(POOL + 11168, fn_1b4d8(rc));
            } else {
                fn_680cc(POOL + 11208, p.add(1).sgi_rd() as u64, p.sgi_rd() as u64);
            }
        }
    }
}

/// 0x1b134: A space (0x3d2d4), then bits 7 to 0 of `m` as " XX" when set and " --" when clear.
#[unsafe(export_name = "rb_fn_1b134")]
#[unsafe(link_section = ".text.fn_1b134")]
#[inline(never)]
pub unsafe extern "C" fn print_bits(m: u64) {
    unsafe {
        fn_3d2d4(32);
        for bit in (0..8).rev() {
            fn_680cc(if (m >> bit) & 1 != 0 { POOL + 10968 } else { POOL + 10972 });
        }
    }
}

/// 0x1b1f0: Reads the controller's two debug switch bytes (0x28d04) and prints a header, the bytes in hex and each as
/// the bit pattern 0x1b134 shows; on failure says so with the error text 0x1b4d8 gives.
#[unsafe(export_name = "rb_fn_1b1f0")]
#[unsafe(link_section = ".text.fn_1b1f0")]
#[inline(never)]
pub unsafe extern "C" fn debug_switches_report() {
    unsafe {
        let mut v = MaybeUninit::<[u8; 2]>::uninit();
        let p = v.as_mut_ptr() as *mut u8;
        let rc = fn_28d04(fn_03ad4(), p as u64, p.add(1) as u64);
        if rc < 0 {
            fn_680cc(POOL + 10976, fn_1b4d8(rc));
            return;
        }
        fn_680cc(POOL + 11016);
        fn_680cc(POOL + 11096, p.sgi_rd() as u64, p.add(1).sgi_rd() as u64);
        fn_1b134(p.sgi_rd() as u64);
        fn_1b134(p.add(1).sgi_rd() as u64);
        fn_3d2d4(10);
    }
}

/// 0x1b2b4: A hex dump of the controller's NVRAM: with `n` of 2 or more a count (else 1) and then a start address are
/// popped from `args`; 16 bytes a line, each line led by the address, stopping at the interrupt key (0x5c3c4), an address
/// of 0x800 or more, or a read failure (0x1b714), each said with its text.
#[unsafe(export_name = "rb_fn_1b2b4")]
#[unsafe(link_section = ".text.fn_1b2b4")]
#[inline(never)]
pub unsafe extern "C" fn nvram_dump(args: u64, n: u64) {
    unsafe {
        // Hides the constant so each text address is one add from a single base, not four instructions each.
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(nomem, nostack, preserves_flags));
        let nl = pool - 0x8000 + 1092;
        let mut byte = MaybeUninit::<u8>::uninit();
        let mut left = if n >= 2 { fn_3d28c(args) } else { 1 };
        let mut addr = fn_3d28c(args);
        let node = fn_03ad4();
        let mut col = 0;
        while left != 0 {
            if fn_5c3c4(args + 1208) != 0 {
                break;
            }
            if addr >= 2048 {
                if col != 0 {
                    fn_680cc(nl);
                }
                fn_680cc(pool + 10784, addr);
                break;
            }
            let rc = fn_1b714(node, addr as i32, byte.as_mut_ptr() as u64, 1);
            if rc < 0 {
                if col != 0 {
                    fn_680cc(nl);
                }
                fn_680cc(pool + 10840, fn_1b4d8(rc));
                break;
            }
            if col == 0 {
                fn_680cc(pool + 10952, addr);
            }
            fn_680cc(pool + 10960, crate::hw::sgi_get(byte.as_ptr()) as u64);
            col += 1;
            if col == 16 {
                fn_680cc(nl);
                col = 0;
            }
            addr += 1;
            left -= 1;
        }
        if col != 0 {
            fn_680cc(nl);
        }
    }
}

/// 0x1bf5c: Reports the error spool (0x1bd00, printing with 0x680cc) of each processor named by a letter A to D, either
/// case, in the text 0x3c7a4 pops from `args` with the node 0x3d28c pops; with `n` below 2, of the local processor.
#[unsafe(export_name = "rb_fn_1bf5c")]
#[unsafe(link_section = ".text.fn_1bf5c")]
#[inline(never)]
pub unsafe extern "C" fn error_spool_command(args: u64, n: u64) {
    unsafe {
        let mut letters = MaybeUninit::<[u8; 8]>::uninit();
        let l = letters.as_mut_ptr() as *mut u8;
        let node;
        if n >= 2 {
            fn_3c7a4(args, l as u64);
            node = fn_3d28c(args);
        } else {
            node = fn_6b5d0();
            l.sgi_wr(rd64(0x9200_0000_0100_0020).wrapping_add(65) as u8);
            l.add(1).sgi_wr(0);
        }
        let print = fn_680cc as usize as u64;
        for cpu in 0..4u64 {
            if fn_57264(l as u64, 97 + cpu) != 0 || fn_57264(l as u64, 65 + cpu) != 0 {
                fn_1bd00(node as i16 as i64, cpu, print);
            }
        }
    }
}

/// 0x1c0e0: Sends a non-maskable interrupt to each processor named by a letter A to D, either case, in the text 0x3c7a4
/// pops from `args` (all four when `n` is below 2), on the node 0x3d28c pops: says so and writes -1 to the processor's
/// register, +0x70 or +0x78 of the block at +0x180000 for A and B or +0x1a0000 for C and D.
#[unsafe(export_name = "rb_fn_1c0e0")]
#[unsafe(link_section = ".text.fn_1c0e0")]
#[inline(never)]
pub unsafe extern "C" fn nmi_command(args: u64, n: u64) {
    unsafe {
        let mut letters = MaybeUninit::<[u8; 32]>::uninit();
        let l = letters.as_mut_ptr() as u64;
        if n >= 2 {
            fn_3c7a4(args, l);
        } else {
            fn_675c8(l, POOL + 10648);
        }
        let node = fn_3d28c(args);
        for cpu in 0..4u64 {
            if fn_57264(l, 97 + cpu) != 0 || fn_57264(l, 65 + cpu) != 0 {
                fn_680cc(POOL + 10656 + 32 * cpu, node);
                let block = 0x9200_0000_0180_0000 + ((cpu & 2) << 20);
                wr64(block + (node << 33) + 112 + (cpu & 1) * 8, !0);
            }
        }
    }
}

/// 0x1c2e8: Sends a soft reset to all processors of the node 0x3d28c pops from `args`: says so and writes 1 to the
/// register at +0x4018 of the node block. When the platform field (bits 15:12 of the register at 0x9000000014000000) is 4
/// it says "not implemented" with a platform name instead; the other two names are reached only by a changed re-read.
#[unsafe(export_name = "rb_fn_1c2e8")]
#[unsafe(link_section = ".text.fn_1c2e8")]
#[inline(never)]
pub unsafe extern "C" fn soft_reset_command(args: u64) {
    unsafe {
        const PLATFORM: u64 = 0x9000_0000_1400_0000;
        let node = fn_3d28c(args);
        if rd64(PLATFORM) & 0xF000 != 0x4000 {
            fn_680cc(POOL + 10600, node);
            wr64(0x9200_0000_01E0_0000 + (node << 33) + 16408, 1);
            return;
        }
        let name = if rd64(PLATFORM) & 0xF000 == 0x4000 {
            POOL + 4416
        } else if rd64(PLATFORM) & 0xF000 == 0x8000 {
            POOL + 4424
        } else {
            POOL + 4432
        };
        fn_680cc(POOL + 4384, name);
    }
}

/// 0x1e3fc: Asks for the secondary cache size in MB, showing the current value (the word of a table that bits 18:16 of
/// `value` index) and taking 0, 1, 2, 4, 8 or 16, until it gets one. Returns `value` with bits 18:16 replaced by 0 to 5 for
/// those sizes, or `value` as it was when the answer is empty or cannot be read.
#[unsafe(export_name = "rb_fn_1e3fc")]
#[unsafe(link_section = ".text.fn_1e3fc")]
#[inline(never)]
pub unsafe extern "C" fn prompt_cache_size(value: u64) -> u64 {
    unsafe {
        /// Answer `n` (a power of two up to 16) is code `n.trailing_zeros() + 1`, three bits a code at bit `3 * n`.
        const CODES: u64 = 1 << 3 | 2 << 6 | 3 << 12 | 4 << 24 | 5 << 48;
        let mut answer = MaybeUninit::<[u8; 8]>::uninit();
        let text = answer.as_mut_ptr() as u64;
        let current = rd64(DATA + 22952 + ((value >> 16) & 7) * 8);
        // Keeps the compiler from holding each address in its own register.
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(pure, nomem, nostack));
        loop {
            fn_680cc(pool + 7728, pool + 7744, current);
            if fn_43968(text, 8) == 0 || fn_675a0(text) == 0 {
                return value;
            }
            let same = fn_667f0(text, pool + 560) == 0;
            let n = fn_67518(text);
            let code = if n <= 16 { (CODES >> (n * 3)) & 7 } else { 0 };
            if code != 0 || same {
                return ((code as i32) << 16) as i64 as u64 | (value & !0x7_0000);
            }
            fn_680cc(pool + 7768);
        }
    }
}

/// 0x2cde4: The checksum of the NVRAM registers: a byte that starts at 0xa5, is rotated left one bit after each of
/// registers 0 to 32720 (read by 0x2cdc0) and takes the low byte of each, apart from registers 1135 and 1212, which hold
/// the checksum and the valid flag.
#[unsafe(export_name = "rb_fn_2cde4")]
#[unsafe(link_section = ".text.fn_2cde4")]
#[inline(never)]
pub unsafe extern "C" fn nvram_checksum() -> u64 {
    unsafe {
        let mut sum: u8 = 0xa5;
        for register in 0..0x7fd1u64 {
            let value = fn_2cdc0(register);
            if register != 1135 && register != 1212 {
                sum ^= value as u8;
            }
            sum = sum.rotate_left(1);
        }
        sum as u64
    }
}

/// 0x2cf64: The command that runs 0x2cf10, which marks the NVRAM inventory invalid when its checksum holds and else says
/// it already is.
#[unsafe(export_name = "rb_fn_2cf64")]
#[unsafe(link_section = ".text.fn_2cf64")]
#[inline(never)]
pub unsafe extern "C" fn invalidate_nvram_inventory_command() -> u64 {
    unsafe { fn_2cf10() }
}

/// 0x301b8: Unless 0x38ba8 refuses mode 0, hands 0x58c34 a name, a number and two status bits: bit 49 of `$f0` (bit 0 of the
/// flags) and bit 48 of a second read (bit 1). `mode` 0 gives the name `io7prom` and number 0, 1 the name 0x3c7a4 pops
/// from `args` and number 0, 2 a number popped by 0x3d28c and then the name; any other mode leaves the name unset.
#[unsafe(export_name = "rb_fn_301b8")]
#[unsafe(link_section = ".text.fn_301b8")]
#[inline(never)]
pub unsafe extern "C" fn load_named_entry_command(args: u64, mode: u64) {
    unsafe {
        let mut name = MaybeUninit::<[u8; 32]>::uninit();
        let text = name.as_mut_ptr() as u64;
        if fn_38ba8(args, 0) != 0 {
            return;
        }
        let mut number = 0;
        if mode == 0 {
            fn_675c8(text, STRINGS + 2128);
        } else if mode == 1 {
            fn_3c7a4(args, text);
        } else if mode == 2 {
            number = fn_3d28c(args) as i32 as i64 as u64;
            fn_3c7a4(args, text);
        }
        let first = fn_03a20();
        let second = fn_03a20();
        fn_58c34(text, number, ((first >> 49) & 1) | (((second >> 48) & 1) << 1));
    }
}

/// 0x302a0: Like 0x301b8 but with no name: the number is 1, or with `flag` the word 0x3d28c pops from `args`.
#[unsafe(export_name = "rb_fn_302a0")]
#[unsafe(link_section = ".text.fn_302a0")]
#[inline(never)]
pub unsafe extern "C" fn load_default_entry_command(args: u64, flag: u64) {
    unsafe {
        let mut number = 1;
        if flag != 0 {
            number = fn_3d28c(args) as i32 as i64 as u64;
        }
        let first = fn_03a20();
        let second = fn_03a20();
        fn_58c34(0, number, ((first >> 49) & 1) | (((second >> 48) & 1) << 1));
    }
}

/// 0x32eb8: Pops a length and a start address from `args`, and unless either is not page-aligned (the low 12 bits of
/// both) runs the memory patterns over the directory-space image of that range (0x32e38, mode 1) with the verbose bit
/// (16) of `$f0` set. The flag it passes is bit 0 of the start node's register at +0x1fc0000. Ends by restoring `$f0` and
/// warning that the directory contents are now randomized.
#[unsafe(export_name = "rb_fn_32eb8")]
#[unsafe(link_section = ".text.fn_32eb8")]
#[inline(never)]
pub unsafe extern "C" fn test_directory_command(args: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 16]>::uninit();
        let len = fn_3d28c(args);
        let start = fn_3d28c(args);
        let flag = (rd64(NODE_REGISTERS | 0x01fc_0000 | (((start >> 33) & 0x7f) << 33)) & 1 != 0) as u64;
        let saved = fn_03a20();
        fn_03a14(saved | 0x10000);
        if (len | start) & 0xfff != 0 {
            fn_680cc(POOL + 5960);
        } else if len != 0 {
            let n = lw::<16>(rd64(args + 8));
            fn_32e38(flag, start, len + start, 1, buf.as_mut_ptr() as u64, n);
        }
        fn_03a14(saved);
        fn_680cc(POOL + 6008);
    }
}

/// 0x33080: Pops a length and a start address from `args`; unless a bit of either below bit 14 is set (it says the
/// addresses must be page-aligned) it calls 0x5c2c0 on the range, with the flag of bit 0 of the start node's register at
/// +0x1fc0000, when the length is not 0.
#[unsafe(export_name = "rb_fn_33080")]
#[unsafe(link_section = ".text.fn_33080")]
#[inline(never)]
pub unsafe extern "C" fn init_directory_command(args: u64) {
    unsafe {
        let len = fn_3d28c(args);
        let start = fn_3d28c(args);
        let flag = (rd64(NODE_REGISTERS | 0x01fc_0000 | (((start >> 33) & 0x7f) << 33)) & 1 != 0) as u64;
        if (len | start) & 0x3fff != 0 {
            fn_680cc(POOL + 5960);
        } else if len != 0 {
            fn_5c2c0(flag, start, len + start);
        }
    }
}

/// 0x33cd4: Changes each `c` of `s` that is followed by `p` or `P` into `x`.
#[unsafe(export_name = "rb_fn_33cd4")]
#[unsafe(link_section = ".text.fn_33cd4")]
#[inline(never)]
pub unsafe extern "C" fn replace_before_p_with_x(s: u64, c: u64) {
    unsafe {
        let mut at = fn_57264(s, c);
        while at != 0 {
            let next = rd8(at + 1);
            if next == b'p' || next == b'P' {
                wr8(at, b'x');
            }
            at = fn_57264(at + 1, c);
        }
    }
}

/// 0x33d4c: Enables or disables processors and memory banks of the node 0x3d28c pops from `args`: `flags` bit 0 takes the
/// letters (A to D name processors, 0 to 7 memory banks, either case) from the text 0x3c7a4 pops, with every `c` before
/// a `p` turned to `x`, else all of them; bit 1 makes the change temporary and bit 2 an enable (0x33b10, 0x336dc).
/// On an IP34 it only says the platform cannot do it, unless bit 2 is set. Ends by saying a reset is required.
#[unsafe(export_name = "rb_fn_33d4c")]
#[unsafe(link_section = ".text.fn_33d4c")]
#[inline(never)]
pub unsafe extern "C" fn enable_disable_command(args: u64, flags: u64) {
    unsafe {
        let mut names = MaybeUninit::<[u8; 32]>::uninit();
        let mut bank = MaybeUninit::<[u8; 32]>::uninit();
        let list = names.as_mut_ptr() as *mut u8;
        let text = list as u64;
        let copy = bank.as_mut_ptr() as u64;
        fn_64198(text, 32);
        fn_64198(copy, 8);
        if flags & 1 != 0 {
            fn_3c7a4(args, text);
            replace_before_p_with_x(text, 99);
            replace_before_p_with_x(text, 67);
        } else {
            for i in 0..4 {
                list.add(i).sgi_wr(65 + i as u8);
            }
            for i in 0..8 {
                list.add(4 + i).sgi_wr(48 + i as u8);
            }
            list.add(12).sgi_wr(0);
        }
        let node = fn_3d28c(args) as i16 as i64 as u64;
        if rd64(PLATFORM) & 0xf000 == 0x4000 && flags & 4 == 0 {
            let name = if rd64(PLATFORM) & 0xf000 == 0x4000 {
                POOL + 4416
            } else if rd64(PLATFORM) & 0xf000 == 0x8000 {
                POOL + 4424
            } else {
                POOL + 4432
            };
            fn_680cc(POOL + 5880, name);
            return;
        }
        for cpu in 0..4u64 {
            if fn_57264(text, 97 + cpu) != 0 || fn_57264(text, 65 + cpu) != 0 {
                fn_33b10(node, cpu, flags & 4, flags & 2);
            }
        }
        for digit in 48..56u64 {
            let at = fn_57264(text, digit);
            if at != 0 {
                fn_64be8(copy, at, fn_675a0(at) + 1);
                fn_336dc(node, copy, flags & 4);
                break;
            }
        }
        fn_680cc(POOL + 5920);
    }
}

/// 0x389c4: Checks a TLB slot (0x38948, through the global pointer table): the one 0x3d28c pops from `args` with `flag`,
/// else -1.
#[unsafe(export_name = "rb_fn_389c4")]
#[unsafe(link_section = ".text.fn_389c4")]
#[inline(never)]
pub unsafe extern "C" fn check_tlb_slot_command(args: u64, flag: u64) {
    unsafe {
        let slot = if flag != 0 { gp_call!(-31280, (u64) -> u64, args) as i32 as i64 as u64 } else { u64::MAX };
        gp_call!(-31032, (u64), slot);
    }
}

/// 0x38b88: Continues after the trap (0x5468, through the global pointer table).
#[unsafe(export_name = "rb_fn_38b88")]
#[unsafe(link_section = ".text.fn_38b88")]
#[inline(never)]
pub unsafe extern "C" fn continue_command() -> u64 {
    unsafe { gp_call!(-30976, () -> u64,) }
}

/// 0x38ba8: 0 when the word the record at +8 of `args` points to is not `mode`. When it is, says the command cannot run
/// in that mode (`Cac` for 2, `Unc` for 1, `Dex` otherwise) and returns 1.
#[unsafe(export_name = "rb_fn_38ba8")]
#[unsafe(link_section = ".text.fn_38ba8")]
#[inline(never)]
pub unsafe extern "C" fn refuse_in_mode(args: u64, mode: u64) -> u64 {
    unsafe {
        if lw::<0>(rd64(args + 8)) != mode {
            return 0;
        }
        let name = if mode == 2 {
            680
        } else if mode == 1 {
            684
        } else {
            688
        };
        gp_call!(-31392, (u64, u64) -> u64, g!(-31400) + 624, g!(-31400) + name);
        1
    }
}

/// 0x393cc: Pops a node from `dev` (0x3d28c, its low 16 bits) and shows the register at the offset in the command record's
/// +8, in that node's register block, with its 32-bit value (0x39c60, kind 3).
#[unsafe(export_name = "rb_fn_393cc")]
#[unsafe(link_section = ".text.fn_393cc")]
#[inline(never)]
pub unsafe extern "C" fn show_register_of_node(dev: u64, cmd: u64) {
    unsafe {
        let node = gp_call!(-31280, (u64) -> u64, dev) as i16 as i64 as u64;
        let register = rd64(cmd + 8).wrapping_add(node << 33).wrapping_add(g!(-32680));
        gp_call!(-30872, (u64, u64, u64, u64, u64), g!(-30880) + 31184, cmd, register, lw::<0>(register), 3);
    }
}

/// 0x3942c: Like 0x393cc for the local node (0x6b5d0), kind 2.
#[unsafe(export_name = "rb_fn_3942c")]
#[unsafe(link_section = ".text.fn_3942c")]
#[inline(never)]
pub unsafe extern "C" fn show_register_of_local_node(_dev: u64, cmd: u64) {
    unsafe {
        let node = fn_6b5d0();
        let register = rd64(cmd + 8) | (node << 33).wrapping_add(node_registers());
        gp_call!(-30872, (u64, u64, u64, u64, u64), g!(-30880) + 31184, cmd, register, lw::<0>(register), 2);
    }
}

/// 0x39488: Like 0x3942c, but shows the value 0x39b1c gives for the record instead of a read of the register (kind 1).
#[unsafe(export_name = "rb_fn_39488")]
#[unsafe(link_section = ".text.fn_39488")]
#[inline(never)]
pub unsafe extern "C" fn show_register_value_of_local_node(_dev: u64, cmd: u64) {
    unsafe {
        let node = fn_6b5d0();
        let value = gp_call!(-30864, (u64, u64) -> u64, g!(-30880) + 31184, cmd);
        let register = rd64(cmd + 8) | (node << 33).wrapping_add(NODE_REGISTERS);
        gp_call!(-30872, (u64, u64, u64, u64, u64), g!(-30880) + 31184, cmd, register, value, 1);
    }
}

/// The register tables the show commands give 0x39c60, as offsets from the base word at gp slot -30880.
const TABLE_A: u64 = 31184;
const TABLE_B: u64 = 31152;
const TABLE_C: u64 = 31248;
const TABLE_D: u64 = 31216;
const PI_TABLE: u64 = 31120;
/// The gp slots of the register windows the commands add the command's offset to.
const WINDOW_NODE_BLOCK: i32 = -32680;
const WINDOW_C: i32 = -32424;
const WINDOW_D_NODE: i32 = -32312;
const WINDOW_D: i32 = -32304;

/// Shows a register with 0x39c60: the table at `offset` into the pointer table's base word, the command, the address, the
/// value and how the value was got (0 popped, 1 computed by 0x39b1c, 2 and 3 read, from a fixed or a chosen node).
#[inline(always)]
unsafe fn show(table: u64, cmd: u64, address: u64, value: u64, kind: u64) {
    unsafe {
        fn_39c60(g!(-30880) + table, cmd, address, value, kind);
    }
}

/// 0x39504: Like 0x3942c with the popped word as the value shown, not a read of the register (kind 0): the register is the
/// command's offset in the local node's block.
#[unsafe(export_name = "rb_fn_39504")]
#[unsafe(link_section = ".text.fn_39504")]
#[inline(never)]
pub unsafe extern "C" fn show_popped_value_of_local_node_register(args: u64, cmd: u64) {
    unsafe {
        let node = fn_6b5d0();
        let value = fn_3d28c(args);
        show(TABLE_A, cmd, rd64(cmd + 8) | (node << 33).wrapping_add(NODE_REGISTERS), value, 0);
    }
}

/// 0x3957c: Shows the command's register address as it is, in table B, with the value 0x39b1c gives (kind 1).
#[unsafe(export_name = "rb_fn_3957c")]
#[unsafe(link_section = ".text.fn_3957c")]
#[inline(never)]
pub unsafe extern "C" fn show_register_value_b(_args: u64, cmd: u64) {
    unsafe {
        let value = fn_39b1c(g!(-30880) + TABLE_B, cmd);
        show(TABLE_B, cmd, rd64(cmd + 8), value, 1);
    }
}

/// 0x395cc: Shows the command's register address as it is, in table B, with the popped word as the value (kind 0).
#[unsafe(export_name = "rb_fn_395cc")]
#[unsafe(link_section = ".text.fn_395cc")]
#[inline(never)]
pub unsafe extern "C" fn show_popped_value_b(args: u64, cmd: u64) {
    unsafe {
        let value = fn_3d28c(args);
        show(TABLE_B, cmd, rd64(cmd + 8), value, 0);
    }
}

/// 0x39614: Pops a node (its low 16 bits, sign-extended) and shows, in table C, the 64-bit register at the command's offset
/// in that node's window (kind 3).
#[unsafe(export_name = "rb_fn_39614")]
#[unsafe(link_section = ".text.fn_39614")]
#[inline(never)]
pub unsafe extern "C" fn show_register_of_node_c(args: u64, cmd: u64) {
    unsafe {
        let node = fn_3d28c(args) as i16 as i64 as u64;
        let register = rd64(cmd + 8).wrapping_add(node << 33).wrapping_add(g!(WINDOW_NODE_BLOCK));
        show(TABLE_C, cmd, register, rd64(register), 3);
    }
}

/// 0x39674: Shows, in table C, the 64-bit register at the command's offset in a fixed window (kind 2).
#[unsafe(export_name = "rb_fn_39674")]
#[unsafe(link_section = ".text.fn_39674")]
#[inline(never)]
pub unsafe extern "C" fn show_register_c(_args: u64, cmd: u64) {
    unsafe {
        let register = rd64(cmd + 8).wrapping_add(g!(WINDOW_C));
        show(TABLE_C, cmd, register, rd64(register), 2);
    }
}

/// 0x396ac: Shows the command's offset in the fixed window of table C with the value 0x39b1c gives (kind 1).
#[unsafe(export_name = "rb_fn_396ac")]
#[unsafe(link_section = ".text.fn_396ac")]
#[inline(never)]
pub unsafe extern "C" fn show_register_value_c(_args: u64, cmd: u64) {
    unsafe {
        let value = fn_39b1c(g!(-30880) + TABLE_C, cmd);
        show(TABLE_C, cmd, rd64(cmd + 8).wrapping_add(g!(WINDOW_C)), value, 1);
    }
}

/// 0x39704: Shows the command's offset in the fixed window of table C with the popped word as the value (kind 0).
#[unsafe(export_name = "rb_fn_39704")]
#[unsafe(link_section = ".text.fn_39704")]
#[inline(never)]
pub unsafe extern "C" fn show_popped_value_c(args: u64, cmd: u64) {
    unsafe {
        let value = fn_3d28c(args);
        show(TABLE_C, cmd, rd64(cmd + 8).wrapping_add(g!(WINDOW_C)), value, 0);
    }
}

/// 0x39754: As 0x39614 for table D and its own node window.
#[unsafe(export_name = "rb_fn_39754")]
#[unsafe(link_section = ".text.fn_39754")]
#[inline(never)]
pub unsafe extern "C" fn show_register_of_node_d(args: u64, cmd: u64) {
    unsafe {
        let node = fn_3d28c(args) as i16 as i64 as u64;
        let register = rd64(cmd + 8).wrapping_add(node << 33).wrapping_add(g!(WINDOW_D_NODE));
        show(TABLE_D, cmd, register, rd64(register), 3);
    }
}

/// 0x397b4: As 0x39674 for table D.
#[unsafe(export_name = "rb_fn_397b4")]
#[unsafe(link_section = ".text.fn_397b4")]
#[inline(never)]
pub unsafe extern "C" fn show_register_d(_args: u64, cmd: u64) {
    unsafe {
        let register = rd64(cmd + 8).wrapping_add(g!(WINDOW_D));
        show(TABLE_D, cmd, register, rd64(register), 2);
    }
}

/// 0x397ec: As 0x396ac for table D.
#[unsafe(export_name = "rb_fn_397ec")]
#[unsafe(link_section = ".text.fn_397ec")]
#[inline(never)]
pub unsafe extern "C" fn show_register_value_d(_args: u64, cmd: u64) {
    unsafe {
        let value = fn_39b1c(g!(-30880) + TABLE_D, cmd);
        show(TABLE_D, cmd, rd64(cmd + 8).wrapping_add(g!(WINDOW_D)), value, 1);
    }
}

/// 0x39844: As 0x39704 for table D.
#[unsafe(export_name = "rb_fn_39844")]
#[unsafe(link_section = ".text.fn_39844")]
#[inline(never)]
pub unsafe extern "C" fn show_popped_value_d(args: u64, cmd: u64) {
    unsafe {
        let value = fn_3d28c(args);
        show(TABLE_D, cmd, rd64(cmd + 8).wrapping_add(g!(WINDOW_D)), value, 0);
    }
}

/// 0x39894: Pops a node (low 16 bits, sign-extended) then a word (low 32 bits, sign-extended), finds the processor interface
/// register at the command's offset with 0x3999c (the word is its second-block flag) and shows its 64-bit value (kind 3).
#[unsafe(export_name = "rb_fn_39894")]
#[unsafe(link_section = ".text.fn_39894")]
#[inline(never)]
pub unsafe extern "C" fn show_pi_register_of_node_and_block(args: u64, cmd: u64) {
    unsafe {
        let node = fn_3d28c(args);
        let second = fn_3d28c(args);
        let register = fn_3999c(rd64(cmd + 8), node as i16 as i64 as u64, second as i32 as i64 as u64);
        show(PI_TABLE, cmd, register, rd64(register), 3);
    }
}

/// 0x39918: As 0x39894, but the first word popped is the second-block flag and the second is the node.
#[unsafe(export_name = "rb_fn_39918")]
#[unsafe(link_section = ".text.fn_39918")]
#[inline(never)]
pub unsafe extern "C" fn show_pi_register_of_block_and_node(args: u64, cmd: u64) {
    unsafe {
        let second = fn_3d28c(args);
        let node = fn_3d28c(args);
        let register = fn_3999c(rd64(cmd + 8), node as i16 as i64 as u64, second as i32 as i64 as u64);
        show(PI_TABLE, cmd, register, rd64(register), 3);
    }
}

/// 0x39a0c: As 0x39918 with the node 0x3c688 gives, and only the second-block flag popped.
#[unsafe(export_name = "rb_fn_39a0c")]
#[unsafe(link_section = ".text.fn_39a0c")]
#[inline(never)]
pub unsafe extern "C" fn show_pi_register_of_block(args: u64, cmd: u64) {
    unsafe {
        let second = fn_3d28c(args);
        let node = fn_3c688();
        let register = fn_3999c(rd64(cmd + 8), node as i16 as i64 as u64, second as i32 as i64 as u64);
        show(PI_TABLE, cmd, register, rd64(register), 3);
    }
}

/// 0x39a84: Pops a node (low 16 bits, sign-extended) and shows the 64-bit register at the command's offset in that node's
/// block (the window of 0x3942c), against the processor interface table (kind 3).
#[unsafe(export_name = "rb_fn_39a84")]
#[unsafe(link_section = ".text.fn_39a84")]
#[inline(never)]
pub unsafe extern "C" fn show_pi_register_of_node(args: u64, cmd: u64) {
    unsafe {
        let node = fn_3d28c(args) as i16 as i64 as u64;
        let register = rd64(cmd + 8).wrapping_add(node << 33).wrapping_add(g!(WINDOW_NODE_BLOCK));
        show(PI_TABLE, cmd, register, rd64(register), 3);
    }
}

/// 0x34058: The built-in self test command: pops its option letters (L or A, E or R, F) and refuses both of a pair, and
/// the IP34 unless `mode` is 1. Without F, `mode` 0 and 1 with E warn that the test resets the system and cancel unless the
/// answer starts with y. `mode` above 2 gets no prompt (SGI's reads an unset stack word there).
#[unsafe(export_name = "rb_fn_34058")]
#[unsafe(link_section = ".text.fn_34058")]
#[inline(never)]
pub unsafe extern "C" fn bist_command(args: u64, mode: u64) {
    unsafe {
        let mut prompt = 0u32;
        match mode {
            0 => {
                prompt = 1;
                fn_3d28c(args);
            }
            1 => {
                prompt = 1;
                fn_6b5d0();
            }
            2 => {
                fn_3d28c(args);
            }
            _ => {}
        }
        let mut buf = MaybeUninit::<[u8; 32]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        fn_3c7a4(args, b);
        if rd64(PLATFORM) & 0xF000 == 0x4000 && mode != 1 {
            let name = if rd64(PLATFORM) & 0xF000 == 0x4000 {
                4416
            } else if rd64(PLATFORM) & 0xF000 == 0x8000 {
                4424
            } else {
                4432
            };
            fn_680cc(POOL + 4384, POOL + name);
            return;
        }
        let logic = fn_57264(b, 108) != 0 || fn_57264(b, 76) != 0;
        let array = fn_57264(b, 97) != 0 || fn_57264(b, 65) != 0;
        let execute = fn_57264(b, 101) != 0 || fn_57264(b, 69) != 0;
        let results = fn_57264(b, 114) != 0 || fn_57264(b, 82) != 0;
        let force = fn_57264(b, 102) != 0 || fn_57264(b, 70) != 0;
        if logic && array {
            fn_680cc(POOL + 5672);
        } else if execute && results {
            fn_680cc(POOL + 5720);
            fn_680cc(POOL + 5776);
        } else if !force && prompt != 0 && execute {
            fn_680cc(POOL + 5808);
            fn_43968(b, 32);
            let answer = *(b as *const u8);
            if answer != 121 && answer != 89 {
                fn_680cc(POOL + 5864);
            }
        }
    }
}

/// `lwu`: a word read, zero-extended. The compiler builds it from a load and two shifts.
#[inline(always)]
unsafe fn lwu(address: u64) -> u64 {
    unsafe {
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("lwu {v}, 0({a})", v = out(reg) v, a = in(reg) address, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lwu_at(address);
        }
        v
    }
}

/// Hides a value from the compiler's constant tests, so a chain of comparisons stays a chain.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let o: u64;
    unsafe { asm!("/* {0} */", inout(reg) v => o, options(pure, nomem, nostack, preserves_flags)) };
    o
}

/// The string pool and the string table, as the global pointer table holds them: one load where the constant takes four instructions.
#[inline(always)]
unsafe fn pool() -> u64 {
    unsafe { g!(-31400) }
}

#[inline(always)]
unsafe fn strings() -> u64 {
    unsafe { g!(-31376) }
}

/// 0x39ae4: Shows the register at the command's offset in the fixed window, read as 64 bits (kind 2), in the processor
/// interface table.
#[unsafe(export_name = "rb_fn_39ae4")]
#[unsafe(link_section = ".text.fn_39ae4")]
#[inline(never)]
pub unsafe extern "C" fn show_pi_register(_args: u64, cmd: u64) {
    unsafe {
        let register = rd64(cmd + 8).wrapping_add(g!(WINDOW_C));
        show(PI_TABLE, cmd, register, rd64(register), 2);
    }
}

/// 0x39c08: As 0x39ae4 with the value 0x39b1c gives (kind 1).
#[unsafe(export_name = "rb_fn_39c08")]
#[unsafe(link_section = ".text.fn_39c08")]
#[inline(never)]
pub unsafe extern "C" fn show_pi_register_value(_args: u64, cmd: u64) {
    unsafe {
        let value = fn_39b1c(g!(-30880) + PI_TABLE, cmd);
        show(PI_TABLE, cmd, rd64(cmd + 8).wrapping_add(g!(WINDOW_C)), value, 1);
    }
}

/// 0x39c60: `(table, cmd, address, value, kind)`: prints the register's name (the command's 32-bit offset into the table's
/// strings) and address, the value with the text for its kind, then the bit fields (0x3b6ac).
#[unsafe(export_name = "rb_fn_39c60")]
#[unsafe(link_section = ".text.fn_39c60")]
#[inline(never)]
pub unsafe extern "C" fn print_register_value(table: u64, cmd: u64, address: u64, value: u64, kind: u64) {
    unsafe {
        fn_680cc(pool() + 4048, lwu(cmd).wrapping_add(rd64(table + 16)), address);
        fn_680cc(pool() + 1168, value, rd64(g!(-30824).wrapping_add(0x5988 + (kind << 3))));
        fn_3b6ac(table, cmd, 0, 0, 16, value, g!(-31392));
    }
}

/// 0x39d04: As 0x39ae4 with the popped word as the value shown (kind 0).
#[unsafe(export_name = "rb_fn_39d04")]
#[unsafe(link_section = ".text.fn_39d04")]
#[inline(never)]
pub unsafe extern "C" fn show_popped_pi_register_value(args: u64, cmd: u64) {
    unsafe {
        let value = fn_3d28c(args);
        show(PI_TABLE, cmd, rd64(cmd + 8).wrapping_add(g!(WINDOW_C)), value, 0);
    }
}

/// 0x39d54: `(name)`: the help text, the doubleword at +16 of the command record 0x3d780 finds for `name`, or 0.
#[unsafe(export_name = "rb_fn_39d54")]
#[unsafe(link_section = ".text.fn_39d54")]
#[inline(never)]
pub unsafe extern "C" fn command_help_text(name: u64) -> u64 {
    unsafe {
        let record = fn_3d780(name);
        if record == 0 { 0 } else { rd64(record + 16) }
    }
}

/// 0x39d88: Without `flag` lists the command table's names, paged (0x3d304), leaving out dotted ones and indenting flagged
/// ones. With it pops a name and prints its help text (0x39d54), or says there is none.
#[unsafe(export_name = "rb_fn_39d88")]
#[unsafe(link_section = ".text.fn_39d88")]
#[inline(never)]
pub unsafe extern "C" fn help_command(args: u64, flag: u64) {
    unsafe {
        if flag != 0 {
            let mut name = MaybeUninit::<[u8; 48]>::uninit();
            let n = name.as_mut_ptr() as u64;
            fn_3c7a4(args, n);
            let text = fn_39d54(n);
            if text != 0 {
                fn_680cc(pool() + 4040, text);
            } else {
                fn_680cc(pool() + 4000, n);
            }
            return;
        }
        let mut page_state: u32 = c32!(0);
        let mut entry = g!(-30824) + 18752;
        loop {
            let name = rd64(entry);
            if name == 0 {
                return;
            }
            if rd8(name) != b'.' {
                if fn_3d304(&mut page_state as *mut u32 as u64, 23) == 0 {
                    return;
                }
                let indent = if rd32(entry - 8) != 0 { pool() + 3992 } else { strings() + 11232 };
                fn_680cc(pool() + 3984, indent, name);
            }
            entry += 24;
        }
    }
}

/// 0x39e98: Pops up to four arguments (`flag` says how many) and a routine address and calls it, through 0x5824 with the gp
/// at +224 of the register record when bit 18 of the status word is set. The result goes to +16 of the register record.
#[unsafe(export_name = "rb_fn_39e98")]
#[unsafe(link_section = ".text.fn_39e98")]
#[inline(never)]
pub unsafe extern "C" fn call_with_arguments_command(args: u64, flag: u64) {
    unsafe {
        let e = if flag >= 5 { fn_3d28c(args) } else { 0 };
        let d = if opaque(flag) >= 4 { fn_3d28c(args) } else { 0 };
        let c = if opaque(flag) >= 3 { fn_3d28c(args) } else { 0 };
        let b = if opaque(flag) >= 2 { fn_3d28c(args) } else { 0 };
        let routine = fn_3d28c(args);
        let result = if fn_03a20() & (1 << 18) == 0 {
            let f: unsafe extern "C" fn(u64, u64, u64, u64) -> u64 = core::mem::transmute(routine);
            f(b, c, d, e)
        } else {
            fn_05824(b, c, d, e, routine, rd64(rd64(args) + 224))
        };
        wr64(rd64(args) + 16, result);
    }
}

/// 0x39fd0: `(address, first, second, mode)`: calls the routine at `address` through 0x411c, keeping the callee registers
/// around it, and returns its result. Says the address unless `mode` byte 15 is set; for mode word 2 (cached) it first
/// invalidates the secondary cache and gives 0x411c flags 5.
#[unsafe(export_name = "rb_fn_39fd0")]
#[unsafe(link_section = ".text.fn_39fd0")]
#[inline(never)]
pub unsafe extern "C" fn call_routine(address: u64, first: u64, second: u64, mode: u64) -> u64 {
    unsafe {
        if rd8(mode + 15) == 0 {
            fn_680cc(strings() + 11992, address);
        }
        let mut saved = MaybeUninit::<[u64; 9]>::uninit();
        fn_041f8(saved.as_mut_ptr() as u64);
        let cached = rd32(mode) == 2;
        if cached {
            fn_03084();
        }
        let result = fn_0411c_call(address, first, second, if cached { 5 } else { 0 }, 0);
        fn_04224(saved.as_mut_ptr() as u64);
        result
    }
}

/// 0x3a09c: Pops the second argument when `flag` is at least 3, the first when it is at least 2, then a routine address;
/// calls the routine (0x39fd0, with the record at +8 of `args`) and prints what it returned.
#[unsafe(export_name = "rb_fn_3a09c")]
#[unsafe(link_section = ".text.fn_3a09c")]
#[inline(never)]
pub unsafe extern "C" fn call_routine_command(args: u64, flag: u64) {
    unsafe {
        let second = if flag >= 3 { fn_3d28c(args) } else { 0 };
        let first = if flag >= 2 { fn_3d28c(args) } else { 0 };
        let address = fn_3d28c(args);
        let result = fn_39fd0(address, first, second, rd64(args + 8));
        fn_680cc(pool() + 3968, result);
    }
}

/// 0x3a148: Pops a value and a register number (32 means 31) and stores the value in the register array `args` points to.
#[unsafe(export_name = "rb_fn_3a148")]
#[unsafe(link_section = ".text.fn_3a148")]
#[inline(never)]
pub unsafe extern "C" fn set_saved_register_command(args: u64) {
    unsafe {
        let value = fn_3d28c(args);
        let number = fn_3d28c(args);
        let number = if number == 32 { 31 } else { number };
        wr64(rd64(args).wrapping_add(number << 3), value);
    }
}

/// 0x3a1a8: Pops a register number and pushes (0x3d948) that doubleword of the register array `args` points to.
#[unsafe(export_name = "rb_fn_3a1a8")]
#[unsafe(link_section = ".text.fn_3a1a8")]
#[inline(never)]
pub unsafe extern "C" fn get_saved_register_command(args: u64) {
    unsafe {
        let number = fn_3d28c(args);
        fn_3d948(args, rd64(rd64(args).wrapping_add(number << 3)));
    }
}

/// 0x3a2ac: Modifies memory at a popped address in units of `flag >> 8` bytes: with two or more arguments (`flag`'s low
/// byte) fills a count (default 1) with a value; with fewer shows each unit and reads a line (hex stores, empty skips).
#[unsafe(export_name = "rb_fn_3a2ac")]
#[unsafe(link_section = ".text.fn_3a2ac")]
#[inline(never)]
pub unsafe extern "C" fn modify_memory_command(args: u64, flag: u64) {
    unsafe {
        let arguments = flag & 0xFF;
        let count = if arguments >= 3 { fn_3d28c(args) } else { 1 };
        let value = if arguments >= 2 { fn_3d28c(args) } else { 0 };
        let mut address = fn_3d28c(args);
        fn_3a4c0(args, address);
        let size = flag >> 8;
        if arguments >= 2 {
            for _ in 0..count {
                fn_3a258(address, size, value);
                address = address.wrapping_add(size);
            }
            return;
        }
        let mut line = MaybeUninit::<[u8; 80]>::uninit();
        let text = line.as_mut_ptr() as u64;
        loop {
            fn_680cc(pool() + 3904, address, size + size, fn_3a464(address, size));
            if fn_43968(text, 80) == 0 {
                return;
            }
            let first = rd8(text);
            if first != 0 {
                if !first.is_ascii_hexdigit() {
                    return;
                }
                fn_3a258(address, size, fn_683b8(text, 0, 16));
            }
            address = address.wrapping_add(size);
        }
    }
}

/// 0x3a518: Shows a count (default 1) of units of `flag >> 8` bytes (0 shows characters) from a popped address, 16 bytes a
/// line, until the interrupt key (0x5c3c4, deadline at +1208 of `args`) is pressed.
#[unsafe(export_name = "rb_fn_3a518")]
#[unsafe(link_section = ".text.fn_3a518")]
#[inline(never)]
pub unsafe extern "C" fn display_memory_command(args: u64, flag: u64) {
    unsafe {
        let mut count = if flag & 0xFF >= 2 { fn_3d28c(args) } else { 1 };
        let mut address = fn_3d28c(args);
        fn_3a4c0(args, address);
        let size = flag >> 8;
        let per_line: i32 = if size == 0 { 8 } else { (16 / size) as i32 };
        let mut column: i32 = 0;
        while count != 0 {
            if fn_5c3c4(args + 1208) != 0 {
                break;
            }
            if column == 0 {
                fn_680cc(pool() + 3864, address);
            }
            if size == 0 {
                let c = fn_3a464(address, 1) as i32;
                fn_680cc(if (32..127).contains(&c) { pool() + 3888 } else { pool() + 3896 }, c as i64 as u64);
            } else {
                fn_680cc(pool() + 3880, size + size, fn_3a464(address, size));
            }
            column += 1;
            if column == per_line {
                fn_680cc(strings() + 1092);
                column = 0;
            }
            address = address.wrapping_add(if size == 0 { 1 } else { size });
            count -= 1;
        }
        if column != 0 {
            fn_680cc(strings() + 1092);
        }
    }
}

/// 0x3b4f4: Pops a floating-point register number and pushes (0x3d948) that register's value (0x3e90).
#[unsafe(export_name = "rb_fn_3b4f4")]
#[unsafe(link_section = ".text.fn_3b4f4")]
#[inline(never)]
pub unsafe extern "C" fn get_fp_register_command(args: u64) {
    unsafe {
        let number = fn_3d28c(args);
        fn_3d948(args, fn_03e90(number));
    }
}

/// 0x3d65c: The doubleword at +0 of the 16-byte entry `index` of the table at `table`. Assembly: the compiler leaves the
/// load out of the return's delay slot, four bytes over SGI's size.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_3d65c")]
#[unsafe(link_section = ".text.fn_3d65c")]
pub unsafe extern "C" fn table_entry_first_word(_index: u64, _table: u64) -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "dsll $2, $4, 4",
        "daddu $2, $5, $2",
        "jr $31",
        "ld $2, 0($2)",
        ".set pop",
    )
}

/// 0x3c4b0: Pops two words and pushes (0x3d948) the first ORed with the second shifted left 30.
#[unsafe(export_name = "rb_fn_3c4b0")]
#[unsafe(link_section = ".text.fn_3c4b0")]
#[inline(never)]
pub unsafe extern "C" fn push_word_pair_shift_30(args: u64) {
    unsafe {
        let low = fn_3d28c(args);
        let high = fn_3d28c(args);
        fn_3d948(args, low | (high << 30));
    }
}

/// 0x3c504: Pops two words and pushes (0x3d948) the first ORed with the second shifted left 24 plus the node register window
/// base.
#[unsafe(export_name = "rb_fn_3c504")]
#[unsafe(link_section = ".text.fn_3c504")]
#[inline(never)]
pub unsafe extern "C" fn push_word_pair_window_24(args: u64) {
    unsafe {
        let low = fn_3d28c(args);
        let high = fn_3d28c(args);
        fn_3d948(args, low | (high << 24).wrapping_add(node_registers()));
    }
}

/// The offset in the saved register record (the doubleword at +0 of the argument block) of the coprocessor 0 register
/// `code` (Status 12, Cause 13, EPC 14, BadVAddr 8, ErrorEPC 30), or 0 when it is not saved.
#[inline(always)]
fn saved_cp0_offset(code: u64) -> u64 {
    if code == 12 {
        256
    } else if code == 13 {
        264
    } else if code == 14 {
        272
    } else if code == 8 {
        280
    } else if code == 30 {
        288
    } else {
        0
    }
}

/// 0x3be14: Pops a value and writes coprocessor 0 register `code`: the saved copy (with a note that it was changed) for
/// the five registers the exception record holds, else the register itself (0x3d68).
#[unsafe(export_name = "rb_fn_3be14")]
#[unsafe(link_section = ".text.fn_3be14")]
#[inline(never)]
pub unsafe extern "C" fn write_cp0_register(args: u64, code: u64) {
    unsafe {
        let value = fn_3d28c(args);
        let offset = saved_cp0_offset(code);
        if offset == 0 {
            fn_03d68(code, value);
        } else {
            wr64(rd64(args) + offset, value);
            fn_680cc(pool() + 936);
        }
    }
}

/// 0x3bedc: Pushes (0x3d948) coprocessor 0 register `code`: the saved copy for the five registers the exception record
/// holds, else the register itself (0x3c40).
#[unsafe(export_name = "rb_fn_3bedc")]
#[unsafe(link_section = ".text.fn_3bedc")]
#[inline(never)]
pub unsafe extern "C" fn push_cp0_register(args: u64, code: u64) {
    unsafe {
        let offset = saved_cp0_offset(code);
        let value = if offset == 0 { fn_03c40(code) } else { rd64(rd64(args) + offset) };
        fn_3d948(args, value);
    }
}

/// 0x3ba68: Prints coprocessor 0 register `sel & 0xff` (a number past 30 is refused): its name and number, the value with
/// the text for where it came from (the saved copy, a popped value when bit 8 is set, or the register) and its bit fields.
#[unsafe(export_name = "rb_fn_3ba68")]
#[unsafe(link_section = ".text.fn_3ba68")]
#[inline(never)]
pub unsafe extern "C" fn print_cp0_register(args: u64, sel: u64) {
    unsafe {
        let code = sel & 0xFF;
        if code >= 31 {
            fn_680cc(pool() + 1104);
            return;
        }
        let offset = saved_cp0_offset(code);
        let (value, source) = if sel & 0x100 != 0 {
            (fn_3d28c(args), pool() + 472)
        } else if offset != 0 {
            (rd64(rd64(args) + offset), pool() + 1192)
        } else {
            (fn_03c40(code), pool() + 504)
        };
        fn_680cc(pool() + 1144, rd64(g!(-31384) + 0xA1530 + (code << 3)), code);
        fn_680cc(pool() + 1168, value, source);
        let table = g!(-30824) + 22888;
        fn_3b6ac(table, rd64(table) + code * 24, 0, 0, 16, value, g!(-31392));
    }
}

/// 0x3b6ac: Prints the bit fields of `value` that record `cmd` lists (first index at +16, count at +18, into 16-byte field
/// records): in brackets with `compact`, else one per line with range and kind. `literal` shows each field's fixed value
/// at +8 instead (a placeholder when its flag byte is clear).
#[unsafe(export_name = "rb_fn_3b6ac")]
#[unsafe(link_section = ".text.fn_3b6ac")]
#[inline(never)]
pub unsafe extern "C" fn print_register_fields(table: u64, cmd: u64, compact: u64, literal: u64, digits: u64, value: u64, print: u64) {
    unsafe {
        let first = rd16(cmd + 16) as u64;
        let count = rd8(cmd + 18) as u64;
        let names = rd64(table + 16);
        let say: unsafe extern "C" fn(u64, ...) -> u64 = core::mem::transmute(print);
        let marks = g!(-30568);
        if compact != 0 {
            say(marks + 8976, 0x5B);
        }
        if count == 0 {
            return;
        }
        let mut text = MaybeUninit::<[u8; 80]>::uninit();
        let mut shift = MaybeUninit::<[u8; 2]>::uninit();
        let buf = text.as_mut_ptr() as u64;
        let shift_at = shift.as_mut_ptr() as u64;
        let end = (first + count) << 4;
        let last = end - 16;
        let mut at = first << 4;
        loop {
            let field = rd64(table + 8) + at;
            let high = rd8(field + 4) as i32;
            let low = rd8(field + 5) as i32;
            let kind = rd8(field + 6) as u64;
            let flag = rd8(field + 7);
            let width = (high - low + 1) as i64 as u64;
            let name = lwu(field) + names;
            let shown;
            if literal == 0 {
                let mut v = value >> low;
                if high != 63 {
                    v &= 1u64.wrapping_shl(width as u32).wrapping_sub(1);
                }
                shown = v;
                fn_39244(buf, digits, v, width, 1);
            } else {
                shown = rd64(field + 8);
                if flag != 0 {
                    fn_39244(buf, digits, shown, width, 1);
                } else {
                    fn_675c8(buf, marks + 8980);
                }
            }
            if compact != 0 {
                say(marks + 8984, name, buf, marks + if at < last { 8992 } else { 8996 });
            } else {
                if high == low {
                    say(marks + 9000, high as u64);
                } else {
                    say(marks + 9016, high as u64, low as u64);
                }
                say(marks + 9032, rd64(g!(-31384) + 0xD93A0 + (kind << 4)), name, buf);
                if shown != 0 {
                    let angle = fn_57264(name, 0x3C);
                    if angle != 0 && (literal == 0 || flag != 0) {
                        fn_3915c(angle, shift_at, shift_at + 1);
                        let by = rd8(shift_at + 1) as u64;
                        if by != 0 {
                            let width = (by as i32 + high - low + 1) as i64 as u64;
                            fn_39244(buf, digits, shown << by, width, 1);
                            say(marks + 9048, rd8(shift_at + 1) as u64, buf);
                        }
                    }
                }
                say(strings() + 1092);
            }
            at += 16;
            if at == end {
                break;
            }
        }
    }
}

/// Unsigned divide that traps on zero (`teq`, code 7) as SGI's does, where Rust's would panic.
#[inline(always)]
unsafe fn divide(left: u64, right: u64, remainder: bool) -> u64 {
    unsafe {
        let out: u64;
        if remainder {
            asm!("ddivu $zero, {l}, {r}", "teq {r}, $zero, 7", "mfhi {o}", l = in(reg) left, r = in(reg) right, o = out(reg) out, options(nomem, nostack));
        } else {
            asm!("ddivu $zero, {l}, {r}", "teq {r}, $zero, 7", "mflo {o}", l = in(reg) left, r = in(reg) right, o = out(reg) out, options(nomem, nostack));
        }
        out
    }
}

/// 0x3bf88: Applies operator `op & 0xffff` (ASCII, or 264-267 loads, 412/413 or/and, 414/415 shifts, 418-421 compares) to
/// popped words, right operand first (unary with bit 16), and pushes the result unless bit 17 is set. A zero divisor warns,
/// then traps. SGI pushes a stack leftover for an unknown operator; this pushes 0.
#[unsafe(export_name = "rb_fn_3bf88")]
#[unsafe(link_section = ".text.fn_3bf88")]
#[inline(never)]
pub unsafe extern "C" fn evaluate_expression(args: u64, op: u64) {
    unsafe {
        let right = if op & 0x1_0000 == 0 { fn_3d28c(args) } else { opaque(0) };
        let left = fn_3d28c(args);
        let result = match op & 0xFFFF {
            33 => (left == 0) as u64,
            37 => {
                if right == 0 {
                    fn_680cc(pool() + 880);
                }
                divide(left, right, true)
            }
            38 => right & left,
            42 => right.wrapping_mul(left),
            43 => right.wrapping_add(left),
            45 => left.wrapping_sub(right),
            47 => {
                if right == 0 {
                    fn_680cc(pool() + 848);
                }
                divide(left, right, false)
            }
            60 => (left < right) as u64,
            62 => (right < left) as u64,
            94 => right ^ left,
            105 | 267 => rd64(left),
            110 => left.wrapping_neg(),
            124 => right | left,
            126 => !left,
            264 => rd8(left) as u64,
            265 => rd16(left) as u64,
            266 => rd32(left) as u64,
            412 => (left != 0 || right != 0) as u64,
            413 => (left != 0 && right != 0) as u64,
            414 => left.wrapping_shl(right as u32),
            415 => left.wrapping_shr(right as u32),
            418 => (right == left) as u64,
            419 => (right != left) as u64,
            420 => (right >= left) as u64,
            421 => (left >= right) as u64,
            _ => {
                fn_680cc(pool() + 912, op & 0x7F);
                0
            }
        };
        if op & 0x2_0000 == 0 {
            fn_3d948(args, result);
        }
    }
}

/// The mapped flash window at flash offset 0.
const FLASH: u64 = 0xC000_0000_1FC0_0000;

/// 0x3a258: Stores `value` at `address` as a byte, halfword, word or doubleword for `size` 1, 2, 4 or 8; any other size
/// stores nothing.
#[unsafe(export_name = "rb_fn_3a258")]
#[unsafe(link_section = ".text.fn_3a258")]
#[inline(never)]
pub unsafe extern "C" fn store_sized(address: u64, size: u64, value: u64) {
    unsafe {
        // The empty asm keeps the compare chain: left alone LLVM makes a binary search, four bytes over SGI's size.
        let mut size = size;
        if size == 1 {
            return wr8(address, value as u8);
        }
        asm!("", inout("$5") size, options(nomem, nostack, preserves_flags));
        if size == 2 {
            return wr16(address, value as u16);
        }
        asm!("", inout("$5") size, options(nomem, nostack, preserves_flags));
        if size == 4 {
            return wr32(address, value as u32);
        }
        if size == 8 {
            wr64(address, value);
        }
    }
}

/// 0x161d0: The address of the first byte of the `len` bytes at `first` that differs from the byte at the same place from
/// `second`, or -1 when they are equal.
#[unsafe(export_name = "rb_fn_161d0")]
#[unsafe(link_section = ".text.fn_161d0")]
#[inline(never)]
pub unsafe extern "C" fn first_mismatch(first: u64, second: u64, len: u64) -> u64 {
    unsafe {
        let mut at = first;
        let mut other = second;
        while at != first.wrapping_add(len) {
            if rd8(at) != rd8(other) {
                return at;
            }
            other = other.wrapping_add(1);
            at = at.wrapping_add(1);
        }
        u64::MAX
    }
}

/// 0x2cf10: When the NVRAM checksum self test (0x2cea8) passes, clears the valid flag (0x2ce84 with 1213 and 0) and stores
/// the new checksum (0x2cde4) with 1212; else says the inventory is already invalid.
#[unsafe(export_name = "rb_fn_2cf10")]
#[unsafe(link_section = ".text.fn_2cf10")]
#[inline(never)]
pub unsafe extern "C" fn invalidate_nvram_inventory() {
    unsafe {
        if fn_2cea8() != 0 {
            fn_2ce84(1213, 0);
            fn_2ce84(1212, fn_2cde4());
        } else {
            fn_680cc(g!(-31512) + 12016);
        }
    }
}

/// 0x1b4d8: Jumps to the routine the table at flash 0x6c948 holds for the error `code`, -125 to -100, which returns its
/// text; any other code takes the entry of code -119, which is the text of 0x1b514 (as are five more). A tail jump: the
/// routines go on from here with `$ra` untouched.
#[unsafe(export_name = "rb_fn_1b4d8")]
#[unsafe(link_section = ".text.fn_1b4d8")]
#[inline(never)]
pub unsafe extern "C" fn error_text(code: u64) -> u64 {
    unsafe {
        // `addiu`: a 32-bit add that sign-extends; the compiler's `i32` add is preceded by an `sll`.
        let index: u64;
        asm!("addiu {i}, {c}, 125", c = in(reg) code, i = out(reg) index, options(pure, nomem, nostack));
        let slot = if index < 26 { index } else { 6 };
        asm!("jr {t}", t = in(reg) crate::hw::rd64_in(FLASH + 0x6C948 + (slot << 3)), options(noreturn));
    }
}

/// 0x1b514: The text for an error code with no routine of its own; also where six table entries of 0x1b4d8 land.
#[unsafe(export_name = "rb_fn_1b514")]
#[unsafe(link_section = ".text.fn_1b514")]
#[inline(never)]
pub unsafe extern "C" fn error_text_unknown() -> u64 {
    FLASH + 0x75000
}

/// 0x5468: Steps over the trapping instruction (EPC plus 4), reloads the general registers the trap handler parked in
/// floating-point registers 6 to 25, 27 to 29 and 31, and returns from the exception. Assembly: Rust has no form for it.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05468")]
#[unsafe(link_section = ".text.fn_05468")]
pub unsafe extern "C" fn resume_after_trap() -> ! {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "dmfc0 $25, $14",
        "dmfc1 $1, $f6",
        "dmfc1 $4, $f7",
        "dmfc1 $5, $f8",
        "dmfc1 $6, $f9",
        "dmfc1 $2, $f10",
        "dmfc1 $3, $f11",
        "dmfc1 $12, $f12",
        "daddi $25, $25, 4",
        "dmtc0 $25, $14",
        "dmfc1 $13, $f13",
        "dmfc1 $14, $f14",
        "dmfc1 $15, $f15",
        "dmfc1 $8, $f16",
        "dmfc1 $9, $f17",
        "dmfc1 $10, $f18",
        "dmfc1 $11, $f19",
        "dmfc1 $16, $f20",
        "dmfc1 $17, $f21",
        "dmfc1 $18, $f22",
        "dmfc1 $19, $f23",
        "dmfc1 $20, $f24",
        "dmfc1 $21, $f25",
        "dmfc1 $24, $f27",
        "dmfc1 $25, $f28",
        "dmfc1 $29, $f29",
        "dmfc1 $31, $f31",
        "eret",
        ".set pop",
    )
}

/// 0x54d8: Says a breakpoint was hit, with the upper half of the instruction word at EPC and EPC itself, and asks whether to
/// go on: any key but `q` resumes (0x5468), `q` goes back to the monitor through the code at 0x1f64 with 242 and the
/// text of that.
#[unsafe(export_name = "rb_fn_054d8")]
#[unsafe(link_section = ".text.fn_054d8")]
#[inline(never)]
pub unsafe extern "C" fn breakpoint_prompt(_a0: u64, _a1: u64) -> ! {
    unsafe {
        fn_43988(FLASH + 0x8A258);
        let epc = crate::dmfc0!("14");
        fn_3c9e0((rd32(epc) >> 16) as u64 & 0xF_FFFF);
        fn_43988(FLASH + 0x8A26B);
        fn_3c9e0(epc);
        fn_43988(FLASH + 0x8A2A8);
        if fn_43c78() != 0x71 {
            fn_05468();
        }
        asm!("j fn_01a24 + 1344", in("$4") 242u64, in("$5") FLASH + 0x8A278, options(noreturn));
    }
}

/// 0x3c90c: The answer of the function at gp-30528 when given what the function at gp-31280 gives for `cpu`.
#[unsafe(export_name = "rb_fn_3c90c")]
#[unsafe(link_section = ".text.fn_3c90c")]
#[inline(never)]
pub unsafe extern "C" fn unknown_3c90c(cpu: u64) -> u64 {
    unsafe {
        let mut value = gp_call!(-31280, (u64) -> u64, cpu);
        // Keeps the second call a call: SGI returns through its own epilogue.
        asm!("", inout("$2") value, options(nomem, nostack, preserves_flags));
        gp_call!(-30528, (u64) -> u64, value)
    }
}

/// 0x3d2d4: Writes the character `c` through the function at +32 of the console object 0x3a38 gives.
#[unsafe(export_name = "rb_fn_3d2d4")]
#[unsafe(link_section = ".text.fn_3d2d4")]
#[inline(never)]
pub unsafe extern "C" fn put_char(c: u64) {
    unsafe {
        let console = fn_03a38();
        let write: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(console + 32));
        write(c);
    }
}

/// 0x3d66c: The length of the 16-byte entry `index` of the table at `table`, the next entry's first doubleword less its
/// own; 0 for the last entry, whose index is one less than the count at word 24888 of the block gp-30368 points to.
#[unsafe(export_name = "rb_fn_3d66c")]
#[unsafe(link_section = ".text.fn_3d66c")]
#[inline(never)]
pub unsafe extern "C" fn table_entry_length(index: u64, table: u64) -> u64 {
    unsafe {
        let last: u64;
        // `addiu`: a 32-bit add that sign-extends, where the compiler's own add costs a shift pair more.
        asm!("addiu {l}, {c}, -1", c = in(reg) lw::<24888>(g!(-30368)), l = out(reg) last, options(pure, nomem, nostack));
        let mut entry = table.wrapping_add(index << 4);
        // SGI forms the entry address before the compare, so the last entry retires the same count.
        asm!("/* {0} */", inout(reg) entry, options(nomem, nostack, preserves_flags));
        if index == last {
            return 0;
        }
        rd64(entry + 16).wrapping_sub(rd64(entry))
    }
}

/// 0x3dea8: Appends the pair `(kind, value)` to the list of 16-byte entries at `rec`+32 (count at +1056, 64 at most; a
/// full list drops it) and gives the address just before the new entry's slot.
#[unsafe(export_name = "rb_fn_3dea8")]
#[unsafe(link_section = ".text.fn_3dea8")]
#[inline(never)]
pub unsafe extern "C" fn append_token(rec: u64, kind: u64, value: u64) -> u64 {
    unsafe {
        let n = rd32(rec + 0x420) as i32;
        let next = n.wrapping_add(1);
        let slot = rec.wrapping_add((next as i64 as u64) << 4);
        if n < 64 {
            wr32(rec + 0x420, next as u32);
            wr64(slot + 24, value);
            wr64(slot + 16, kind);
        }
        slot
    }
}

/// 0x41b60: Sets the three doublewords at +0, +8 and +16 of the record to `start`, the word at +24 and the byte at +28
/// to 0, and returns 0.
#[unsafe(export_name = "rb_fn_41b60")]
#[unsafe(link_section = ".text.fn_41b60")]
#[inline(never)]
pub unsafe extern "C" fn unknown_41b60(rec: u64, start: u64) -> u64 {
    unsafe {
        wr8(rec + 28, 0);
        wr32(rec + 24, 0);
        wr64(rec + 16, start);
        wr64(rec + 8, start);
        wr64(rec, start);
        0
    }
}

/// 0x43968: Calls 0x67dc8 with `buf`, `n` and two zeros, and returns its answer.
#[unsafe(export_name = "rb_fn_43968")]
#[unsafe(link_section = ".text.fn_43968")]
#[inline(never)]
pub unsafe extern "C" fn unknown_43968(buf: u64, n: u64) -> u64 {
    unsafe {
        let mut value = fn_67dc8(buf, n, 0, 0);
        // Keeps the call a call: SGI returns through its own epilogue.
        asm!("", inout("$2") value, options(nomem, nostack, preserves_flags));
        value
    }
}

/// 0x43d1c: Says the field-replaceable-unit analyzer is not implemented, through the print routine `print`, and
/// returns 1.
#[unsafe(export_name = "rb_fn_43d1c")]
#[unsafe(link_section = ".text.fn_43d1c")]
#[inline(never)]
pub unsafe extern "C" fn fru_analysis_unsupported_a(print: u64) -> u64 {
    unsafe {
        let print: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(print);
        print(g!(-29016) + 7424);
        1
    }
}

/// 0x43d44: As 0x43d1c, with the text that names `node` (printed through `print` with the node number).
#[unsafe(export_name = "rb_fn_43d44")]
#[unsafe(link_section = ".text.fn_43d44")]
#[inline(never)]
pub unsafe extern "C" fn fru_analysis_unsupported_b(node: u64, print: u64) -> u64 {
    unsafe {
        let print: unsafe extern "C" fn(u64, u64) -> u64 = core::mem::transmute(print);
        // SGI swaps the arguments through `$v0`: one more move than the compiler's own.
        let mut node = node;
        asm!("", inout("$2") node, options(nomem, nostack, preserves_flags));
        let mut value = print(g!(-29016) + 7464, node);
        // Keeps the call a call: SGI returns through its own epilogue.
        asm!("", inout("$2") value, options(nomem, nostack, preserves_flags));
        value
    }
}

/// 0x14b50: Continues on the stack top 0x14ac8 is given: the word 0x3d28c pops from `args`, or 0 when `flag` is zero.
#[unsafe(export_name = "rb_fn_14b50")]
#[unsafe(link_section = ".text.ovf.fn_14b50")]
#[inline(never)]
pub unsafe extern "C" fn start_on_stack_command(args: u64, flag: u64) {
    unsafe {
        let top = if flag != 0 { fn_3d28c(args) } else { 0 };
        fn_14ac8(top);
    }
}

/// 0x3c8c0: Waits as many seconds as the word the function at gp-31280 pops from `args` (microseconds through the
/// function at gp-30528).
#[unsafe(export_name = "rb_fn_3c8c0")]
#[unsafe(link_section = ".text.fn_3c8c0")]
#[inline(never)]
pub unsafe extern "C" fn sleep_command(args: u64) {
    unsafe {
        let mut micro = gp_call!(-31280, (u64) -> u64, args);
        let wait: unsafe extern "C" fn(u64) = core::mem::transmute(g!(-30528));
        // SGI's shift-and-add chain for 1,000,000, whose instruction count the wait that follows has to keep.
        asm!(
            "dsll {t}, {v}, 4", "dsubu {t}, {t}, {v}", "dsll {t}, {t}, 2", "daddu {t}, {t}, {v}",
            "dsll {t}, {t}, 5", "daddu {t}, {t}, {v}", "dsll {t}, {t}, 3", "daddu {v}, {t}, {v}",
            v = inout(reg) micro, t = out(reg) _, options(nomem, nostack)
        );
        wait(micro << 6);
    }
}

/// 0x3d28c: Pops one doubleword from the stack of 8-byte slots at +1072 of `dev` (the count is the word at +1200). An
/// empty stack prints a message and gives 0.
#[unsafe(export_name = "rb_fn_3d28c")]
#[unsafe(link_section = ".text.ovf.fn_3d28c")]
#[inline(never)]
pub unsafe extern "C" fn pop_word(dev: u64) -> u64 {
    unsafe {
        let count = crate::hw::sgi_read((dev + 1200) as *const i32);
        if count == 0 {
            gp_call!(-31392, (u64), g!(-31376) + 24704);
            return 0;
        }
        let top = count.wrapping_sub(1);
        wr32(dev + 1200, top as u32);
        crate::hw::sgi_get(dev.wrapping_add((top as i64 as u64) << 3).wrapping_add(1072) as *const u64)
    }
}

/// 0x3d814: The word at +8 of the record 0x3d780 finds for `name`, or 0 when it finds none.
#[unsafe(export_name = "rb_fn_3d814")]
#[unsafe(link_section = ".text.ovf.fn_3d814")]
#[inline(never)]
pub unsafe extern "C" fn symbol_value(name: u64) -> u64 {
    unsafe {
        let record = fn_3d780(name);
        if record == 0 { 0 } else { lw::<8>(record) }
    }
}

/// 0x3d948: Pushes `value` on the stack 0x3d28c pops from: slot count + 1 of 8 bytes at +1064 of `dev`, the count
/// (the word at +1200) stepping. At 16 or more it prints a message and pushes nothing.
#[unsafe(export_name = "rb_fn_3d948")]
#[unsafe(link_section = ".text.ovf.fn_3d948")]
#[inline(never)]
pub unsafe extern "C" fn push_word(dev: u64, value: u64) {
    unsafe {
        let count = crate::hw::sgi_read((dev + 1200) as *const i32);
        if count >= 16 {
            fn_680cc(g!(-30376) + 24680);
            return;
        }
        let top = count.wrapping_add(1) as i64 as u64;
        wr32(dev + 1200, top as u32);
        wr64(dev.wrapping_add(top << 3) + 1064, value);
    }
}

/// 0x41d34: Looks up the data symbol the debug table is kept under (0x41c18) and stores `hook` at +72 of the table
/// it points to; when the lookup fails (-1) it says so.
#[unsafe(export_name = "rb_fn_41d34")]
#[unsafe(link_section = ".text.fn_41d34")]
#[inline(never)]
pub unsafe extern "C" fn install_debug_hook(hook: u64) {
    unsafe {
        let mut query = MaybeUninit::<[u64; 4]>::uninit();
        let query = query.as_mut_ptr() as *mut u64;
        query.sgi_wr(g!(-29032) + 24696);
        query.add(3).sgi_wr(hook);
        let found = fn_41c18(query as u64);
        let hook = query.add(3).sgi_read();
        if found == -1 {
            fn_680cc(g!(-29032) + 24712);
        } else {
            wr64(rd64(query.add(1).sgi_read()) + 72, hook);
        }
    }
}

/// 0x43770: Sets the node's port register pair for `port` (bit 0 picks the register of the pair, bit 1 the block):
/// with `on` writes the enable command and then the start command, without it writes the plain command only.
#[unsafe(export_name = "rb_fn_43770")]
#[unsafe(link_section = ".text.fn_43770")]
#[inline(never)]
pub unsafe extern "C" fn set_port_monitor(node: u64, port: u64, on: u64) {
    unsafe {
        let block = if port & 2 != 0 { 0x20_0090 } else { 0x90 };
        let register = (node << 33).wrapping_add(block).wrapping_add(g!(-32680));
        let plain = (port & 1) + 16;
        if on != 0 {
            wr64(register, plain | 0x100);
            wr64(register, (port & 1) + 12);
        } else {
            wr64(register, plain);
        }
    }
}

/// 0x43ce4: Starts the debug session for `a`: 0x41e58 and 0x41d8c (alternate register set, -1) on it, then installs
/// the debug hook the global pointer table holds at gp-28992.
#[unsafe(export_name = "rb_fn_43ce4")]
#[unsafe(link_section = ".text.ovf.fn_43ce4")]
#[inline(never)]
pub unsafe extern "C" fn start_debug_session(a: u64) {
    unsafe {
        fn_41e58(a);
        fn_41d8c(u64::MAX, a);
        fn_41d34(g!(-28992));
    }
}

/// 0x3a464: The `size` bytes (1, 2, 4 or 8) at `address`, zero-extended. Any other size returns what the stack slot held.
#[unsafe(export_name = "rb_fn_3a464")]
#[unsafe(link_section = ".text.ovf.fn_3a464")]
#[inline(never)]
pub unsafe extern "C" fn load_sized(address: u64, size: u64) -> u64 {
    unsafe {
        let slot = MaybeUninit::<u64>::uninit();
        let mut size = size;
        let value;
        if size == 1 {
            value = *(address as *const u8) as u64;
        } else {
            asm!("", inout("$5") size, options(nomem, nostack, preserves_flags));
            if size == 2 {
                value = crate::hw::sgi_get(address as *mut u16) as u64;
            } else {
                asm!("", inout("$5") size, options(nomem, nostack, preserves_flags));
                if size == 4 {
                    value = crate::hw::sgi_get(address as *mut u32) as u64;
                } else if size == 8 {
                    value = crate::hw::sgi_get(address as *mut u64);
                } else {
                    value = crate::hw::sgi_read(slot.as_ptr());
                }
            }
        }
        value
    }
}

/// 0x3c740: Pops a word from `args` and pushes it back: sign-extended from 32 bits when `tag` is -1, else with its top
/// byte replaced by the low byte of `tag`.
#[unsafe(export_name = "rb_fn_3c740")]
#[unsafe(link_section = ".text.fn_3c740")]
#[inline(never)]
pub unsafe extern "C" fn retag_top_word(args: u64, tag: u64) {
    unsafe {
        let popped = gp_call!(-31280, (u64) -> u64, args);
        let mut value = popped as i32 as i64 as u64;
        if tag != u64::MAX {
            // The barrier keeps shift-and-shift: left alone LLVM builds the mask in four instructions.
            let mut low = popped << 8;
            asm!("/* {0} */", inout(reg) low, options(nomem, nostack, preserves_flags));
            value = (low >> 8) | (tag << 56);
        }
        gp_call!(-30752, (u64, u64), args, value);
    }
}

/// 0x3c7a4: Pops a byte count, then for each eight bytes pops a word into `buf`, and ends the buffer with a zero byte.
#[unsafe(export_name = "rb_fn_3c7a4")]
#[unsafe(link_section = ".text.ovf.fn_3c7a4")]
#[inline(never)]
pub unsafe extern "C" fn pop_bytes_to_buffer(args: u64, buf: u64) {
    unsafe {
        let mut count = gp_call!(-31280, (u64) -> u64, args) as i32 as i64;
        asm!("/* {0} */", inout(reg) count, options(nomem, nostack, preserves_flags));
        let mut left = count as i32;
        let mut at = buf;
        while left > 0 {
            let word = c64!(gp_call!(-31280, (u64) -> u64, args));
            gp_call!(-30544, (u64, u64, u64), at, core::ptr::addr_of!(word) as u64, 8);
            left = left.wrapping_sub(8);
            asm!("/* {0} */", inout(reg) left, options(nomem, nostack, preserves_flags));
            at = at.wrapping_add(8);
        }
        wr8((count as u64).wrapping_add(buf), 0);
    }
}

/// 0x3c838: Pops `rows` buffers of 32 bytes with 0x3c7a4, then prints them last to first. The frame holds three.
#[unsafe(export_name = "rb_fn_3c838")]
#[unsafe(link_section = ".text.fn_3c838")]
#[inline(never)]
pub unsafe extern "C" fn pop_and_print_rows(args: u64, rows: u64) {
    unsafe {
        let mut buffers = MaybeUninit::<[u8; 96]>::uninit();
        let first = buffers.as_mut_ptr() as u64;
        if rows != 0 {
            let mut end = first.wrapping_add(rows << 5);
            let mut at = first;
            loop {
                gp_call!(-31000, (u64, u64), args, at);
                at = at.wrapping_add(32);
                asm!("/* {0} */", inout(reg) at, options(nomem, nostack, preserves_flags));
                if at == end {
                    break;
                }
            }
            asm!("/* {0} */", inout(reg) end, options(nomem, nostack, preserves_flags));
            let stop = first.wrapping_sub(32);
            let mut at = end.wrapping_sub(32);
            loop {
                gp_call!(-30536, (u64), at);
                at = at.wrapping_sub(32);
                asm!("/* {0} */", inout(reg) at, options(nomem, nostack, preserves_flags));
                if at == stop {
                    break;
                }
            }
        }
    }
}

/// 0x3c9e0: Prints `value` as 16 hex digits, most significant first, through the console writer at gp-30504. Returns
/// -1 as soon as the writer does, else 0.
#[unsafe(export_name = "rb_fn_3c9e0")]
#[unsafe(link_section = ".text.fn_3c9e0")]
#[inline(never)]
pub unsafe extern "C" fn print_hex_digits(value: u64) -> i64 {
    unsafe {
        let mut value = value;
        let mut i = 0u32;
        loop {
            let digit = value >> 60;
            let base = if digit < 10 { 48 } else { 87 };
            let r = gp_call!(-30504, (u64) -> i64, digit + base);
            i += 1;
            if r < 0 {
                return -1;
            }
            value <<= 4;
            if i == 16 {
                return 0;
            }
        }
    }
}

/// 0x3d47c: Copies the string at `src` to `dst` with the lowercase letters made uppercase, and returns the address of
/// the terminating zero it wrote. Source bytes are read as the big-endian doubleword that holds them.
#[unsafe(export_name = "rb_fn_3d47c")]
#[unsafe(link_section = ".text.fn_3d47c")]
#[inline(never)]
pub unsafe extern "C" fn copy_uppercase(dst: u64, src: u64) -> u64 {
    unsafe {
        let mut out = dst;
        let mut from = src;
        loop {
            let word = crate::hw::sgi_read((from & !7) as *const u64) << ((from & 7) << 3);
            let c = (word >> 56) as u8;
            if c == 0 {
                break;
            }
            from += 1;
            wr8(out, if c.wrapping_sub(97) < 26 { c - 32 } else { c });
            out += 1;
        }
        wr8(out, 0);
        out
    }
}

/// 0x3d844: The address of the first 24-byte record whose first doubleword is not zero and whose word at +8 is `id`, in
/// the table at +0x4930 of the first table pointer (the second pointer, +0xb4930, gives the address returned); the table
/// ends at the record whose doubleword at +16 is zero. 0 when none matches.
#[unsafe(export_name = "rb_fn_3d844")]
#[unsafe(link_section = ".text.fn_3d844")]
#[inline(never)]
pub unsafe extern "C" fn find_record_by_id(id: u64) -> u64 {
    unsafe {
        let mut table: u64 = g!(-30360);
        let mut shadow: u64 = g!(-30352);
        if rd64(table + 0x4940) != 0 {
            let mut used = rd64(table + 0x4930);
            loop {
                if used != 0 && lw::<0x4938>(table) == id {
                    return shadow + 0xB_4930;
                }
                shadow += 24;
                let more = rd64(table + 0x4958);
                table += 24;
                if more == 0 {
                    break;
                }
                used = rd64(table + 0x4930);
            }
        }
        0
    }
}

/// 0x5594: Says a watchpoint was hit with EPC and asks whether to go on: any key but `q` resumes (0x5468), `q` goes back
/// to the monitor through the code at 0x1f64 with the two arguments it was given.
#[unsafe(export_name = "rb_fn_05594")]
#[unsafe(link_section = ".text.ovf.fn_05594")]
#[inline(never)]
pub unsafe extern "C" fn watchpoint_prompt(a0: u64, a1: u64) -> ! {
    unsafe {
        fn_43988(FLASH + 0x8A28F);
        fn_3c9e0(crate::dmfc0!("14"));
        fn_3c9ac(10);
        fn_43988(FLASH + 0x8A2A8);
        if fn_43c78() != 0x71 {
            fn_05468();
        }
        asm!("j fn_01a24 + 1344", in("$4") a0, in("$5") a1, options(noreturn));
    }
}

/// 0x3c39c: Pops an address and pushes it back remapped for `mode` 0 to 3 (node bits kept, the rest shifted right three
/// under a per-mode mask, a per-mode constant ORed in; mode 2 also pops a second word). Other modes push it unchanged.
#[unsafe(export_name = "rb_fn_3c39c")]
#[unsafe(link_section = ".text.fn_3c39c")]
#[inline(never)]
pub unsafe extern "C" fn push_remapped_address(args: u64, mode: u64) {
    unsafe {
        let word = gp_call!(-31280, (u64) -> u64, args);
        let node = word & (0x7F << 33);
        let shifted = word >> 3;
        let value = if mode == 0 || mode == 1 {
            node | (shifted & 0x3FFF_FFF0) | g!(-32192)
        } else if mode == 2 {
            let second = gp_call!(-31280, (u64) -> u64, args);
            (shifted & 0x30) | node | (shifted & 0x3FFF_F800) | ((second & 0x1E) << 5) | g!(-32200)
        } else if mode == 3 {
            node | ((shifted & 0x3FFF_FFFF) ^ 7) | g!(-32208)
        } else {
            word
        };
        gp_call!(-30752, (u64, u64), args, value);
    }
}

/// 0x3c69c: Pops an address and a node number, pushes the masked address with the node in bits 39:33, and sets bit 23
/// when it matches the pattern in the global pointer table and the node is not the local one (0x3c688).
#[unsafe(export_name = "rb_fn_3c69c")]
#[unsafe(link_section = ".text.fn_3c69c")]
#[inline(never)]
pub unsafe extern "C" fn push_node_address(args: u64) {
    unsafe {
        let address = gp_call!(-31280, (u64) -> u64, args);
        let node = gp_call!(-31280, (u64) -> u64, args);
        let mut value = (address & g!(-32280)) | (node << 33);
        // Slots keep the node and value out of registers across the call, as SGI's frame does.
        let mut slots = MaybeUninit::<[u64; 2]>::uninit();
        let slots = slots.as_mut_ptr() as *mut u64;
        crate::hw::sgi_write(slots.add(1), node);
        let hit = value & g!(-32176) == g!(-32424);
        crate::hw::sgi_write(slots, value);
        if hit {
            let local = gp_call!(-30848, () -> i64,);
            if local != crate::hw::sgi_read(slots.add(1)) as i32 as i64 {
                value = crate::hw::sgi_read(slots) | 0x80_0000;
            }
        }
        gp_call!(-30752, (u64, u64), args, value);
    }
}

/// 0x3d504: The 24-byte record in the table `*args` (ends at a zero first word) named `name` uppercased, its name at the
/// offset in the record from `args[2]`; with `partial` a lone prefix match counts too. 0 when none.
#[unsafe(export_name = "rb_fn_3d504")]
#[unsafe(link_section = ".text.fn_3d504")]
#[inline(never)]
pub unsafe extern "C" fn find_record_by_name(args: u64, name: u64, partial: u64) -> u64 {
    unsafe {
        let strings = rd64(args + 16);
        let table = rd64(args);
        // 80 bytes for the uppercased name, then the last prefix match.
        let mut frame = MaybeUninit::<[u64; 11]>::uninit();
        let upper = frame.as_mut_ptr() as u64;
        let slot = (upper + 80) as *mut u64;
        fn_3d47c(upper, name);
        let mut record = table;
        if partial == 0 {
            loop {
                if lw::<0>(record) == 0 {
                    record = 0;
                    break;
                }
                if fn_667f0(upper, lwu_at::<0>(record) + strings) == 0 {
                    break;
                }
                record += 24;
            }
            return record;
        }
        let len = fn_675a0(upper) as i32 as u64;
        let mut matches = 0i32;
        crate::hw::sgi_write(slot, 0);
        loop {
            if lw::<0>(record) == 0 {
                record = if matches == 1 { crate::hw::sgi_read(slot) } else { 0 };
                break;
            }
            if fn_41fb8(upper, lwu_at::<0>(record) + strings, len) == 0 {
                let exact = fn_667f0(upper, lwu_at::<0>(record) + strings);
                matches += 1;
                if exact == 0 {
                    break;
                }
                crate::hw::sgi_write(slot, record);
            }
            record += 24;
        }
        record
    }
}

/// 0x3d69c: Looks up the string `*cursor` in the first `count` 16-byte entries of `table`; on a match points `cursor` at
/// the entry's address, first word and length (0x3d648, 0x3d65c, 0x3d66c) and returns its index, else -1.
#[unsafe(export_name = "rb_fn_3d69c")]
#[unsafe(link_section = ".text.fn_3d69c")]
#[inline(never)]
pub unsafe extern "C" fn resolve_named_entry(cursor: u64, table: u64, strings: u64, count: i64) -> i64 {
    unsafe {
        let mut index = 0i32;
        let mut entry = table;
        let end = table.wrapping_add((count as u64) << 4);
        if count > 0 {
            loop {
                if rd64(entry) == 0 {
                    return -1;
                }
                let mut want = rd64(cursor);
                let mut name = lwu_at::<8>(entry) + strings;
                entry += 16;
                loop {
                    let c = lbu(want);
                    let other = lbu(name);
                    want += 1;
                    name += 1;
                    if other != c {
                        break;
                    }
                    if c == 0 {
                        wr32(cursor + 16, fn_3d66c(index as i64 as u64, table) as u32);
                        wr64(cursor + 8, fn_3d65c(index as i64 as u64, table));
                        wr64(cursor, fn_3d648(index as i64 as u64, strings, table));
                        return index as i64;
                    }
                }
                index = index.wrapping_add(1);
                if entry == end {
                    break;
                }
            }
        }
        -1
    }
}

/// 0x3d780: The 24-byte command record named `name`, found through the first table and answered from the second
/// (records end where +0x4940 is zero; nameless ones are skipped). 0 when none.
#[unsafe(export_name = "rb_fn_3d780")]
#[unsafe(link_section = ".text.fn_3d780")]
#[inline(never)]
pub unsafe extern "C" fn find_command_by_name(name: u64) -> u64 {
    unsafe {
        let mut table: u64 = g!(-30360);
        let mut shadow: u64 = g!(-30352);
        if rd64(table + 0x4940) == 0 {
            return 0;
        }
        loop {
            let text = rd64(table + 0x4930);
            if text != 0 && fn_667f0(text, name) == 0 {
                return shadow + 0xB_4930;
            }
            table += 24;
            // The barrier stops the compiler holding a second, pre-offset copy of the pointer.
            asm!("/* {0} */", inout(reg) table, options(nomem, nostack, preserves_flags));
            let more = rd64(table + 0x4940);
            shadow += 24;
            if more == 0 {
                return 0;
            }
        }
    }
}

/// 0x3d8a0: Pushes the string as 8-byte words from its last chunk to its first through 0x3dea8, then its length.
#[unsafe(export_name = "rb_fn_3d8a0")]
#[unsafe(link_section = ".text.fn_3d8a0")]
#[inline(never)]
pub unsafe extern "C" fn push_string_words(args: u64, text: u64) {
    unsafe {
        let mut len = fn_675a0(text) as i32 as i64;
        // Barriers keep the length extended once and the mask applied before the sign test.
        asm!("/* {0} */", inout(reg) len, options(nomem, nostack, preserves_flags));
        let mut last = (len - 1) & -8;
        asm!("/* {0} */", inout(reg) last, options(nomem, nostack, preserves_flags));
        if last >= 0 {
            let mut chunk = MaybeUninit::<u64>::uninit();
            let mut at = (last as u64).wrapping_add(text);
            loop {
                fn_64be8(chunk.as_mut_ptr() as u64, at, 8);
                fn_3dea8(args, g!(-30344), crate::hw::sgi_read(chunk.as_ptr()));
                at = at.wrapping_sub(8);
                if at < text {
                    break;
                }
            }
        }
        fn_3dea8(args, g!(-30344), len as u64);
    }
}

/// 0x3d98c: Like 0x3d504 for the 16-byte entries `ctx[1]` holds: the range is the halfword at +0x10 and the byte at
/// +0x12 of `header` (first entry, count).
#[unsafe(export_name = "rb_fn_3d98c")]
#[unsafe(link_section = ".text.fn_3d98c")]
#[inline(never)]
pub unsafe extern "C" fn find_table_entry_by_name(ctx: u64, header: u64, name: u64, partial: u64) -> u64 {
    unsafe {
        let at = header + 16;
        let first = (((lw::<0>(at & !3) as i32) << ((at & 3) << 3)) >> 16) as u64 & 0xFFFF;
        let count = rd8(header + 18) as i32;
        let strings = rd64(ctx + 16);
        let table = rd64(ctx + 8);
        let mut upper = MaybeUninit::<[u8; 80]>::uninit();
        let upper = upper.as_mut_ptr() as u64;
        fn_3d47c(upper, name);
        let mut index = 0i32;
        let mut entry = table + (first << 4);
        if partial == 0 {
            if count > 0 {
                let end = table + (((count as u64).wrapping_add(first) as i32 as i64 as u64) << 4);
                loop {
                    if fn_667f0(upper, lwu_at::<0>(entry) + strings) == 0 {
                        return table + ((index as i64 as u64) << 4);
                    }
                    entry += 16;
                    index += 1;
                    if entry == end {
                        break;
                    }
                }
            }
            return 0;
        }
        let len = fn_675a0(upper);
        if count > 0 {
            let mut matches = 0i32;
            let mut last = 0i32;
            loop {
                if fn_41fb8(upper, lwu_at::<0>(entry) + strings, len) == 0 {
                    let exact = fn_667f0(upper, lwu_at::<0>(entry) + strings);
                    matches += 1;
                    if exact == 0 {
                        return table + ((index as i64 as u64) << 4);
                    }
                    last = index;
                }
                index += 1;
                entry += 16;
                if index == count {
                    break;
                }
            }
            if matches == 1 {
                return table + ((last as i64 as u64) << 4);
            }
        }
        0
    }
}

/// 0x3db30: The register offset (low 21 bits of the record 0x3dc94 finds) for a name starting `RR_` or `NI_` in either
/// case. Prints and returns -1 for any other name or an unknown register.
#[unsafe(export_name = "rb_fn_3db30")]
#[unsafe(link_section = ".text.fn_3db30")]
#[inline(never)]
pub unsafe extern "C" fn parse_prefixed_register(ctx: u64, name: u64) -> u64 {
    unsafe {
        let upper = |c: u8| if c.wrapping_sub(97) < 26 { c - 32 } else { c };
        let (c0, c1, c2) = (upper(rd8(name)), upper(rd8(name + 1)), rd8(name + 2));
        let table = if c0 == b'R' && c1 == b'R' && c2 == b'_' {
            g!(-30368) + 0x79B0
        } else if c0 == b'N' && c1 == b'I' && c2 == b'_' {
            g!(-30368) + 0x7990
        } else {
            fn_680cc_one(g!(-30376) + 0x6110, name);
            return u64::MAX;
        };
        let record = fn_3dc94(ctx, table, name, 1);
        if record == 0 {
            fn_680cc_one(g!(-30376) + 0x6148, name);
            return u64::MAX;
        }
        rd64(record + 8) & 0x1F_FFFF
    }
}

/// The record pointer a node keeps at +208 of its block at +0x2000.
#[inline(always)]
unsafe fn node_record(node: u64) -> u64 {
    unsafe { rd64(LOCAL_BLOCK.wrapping_add(node << 33) + 208) }
}

/// 0x3dc94: Finds the record named `name` (a lone prefix counts) in `table`, files the table and the record at +16 and
/// +24 of `ctx` and returns it. With none and `list` set, prints each record whose name starts with `name`, paged, and
/// returns 0.
#[unsafe(export_name = "rb_fn_3dc94")]
#[unsafe(link_section = ".text.ovf.fn_3dc94")]
#[inline(never)]
pub unsafe extern "C" fn lookup_register_name(ctx: u64, table: u64, name: u64, list: u64) -> u64 {
    unsafe {
        // Volatile stack slots keep these out of callee-saved registers, as SGI's frame does.
        let mut spill = MaybeUninit::<[u64; 4]>::uninit();
        let spill = spill.as_mut_ptr() as *mut u64;
        // The uppercased name (32 bytes), then the page counter word: one base address for both.
        let mut frame = MaybeUninit::<[u64; 5]>::uninit();
        let upper = frame.as_mut_ptr() as u64;
        spill.sgi_write(list);
        spill.add(1).sgi_write(ctx);
        spill.add(2).sgi_write(fn_675a0(name));
        wr32(upper + 32, 1);
        let record = fn_3d504(table, name, 1);
        if record != 0 {
            let ctx = spill.add(1).sgi_read();
            wr64(ctx + 24, record);
            wr64(ctx + 16, table);
            return record;
        }
        if spill.sgi_read() == 0 {
            return 0;
        }
        fn_3d47c(upper, name);
        spill.add(3).sgi_write(0);
        let mut offset = 0u64;
        while rd32(rd64(table) + offset) != 0 {
            let text = lwu_at::<0>(rd64(table) + offset) + rd64(table + 16);
            if fn_41fb8(upper, text, spill.add(2).sgi_read() as i32 as u64) == 0 {
                if fn_3d304(upper + 32, 23) == 0 {
                    return 0;
                }
                if spill.add(3).sgi_read() == 0 {
                    fn_680cc(g!(-30376) + 24792);
                    let mut one: u64;
                    asm!("li {0}, 1", out(reg) one, options(nomem, nostack, preserves_flags));
                    spill.add(3).sgi_write(one);
                }
                fn_680cc(g!(-30376) + 24840, lwu_at::<0>(rd64(table) + offset) + rd64(table + 16));
            }
            offset += 24;
        }
        0
    }
}

/// 0x3dde0: The index of the entry of a name table equal to `name` ignoring case, or -1. The table (global slot -30336)
/// holds 32 string pointers at +0x1530 and the entry count, signed, at +0x1630.
#[unsafe(export_name = "rb_fn_3dde0")]
#[unsafe(link_section = ".text.fn_3dde0")]
#[inline(never)]
pub unsafe extern "C" fn find_name_ignoring_case(name: u64) -> i64 {
    unsafe {
        let base: u64 = g!(-30336);
        let count = lw::<0x1630>(base) as i32;
        let fold = |c: u64| if c.wrapping_sub(97) < 26 { c - 32 } else { c };
        let mut index = 0i32;
        while index < count {
            let mut want = name;
            let mut have = rd64(base + 0x1530 + ((index as u64) << 3));
            loop {
                let (a, b) = (lbu(want), lbu(have));
                want += 1;
                have += 1;
                if fold(a) != fold(b) {
                    break;
                }
                if a == 0 {
                    return index as i64;
                }
            }
            index += 1;
        }
        -1
    }
}

/// 0x3e94c: Runs the zero-ended list of 16-byte script entries at the position in `ctx` +1064 (tag, operand), leaving
/// the position after the list; with `skip` it only steps over them. Tag 1 repeats the next list a popped number of
/// times, 2 forever, 3 while a popped value is nonzero, 4 is a for loop (test, step, body), 5 an if, 6 times the next
/// list and prints the microseconds or milliseconds; any other tag is a routine's address, called with `ctx` and the
/// operand. 0 at the end of the list, -1 on the interrupt key or when a nested list fails.
#[unsafe(export_name = "rb_fn_3e94c")]
#[unsafe(link_section = ".text.fn_3e94c")]
#[inline(never)]
pub unsafe extern "C" fn run_script(ctx: u64, skip: u64) -> i64 {
    unsafe {
        if fn_5c3c4(ctx + 1208) != 0 {
            return -1;
        }
        loop {
            let entry = rd64(ctx + 1064);
            wr64(ctx + 1064, entry + 16);
            let tag = rd64(entry);
            if tag == 0 {
                return 0;
            }
            let top = entry + 16;
            match tag {
                1 => {
                    let mut count = fn_3d28c(ctx);
                    let list = rd64(ctx + 1064);
                    if skip == 0 {
                        while count >= 2 {
                            if run_script(ctx, 0) < 0 {
                                return -1;
                            }
                            count -= 1;
                            wr64(ctx + 1064, list);
                        }
                    }
                    if run_script(ctx, skip) < 0 {
                        return -1;
                    }
                }
                2 => {
                    if skip == 0 {
                        loop {
                            if run_script(ctx, 0) < 0 {
                                return -1;
                            }
                            wr64(ctx + 1064, top);
                        }
                    }
                }
                3 => {
                    loop {
                        if run_script(ctx, skip) < 0 {
                            return -1;
                        }
                        if fn_3d28c(ctx) == 0 {
                            break;
                        }
                        if run_script(ctx, 0) < 0 {
                            return -1;
                        }
                        wr64(ctx + 1064, top);
                    }
                    if run_script(ctx, 1) < 0 {
                        return -1;
                    }
                }
                4 => loop {
                    if run_script(ctx, skip) < 0 {
                        return -1;
                    }
                    if fn_3d28c(ctx) == 0 {
                        if run_script(ctx, 1) < 0 || run_script(ctx, 1) < 0 {
                            return -1;
                        }
                        break;
                    }
                    let step = rd64(ctx + 1064);
                    if run_script(ctx, 1) < 0 || run_script(ctx, 0) < 0 {
                        return -1;
                    }
                    wr64(ctx + 1064, step);
                    if run_script(ctx, 0) < 0 {
                        return -1;
                    }
                    wr64(ctx + 1064, top);
                },
                5 => {
                    if run_script(ctx, 0) < 0 {
                        return -1;
                    }
                    let test = fn_3d28c(ctx);
                    if run_script(ctx, (test == 0) as u64) < 0 {
                        return -1;
                    }
                }
                6 => {
                    if skip != 0 {
                        if run_script(ctx, 1) < 0 {
                            return -1;
                        }
                    } else {
                        let start = fn_6b73c();
                        if run_script(ctx, 0) < 0 {
                            return -1;
                        }
                        let took = fn_6b73c() - start;
                        if took < 1000 {
                            fn_680cc(g!(-30376) + 24936, took);
                        } else if took < 1_000_000 {
                            fn_680cc(g!(-30376) + 24960, took / 1000, took % 1000);
                        } else {
                            fn_680cc(g!(-30376) + 24992, took / 1_000_000, took % 1_000_000);
                        }
                    }
                }
                _ => {
                    if skip == 0 {
                        let routine: unsafe extern "C" fn(u64, u64) = core::mem::transmute(fn_05e70(tag));
                        routine(ctx, rd64(entry + 8));
                    }
                }
            }
        }
    }
}

/// 0x3ed60: Reports a bad token of a command line: the context's indent in spaces, then spaces up to the token's end,
/// then `text`, or the fixed message when the token's flag (byte +28) is set. When the token's start (+8) is itself a
/// command name it prints that command's help text pointer instead and stops.
#[unsafe(export_name = "rb_fn_3ed60")]
#[unsafe(link_section = ".text.fn_3ed60")]
#[inline(never)]
pub unsafe extern "C" fn report_command_error(text: u64, token: u64, ctx: u64) -> u64 {
    unsafe {
        let command = fn_3d780(rd64(token + 8));
        if command != 0 {
            return fn_680cc(g!(-30376) + 24728, rd64(command + 16));
        }
        let mut column = 0i32;
        while column < crate::hw::sgi_read((ctx + 0x4B4) as *const i32) {
            fn_3d2d4(32);
            column += 1;
        }
        let mut at = rd64(token + 8);
        while at < rd64(token + 16) {
            fn_3d2d4(32);
            at += 1;
        }
        let text = if rd8(token + 28) != 0 { g!(-30376) + 24760 } else { text };
        fn_680cc(g!(-30376) + 24784, text)
    }
}

/// 0x41c18: Finds the name at `*cursor` in the debug symbol table the node record chain names when the debug mode bit
/// (0x2000 of 0x3a20) is set and the chain is complete, else in the built-in table; the index or -1.
#[unsafe(export_name = "rb_fn_41c18")]
#[unsafe(link_section = ".text.fn_41c18")]
#[inline(never)]
pub unsafe extern "C" fn find_debug_symbol(cursor: u64) -> i64 {
    unsafe {
        if fn_03a20() & 0x2000 != 0 && node_record(fn_6b5d0()) != 0 && rd64(node_record(fn_6b5d0()) + 48) != 0 {
            let (x, y, z) = (fn_6b5d0(), fn_6b5d0(), fn_6b5d0());
            // SGI reads the third node's record first, then the second's and the first's.
            let count = lw::<44>(node_record(z));
            let (second, first) = (node_record(y), node_record(x));
            let strings = rd64(second + 56);
            let found = fn_3d69c(cursor, rd64(first + 48), strings, count);
            if found != -1 {
                return found;
            }
        }
        fn_3d69c(cursor, g!(-29048) + 7256, g!(-29040) + 3288, lw::<24888>(g!(-29040)))
    }
}

/// 0x41d8c: Files at +32 of `block` the address of a register set of a node and says so: `which` below 512 names it
/// (bit 0 the set, the rest the node), anything else is this node with the set the word at the global slot -32688 holds.
/// Then sets bit 14 of the status word.
#[unsafe(export_name = "rb_fn_41d8c")]
#[unsafe(link_section = ".text.fn_41d8c")]
#[inline(never)]
pub unsafe extern "C" fn select_register_set(which: u64, block: u64) {
    unsafe {
        let (node, set) = if which < 512 {
            (which >> 1, (which & 1) << 10)
        } else {
            (fn_6b5d0(), rd64(g!(-32688)) << 10)
        };
        let address = 0x9600_0000_0000_0000u64.wrapping_add(node << 33) | (0x9000 + set) & 0x00FF_FFFF_FFFF_FFFF;
        fn_680cc(g!(-29032) + 24656, address);
        wr64(block + 32, address);
        fn_03a14(fn_03a20() | 0x4000);
    }
}

/// 0x41e58: Turns debug mode on (bit 13 of the status word) when it is off, this node's record chain holds the
/// magic word `XFER` and a nonzero pointer at +48; says so, else prints the refusal.
#[unsafe(export_name = "rb_fn_41e58")]
#[unsafe(link_section = ".text.fn_41e58")]
#[inline(never)]
pub unsafe extern "C" fn enable_debug_mode() {
    unsafe {
        if fn_03a20() & 0x2000 == 0
            && node_record(fn_6b5d0()) != 0
            && lw::<0>(node_record(fn_6b5d0())) as i32 == 0x5846_4552
            && rd64(node_record(fn_6b5d0()) + 48) != 0
        {
            fn_680cc(rd64(g!(-29024) + 23720));
            fn_03a14(fn_03a20() | 0x2000);
        } else {
            fn_680cc(rd64(g!(-29024) + 23728));
        }
    }
}

/// 0x4382c: Parses the command `line` into the script at +32 of `ctx` and runs it with the line's length `len` filed at
/// +1204; a parse that fails prints through 0x3ed60 when the script is full (64 entries), and returns what it answers.
#[unsafe(export_name = "rb_fn_4382c")]
#[unsafe(link_section = ".text.ovf.fn_4382c")]
#[inline(never)]
pub unsafe extern "C" fn run_command_line(ctx: u64, line: u64, len: u64) -> u64 {
    unsafe {
        wr64(ctx + 24, 0);
        wr64(ctx + 16, 0);
        wr32(ctx + 1056, 0);
        let space = MaybeUninit::<[u64; 4]>::uninit();
        // Rebuilt from the stack pointer at each use, as SGI does, rather than held in a saved register.
        let token = || {
            let mut at = space.as_ptr() as u64;
            asm!("/* {0} */", inout(reg) at, options(nomem, nostack, preserves_flags));
            at
        };
        fn_41b60(token(), line);
        wr32(ctx + 1204, len as u32);
        wr32(ctx + 1200, 0);
        let status = fn_3ee40(token(), ctx, 0);
        if status != 0 {
            return status;
        }
        if rd32(ctx + 1056) == 64 {
            return report_command_error(g!(-29056) + 25024, token(), ctx);
        }
        wr64(ctx + 1064, ctx + 32);
        run_script(ctx, 0) as u64
    }
}

unsafe extern "C" {
    #[link_name = "fn_3ed60"]
    fn fn_3ed60_pc(msg: u64, scan: u64, ctx: u64);
    #[link_name = "fn_3ded4"]
    fn fn_3ded4_pc(out: u64, scan: u64) -> i64;
    #[link_name = "fn_3dde0"]
    fn fn_3dde0_pc(name: u64) -> i64;
    #[link_name = "fn_3dc94"]
    fn fn_3dc94_pc(ctx: u64, table: u64, name: u64, flag: u64) -> u64;
    #[link_name = "fn_3db30"]
    fn fn_3db30_pc(ctx: u64, name: u64, mode: u64) -> i64;
    #[link_name = "fn_3d844"]
    fn fn_3d844_pc(id: u64) -> u64;
    #[link_name = "fn_3d8a0"]
    fn fn_3d8a0_pc(args: u64, text: u64);
    #[link_name = "fn_3d98c"]
    fn fn_3d98c_pc(first: u64, second: u64, name: u64, flag: u64) -> u64;
    #[link_name = "fn_3d948"]
    fn fn_3d948_pc(args: u64, value: u64);
    #[link_name = "fn_3dea8"]
    fn fn_3dea8_pc(args: u64, kind: u64, value: u64);
    #[link_name = "fn_41c18"]
    fn fn_41c18_pc(rec: u64) -> i64;
    #[link_name = "fn_675f4"]
    fn fn_675f4_pc(out: u64, fmt: u64, a: u64, b: u64, c: u64) -> u64;
    #[link_name = "fn_675f4"]
    fn fn_675f4_pc4(out: u64, fmt: u64, a: u64, b: u64) -> u64;
    #[link_name = "fn_675c8"]
    fn fn_675c8_pc(dst: u64, src: u64) -> u64;
}

/// Appends one token to the list the parser builds.
#[inline(always)]
unsafe fn tk(ctx: u64, kind: u64, value: u64) {
    unsafe { fn_3dea8_pc(ctx, kind, value) };
}

/// A word of one of the parser's tables: `base` is the tables' base plus 0xb0000, `OFF` the table's offset from it, kept in the load as SGI's code does.
#[inline(always)]
unsafe fn yy<const OFF: i64>(base: u64, i: i64) -> i32 {
    unsafe {
        let v: i32;
        #[cfg(target_endian = "big")]
        asm!("lw {v}, {off}({a})", v = out(reg) v, a = in(reg) base.wrapping_add((i as u64) << 2), off = const OFF, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lw_at(base.wrapping_add((i as u64) << 2).wrapping_add(OFF as u64)) as i32;
        }
        v
    }
}

/// 0x3ee40: `(scan, ctx, flag)`: an LALR(1) parser of the command line `scan` that appends the tokens of what it reads to the list in `ctx`; 0 for an accepted line, 1 after a syntax error (0x3ed60)
/// or a line it cannot recover. 20 stack entries; a rule's action is a `match` here, as SGI's jump table behind it is not read.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ee40")]
#[unsafe(link_section = ".text.fn_3ee40")]
pub unsafe extern "C" fn parse_command_line(scan: u64, ctx: u64, _flag: u64) -> u64 {
    unsafe {
        const PACT: i64 = 0x1650;
        const YACT: i64 = -0x5b8;
        const YCHK: i64 = 0x3250;
        const DEF: i64 = 0x3dc0;
        const RLEN: i64 = 0x2a48;
        const LHS: i64 = 0x2240;
        const PGO: i64 = 0x21c0;
        const EXCA: i64 = -0x5d0;
        let b = g!(-30352) + 0xb0000;
        let tabs = g!(-30368);
        let t_ni = tabs + 0x7990;
        let t_rr = tabs + 0x79b0;
        let t_names = tabs + 0x79d0;
        let t_regs = tabs + 0x79f0;
        let t_bits = tabs + 0x7a10;
        let gpv: u64;
        asm!("move {}, $gp", out(reg) gpv, options(pure, nomem, nostack));
        let mut lex = MaybeUninit::<[u64; 4]>::uninit();
        let mut yyval = MaybeUninit::<[u64; 4]>::uninit();
        let mut states = MaybeUninit::<[i32; 20]>::uninit();
        let mut vals = MaybeUninit::<[[u64; 4]; 20]>::uninit();
        let mut symrec = MaybeUninit::<[u64; 2]>::uninit();
        let lex_a = lex.as_mut_ptr() as u64;
        let yv = yyval.as_mut_ptr() as u64;
        let sbase = states.as_mut_ptr() as u64;
        let vbase = vals.as_mut_ptr() as u64;
        let rec = symrec.as_mut_ptr() as u64;
        let mut s1 = sbase.wrapping_sub(4);
        let mut s4 = vbase.wrapping_sub(32);
        let mut errflag = 0i32;
        let mut look = -1i32;
        let mut state = 0i64;
        macro_rules! look {
            ($t:expr, $n:expr, $f:expr) => {
                fn_3dc94_pc(ctx, $t, $n, $f)
            };
        }
        macro_rules! fail {
            ($m:expr) => {{
                fn_3ed60_pc(g!(-30376) + $m, scan, ctx);
                return 1;
            }};
        }
        macro_rules! pick {
            ($n:expr, $(($t:expr, $s:expr)),+) => {{
                'pk: {
                    $(
                        let r = look!($t, $n, 1);
                        if r != 0 {
                            break 'pk ($s, r);
                        }
                    )+
                    fail!(0x6200);
                }
            }};
        }
        loop {
            // push
            s1 = s1.wrapping_add(4);
            if s1 >= sbase + 80 {
                fn_3ed60_pc(g!(-30376) + 0x61d8, scan, ctx);
                return 1;
            }
            wr32(s1, state as u32);
            let a7 = s4.wrapping_add(32);
            for i in 0..4 {
                wr64(a7 + 8 * i, rd64(yv + 8 * i));
            }
            s4 = a7;
            loop {
                let pact = yy::<PACT>(b, state);
                if pact > -10000000 {
                    if look < 0 {
                        let k = fn_3ded4_pc(lex_a, scan);
                        look = if k < 0 { 0 } else { k as i32 };
                    }
                    let n = pact.wrapping_add(look);
                    if n >= 0 && n < 0x701 {
                        let ns = yy::<YACT>(b, n as i64);
                        if yy::<YCHK>(b, ns as i64) == look {
                            look = -1;
                            for i in 0..4 {
                                wr64(yv + 8 * i, rd64(lex_a + 8 * i));
                            }
                            if errflag > 0 {
                                errflag -= 1;
                            }
                            state = ns as i64;
                            break;
                        }
                    }
                }
                let mut rule = yy::<DEF>(b, state) as i64;
                if rule == -2 {
                    if look < 0 {
                        let k = fn_3ded4_pc(lex_a, scan);
                        look = if k < 0 { 0 } else { k as i32 };
                    }
                    let x0 = tabs + 0x7a30;
                    let mut x = x0;
                    if !(yy::<EXCA>(b, 0) == -1 && rd32(x0 + 4) as i32 == state as i32) {
                        loop {
                            let w = rd32(x + 8) as i32;
                            x += 8;
                            if w == -1 && rd32(x + 4) as i32 == state as i32 {
                                break;
                            }
                        }
                    }
                    loop {
                        let t = rd32(x + 8) as i32;
                        x += 8;
                        if t < 0 || t == look {
                            break;
                        }
                    }
                    rule = rd32(x + 4) as i32 as i64;
                    if rule < 0 {
                        return 0;
                    }
                }
                if rule == 0 {
                    match errflag {
                        0 => {
                            fn_3ed60_pc(g!(-30376) + 0x61f0, scan, ctx);
                        }
                        1 | 2 => {}
                        _ => {
                            if look == 0 {
                                return 1;
                            }
                            look = -1;
                            continue;
                        }
                    }
                    errflag = 3;
                    loop {
                        if s1 < sbase {
                            return 1;
                        }
                        let a = yy::<PACT>(b, rd32(s1) as i32 as i64);
                        let n = a.wrapping_add(0x100);
                        if n >= 0 && a < 0x601 {
                            let ns = yy::<YACT>(b, n as i64);
                            if yy::<YCHK>(b, ns as i64) == 0x100 {
                                state = ns as i64;
                                break;
                            }
                        }
                        s1 = s1.wrapping_sub(4);
                        s4 = s4.wrapping_sub(32);
                    }
                    break;
                }
                // reduce
                let w = yy::<RLEN>(b, rule);
                let n = (w >> 1) as i64 as u64;
                let lhs = yy::<LHS>(b, rule) as i64;
                let pg = yy::<PGO>(b, lhs);
                s4 = a7.wrapping_sub(n << 5);
                for i in 0..4 {
                    wr64(yv + 8 * i, rd64(s4 + 32 + 8 * i));
                }
                s1 = s1.wrapping_sub(n << 2);
                let g1 = (rd32(s1) as i32).wrapping_add(pg);
                let mut ns = 0i32;
                if g1 < 0x700 {
                    ns = yy::<YACT>(b, g1 as i64 + 1);
                    if yy::<YCHK>(b, ns as i64) != lhs.wrapping_neg() as i32 {
                        ns = yy::<YACT>(b, pg as i64);
                    }
                } else {
                    ns = yy::<YACT>(b, pg as i64);
                }
                state = ns as i64;
                if w & 1 != 0 && (rule as u64) < 368 {
                    'act: {
                        let (slot, val) = match rule {
                13 => {
                    let n = a7.wrapping_sub(32);
                    let k = fn_3dde0_pc(n);
                    if k >= 0 {
                        (-29272, k as u64 | 0x100)
                    } else {
                        pick!(n, (t_ni, -30040), (t_names, -29600), (t_rr, -29584), (t_regs, -29488), (t_bits, -29536))
                    }
                }
                14 => {
                    let n = a7.wrapping_sub(32);
                    pick!(n, (t_ni, -29416), (t_names, -30240), (t_rr, -30224), (t_regs, -30136), (t_bits, -30184))
                }
                15 => {
                    let k = fn_3dde0_pc(a7);
                    if k >= 0 {
                        (-29272, k as u64)
                    } else {
                        let found = 'pk: {
                            for (t, s) in [(t_ni, -30064), (t_regs, -29512), (t_bits, -29560), (t_names, -29616)] {
                                let r = look!(t, a7, 1);
                                if r != 0 {
                                    break 'pk (s, r);
                                }
                            }
                            if look!(t_rr, a7, 1) == 0 {
                                fail!(0x6200);
                            }
                            fail!(0x6218);
                        };
                        found
                    }
                }
                16 => pick!(a7, (t_ni, -29440), (t_regs, -30160), (t_bits, -30208), (t_names, -30256)),
                17 => pick!(a7, (t_ni, -30088)),
                18 => pick!(a7, (t_ni, -30112)),
                19 => pick!(a7, (t_ni, -29464)),
                49 | 56 => {
                    let k = fn_3dde0_pc(a7.wrapping_sub(if rule == 49 { 32 } else { 64 }));
                    if k < 0 {
                        fail!(0x6200);
                    }
                    (-29728, k as u64)
                }
                57 => {
                    if rd64(a7) == 0 {
                        fail!(0x6240);
                    }
                    tk(ctx, 1, 0);
                    break 'act;
                }
                307 => {
                    wr64(rec, a7);
                    let v = look!(t_ni, a7, 0);
                    wr64(yv + 8, v);
                    if v != 0 {
                        wr64(yv, t_ni);
                        (-30344, g!(-32424) | rd64(v + 8))
                    } else {
                        let v = look!(t_regs, a7, 0);
                        wr64(yv + 8, v);
                        if v != 0 {
                            wr64(yv, t_regs);
                            (-30344, (-7i64 as u64) << 60 | rd64(v + 8))
                        } else {
                            let v = look!(t_bits, a7, 0);
                            wr64(yv + 8, v);
                            if v != 0 {
                                wr64(yv, t_bits);
                                (-30344, (-55i64 as u64) << 57 | rd64(v + 8))
                            } else {
                                let v = look!(t_names, a7, 0);
                                wr64(yv + 8, v);
                                if v != 0 {
                                    wr64(yv, t_names);
                                    (-30344, (-55i64 as u64) << 57 | rd64(v + 8))
                                } else {
                                    let k = fn_3dde0_pc(a7);
                                    if k >= 0 {
                                        (-29104, k as u64)
                                    } else {
                                        if fn_41c18_pc(rec) < 0 {
                                            fail!(0x6258);
                                        }
                                        (-30344, rd64(rec + 8))
                                    }
                                }
                            }
                        }
                    }
                }
                328 => {
                    let k = fn_3db30_pc(ctx, a7, 1);
                    if k == -1 {
                        return 1;
                    }
                    (-30344, k as u64)
                }
                360 => {
                    let first = rd64(ctx + 24);
                    if first == 0 {
                        fail!(0x6278);
                    }
                    let e = fn_3d98c_pc(rd64(ctx + 16), first, a7.wrapping_sub(64), 1);
                    if e == 0 {
                        fail!(0x62a0);
                    }
                    fn_3d948_pc(ctx, rd8(e + 5) as u64);
                    (-29224, 108)
                }
                361 => {
                    fn_3d8a0_pc(ctx, a7);
                    break 'act;
                }
                362 => {
                    fn_3d8a0_pc(ctx, a7 + 8);
                    break 'act;
                }
                363 => {
                    fn_675f4_pc(yv, g!(-30376) + 0x62c0, a7.wrapping_sub(160), rd64(a7.wrapping_sub(96)), rd64(a7.wrapping_sub(32)));
                    break 'act;
                }
                364 => {
                    fn_675f4_pc4(yv, g!(-30376) + 0x62d0, a7.wrapping_sub(96), rd64(a7.wrapping_sub(32)));
                    break 'act;
                }
                365 => {
                    fn_675c8_pc(yv, a7);
                    break 'act;
                }
                366 => {
                    let r = fn_3d844_pc(rd32(a7 + 4) as i32 as i64 as u64);
                    fn_3d8a0_pc(ctx, rd64(r));
                    break 'act;
                }
                2 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                7 => (-29872, 16),
                8 => (-29872, 10),
                9 => (-29872, 8),
                10 => (-29872, 2),
                11 => (-29248, -1i64 as u64),
                12 => (-29248, rd64(a7)),
                20 => (-29896, 0),
                21 => (-29920, 1),
                22 => (-29920, 0),
                23 => (-29320, 2),
                24 => (-29320, 1),
                25 => (-29968, 258),
                26 => (-29968, 257),
                27 => (-29968, 514),
                28 => (-29968, 513),
                29 => (-29968, 1026),
                30 => (-29968, 1025),
                31 => (-29968, 2050),
                32 => (-29968, 2049),
                33 => (-29968, 2),
                34 => (-29968, 1),
                35 => (-29344, 259),
                36 => (-29344, 258),
                37 => (-29344, 257),
                38 => (-29344, 515),
                39 => (-29344, 514),
                40 => (-29344, 513),
                41 => (-29344, 1027),
                42 => (-29344, 1026),
                43 => (-29344, 1025),
                44 => (-29344, 2051),
                45 => (-29344, 2050),
                46 => (-29344, 2049),
                47 => (-29992, 0),
                48 => (-29704, 0),
                50 => (-29296, -1i64 as u64),
                51 => (-30200, 0),
                52 => (-29576, 0),
                53 => (-30216, 0),
                54 => (-29296, rd64(a7.wrapping_sub(64))),
                55 => (-29704, 0),
                58 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                59 => {
                    tk(ctx, 2, 0);
                    break 'act;
                }
                60 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                61 => {
                    tk(ctx, 3, 0);
                    break 'act;
                }
                62..=63 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                64 => {
                    tk(ctx, 4, 0);
                    break 'act;
                }
                65..=67 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                68 => {
                    tk(ctx, 5, 0);
                    break 'act;
                }
                69..=70 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                71 => (-29752, 0),
                72 => (-29128, 0),
                73 => {
                    tk(ctx, 6, 0);
                    break 'act;
                }
                74 => {
                    tk(ctx, 0, 0);
                    break 'act;
                }
                75 => (-29776, 3),
                76 => (-29776, 2),
                77 => (-29776, 1),
                78 => (-29368, 3),
                79 => (-29368, 2),
                80 => (-29368, 1),
                81 => (-30016, 5),
                82 => (-30016, 4),
                83 => (-30016, 3),
                84 => (-30016, 2),
                85 => (-30016, 1),
                86 => (-29632, 1),
                87 => (-29632, 0),
                88 => (-30272, 0),
                89 => (-29648, 2),
                90 => (-29648, 1),
                91 => (-29392, 1),
                92 => (-29392, 0),
                93 => (-29392, 1),
                94 => (-29392, 0),
                95 => (-30288, 0),
                96 => (-29664, 1),
                97 => (-29664, 0),
                98 => (-30304, 0),
                99 => (-29680, 1),
                100 => (-29680, 0),
                101 => (-30320, 1),
                102 => (-30320, 0),
                103 => (-29696, 1),
                104 => (-29696, 0),
                105 => (-29072, 1),
                106 => (-29072, 0),
                107 => (-29720, 1),
                108 => (-29720, 0),
                109 => (-29096, 0),
                110 => (-29744, 0),
                111 => (-29120, 0),
                112 => (-29768, 0),
                113 => (-29144, 0),
                114 => (-29792, 0),
                115 => (-29168, 0),
                116 => (-29816, 0),
                117 => (-29192, 0),
                118 => (-29840, 0),
                119 => (-29216, 4),
                120 => (-29216, 3),
                121 => (-30168, 0),
                122 => (-29544, 0),
                123 => (-29864, 0),
                124 => (-29240, 0),
                125 => (-29888, 0),
                126 => (-29264, 0),
                127 => (-29912, 0),
                128 => (-29288, 0),
                129 => (-29936, 0),
                130 => (-29312, 0),
                131 => (-29312, 1),
                132 => (-29312, 2),
                133 => (-30032, 0),
                134 => (-29960, 5),
                135 => (-29960, 4),
                136 => (-29960, 1),
                137 => (-29960, 0),
                138 => (-29960, 3),
                139 => (-29960, 2),
                140 => (-29336, 0),
                141 => (-29984, 0),
                142 => (-29360, 0),
                143 => (-30008, 0),
                144 => (-29384, 0),
                145 => (-29408, 0),
                146 => (-30056, 1),
                147 => (-30056, 0),
                148 => (-29432, 2),
                149 => (-29432, 1),
                150 => (-29432, 0),
                151 => (-30080, 0),
                152 => (-29456, 2),
                153 => (-29456, 0),
                154 => (-30104, 0),
                155 => (-29480, 0),
                156 => (-30128, 0),
                157 => (-30152, 0),
                158 => (-29528, 0),
                159 => (-30176, 0),
                160 => (-29504, 0),
                161 => (-29552, 0),
                162 => (-29592, 0),
                163 => (-30232, 3),
                164 => (-30232, 2),
                165 => (-30232, 1),
                166 => (-30232, 0),
                167 => (-29608, 2),
                168 => (-29608, 1),
                169 => (-30248, 1),
                170 => (-30248, 0),
                171 => (-29624, 1),
                172 => (-29624, 0),
                173 => (-30264, 2),
                174 => (-30264, 0),
                175 => (-30344, g!(-32712)),
                176 => (-29640, 0),
                177 => (-30344, g!(-32712)),
                178 => (-29640, 1),
                179 => (-30344, g!(-32712)),
                180 => (-30280, 0),
                181 => (-29656, 1),
                182 => (-29656, 0),
                183 => (-30296, 1),
                184 => (-30296, 0),
                185 => (-29672, 1),
                186 => (-29672, 0),
                187 => (-30312, 1),
                188 => (-30312, 0),
                189 => (-29688, 3),
                190 => (-29688, 2),
                191 => (-29688, 1),
                192 => (-29064, 2),
                193 => (-29064, 1),
                194 => (-29088, 2),
                195 => (-29088, 0),
                196 => (-29736, 1),
                197 => (-29736, 0),
                198 => (-29136, 0),
                199 => (-29112, 0),
                200 => (-29112, 1),
                201 => (-29760, 0),
                202 => (-29760, 1),
                203 => (-29712, 0),
                204 => (-29808, 2),
                205 => (-29808, 1),
                206 => (-29808, 0),
                207 => (-29184, 2),
                208 => (-29184, 1),
                209 => (-29832, 0),
                210 => (-29832, 1),
                211 => (-29784, 1),
                212 => (-29784, 0),
                213 => (-29160, 1),
                214 => (-29160, 0),
                215 => (-29208, 1),
                216 => (-29208, 0),
                217 => (-29256, 2),
                218 => (-29256, 0),
                219 => (-29856, 0),
                220 => (-29232, 0),
                221 => (-29232, 1),
                222 => (-29880, 1),
                223 => (-29904, 0),
                224 => (-29880, 0),
                225 => (-29280, 1),
                226 => (-29280, 0),
                227 => (-29928, 0),
                228 => (-29304, 0),
                229 => (-29952, 0),
                230 => (-29952, 1),
                231 => (-29952, 2),
                232 => (-29952, 3),
                233 => (-29328, 2),
                234 => (-29328, 1),
                235 => (-29976, 3),
                236 => (-29976, 2),
                237 => (-29976, 1),
                238 => (-29976, 0),
                239 => (-29352, 2),
                240 => (-29352, 0),
                241 => (-30000, 1),
                242 => (-30000, 0),
                243 => (-29376, 1),
                244 => (-29376, 0),
                245 => (-30024, 1),
                246 => (-30024, 0),
                247 => (-29400, 0),
                248 => (-30048, 4),
                249 => (-30048, 0),
                250 => (-29424, 0),
                251 => (-30048, 5),
                252 => (-30048, 1),
                253 => (-29424, 1),
                254 => (-30072, 7),
                255 => (-30072, 6),
                256 => (-30072, 3),
                257 => (-30072, 2),
                258 => (-29448, 6),
                259 => (-29448, 2),
                260 => (-30096, 6),
                261 => (-30096, 4),
                262 => (-30096, 2),
                263 => (-30096, 0),
                264 => (-29472, 7),
                265 => (-29472, 6),
                266 => (-29472, 4),
                267 => (-29472, 3),
                268 => (-29472, 2),
                269 => (-29472, 0),
                270 => (-29496, 0),
                271 => (-30144, 0),
                272 => (-29520, 0),
                273 => (-30120, 0),
                274 => (-30192, 0),
                275 => (-30192, 1),
                276 => (-30192, 2),
                277 => (-29568, 128),
                278 => (-29568, 129),
                279 => (-29568, 130),
                280 => (-29568, 131),
                281 => (-29568, 132),
                282 => (-29568, 112),
                283 => (-29568, 113),
                284 => (-29568, 114),
                285 => (-29568, 115),
                286 => (-29568, 116),
                287 => (-29568, 96),
                288 => (-29568, 97),
                289 => (-29568, 98),
                290 => (-29568, 99),
                291 => (-29568, 80),
                292 => (-29568, 81),
                293 => (-29568, 82),
                294 => (-29568, 83),
                295 => (-29568, 64),
                296 => (-29568, 65),
                297 => (-29568, 66),
                298 => (-29568, 67),
                299 => (-29568, 68),
                300 => (-29568, 144),
                301 => (-29568, 145),
                303..=304 => (-30344, rd64(a7)),
                305 => (-29080, 0),
                306 => (-29944, 0),
                310 => (-29152, 144),
                311 => (-29152, 146),
                312 => (-29152, 148),
                313 => (-29152, 150),
                314 => (-29152, 168),
                315 => (-29152, 0),
                316 => (-29152, -1i64 as u64),
                317 => (-29800, 0),
                318 => (-29176, 0),
                319 => (-29824, 0),
                320 => (-29200, 0),
                321 => (-29200, 1),
                322 => (-29200, 2),
                323 => (-29200, 3),
                324 => (-29848, 0),
                327 => (-30344, rd64(a7)),
                330 => (-29224, 0x10000 | rd64(a7.wrapping_sub(32))),
                331 => (-29224, 0x10069),
                332..=336 => (-29224, 0x10000 | rd64(a7.wrapping_sub(32))),
                337 => (-29224, 0x1006e),
                339..=356 => (-29224, rd64(a7.wrapping_sub(32))),
                359 => (-29224, 124),
                367 => (-30344, rd64(a7)),
                _ => break 'act,
                        };
                        asm!("");
                        tk(ctx, crate::hw::gp_slot(gpv.wrapping_add(slot as u64)), val);
                    }
                }
                break;
            }
        }
    }
}

unsafe extern "C" {
    fn fn_1e3fc(value: u64) -> u64;
    fn fn_1e58c(text: u64) -> u64;
    fn fn_1f32c(current: u64, rec: u64);
    fn fn_1f3a0(node: u64, rec: u64) -> u64;
    fn fn_1f4dc(node: u64, rec: u64) -> u64;
}

/// Unsigned divide by a divisor the compiler cannot see through, so it stays a `ddivu` as in SGI's code.
#[inline(always)]
unsafe fn divide_opaque(n: u64, d: u64) -> u64 {
    unsafe {
        let q: u64;
        asm!("ddivu $zero, {n}, {d}", "mflo {q}", n = in(reg) n, d = in(reg) d, q = lateout(reg) q, options(pure, nomem, nostack));
        q
    }
}

/// 0x1f528: `(node, rec)`: copies the node's 80-byte settings record to `rec`, fills it from the board's configuration (0x1f4dc, else
/// 0x1f3a0), then asks for each setting in turn (CPU and Bedrock frequency, processor type R10K/R12K, R14K or R16K, cache mode bits,
/// clock divisors, SCClk tap, requests, HSTL modes, RTC frequency) and prints the result. `MAGIC` as the type asks for the raw mode word
/// instead. An empty answer keeps the value. Returns 0 for a `y` or `Y` at the final question, else -1.
#[unsafe(export_name = "rb_fn_1f528")]
#[unsafe(link_section = ".text.fn_1f528")]
#[inline(never)]
pub unsafe extern "C" fn prompt_cpu_settings(node: u64, rec: u64) -> i64 {
    unsafe {
        let mut line = MaybeUninit::<[u8; 16]>::uninit();
        let b = line.as_mut_ptr() as u64;
        let mut million = 1_000_000u64;
        asm!("/* {0} */", inout(reg) million, options(pure, nomem, nostack));
        macro_rules! pool {
            ($off:expr) => {
                g!(-31608) + $off
            };
        }
        // An answer was typed: a line was read and it is not empty.
        macro_rules! typed {
            () => {
                fn_43968(b, 16) != 0 && fn_675a0(b) != 0
            };
        }
        macro_rules! set {
            ($v:expr) => {
                wr32(rec + 4, $v)
            };
        }
        fn_680cc(pool!(7816), node);
        fn_64be8(rec, (node << 33).wrapping_add(g!(-32632)), 0x50);
        // The platform register is read again when the first compare fails, as in SGI's code.
        let platform = if rd64(g!(-32624)) & 0xF000 == 0x8000 {
            1
        } else if rd64(g!(-32624)) & 0xF000 == 0x4000 {
            2
        } else {
            0
        };
        wr32(rec + 48, platform);
        if fn_1f4dc(node, rec) == 0 {
            fn_1f3a0(node, rec);
        }
        fn_680cc(pool!(7848), pool!(7864), divide_opaque(rd64(rec + 16), million));
        if typed!() {
            wr64(rec + 16, fn_1e58c(b));
        }
        fn_680cc(pool!(7848), pool!(7888), divide_opaque(rd64(rec + 24), million));
        if typed!() {
            wr64(rec + 24, fn_1e58c(b));
        }
        // The processor type: 0 for R10K/R12K, 1 for R14K, 2 for R16K. `raw` skips the rest of the questions.
        let mut mode = 1u64;
        let mut raw = false;
        let mut tap = 0u64;
        'ask: {
            loop {
                fn_680cc(pool!(7728), pool!(7912), rd64(g!(-31568) + 23024));
                if !typed!() {
                    break;
                }
                if fn_675a0(b) != 0 {
                    let mut i = 0u32;
                    loop {
                        let c = rd8(b + i as u64);
                        wr8(b + i as u64, if c > 96 && c < 123 { c - 32 } else { c });
                        i += 1;
                        if (i as u64) >= fn_675a0(b) {
                            break;
                        }
                    }
                }
                if fn_667f0(b, pool!(7944)) == 0 {
                    fn_680cc(pool!(7952), pool!(7968), lw::<4>(rec));
                    if typed!() {
                        set!(fn_683b8(b, 0, 16) as u32);
                    }
                    raw = true;
                    break 'ask;
                }
                if fn_667f0(b, pool!(7992)) == 0 || fn_667f0(b, pool!(7992)) == 0 || fn_667f0(b, pool!(584)) == 0 {
                    mode = 0;
                    break;
                }
                if fn_667f0(b, pool!(600)) == 0 {
                    break;
                }
                if fn_667f0(b, pool!(608)) == 0 {
                    mode = 2;
                    break;
                }
                if fn_667f0(b, pool!(616)) == 0 {
                    fn_680cc(pool!(8000));
                }
            }
            let v = fn_1e3fc(lw::<4>(rec));
            set!(v as u32);
            if mode == 1 || mode == 2 {
                fn_680cc(pool!(7848), pool!(8024), (v >> 23) & 1);
                if typed!() {
                    if fn_67518(b) == 1 {
                        set!(rd32(rec + 4) | 0x80_0000);
                    } else {
                        set!(rd32(rec + 4) & !0x80_0000);
                    }
                }
            } else {
                set!(v as u32 & !0x80_0000);
            }
            fn_680cc(pool!(7848), pool!(8040), (rd32(rec + 4) as u64 >> 14) & 1);
            if typed!() {
                if fn_67518(b) == 0 {
                    set!(rd32(rec + 4) & !0x4000);
                } else {
                    set!(rd32(rec + 4) | 0x4000);
                }
            }
            let mut code = divide(divide_opaque(rd64(rec + 16), million) * 2, divide_opaque(rd64(rec + 24), million), false).wrapping_sub(1) as i32 as i64 as u64;
            fn_680cc(pool!(7848), pool!(8064), code);
            if typed!() {
                code = fn_67518(b);
            }
            set!((rd32(rec + 4) & 0xFFFF_E1FF) | ((code as u32) << 9 & 0x1E00));
            code = ((rd32(rec + 4) >> 19) & 7) as u64;
            fn_680cc(pool!(7848), pool!(8096), code);
            if typed!() {
                code = fn_67518(b);
            }
            set!((rd32(rec + 4) & !0x38_0000) | ((code as u32) << 19 & 0x38_0000));
            // The SCClk tap: 0 to 15 (0 to 31 for the R16K) except the codes whose low three bits are 6 and 7.
            loop {
                let current = ((rd32(rec + 4) >> 25) & 0xF) as u64;
                fn_680cc(pool!(8120), pool!(8144), g!(-31560) + 11232, current);
                if !typed!() {
                    tap = current;
                    break;
                }
                let t = fn_683b8(b, 0, 16) as i32 as i64;
                if mode > 2 {
                    fn_680cc(pool!(8232), mode);
                    return -1;
                }
                if mode < 2 {
                    if t > 16 {
                        fn_680cc(pool!(8160));
                    }
                    if t < 0 || t >= 16 {
                        continue;
                    }
                } else if t < 0 || t >= 32 {
                    continue;
                }
                if t & 7 >= 6 {
                    fn_680cc(pool!(8200), t as u64);
                    continue;
                }
                tap = t as u64;
                break;
            }
            let r4 = rd32(rec + 4);
            if mode < 2 {
                set!((r4 & !0x1E00_0000) | ((tap as u32) << 25 & 0x1E00_0000));
            } else {
                set!((r4 & g!(-32616) as u32) | ((((tap as u32) & 0xF) << 25 | ((tap as u32) & 0x10) << 18) & 0x1E40_0000));
            }
            let mut requests = ((rd32(rec + 4) >> 7) & 3) as u64;
            fn_680cc(pool!(7848), pool!(8264), requests);
            if typed!() {
                requests = fn_683b8(b, 0, 16) & 3;
            }
            set!((rd32(rec + 4) & 0xFFFF_FE7F) | ((requests as u32) << 7 & 0x180));
            fn_680cc(pool!(7848), pool!(8296), ((rd32(rec + 4) >> 30) & 1) as u64);
            if typed!() {
                if fn_67518(b) != 0 {
                    set!(rd32(rec + 4) | 0x4000_0000);
                } else {
                    set!(rd32(rec + 4) & !0x4000_0000);
                }
            }
            let text = if mode == 2 { pool!(8328) } else { pool!(8360) };
            fn_680cc(pool!(7848), text, ((rd32(rec + 4) >> 29) & 1) as u64);
            if typed!() {
                if fn_67518(b) == 0 {
                    set!(rd32(rec + 4) & !0x2000_0000);
                } else {
                    set!(rd32(rec + 4) | 0x2000_0000);
                }
            }
            fn_680cc(pool!(7848), pool!(8400), divide_opaque(rd64(rec + 32), 1000));
            if typed!() {
                wr64(rec + 32, (fn_67518(b) as i32).wrapping_mul(1000) as i64 as u64);
            }
        }
        if !raw {
            wr32(rec + 52, 0);
            wr32(rec + 56, rd32(rec + 56).wrapping_add(1));
            fn_680cc(g!(-31560) + 1092);
            fn_680cc(pool!(8424), pool!(8440), rd64(g!(-31568) + 23016 + mode * 8));
            fn_680cc(pool!(8456), pool!(8472), divide_opaque(rd64(rec + 16), million));
            fn_680cc(pool!(8456), pool!(8488), divide_opaque(rd64(rec + 24), million));
            let mut clock = ((rd32(rec + 4) >> 19) & 7) as u64;
            if mode != 0 {
                if clock == 6 {
                    clock = 11;
                }
                let ddr = rd32(rec + 4) & 0x80_0000 != 0;
                if ddr && (clock == 1 || clock == 2 || clock == 4) {
                    clock = 3;
                }
                fn_680cc(pool!(8424), pool!(8504), pool!(if ddr { 8520 } else { 8524 }));
            }
            let cpu = divide_opaque(rd64(rec + 16), million);
            fn_680cc(pool!(8456), pool!(8528), divide(cpu * 2, (clock + 1) as i32 as i64 as u64, false));
            fn_680cc(pool!(8544), pool!(8568), tap);
            let per = divide_opaque(divide(million, divide_opaque(rd64(rec + 16), million), false), 12) as i32;
            let mut ps = rd16(g!(-31576) + 0xB0000 + 23048 + tap * 2) as i16 as i32;
            if ps == 0 {
                fn_680cc(pool!(8584));
            } else if ps == -1 {
                fn_680cc(pool!(8616));
            } else {
                if mode < 2 {
                    if tap >= 32 {
                        fn_680cc(pool!(8632), tap);
                    }
                    ps = rd16(g!(-31576) + 0xB0000 + 23048 + tap * 2) as i16 as i32;
                }
                fn_680cc(pool!(8680), ps.wrapping_mul(per) as i64 as u64, per as i64 as u64);
            }
        }
        fn_680cc(pool!(8424), pool!(8704), rd64(g!(-31568) + 22952 + ((rd32(rec + 4) as u64 >> 16) & 7) * 8));
        let sysad = ((rd32(rec + 4) >> 30) & 1) as u64;
        fn_680cc(pool!(8720), pool!(8744), sysad, sysad + 1);
        let l2 = ((rd32(rec + 4) >> 29) & 1) as u64;
        if mode == 2 {
            fn_680cc(pool!(8760), pool!(8776), l2, l2 + 1);
        } else {
            fn_680cc(pool!(8720), pool!(8800), l2, l2 + 1);
        }
        fn_680cc(pool!(8760), pool!(8816), ((rd32(rec + 4) >> 14) & 1) as u64);
        let requests = ((rd32(rec + 4) >> 7) & 3) as u64;
        fn_680cc(pool!(8832), pool!(8872), requests, requests + 1);
        fn_680cc(pool!(8888), pool!(8904), lw::<4>(rec));
        fn_680cc(pool!(8920), pool!(8936), divide_opaque(rd64(rec + 32), 1000));
        fn_1f32c(g!(-32696), rec);
        fn_680cc(pool!(8952));
        if fn_43968(b, 16) != 0 && (rd8(b) == b'y' || rd8(b) == b'Y') {
            return 0;
        }
        -1
    }
}
