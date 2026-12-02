//! The baseio subsystem (see subsystems.tsv): loading the base I/O PROM's segments from the table embedded in the flash and
//! entering one. Scenarios are in tools/promdiff/scenarios_ip35_baseio_r7.py.

use core::arch::{asm, naked_asm};

use crate::hw::rd64;

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The string pool the print routines' formats are in, as the mapped flash window addresses it.
const POOL: u64 = 0xC000_0000_1FC6_EFA8;

/// The magic doubleword at +64 of the segment table's header.
const TABLE_MAGIC: u64 = 0x4A46_4B53_5743_534D;

unsafe extern "C" {
    fn fn_03084();
    fn fn_0411c(entry: u64, arg: u64, zero: u64, flags: u64, stack: u64);
    fn fn_2fcd0(tab: u64, idx: u64, entry: u64, arg: u64, stack: u64) -> i64;
    fn fn_2fd9c(tab: u64, idx: u64, src: u64, dst: u64, a4: u64, a5: u64) -> i64;
    fn fn_2ff38(tab: u64, name: u64) -> i64;
    fn fn_2ffbc(tab: u64) -> i64;
    fn fn_30158(tab: u64) -> i64;
    fn fn_667f0(a: u64, b: u64) -> u64;
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
}

/// 0x411c: Leaves the PROM for a loaded program: runs the three cache clean-ups (0x2ef0, 0x2f80,
/// 0x2ffc) for bits 0, 1 and 2 of `flags`, then jumps to `entry` with `arg` and `zero` in `$a0` and `$a1`, on the stack `stack` unless that
/// is 0. The caller's return address is kept in `$s0` and put back for the jump, so the routine has no frame and never returns. Assembly:
/// the frame-less register use and the stack switch have no Rust form.
#[unsafe(export_name = "rb_fn_0411c")]
#[unsafe(link_section = ".text.fn_0411c")]
#[unsafe(naked)]
pub unsafe extern "C" fn jump_to_program(_entry: u64, _arg: u64, _zero: u64, _flags: u64, _stack: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "move $s3, $a0",
        "move $s4, $a1",
        "move $s5, $a2",
        "move $s6, $a3",
        "move $s7, $a4",
        "move $s0, $ra",
        "andi $a0, $s6, 1",
        "beqz $a0, 1f",
        "nop",
        "jal fn_02ef0",
        "nop",
        "1: andi $a0, $s6, 2",
        "beqz $a0, 2f",
        "nop",
        "jal fn_02f80",
        "nop",
        "2: andi $a0, $s6, 4",
        "beqz $a0, 3f",
        "nop",
        "jal fn_02ffc",
        "nop",
        "3: move $ra, $s0",
        "move $a0, $s4",
        "move $a1, $s5",
        "beqz $s7, 4f",
        "nop",
        "move $sp, $s7",
        "4: jr $s3",
        "nop",
        ".set pop",
    )
}

