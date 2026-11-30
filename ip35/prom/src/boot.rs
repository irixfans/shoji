//! The boot subsystem (see subsystems.tsv): the flash window's TLB entries, the console key read, the configuration
//! report and the per-processor enable. Scenarios are in tools/promdiff/scenarios_ip35_boot1.py.

use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;

use crate::hw::{rd8, rd16, rd32, rd64, wr16, wr32, wr64, SgiPtr as _, SgiPtrMut as _};

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The address of a word of the string pool, as 0x1df78, 0x1e034 and 0x30434 form it.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
/// The same pool as 0x33b10 forms it, 0x8000 lower.
const POOL_LOW: u64 = 0xC000_0000_1FC6_EFA8;

unsafe extern "C" {
    fn fn_03a38() -> u64;
    fn fn_03c40(n: u64) -> u64;
    fn fn_1dc74(config: u64, verbose: u64);
    fn fn_1f3a0(node: u64, record: u64) -> u64;
    fn fn_1f4dc(node: u64, record: u64) -> u64;
    fn fn_24cc8(a0: u64, a1: u64, a2: u64, scratch: u64, flag: u64) -> u64;
    fn fn_3c9ac(ch: u64);
    fn fn_3d28c(dev: u64) -> u64;
    fn fn_46268(start: u64, end: u64) -> u64;
    fn fn_59a84() -> u64;
    fn fn_64300(node: u64, name: u64, value: u64, scratch: u64, a4: u64, flag: u64) -> u64;
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_64f48() -> u64;
    fn fn_675f4(buf: u64, fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b54c(value: u64);
    fn fn_6b5d0() -> u64;
    fn fn_6b73c() -> u64;
    fn fn_144b8(timeout: u64) -> u64;
    fn fn_43c78() -> u64;
    fn fn_1df78(config: u64);
    fn fn_03a14(value: u64);
    fn fn_03a20() -> u64;
    fn fn_03ad4() -> u64;
    fn fn_05608(a0: u64, a1: u64, a2: u64);
    fn fn_50c34();
    fn fn_50c9c() -> u64;
    fn fn_50cc4() -> u64;
    fn fn_578ec(table: u64, flags: u64) -> u64;
    fn fn_582a0(table: u64, list: u64, n: u64);
    fn fn_5837c(table: u64, index: u64);
    fn fn_58400(table: u64, index: u64, list: u64);
    fn fn_5860c(a0: u64, a1: u64, buf: u64) -> u64;
    fn fn_58714(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    fn fn_5875c(a0: u64, a1: u64, a2: u64, out: u64) -> i64;
    fn fn_5ea08(line: u64);
    fn fn_64198(dst: u64, len: u64);
    fn fn_68ad8(a0: u64, buf: u64);
    fn fn_68ba0(node: u64) -> u64;
    fn fn_68d20(a0: u64, a1: u64);
    fn fn_68f64() -> u64;
    fn fn_68fe0();
    fn fn_647c8() -> u64;
    fn fn_62418(cpu: u64, level: u64, fmt: u64, args: u64);
    fn fn_6b530() -> u64;
    fn fn_6b79c(us: u64);
    fn fn_03b18() -> u64;
    fn fn_1e624(rec: u64, request: u64, quiet: u64) -> u64;
    fn fn_1f32c(arg: u64, rec: u64);
    fn fn_1f528(id: u64, rec: u64) -> i64;
    fn fn_201ec(id: u64) -> u64;
}

/// Defines one routine that writes a TLB entry for the flash window through 0x5b30. It jumps to its own tail through the
/// uncached alias to do so and returns to its caller through the mapped alias. It stays assembly because Rust cannot
/// choose the alias the code runs from or where it returns to.
macro_rules! map_flash_tlb_entry {
    ($doc:literal, $sym:literal, $sec:literal, $fn:ident, $tail:literal, $index:literal, $page:literal, $lo0:literal, $lo1:literal) => {
        #[doc = $doc]
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $fn() {
            naked_asm!(
                ".set noreorder",
                ".set noat",
                "or $t0, $ra, $zero",
                concat!("dla $t1, ", $tail),
                "lui $at, 0xa000",
                "or $t1, $t1, $at",
                "jr $t1",
                "nop",
                concat!(".global ", $tail),
                concat!($tail, ":"),
                concat!("addiu $a0, $zero, ", $index),
                concat!("addiu $a1, $zero, ", $page),
                "lui $a2, 0xc000",
                "dsll $a2, $a2, 0x10",
                "ori $a2, $a2, 0x1fc0",
                "dsll $a2, $a2, 0x10",
                "lui $a3, 0x6",
                concat!("ori $a3, $a3, ", $lo0),
                "lui $a4, 0x6",
                concat!("ori $a4, $a4, ", $lo1),
                "jal fn_05b30",
                "nop",
                "lui $at, 0x1fff",
                "ori $at, $at, 0xffff",
                "and $t0, $t0, $at",
                "addiu $at, $zero, 3",
                "dsll32 $at, $at, 0x1e",
                "or $t0, $t0, $at",
                "jr $t0",
                "nop",
            )
        }
    };
}

map_flash_tlb_entry!("0x5ce0: Writes TLB entry 61 for the flash window at `0xc000_0000_1fc0_0000` through 0x5b30 (page mask code 2, entry words 0x68016 and 0x6c016), running from the uncached alias, and returns to its caller through the mapped alias.",
    "rb_fn_05ce0", ".text.fn_05ce0", map_flash_tlb_entry_61, "rb_fn_05ce0_at_2c", "61", "2", "0x8016", "0xc016");
map_flash_tlb_entry!("0x5d5c: Writes TLB entry 60 for the flash window at `0xc000_0000_1fc0_0000` through 0x5b30 (page mask code 3, entry words 0x6802e and 0x6c02e), running from the uncached alias, and returns to its caller through the mapped alias.",
    "rb_fn_05d5c", ".text.fn_05d5c", map_flash_tlb_entry_60, "rb_fn_05d5c_at_2c", "60", "3", "0x802e", "0xc02e");

/// 0x144b8: Waits for the console object `$f3` holds (0x3a38; 0x64f48 is called on it first) to have a key, then returns the key. Its check (+8) is polled with
/// the LED set (0x6b54c) to 128, which flips by the object's word at +56 every second; `timeout` microseconds bound the
/// wait, 0 means none, and the wait gives -1 when it runs out. A ready check sets the LED to 255 and returns the result of
/// the object's read (+16).
#[unsafe(export_name = "rb_fn_144b8")]
#[unsafe(link_section = ".text.fn_144b8")]
#[inline(never)]
pub unsafe extern "C" fn poll_object_until_ready(timeout: u64) -> u64 {
    unsafe {
        let obj = fn_03a38();
        fn_64f48();
        let mut next = fn_6b73c();
        let end = if timeout != 0 { fn_6b73c().wrapping_add(timeout) } else { u64::MAX };
        let mut led: u64 = 128;
        loop {
            fn_6b54c(led);
            let mut now = fn_6b73c();
            next = next.wrapping_add(1_000_000);
            loop {
                if now >= end {
                    // In an asm so the compiler builds -1 here instead of keeping it in a register for the whole loop.
                    let timed_out: u64;
                    core::arch::asm!("daddiu {r}, $zero, -1", r = out(reg) timed_out, options(nomem, nostack));
                    return timed_out;
                }
                if now >= next {
                    // `lw` alone: the compiler adds a redundant sign extension after a word read.
                    let word: u64;
                    #[cfg(target_endian = "big")]
                    core::arch::asm!("lw {w}, 56({o})", w = out(reg) word, o = in(reg) obj, options(readonly, nostack, preserves_flags));
                    #[cfg(target_endian = "little")]
                    {
                        word = crate::hw::lw_at(obj.wrapping_add(56));
                    }
                    led ^= word;
                    break;
                }
                let check: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(obj + 8));
                if check() != 0 {
                    fn_6b54c(255);
                    let read: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(obj + 16));
                    return read();
                }
                now = fn_6b73c();
            }
        }
    }
}

