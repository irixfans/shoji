//! The debug monitor subsystem (see subsystems.tsv): command handlers, the help text and the node word accessors they
//! use. Scenarios are in tools/ip27prom-diff/scenarios_ip35_monitor1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, rd8, wr16, wr32, wr64};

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

unsafe extern "C" {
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
        asm!("lwu {b}, 8({e})", b = out(reg) base, e = in(reg) table.wrapping_add(index << 4), options(readonly, nostack, preserves_flags));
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
        let mut page_state: u32 = 0;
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
        let mut end = 0u64;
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
                    if (n == 0 && end == arg) || n >= 256 {
                        break 'bad (13352, arg);
                    }
                } else if (letter == b'b' && bank != 0) || (letter == b'p' && cpu != 0) {
                    let (dst, limit, fmt) = if letter == b'b' { (bank, 7, 13376) } else { (cpu, 8, 13400) };
                    let v = fn_683b8(arg, e, 0) as i32;
                    wr32(dst, v as u32);
                    if (v == 0 && end == arg) || v >= limit {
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
            let handler = fn_05e70(0xC000_0000_1FC0_1C0C);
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