/// 0x4190: Calls `func(arg)` with the callee-saved registers `$s0` to `$s7`, `$s8` and `$ra` kept in the block at `buf` (ten doublewords) and
/// loaded back from it afterwards, so a program that does not preserve them still lets the caller go on. Assembly: it moves the
/// registers themselves.
#[unsafe(export_name = "rb_fn_04190")]
#[unsafe(link_section = ".text.fn_04190")]
#[unsafe(naked)]
pub unsafe extern "C" fn call_keeping_registers(_buf: u64, _func: u64, _arg: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "sd $s0, 0($a0)",
        "sd $s1, 8($a0)",
        "sd $s2, 16($a0)",
        "sd $s3, 24($a0)",
        "sd $s4, 32($a0)",
        "sd $s5, 40($a0)",
        "sd $s6, 48($a0)",
        "sd $s7, 56($a0)",
        "sd $s8, 64($a0)",
        "sd $ra, 72($a0)",
        "move $s7, $a0",
        "jalr $a1",
        "move $a0, $a2",
        "move $a0, $s7",
        "ld $s0, 0($a0)",
        "ld $s1, 8($a0)",
        "ld $s2, 16($a0)",
        "ld $s3, 24($a0)",
        "ld $s4, 32($a0)",
        "ld $s5, 40($a0)",
        "ld $s6, 48($a0)",
        "ld $s7, 56($a0)",
        "ld $s8, 64($a0)",
        "ld $ra, 72($a0)",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x2fcd0: Enters the program segment `idx` of the table `tab`, passing `arg`. With no `entry` it is the entry address in the segment's
/// +160 (the table's entries are 128 bytes), which must lie in the range its load address at +168 and length at +176 give, else a line is
/// printed and the answer is -1. Reports the address (0x67d4c), then jumps there through 0x411c with both caches' clean-ups (flags 6)
/// and the stack `stack`; gives 0 if that ever returns.
#[unsafe(export_name = "rb_fn_2fcd0")]
#[unsafe(link_section = ".text.fn_2fcd0")]
#[inline(never)]
pub unsafe extern "C" fn enter_segment(tab: u64, idx: u64, entry: u64, arg: u64, stack: u64) -> i64 {
    unsafe {
        // The two arguments wait in stack slots, as in SGI's, so they need no saved registers.
        let mut keep = [arg, stack];
        let k = keep.as_mut_ptr();
        crate::hw::sgi_write(k, arg);
        crate::hw::sgi_write(k.add(1), stack);
        let mut entry = entry;
        if entry == 0 {
            core::hint::cold_path();
            let e = tab + (idx << 7);
            let lo = rd64(e + 168);
            entry = rd64(e + 160);
            if entry < lo || entry >= rd64(e + 176).wrapping_add(lo) {
                fn_680cc(POOL + 24464);
                return -1;
            }
        }
        fn_67d4c(POOL + 24504, entry);
        fn_0411c(entry, crate::hw::sgi_read(k), 0, 6, crate::hw::sgi_read(k.add(1)));
        0
    }
}

/// 0x2ff38: The index of the first of the table's 128-byte entries (from +128, their number a doubleword at +120, read once) whose name
/// equals `name` (0x667f0 gives 0), or -1.
#[unsafe(export_name = "rb_fn_2ff38")]
#[unsafe(link_section = ".text.fn_2ff38")]
#[inline(never)]
pub unsafe extern "C" fn find_entry(tab: u64, name: u64) -> i64 {
    unsafe {
        let n = rd64(tab + 120);
        let mut p = tab + 128;
        let mut i = 0u64;
        while i < n {
            if fn_667f0(p, name) == 0 {
                return i as i64;
            }
            i += 1;
            p += 128;
        }
        -1
    }
}

/// 0x2ffbc: Prints the table's entries (their number is the doubleword at +120; more than six is reported and gives -1): for each its
/// index and name, flags, offset, entry, load address, true length and sum, the compressed length and sum when the flags' low three bits
/// are not 0, and the memory length. Gives 0. The count is read once, not after each entry.
#[unsafe(export_name = "rb_fn_2ffbc")]
#[unsafe(link_section = ".text.fn_2ffbc")]
#[inline(never)]
pub unsafe extern "C" fn dump_table(tab: u64) -> i64 {
    unsafe {
        let n = rd64(tab + 120);
        if n >= 7 {
            fn_680cc(POOL + 24040, n);
            return -1;
        }
        let mut p = tab;
        let mut i = 0;
        while i < n {
            fn_680cc(POOL + 24088, i, p + 128);
            fn_680cc(POOL + 24104, rd64(p + 144));
            fn_680cc(POOL + 24128, rd64(p + 152));
            fn_680cc(POOL + 24152, rd64(p + 160));
            fn_680cc(POOL + 24176, rd64(p + 168));
            fn_680cc(POOL + 24200, rd64(p + 176));
            fn_680cc(POOL + 24224, rd64(p + 192));
            if rd64(p + 144) & 7 != 0 {
                fn_680cc(POOL + 24248, rd64(p + 184));
                fn_680cc(POOL + 24272, rd64(p + 200));
            }
            fn_680cc(POOL + 24296, rd64(p + 208));
            i += 1;
            p += 128;
        }
        0
    }
}

/// 0x30158: 0 when the doubleword at +64 of the segment table's header holds the table's magic number, else prints it (as a name, `%y`)
/// with a line saying so and gives -1.
#[unsafe(export_name = "rb_fn_30158")]
#[unsafe(link_section = ".text.fn_30158")]
#[inline(never)]
pub unsafe extern "C" fn check_table_magic(tab: u64) -> i64 {
    unsafe {
        let magic = rd64(tab + 64);
        if magic != TABLE_MAGIC {
            fn_680cc(POOL + 24008, magic);
            return -1;
        }
        0
    }
}

/// 0x58c34: Loads the segment `name` of the base I/O PROM's table (in the flash, at +600 of the record the global pointer table's -28880
/// slot holds). A bad magic (0x30158) or an unknown name (0x2ff38) is reported and gives -1; with no name the table is dumped (0x2ffbc)
/// and the answer is 0. The segment's entry and load addresses are rebuilt in the local node's window from the low 33 or 28 bits, by the
/// range the load address falls in, and the segment is copied or uncompressed there (0x2fd9c; a failure gives -1). With bit 1 of `flags`
/// set it only reports where it would jump and gives 0; otherwise it cleans the secondary cache (0x3084) and enters the segment (0x2fcd0)
/// with `arg`, and gives -1 whether or not that returns.
#[unsafe(export_name = "rb_fn_58c34")]
#[unsafe(link_section = ".text.fn_58c34")]
#[inline(never)]
pub unsafe extern "C" fn load_segment(name: u64, flags: u64, arg: u64) -> i64 {
    unsafe {
        #[cfg(feature = "os-type")]
        if name != 0 {
            crate::ostype::check_entry();
        }
        // the base I/O monitor is big-endian code: a little-endian start enters the ARC layer instead, and stays here if it refuses
        #[cfg(all(feature = "nt-handover", target_endian = "little"))]
        if name != 0 {
            crate::handover::enter_layer();
            return -1;
        }
        let node = fn_6b5d0();
        let tab = g!(-28880) + 600;
        if fn_30158(tab) < 0 {
            fn_680cc(g!(-28872) + 2072);
            return -1;
        }
        if name == 0 {
            fn_2ffbc(tab);
            return 0;
        }
        let idx = fn_2ff38(tab, name);
        if idx < 0 {
            fn_680cc(g!(-28872) + 2104, name);
            return -1;
        }
        let e = g!(-28880) + ((idx as u64) << 7);
        let load = rd64(e + 768);
        let src = rd64(e + 752).wrapping_add(g!(-28880)).wrapping_add(600);
        let window = ((node as u16 as i16 as i64) << 33) as u64;
        let cached_start = load >= 0xA800_0000_0000_0000 && load < g!(-31936);
        let in_second = || {
            let bits = load & g!(-31928);
            bits >= 0x9000_0000_0000_0000 && bits < g!(-31920)
        };
        let mask = if cached_start || in_second() { 0x1_FFFF_FFFF } else { 0x0FFF_FFFF };
        let entry = (mask & rd64(e + 760)) | window | 0xA800_0000_0000_0000;
        let dst = window | (mask & load) | 0xA800_0000_0000_0000;
        let strings = g!(-28872);
        let what = if fn_667f0(name, strings + 2128) == 0 { strings + 2136 } else { name };
        let how = if rd64(e + 744) & 7 == 0 { strings + 2184 } else { strings + 2168 };
        fn_67d4c(strings + 2152, how, what);
        if fn_2fd9c(tab, idx as u64, src, dst, window | g!(-31912), 0xF_FF00) < 0 {
            fn_680cc(strings + 2192);
            return -1;
        }
        if flags & 2 != 0 {
            fn_680cc(strings + 2216, entry);
            return 0;
        }
        fn_03084();
        if fn_2fcd0(tab, idx as u64, entry, arg, 0) < 0 {
            fn_680cc(strings + 2248);
        }
        -1
    }
}