/// 0x18430: 0x59a84.
#[unsafe(export_name = "rb_fn_18430")]
#[unsafe(link_section = ".text.fn_18430")]
#[inline(never)]
pub unsafe extern "C" fn pass_table_span_wrapper() -> u64 {
    unsafe { fn_59a84() }
}

/// 0x1df78: Prints the two clock speeds of the configuration record `rec` in MHz (the doublewords at +16 and +24 over
/// a million), then the Config register word at +4 with its clock fields (0x1dc74).
#[unsafe(export_name = "rb_fn_1df78")]
#[unsafe(link_section = ".text.fn_1df78")]
#[inline(never)]
pub unsafe extern "C" fn print_config_summary(rec: u64) {
    unsafe {
        fn_680cc(POOL + 10256, rd64(rec + 16) / 1_000_000);
        fn_680cc(POOL + 10280, rd64(rec + 24) / 1_000_000);
        fn_680cc(POOL + 10304, 16, rd32(rec + 4) as i32 as i64 as u64);
        fn_1dc74(rd32(rec + 4) as u64, 0);
    }
}

/// 0x1e034: Reports the configuration values of the node `flags` bit 0 picks (0x3d28c on `dev` when set, else the local node,
/// 0x6b5d0): copies its 80-byte record from the node's window at `0x9000000038000060`, prints it as flashed in the
/// PROM, and for the local node as loaded from this processor with the Config register. Then says where the values
/// came from, the board EEPROM (0x1f4dc) or the board or PIMM controller (0x1f3a0), and prints them again, or that
/// the type is unknown.
#[unsafe(export_name = "rb_fn_1e034")]
#[unsafe(link_section = ".text.fn_1e034")]
#[inline(never)]
pub unsafe extern "C" fn load_config_values(dev: u64, flags: u64) {
    unsafe {
        let node = if flags & 1 != 0 { fn_3d28c(dev) } else { fn_6b5d0() };
        let mut rec = MaybeUninit::<[u64; 10]>::uninit();
        let rec = rec.as_mut_ptr() as u64;
        fn_64be8(rec, (node << 33).wrapping_add(0x9000_0000_3800_0060), 80);
        fn_680cc(POOL + 10336);
        fn_1df78(rec);
        if fn_6b5d0() == node {
            fn_680cc(POOL + 10384, node, rd64(0x9200_0000_0100_0020).wrapping_add(65));
            let config = fn_03c40(16);
            fn_680cc(POOL + 10304, 16, config);
            fn_1dc74(config, 1);
        }
        let id = node as i16 as i64 as u64;
        if fn_1f4dc(id, rec) != 0 {
            fn_680cc(POOL + 10440);
        } else if fn_1f3a0(id, rec) != 0 {
            fn_680cc(POOL + 10496);
        } else {
            fn_680cc(POOL + 10552);
            return;
        }
        fn_1df78(rec);
    }
}

/// 0x24ed0: 0x24cc8 on its three arguments, a discarded one-doubleword buffer and 1.
#[unsafe(export_name = "rb_fn_24ed0")]
#[unsafe(link_section = ".text.fn_24ed0")]
#[inline(never)]
pub unsafe extern "C" fn call_with_scratch_buffer(a0: u64, a1: u64, a2: u64) -> u64 {
    unsafe {
        let mut scratch = MaybeUninit::<u64>::uninit();
        fn_24cc8(a0, a1, a2, scratch.as_mut_ptr() as u64, 1)
    }
}

/// 0x30434: Prints the paging prompt, then reads console keys (0x43c78) until one answers it: a space gives 0, a
/// newline or return 0x7ffffffe, Ctrl-C, Q or q 0x7fffffff, C or c 0xffffffff80000001. It then blanks the prompt line with
/// a return, 49 spaces and a return, and gives the answer.
#[unsafe(export_name = "rb_fn_30434")]
#[unsafe(link_section = ".text.fn_30434")]
#[inline(never)]
pub unsafe extern "C" fn prompt_more_output() -> i64 {
    unsafe {
        fn_680cc(POOL + 20520);
        let answer = loop {
            let key = fn_43c78() as i64;
            match key {
                32 => break 0,
                10 | 13 => break 0x7FFF_FFFE,
                3 | 81 | 113 => break 0x7FFF_FFFF,
                67 | 99 => break 0xFFFF_FFFF_8000_0001u64 as i64,
                _ => {}
            }
        };
        fn_3c9ac(13);
        for _ in 0..49 {
            fn_3c9ac(32);
        }
        fn_3c9ac(13);
        answer
    }
}

/// 0x33b10: Enables (`enable` set) or disables the processor `cpu` of `nasid`, for now (`temporary` set) or for good,
/// and says which. Temporarily enabling gives -1; temporarily disabling clears the processor's word of the node at
/// `0x9200000001800000 + 80 + 8 * (cpu & 1) + 0x200000 * (cpu >> 1 & 1)`. For good it sets or removes the environment
/// variable DisableA to DisableD (0x64300) holding the text "Disabled from IP35 POD".
#[unsafe(export_name = "rb_fn_33b10")]
#[unsafe(link_section = ".text.fn_33b10")]
#[inline(never)]
pub unsafe extern "C" fn set_cpu_enable(nasid: u64, cpu: u64, enable: u64, temporary: u64) -> i64 {
    unsafe {
        let (kind, state) = (
            if temporary != 0 { POOL_LOW + 11280 } else { POOL_LOW + 11296 },
            if enable != 0 { POOL_LOW + 11312 } else { POOL_LOW + 11316 },
        );
        fn_680cc(POOL_LOW + 11248, kind, state, nasid, cpu.wrapping_add(65));
        if temporary != 0 {
            if enable != 0 {
                return -1;
            }
            let word = 80 + 8 * (cpu & 1) + if cpu & 2 != 0 { 0x200000 } else { 0 };
            crate::hw::sgi_write((0x9200_0000_0180_0000u64 + (nasid << 33) + word) as *mut u64, 0);
            return 0;
        }
        let name = match cpu {
            0 => POOL_LOW + 1736,
            1 => POOL_LOW + 1752,
            2 => POOL_LOW + 1768,
            _ => POOL_LOW + 1784,
        };
        let mut text = MaybeUninit::<[u8; 64]>::uninit();
        let mut more = MaybeUninit::<[u8; 64]>::uninit();
        let text = text.as_mut_ptr() as u64;
        let more = more.as_mut_ptr() as u64;
        fn_675f4(text, POOL_LOW + 11320, if enable != 0 { POOL_LOW + 11344 } else { POOL_LOW + 11348 });
        if enable != 0 {
            fn_64300(nasid, name, 0, text, 0, enable) as i64
        } else {
            fn_675f4(more, POOL_LOW + 11352, 31);
            fn_64300(nasid, name, more, text, 0, 0) as i64
        }
    }
}

/// 0x43c78: Reads one console key, waiting for it without a limit (0x144b8 with no timeout).
#[unsafe(export_name = "rb_fn_43c78")]
#[unsafe(link_section = ".text.fn_43c78")]
#[inline(never)]
pub unsafe extern "C" fn read_console_key() -> u64 {
    unsafe { fn_144b8(0) }
}

/// 0x59a84: Gives 0x46268 the 40-byte span at +22480 of the table the global pointer table's `-28888` entry points to:
/// its start and its end.
#[unsafe(export_name = "rb_fn_59a84")]
#[unsafe(link_section = ".text.fn_59a84")]
#[inline(never)]
pub unsafe extern "C" fn pass_table_span() -> u64 {
    unsafe {
        let table: u64;
        core::arch::asm!("ld {t}, -28888($gp)", t = out(reg) table, options(readonly, nostack, preserves_flags));
        fn_46268(table + 22480, table + 22520)
    }
}

/// 0x55940: Writes `text` through 0x303f4 (with the rest of its arguments) after counting its newlines into the line count
/// at `*lines`. A count of 0x7fffffff or more asks 0x30434 whether to go on first and stores the answer, which
/// 0x7fffffff makes it write nothing and give -1. Gives 0 otherwise. SGI's instructions: the six register arguments are
/// spilled just below the caller's stack ones, so 0x303f4 reads all of them as one list (the memory error report passes 16).
#[unsafe(export_name = "rb_fn_55940")]
#[unsafe(link_section = ".text.fn_55940")]
#[unsafe(naked)]
pub unsafe extern "C" fn print_paged(_lines: u64, _text: u64) -> i64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -80",
        "sd $a7, 72($sp)",
        "sd $a6, 64($sp)",
        "sd $a5, 56($sp)",
        "sd $a4, 48($sp)",
        "sd $a3, 40($sp)",
        "sd $a2, 32($sp)",
        "sd $a1, 24($sp)",
        "lbu $at, 0($a1)",
        "or $v0, $a1, $zero",
        "sd $s0, 0($sp)",
        "or $s0, $a0, $zero",
        "addiu $a4, $zero, 10",
        "beqz $at, 6f",
        "sd $ra, 8($sp)",
        "b 2f",
        "lw $a3, 0($a0)",
        "1:",
        "lbu $v1, 0($v0)",
        "beqz $v1, 3f",
        "nop",
        "2:",
        "lbu $a0, 0($v0)",
        "bne $a4, $a0, 1b",
        "daddiu $v0, $v0, 1",
        "addiu $a3, $a3, 1",
        "b 1b",
        "sw $a3, 0($s0)",
        "3:",
        "lui $a0, 0x7fff",
        "ori $a0, $a0, 0xffff",
        "slt $a1, $a3, $a0",
        "beqz $a1, 5f",
        "4:",
        "addiu $v0, $zero, -1",
        "beq $a3, $a0, 7f",
        "ld $s0, 0($sp)",
        "daddiu $a1, $sp, 32",
        "jal fn_303f4",
        "ld $a0, 24($sp)",
        "or $v0, $zero, $zero",
        "7:",
        "ld $ra, 8($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 80",
        "5:",
        "jal fn_30434",
        "nop",
        "or $a3, $v0, $zero",
        "lui $a0, 0x7fff",
        "sw $v0, 0($s0)",
        "b 4b",
        "ori $a0, $a0, 0xffff",
        "6:",
        "b 3b",
        "lw $a3, 0($a0)",
    )
}

/// 0x5837c: Takes entry `index` of the 1,024-byte-entry table off its neighbour when the entry's port word at +784 has
/// bits 13:0 clear: clears, in the neighbour's word at +784, the bit of the port the entry's link leads to (bits 13:6 hold
/// one bit per port, from the byte at +50 of the link) and then zeroes the entry's word.
#[unsafe(export_name = "rb_fn_5837c")]
#[unsafe(link_section = ".text.fn_5837c")]
#[inline(never)]
pub unsafe extern "C" fn unlink_idle_entry_from_neighbour(table: u64, index: u64) {
    unsafe {
        let entry = table + (index << 10);
        let word = rd64(entry + 784);
        if word & 0x3fff != 0 {
            return;
        }
        let link = entry + ((word >> 14) & 0xf) * 16;
        let neighbour = table + ((rd16(link + 48) as i16 as i64 as u64) << 10);
        let port = rd8(link + 50) as u32;
        let theirs = rd64(neighbour + 784);
        let kept = (!(1u32 << (port.wrapping_sub(1) & 31)) as u64) & (theirs >> 6) & 0xff;
        crate::hw::sgi_write((neighbour + 784) as *mut u64, (theirs & !0x3fc0) | (kept << 6));
        crate::hw::sgi_write((entry + 784) as *mut u64, 0);
    }
}

/// 0x5aae0: For each of the table's entries (a count at +8, 1,024 bytes each) of kind 1 whose word at +36 has bit 28 clear,
/// clears the byte at +40.
#[unsafe(export_name = "rb_fn_5aae0")]
#[unsafe(link_section = ".text.fn_5aae0")]
#[inline(never)]
pub unsafe extern "C" fn clear_marks_of_unflagged_entries(table: u64) {
    unsafe {
        let mut entry = table;
        let mut i = 0;
        while i < rd32(table + 8) as i32 {
            if rd8(entry + 32) == 1 && rd32(entry + 36) & 0x1000_0000 == 0 {
                crate::hw::sgi_write((entry + 40) as *mut u8, 0);
            }
            i += 1;
            entry += 1024;
        }
    }
}

/// 0x5ad40: For each entry of the table (a count at +8, 1,024 bytes each), marks it in the byte at +40 (kind 1: 0 when bit 28
/// of the word at +36 is clear, else 255) or at +193 (other kinds: 255 when bit 2 of the halfword at +38 is set, else 0).
/// An entry of another kind without that bit then checks its eight links (halfword neighbour index at +64 + 16 * port, -1
/// for none): a link to a kind 1 entry with bit 28 set, or to a kind 2 entry with bit 2 set, is cut (index -1, bit 1 of the
/// byte at +67 set) and any other has bit 1 cleared. Gives 0.
#[unsafe(export_name = "rb_fn_5ad40")]
#[unsafe(link_section = ".text.fn_5ad40")]
#[inline(never)]
pub unsafe extern "C" fn drop_links_to_flagged_entries(table: u64) -> u64 {
    unsafe {
        let mut i = 0;
        while i < rd32(table + 8) as i32 {
            let entry = table + 1024 * i as u64;
            i += 1;
            if rd8(entry + 32) == 1 {
                crate::hw::sgi_write((entry + 40) as *mut u8, if rd32(entry + 36) & 0x1000_0000 == 0 { 0 } else { 255 });
                continue;
            }
            if rd16(entry + 38) & 4 != 0 {
                crate::hw::sgi_write((entry + 193) as *mut u8, 255);
                continue;
            }
            crate::hw::sgi_write((entry + 193) as *mut u8, 0);
            let mut link = entry;
            while link != entry + 128 {
                let to = rd16(link + 64) as i16;
                if to != -1 {
                    let other = table + ((to as i64 as u64) << 10);
                    let cut = match rd8(other + 32) {
                        1 => rd32(other + 36) & 0x1000_0000 != 0,
                        2 => rd16(other + 38) & 4 != 0,
                        _ => false,
                    };
                    if cut {
                        crate::hw::sgi_write((link + 64) as *mut i16, -1);
                    }
                    let flags = rd8(link + 67);
                    crate::hw::sgi_write((link + 67) as *mut u8, if cut { flags | 2 } else { flags & !2 });
                }
                link += 16;
            }
        }
        0
    }
}

/// 0x5babc: Runs the node configuration builder (0x578ec on `table` and `flags`) between the barrier markers 7714 and 7715
/// (0x68fe0 before and after), after waiting 1,000 microseconds per node number (0x6b79c) when the processor is the one 0x68f64 allows;
/// otherwise gives the word at the bottom of its own frame.
#[unsafe(export_name = "rb_fn_5babc")]
#[unsafe(link_section = ".text.fn_5babc")]
#[inline(never)]
pub unsafe extern "C" fn build_node_config_staggered(table: u64, flags: u64) -> u64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let keep = keep.as_mut_ptr() as *mut u64;
        keep.add(1).sgi_write(table);
        fn_68fe0();
        fn_5ea08(7714);
        fn_6b79c(fn_6b5d0() * 1000);
        let result: u64;
        let leader = fn_68f64() != 0;
        let spilled = keep.add(1).sgi_read();
        if leader {
            result = fn_578ec(spilled, flags);
        } else {
            core::arch::asm!("lw {r}, 0($sp)", r = out(reg) result, options(readonly, nostack, preserves_flags));
        }
        fn_68fe0();
        fn_5ea08(7715);
        result
    }
}

/// 0x5ed3c: Builds in the halfword list `list` (a count, then entries; 258 bytes) the entries reachable from entry 1 of the
/// 1,024-byte-entry table: starts the list with 1 and calls 0x58400 on each entry in turn, which may add more. Then calls 0x5837c
/// on the entries from the last back to the first and ends with 0x582a0 on the table, the list and 9.
#[unsafe(export_name = "rb_fn_5ed3c")]
#[unsafe(link_section = ".text.fn_5ed3c")]
#[inline(never)]
pub unsafe extern "C" fn unlink_entries_reachable_from_first(table: u64, list: u64) {
    unsafe {
        fn_64198(list, 258);
        let count = rd16(list) as i16;
        crate::hw::sgi_write(list as *mut i16, count.wrapping_add(1));
        crate::hw::sgi_write((list as i64 + 2 * count as i64 + 2) as *mut i16, 1);
        let mut done = 0;
        while done < rd16(list) as i16 as i64 {
            fn_58400(table, rd16(list + 2 + 2 * done as u64) as i16 as i64 as u64, list);
            done += 1;
        }
        let mut at = list + 2 * done as u64;
        while list < at {
            fn_5837c(table, rd16(at) as i16 as i64 as u64);
            at -= 2;
        }
        fn_582a0(table, list, 9);
    }
}

/// -1, built where it is used: left to the compiler it stays in a callee-saved register across the calls.
#[inline(always)]
fn minus_one() -> i64 {
    let r: i64;
    unsafe { core::arch::asm!("daddiu {r}, $zero, -1", r = out(reg) r, options(nomem, nostack)) };
    r
}

/// 0x647c8: Counts the bits 4 to 7 set in the doubleword at `0x9200000001400150`, reading it once for each.
#[unsafe(export_name = "rb_fn_647c8")]
#[unsafe(link_section = ".text.fn_647c8")]
#[inline(never)]
pub unsafe extern "C" fn count_processor_flags() -> u64 {
    unsafe {
        const REG: u64 = 0x9200_0000_0140_0150;
        let a = (rd64(REG) & 0x10 != 0) as u64;
        let b = (rd64(REG) & 0x20 != 0) as u64;
        let c = (rd64(REG) & 0x40 != 0) as u64;
        let d = (rd64(REG) & 0x80 != 0) as u64;
        a + b + c + d
    }
}

/// 0x67b90: Sets bit 49 of the register 0x3a20 reads and 0x3a14 writes when bit 0 of `flags` is set and clears it when not, then
/// does the same for bit 48 and bit 1.
#[unsafe(export_name = "rb_fn_67b90")]
#[unsafe(link_section = ".text.fn_67b90")]
#[inline(never)]
pub unsafe extern "C" fn set_f0_bits_from_flags(flags: u64) {
    unsafe {
        let v = fn_03a20();
        fn_03a14(if flags & 1 != 0 { v | 1 << 49 } else { v & !(1 << 49) });
        let v = fn_03a20();
        fn_03a14(if flags & 2 != 0 { v | 1 << 48 } else { v & !(1 << 48) });
    }
}

/// 0x69438: Shows a failure on the LEDs and waits for the console: records `led` in the processor's slot (0x6b54c) and in the
/// pair of words at `0x9200000001000108` picked by bit 0 of the word at +0x20, clears this processor's bit 4 + its number (0x6b530) and
/// sets bit 8 of the doubleword at `0x9200000001400150`. Unless the node is of class 3 (0x68ba0) or `flags` is 4, it
/// then flashes `led` against 0 every 250 ms; for class 3 it first writes the text it makes of `led` to the node's console
/// (0x68d20, 0x68ad8) and waits 500 ms. The flashing ends when a console key arrives (0x50cc4) and 0x50c9c says 3 (never when
/// bit 2 of `flags` is set). Then it reports through 0x5608 when bit 0 of `flags` is set and calls 0x50c34 unless bit 1 is.
#[unsafe(export_name = "rb_fn_69438")]
#[unsafe(link_section = ".text.fn_69438")]
#[inline(never)]
pub unsafe extern "C" fn show_failure_leds(led: u64, flags: u64) {
    unsafe {
        const CONTROL: u64 = 0x9200_0000_0140_0150;
        const LED_WORDS: u64 = 0x9200_0000_0100_0000;
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        let text = text.as_mut_ptr() as u64;
        let start = fn_6b73c();
        let mut deadline = start;
        let cpu = fn_6b530();
        wr64(CONTROL, rd64(CONTROL) & !((16u32 << (cpu & 31)) as i32 as i64 as u64));
        wr64(LED_WORDS + 264 + 8 * (rd64(LED_WORDS + 0x20) & 1), led);
        fn_6b54c(led);
        if rd64(CONTROL) & 0x100 == 0 {
            wr64(CONTROL, rd64(CONTROL) | 0x100);
        }
        let mut shown = 0u64;
        if fn_68ba0(fn_6b5d0()) == 3 && flags != 4 {
            fn_675f4(text, POOL_LOW + 12056, led);
            fn_68d20(fn_03ad4(), 258);
            fn_68ad8(fn_03ad4(), text);
            deadline = start + 500_000;
            if fn_6b73c() < deadline {
                while fn_6b73c() < deadline {}
            }
        }
        loop {
            if flags & 4 == 0 && fn_50cc4() != 0 && fn_50c9c() == 3 {
                break;
            }
            fn_6b54c(shown);
            deadline += 250_000;
            if fn_6b73c() < deadline {
                while fn_6b73c() < deadline {}
            }
            shown = (shown ^ led) as i32 as i64 as u64;
        }
        if flags & 1 != 0 {
            fn_05608(0, 253, POOL_LOW + 12072);
        }
        if flags & 2 == 0 {
            fn_50c34();
        }
    }
}

/// 0x5f0e8: Programs the registers of processor slot `cpu` and waits for it (0x5860c, 500000). Only when 0x68f64 says no processor
/// enable bit is set: it reads the register that `cpu + 1` picks (bit 0 shifted left 11, bits 3:1 left 15; 0x5875c), writes it
/// back with bit 28 set (0x58714), writes the processor flag count (0x647c8) to register `(cpu << 3) | 0x8000`, and gives -1
/// when any of those fails. Then 0x68fe0 and the wait, whose result is returned.
#[unsafe(export_name = "rb_fn_5f0e8")]
#[unsafe(link_section = ".text.fn_5f0e8")]
#[inline(never)]
pub unsafe extern "C" fn program_processor_slot_and_wait(cpu: u64) -> i64 {
    unsafe {
        // `value` at +0 and the register number at +8, both in the frame as SGI keeps them.
        let mut slots = MaybeUninit::<[u64; 2]>::uninit();
        let value = slots.as_mut_ptr() as u64;
        let ok = 'steps: {
            if fn_68f64() != 0 {
                let next = cpu.wrapping_add(1);
                let mut high = next & 0xe;
                // Keeps the mask before the shift, as SGI's.
                asm!("/* {0} */", inout(reg) high, options(pure, nomem, nostack));
                wr64(value + 8, (next & 1) << 11 | high << 15);
                if fn_5875c(0, 0, rd64(value + 8), value) < 0 {
                    break 'steps false;
                }
                if fn_58714(0, 0, rd64(value + 8), rd64(value) | 0x1000_0000) < 0 {
                    break 'steps false;
                }
                let count = fn_647c8();
                if fn_58714(0, 0, (((cpu as u32) << 3) as i32 as i64 as u64) | 0x8000, count) < 0 {
                    break 'steps false;
                }
            }
            true
        };
        if !ok {
            return minus_one();
        }
        fn_68fe0();
        fn_5860c(cpu, 500_000, value) as i64
    }
}

/// 0x6582c: Writes a log entry for the local processor: the log routine (0x62418) gets the local byte (0x6b5d0) as a 16-bit
/// number, `level` as a word, the format `fmt` and the address of the arguments after it, which are saved on the stack with `fmt`
/// because the routine takes a variable number. Assembly: Rust has no stable way to define a variadic function.
#[unsafe(export_name = "rb_fn_6582c")]
#[unsafe(link_section = ".text.fn_6582c")]
#[unsafe(naked)]
pub unsafe extern "C" fn log_entry_for_local_cpu(_level: u64, _fmt: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        concat!(
            "daddiu $sp, $sp, -80\n",
            "sd $a1, 24($sp)\n",
            "sd $a2, 32($sp)\n",
            "sd $a3, 40($sp)\n",
            "sd $a4, 48($sp)\n",
            "sd $a5, 56($sp)\n",
            "sd $a6, 64($sp)\n",
            "sd $a7, 72($sp)\n",
            "sd $ra, 0($sp)\n",
            "jal fn_6b5d0\n",
            "sw $a0, 20($sp)\n",
            "lw $a1, 20($sp)\n",
            "dsll32 $a0, $v0, 0x10\n",
            "daddiu $a3, $sp, 32\n",
            "ld $a2, 24($sp)\n",
            "jal fn_62418\n",
            "dsra32 $a0, $a0, 0x10\n",
            "ld $ra, 0($sp)\n",
            "jr $ra\n",
            "daddiu $sp, $sp, 80\n",
        ),
    )
}

/// 0x1e8a8: `(args)`: restarts the processors named by the words 0x3d28c pops from `args` (up to 32 are kept; the list ends at the
/// word the global table holds in slot -32712). It stops with a text when a listed processor is this one and the mode word
/// is 0, when the mode is 0 and the stack is below its limit, when a processor's scratch register does not answer, when the CPU
/// settings prompt fails, or when rewriting a processor's configuration sector fails. Otherwise it clears that processor's four
/// request registers (all but this processor's own) and rewrites the sector.
#[unsafe(export_name = "rb_fn_1e8a8")]
#[unsafe(link_section = ".text.fn_1e8a8")]
#[inline(never)]
pub unsafe extern "C" fn restart_cpus(args: u64) {
    unsafe {
        let mut list = MaybeUninit::<[[u64; 11]; 32]>::uninit();
        let base = list.as_mut_ptr() as u64;
        let end_word = g!(-32712);
        let mut n: i64 = 0;
        let mut w = fn_3d28c(args);
        if end_word != w {
            loop {
                if n < 32 {
                    wr16(base + n as u64 * 88, w as u16);
                    n += 1;
                }
                w = fn_3d28c(args);
                if end_word == w {
                    break;
                }
            }
            for i in 0..n as u64 {
                if rd16(base + i * 88) as i16 as u64 == fn_6b5d0() && rd32(rd64(args + 8)) == 0 {
                    fn_680cc(g!(-31608) + 10008);
                    return;
                }
            }
        }
        let mode = rd32(rd64(args + 8));
        if mode == 0 && fn_03b18() < g!(-32704) {
            fn_680cc(g!(-31608) + 9464);
            return;
        }
        for i in 0..n as u64 {
            let id = rd16(base + i * 88) as i16 as u64;
            if fn_201ec(id) == 0 {
                fn_680cc(g!(-31608) + 9576, id);
                return;
            }
        }
        for i in 0..n as u64 {
            let e = base + i * 88;
            if fn_1f528(rd16(e) as i16 as u64, e + 8) < 0 {
                return;
            }
            wr32(e + 60, 0);
            fn_1f32c(g!(-32696), e + 8);
        }
        let own = fn_6b5d0() << 33;
        let request = if rd32(rd64(args + 8)) == 2 {
            own.wrapping_add(0xA800_0000_0000_0000)
        } else {
            own.wrapping_add(0x9600_0000_0000_0000)
        } | 0x180_0000;
        for i in 0..n as u64 {
            let e = base + i * 88;
            let id = rd16(e) as i16 as u64;
            fn_680cc(g!(-31608) + 9736, id);
            let keep = rd64(g!(-32688)) as u32 as i32;
            for k in 0..4i32 {
                if id == fn_6b5d0() && k == keep {
                    continue;
                }
                let mut off = if k & 1 != 0 { 0x58 } else { 0x50 };
                if k & 2 != 0 {
                    off += 0x20_0000;
                }
                let reg = g!(-32680).wrapping_add(off).wrapping_add(id << 33);
                if rd64(reg) != 0 {
                    wr64(reg, 0);
                }
            }
            let rc = fn_1e624(e, request, 0);
            if rc != 0 {
                if rc == 2 {
                    fn_680cc(g!(-31608) + 10040);
                } else {
                    fn_680cc(g!(-31608) + 10088);
                }
                return;
            }
            fn_680cc(g!(-31608) + 10128, id);
        }
    }
}
