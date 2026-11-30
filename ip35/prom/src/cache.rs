//! The cache subsystem (see subsystems.tsv): primary and secondary cache line reads and the monitor's cache printers.
//! Scenarios are in tools/promdiff/scenarios_ip35_cache1.py and scenarios_ip35_cache_h1.py.
//!
//! Calls through the global pointer table stay indirect, as SGI's: its slots hold flash-window addresses, which a direct
//! call need not reach.

use core::arch::asm;

use crate::cache_op;
use crate::hw::{rd32, rd64, rd8, wr32, wr64, wr8};

/// The cached-coherent window (attribute 5) of physical memory, the base the cache routines address a line from.
const XKPHYS_CCA5: u64 = 0xa800_0000_0000_0000;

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

/// The formatted print routine (0x680cc) as the table holds it.
type Print = unsafe extern "C" fn(u64, ...) -> u64;

/// The address of a word of the string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;

/// `mfc0 reg` as the 32-bit value the register holds; typed `u32` so a widening costs the shifts it needs and no mask.
macro_rules! rd_cp0 {
    ($reg:literal) => {{
        let v: u32;
        unsafe { asm!(concat!("mfc0 {v}, $", $reg), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
}

/// CP0 28 (low word, zero-extended) and CP0 29 (high word), read in SGI's order.
#[inline(always)]
fn tag_word() -> u64 {
    let lo = rd_cp0!("28") as u64;
    (rd_cp0!("29") as u64) << 32 | lo
}

unsafe extern "C" {
    fn fn_027cc(n: u64) -> u64;
    fn fn_02ef0();
    fn fn_03a14(v: u64);
    fn fn_04318(index: u64, out: u64);
    fn fn_03a20() -> u64;
    fn fn_37c5c(v: u64) -> u64;
    fn fn_056f0(top: u64);
    fn fn_64198(dst: u64, len: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
}

/// 0x4318: Index Load Tag and then Index Load Data of the 16 words of the instruction cache line at `index`: the
/// tag (CP0 28 low, CP0 29 high) goes to `out`, each word's pair of registers to the 16 doublewords from `out + 8`, and
/// the ECC byte (CP0 26) of each to the 16 bytes from `out + 136`.
#[unsafe(export_name = "rb_fn_04318")]
#[unsafe(link_section = ".text.fn_04318")]
#[inline(never)]
pub unsafe extern "C" fn read_icache_line(index: u64, out: u64) {
    unsafe {
        cache_op!("0x4", index);
        let tag = tag_word();
        wr64(out, tag);
        let end = index.wrapping_add(64) as i64;
        let (mut at, mut data, mut ecc) = (index as i64, out + 8, out + 136);
        loop {
            cache_op!("0x18", at);
            let word = tag_word();
            wr64(data, word);
            wr8(ecc, rd_cp0!("26") as u8);
            // The barriers order the pointer steps after the stores, as SGI's, so one fills the branch's delay slot.
            asm!("/* {0} */", inout(reg) data, options(pure, nomem, nostack));
            data += 8;
            at += 4;
            asm!("/* {0} */", inout(reg) ecc, options(pure, nomem, nostack));
            ecc += 1;
            if at >= end {
                break;
            }
        }
    }
}

/// 0x35f68: Loads the secondary cache tag at `index` into the record `rec` (0x3424 stores it at +16), then stores `index`
/// at +0 and `expected` at +8. Gives 0 when the tag is `expected`, else reports the record (0x36474) and gives 1.
#[unsafe(export_name = "rb_fn_35f68")]
#[unsafe(link_section = ".text.fn_35f68")]
#[inline(never)]
pub unsafe extern "C" fn check_scache_tag(index: u64, expected: u64, rec: u64) -> u64 {
    unsafe {
        gp_call!(-31440, (u64, u64) -> u64, index, rec);
        let tag = rd64(rec + 16);
        wr64(rec + 8, expected);
        wr64(rec, index);
        if tag != expected {
            gp_call!(-31432, (u64), rec);
            return 1;
        }
        0
    }
}

/// 0x37c0c: Pops the line index from the monitor stack `dev` (0x3d28c), sign-extended from 32 bits, and prints the
/// secondary cache line there with its data (0x37d8c) for way 0, then way 1. Overflow code: the Rust is 4 bytes over SGI's.
#[unsafe(export_name = "rb_fn_37c0c")]
#[unsafe(link_section = ".text.ovf.fn_37c0c")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_both_ways(dev: u64) -> u64 {
    unsafe {
        let index = gp_call!(-31280, (u64) -> u64, dev) as i32 as i64 as u64;
        gp_call!(-31168, (u64, u64, u64) -> u64, index, 0, 1);
        gp_call!(-31168, (u64, u64, u64) -> u64, index, 1, 1)
    }
}

/// 0x37c5c: The number of set bits of `v`, by clearing the lowest one each time round.
#[unsafe(export_name = "rb_fn_37c5c")]
#[unsafe(link_section = ".text.fn_37c5c")]
#[inline(never)]
pub unsafe extern "C" fn count_set_bits(mut v: u64) -> u64 {
    if v == 0 {
        return 0;
    }
    let mut n = 0;
    loop {
        v &= v - 1;
        n += 1;
        // Keeps the compiler from turning the loop into its own population count.
        unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack)) };
        if v == 0 {
            return n;
        }
    }
}

/// 0x37c80: Pops the line index from the monitor stack `dev` (0x3d28c) and prints both ways of the instruction cache line
/// there: each way's address and number, then its tag and LRU state, from a line read by 0x4318 into a cleared buffer.
#[unsafe(export_name = "rb_fn_37c80")]
#[unsafe(link_section = ".text.fn_37c80")]
#[inline(never)]
pub unsafe extern "C" fn print_icache_way(dev: u64) {
    unsafe {
        let index = gp_call!(-31280, (u64) -> u64, dev) & 0xFF_FFFF_FFFF;
        let mut buf = core::mem::MaybeUninit::<[u64; 19]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        for way in 0..2u64 {
            let addr = XKPHYS_CCA5 | (way | index);
            let print: Print = core::mem::transmute(g!(-31392));
            print(g!(-31400) + 4280, addr, way);
            gp_call!(-31160, (u64, u64), buf, 152);
            gp_call!(-31152, (u64, u64), addr, buf);
            gp_call!(-31144, (u64), buf);
        }
    }
}

/// 0x37d8c: Reads the secondary cache line at `addr` rounded down to 128 bytes plus `off` (0x32ac) and prints its tag
/// with 0x37ffc, with the line's 128 data bytes when `with_data` is not zero. Gives what the printer gives.
#[unsafe(export_name = "rb_fn_37d8c")]
#[unsafe(link_section = ".text.fn_37d8c")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_line(addr: u64, off: u64, with_data: u64) -> u64 {
    unsafe {
        let mut line = core::mem::MaybeUninit::<[u64; 16]>::uninit();
        let line = if with_data != 0 { line.as_mut_ptr() as u64 } else { 0 };
        let mut tag = crate::c64!(0u64);
        gp_call!(-31128, (u64, u64, u64, u64), off.wrapping_add((addr | XKPHYS_CCA5) & !127), &mut tag as *mut u64 as u64, 0, line);
        gp_call!(-31120, (u64, u64) -> u64, crate::c64!(tag), line)
    }
}

/// 0xdae4: The monitor command that prints the instruction cache's start-up values as assembler lines to paste into the
/// PROM's start-up source: refuses unless the word `*(dev + 8)` points at is 1 ("run uncached"). Else prints a heading, then
/// for each of 8 lines from the address 0x27cc(1) gives (read by 0x4318 into a cleared buffer) the line's address, its tag
/// as two words, and its 16 words as two halves, the parity of the whole word (0x37c5c) and the address, then a closing line.
#[unsafe(export_name = "rb_fn_0dae4")]
#[unsafe(link_section = ".text.fn_0dae4")]
#[inline(never)]
pub unsafe extern "C" fn print_icache_init_sequence(dev: u64) {
    unsafe {
        if rd32(rd64(dev + 8)) != 1 {
            fn_680cc(POOL + 13608);
            return;
        }
        fn_02ef0();
        let start = fn_027cc(1);
        for heading in [13648, 13704, 13760, 13832] {
            fn_680cc(POOL + heading);
        }
        let mut buf = core::mem::MaybeUninit::<[u64; 19]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        let mut addr = start & !63;
        let mut line = (start & 0xFF_FFFF_FFC0) | XKPHYS_CCA5;
        let end = line + 512;
        loop {
            fn_64198(buf, 152);
            fn_04318(line, buf);
            fn_680cc(POOL + 13840, line);
            let tag = rd64(buf);
            fn_680cc(POOL + 13880, tag >> 32, tag & 0xFFFF_FFFF, tag);
            let mut word = buf;
            let mut at = addr;
            while word != buf + 128 {
                let w = rd64(word + 8);
                let parity = fn_37c5c(w) & 1;
                fn_680cc(POOL + 13928, w >> 32, w & 0xFFFF_FFFF, parity, w, at);
                word += 8;
                at += 4;
            }
            addr += 64;
            line += 64;
            if line == end {
                break;
            }
        }
        fn_680cc(POOL + 13992);
    }
}

/// 0x14ac8: Sets bit 18 of the word 0x3a20 gives (0x3a14) and goes on to 0x56f0 with the stack top `top`. With none, the top is the
/// local node's window (node number from 0x6b5d0, cached) or'd with 0x3fff000, less the register at 0x9200000001000020 shifted up 16.
#[unsafe(export_name = "rb_fn_14ac8")]
#[unsafe(link_section = ".text.fn_14ac8")]
#[inline(never)]
pub unsafe extern "C" fn start_on_stack_top(top: u64) {
    unsafe {
        let mut top = top;
        if top == 0 {
            let node = fn_6b5d0();
            top = (node << 33).wrapping_add(XKPHYS_CCA5) | 0x03FF_F000;
            top = top.wrapping_sub(rd64(0x9200_0000_0100_0020) << 16);
        }
        fn_03a14(fn_03a20() | 0x40000);
        fn_056f0(top);
    }
}

/// 0x4e80: Sets bit 3 of `$v0` (the status word the cache-line walk at 0x4980 keeps in `$f6`), stores it back to `$f6`
/// and returns. Not called: the walk jumps here out of the instruction cache with its status word in `$v0`, so it stays
/// assembly (`dmtc1` has no Rust form).
#[unsafe(export_name = "rb_fn_04e80")]
#[unsafe(link_section = ".text.fn_04e80")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_walk_status_bit() {
    core::arch::naked_asm!(
        ".set noreorder",
        "ori $v0, $v0, 8",
        "jr $ra",
        "dmtc1 $v0, $f6",
    )
}

/// The word of the string pool at `off` from the second base the global pointer table holds (slot -31376).
macro_rules! pb {
    ($off:expr) => {
        g!(-31376) + $off
    };
}

/// `lwu`: the unsigned word at `$base + $off`, as one instruction (the compiler's load is a `lw` and two shifts).
macro_rules! lwu {
    ($base:expr, $off:literal) => {{
        let v: u64;
        #[cfg(target_endian = "big")]
        asm!("lwu {v}, {o}({a})", v = out(reg) v, a = in(reg) $base, o = const $off, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lwu_at(($base).wrapping_add($off as u64));
        }
        v
    }};
}

/// The address of `$buf` as a value the compiler cannot reuse, so each call forms it from the stack pointer again.
macro_rules! fresh {
    ($buf:ident) => {{
        let mut p = $buf.as_mut_ptr() as u64;
        asm!("/* {0} */", inout(reg) p, options(nomem, nostack));
        p
    }};
}

/// `say!` with the format at `$fmt` in the first pool, whose base is read from the table once.
macro_rules! say_a {
    ($fmt:expr $(, $a:expr)*) => {{
        let a = g!(-31400);
        say!(a + $fmt $(, $a)*)
    }};
}

/// The formatted print routine, called as the global pointer table holds it.
macro_rules! say {
    ($($a:expr),+) => {{
        let print: Print = core::mem::transmute(g!(-31392));
        print($($a),+)
    }};
}

/// 0x36474: Reports a secondary cache tag failure in the record `rec` (index at +0, expected tag at +8, received tag at +16,
/// subtest number at +24): the module and CPU, the subtest name, the address and way, both tags and their difference as two
/// words each, each broken into its fields, then the bits of the difference named as check bits or tag bits.
#[unsafe(export_name = "rb_fn_36474")]
#[unsafe(link_section = ".text.fn_36474")]
#[inline(never)]
pub unsafe extern "C" fn report_scache_tag_failure(rec: u64) {
    unsafe {
        // The three tag rows are unrolled; a loop over an array costs a call per element.
        let cpu = gp_call!(-31424, () -> u64,);
        let index = rd64(rec).wrapping_add(XKPHYS_CCA5);
        let got = rd64(rec + 16);
        let want = rd64(rec + 8);
        let module = ((rd64(g!(-32488)) >> 43) << 48) as i64 >> 48;
        let syndrome = want ^ got;
        say_a!(18492);
        say_a!(25120, module, cpu);
        let a = g!(-31400);
        say!(a + 25168, a + 25184, rd64(g!(-31384) + 0xb5cb8 + (((rd32(rec + 24) as i32 as i64) << 3) as u64)));
        let a = g!(-31400);
        say!(a + 25200, a + 25240, index, index & 1);
        say!(pb!(1092));
        let a = g!(-31400);
        say!(a + 25248, a + 25264);
        let a = g!(-31400);
        say!(a + 25280, pb!(11232), a + 25312, a + 25320);
        macro_rules! words {
            ($label:expr, $v:expr) => {{
                let a = g!(-31400);
                say!(a + 25328, a + $label, $v >> 32, $v & 0xFFFF_FFFF)
            }};
        }
        words!(25360, want);
        words!(25376, got);
        words!(25392, syndrome);
        say!(pb!(1092));
        let a = g!(-31400);
        say!(a + 25248, a + 25408);
        let a = g!(-31400);
        say!(a + 25424, pb!(11232), a + 25472, a + 25480, a + 25488, pb!(10160));
        macro_rules! fields {
            ($label:expr, $v:expr) => {{
                let a = g!(-31400);
                say!(a + 25496, a + $label, ($v >> 14) & 0x3F_FFFF, ($v >> 10) & 3, ($v >> 7) & 3, $v & 0x7F)
            }};
        }
        fields!(25360, want);
        fields!(25376, got);
        fields!(25392, syndrome);
        say!(pb!(1092));
        let a = g!(-31400);
        say!(a + 25248, a + 25552);
        let mut bit = 0u64;
        while bit < 64 {
            if syndrome >> bit & 1 != 0 {
                let a = g!(-31400);
                match bit {
                    0..=6 => say!(a + 25568, bit),
                    7 | 8 => say!(a + 25592, bit - 5),
                    10 | 11 | 14..=35 => say!(a + 25592, bit - 10),
                    _ => 0,
                };
            }
            bit += 1;
        }
        say_a!(18492);
    }
}

/// 0x37e58: Pops a line index from the monitor stack `dev` and prints the tag of both ways of the instruction cache line
/// there: the address and way, then the tag as two words and whole.
#[unsafe(export_name = "rb_fn_37e58")]
#[unsafe(link_section = ".text.fn_37e58")]
#[inline(never)]
pub unsafe extern "C" fn print_icache_tag_and_line(dev: u64) {
    unsafe {
        let index = gp_call!(-31280, (u64) -> u64, dev) & 0xFF_FFFF_FFFF;
        let mut buf = core::mem::MaybeUninit::<[u64; 17]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        for way in 0..2u64 {
            let addr = (way | index) | XKPHYS_CCA5;
            say!(g!(-31400) + 4280, addr, way);
            gp_call!(-31152, (u64, u64), addr, buf);
            let tag = rd64(buf);
            say!(g!(-31400) + 4304, tag >> 32, tag & 0xFFFF_FFFF, tag);
        }
    }
}

/// 0x37f30: Reads the primary data cache line at `addr` rounded down to 32 bytes plus `off` (0x3260) and prints its tag
/// fields with 0x38318, with the line's 32 data bytes when `with_data` is not zero. Gives 0.
#[unsafe(export_name = "rb_fn_37f30")]
#[unsafe(link_section = ".text.fn_37f30")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_line(addr: u64, off: u64, with_data: u64) -> u64 {
    unsafe {
        let mut line = core::mem::MaybeUninit::<[u64; 4]>::uninit();
        let line = if with_data != 0 { line.as_mut_ptr() as u64 } else { 0 };
        let tag = gp_call!(-31112, (u64, u64) -> u64, off.wrapping_add((addr | XKPHYS_CCA5) & !31), line);
        gp_call!(-31104, (u64, u64, u64), tag, line, 32);
        0
    }
}

/// 0x37ffc: With a `line`, prints its 128 bytes as eight lines of four words. Without, prints the secondary cache tag `tag` as
/// its address bits, state with its name, virtual index, ECC and MRU bit.
#[unsafe(export_name = "rb_fn_37ffc")]
#[unsafe(link_section = ".text.fn_37ffc")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_tag_state(tag: u64, line: u64) {
    unsafe {
        if line == 0 {
            let state = (tag >> 10) & 3;
            let name = rd64(g!(-31384) + 0xa18a8 + (state << 3));
            say!(pb!(11840), tag & g!(-32328), state, name, (tag >> 7) & 3, tag & 0x7F, (tag >> 63));
            return;
        }
        for i in 0..8 {
            let at = line + i * 16;
            say!(pb!(11816), lwu!(at, 0), lwu!(at, 4), lwu!(at, 8), lwu!(at, 12));
        }
    }
}

/// 0x3812c: Prints the instruction cache record `rec` (0x4318's layout): its tag as address, LRU bit and parity, then the 16
/// words (low 36 bits) each with its ECC byte, "OK" when that equals the parity of the word (0x37c5c) else "BAD", two to a line.
#[unsafe(export_name = "rb_fn_3812c")]
#[unsafe(link_section = ".text.fn_3812c")]
#[inline(never)]
pub unsafe extern "C" fn print_cache_tag_lru(rec: u64) {
    unsafe {
        let tag = rd64(rec);
        let valid = if tag & 0x40 != 0 { pb!(11936) } else { pb!(11944) };
        say!(pb!(11896), tag, (tag >> 3) & 1, valid, (tag >> 2) & 1);
        for i in 0..16u64 {
            let word = rd64(rec + 8 + i * 8) & 0xF_FFFF_FFFF;
            let ecc = rd8(rec + 136 + i) as u64;
            let parity = gp_call!(-31088, (u64) -> u64, word) & 1;
            let verdict = if ecc == parity { pb!(11976) } else { pb!(11980) };
            let end = if i & 1 != 0 { pb!(1092) } else { pb!(11984) };
            say!(pb!(11952), word, ecc, verdict, end);
        }
    }
}

/// 0x38278: Pops a line index from the monitor stack `dev` and prints both ways of the instruction cache line at it (address
/// 64 bytes to the index), each with its tag and, through 0x3812c, its words, from a line read by 0x4318 into a cleared buffer.
#[unsafe(export_name = "rb_fn_38278")]
#[unsafe(link_section = ".text.fn_38278")]
#[inline(never)]
pub unsafe extern "C" fn print_icache_line(dev: u64) {
    unsafe {
        let mut at = (gp_call!(-31280, (u64) -> u64, dev) << 6).wrapping_add(XKPHYS_CCA5);
        let mut buf = core::mem::MaybeUninit::<[u64; 19]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        // The address is even, so its low bit is the way: 0, then 1, then even again.
        loop {
            say_a!(4280, at, at & 1);
            gp_call!(-31160, (u64, u64), buf, 152);
            gp_call!(-31152, (u64, u64), at, buf);
            gp_call!(-31144, (u64), buf);
            at += 1;
            if at & 1 == 0 {
                break;
            }
        }
    }
}

/// 0x38318: Prints the primary data cache tag `tag`: its address bits, the two state fields with their names, then the sp, scw
/// and LRU bits; then the `len` bytes of `line` (when not null), four words to a line.
#[unsafe(export_name = "rb_fn_38318")]
#[unsafe(link_section = ".text.fn_38318")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_tag_fields(tag: u64, mut line: u64, mut len: u64) {
    unsafe {
        let s = (tag >> 6) & 3;
        let sm = tag >> 61;
        let mut table = g!(-31384) + 0xa0000;
        // Keeps the table offsets as the loads' own, as SGI's.
        asm!("/* {0} */", inout(reg) table, options(pure, nomem, nostack));
        say!(pb!(11760), tag & g!(-32320), s, rd64((table + (s << 3)) + 6280), sm, rd64((table + (sm << 3)) + 6224));
        say!(pb!(11792), (tag >> 2) & 1, (tag & 2 != 0) as u64, (tag & 8 != 0) as u64);
        while len != 0 && line != 0 {
            say!(pb!(11816), lwu!(line, 0), lwu!(line, 4), lwu!(line, 8), lwu!(line, 12));
            len -= 16;
            line += 16;
            // Keeps the compiler from turning the pointer test into a count of steps.
            asm!("/* {0} */", inout(reg) line, options(pure, nomem, nostack));
        }
    }
}

/// 0x38464: Prints the secondary cache tag of way `way` of the line `set` (128 bytes to the index) with 0x37ffc, and when
/// `with_data` is not zero, then the line's 128 bytes. The line is read by 0x32ac.
#[unsafe(export_name = "rb_fn_38464")]
#[unsafe(link_section = ".text.fn_38464")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_set_way(set: u64, way: u64, with_data: u64) {
    unsafe {
        let mut line = core::mem::MaybeUninit::<[u64; 16]>::uninit();
        let line = if with_data != 0 { line.as_mut_ptr() as u64 } else { 0 };
        let mut tag = crate::c64!(0u64);
        gp_call!(-31128, (u64, u64, u64, u64), way.wrapping_add((((set as u32) << 7) as i32 as i64 as u64).wrapping_add(XKPHYS_CCA5)), &mut tag as *mut u64 as u64, 0, line);
        gp_call!(-31120, (u64, u64), crate::c64!(tag), line);
    }
}

/// 0x384dc: Prints both ways of every line of the secondary cache (its size, 0x2af0, over 128 bytes, over two ways), by
/// 0x38464 with `with_data`.
#[unsafe(export_name = "rb_fn_384dc")]
#[unsafe(link_section = ".text.fn_384dc")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_all_sets(with_data: u64) {
    unsafe {
        let mut sets = (gp_call!(-31360, () -> u64,) as i32 / 256) as i64;
        // Keeps the compiler from rewriting the loop's trip count.
        asm!("/* {0} */", inout(reg) sets, options(pure, nomem, nostack));
        let mut set = 0i64;
        while set < sets {
            gp_call!(-31096, (u64, u64, u64), set as u64, 0, with_data);
            gp_call!(-31096, (u64, u64, u64), set as u64, 1, with_data);
            set += 1;
        }
    }
}

/// 0x385d0: Pops a line index from the monitor stack `dev` and prints both ways of the instruction cache line at it (address
/// 64 bytes to the index), each with its tag as two words and whole.
#[unsafe(export_name = "rb_fn_385d0")]
#[unsafe(link_section = ".text.fn_385d0")]
#[inline(never)]
pub unsafe extern "C" fn print_icache_tag_pair(dev: u64) {
    unsafe {
        let mut at = (gp_call!(-31280, (u64) -> u64, dev) << 6).wrapping_add(XKPHYS_CCA5);
        let mut buf = core::mem::MaybeUninit::<[u64; 17]>::uninit();
        let buf = buf.as_mut_ptr() as u64;
        for way in 0..2u64 {
            say!(g!(-31400) + 4280, at, way);
            gp_call!(-31152, (u64, u64), at, buf);
            let tag = rd64(buf);
            say!(g!(-31400) + 4304, tag >> 32, tag & 0xFFFF_FFFF, tag);
            at += 1;
        }
    }
}

/// 0x3868c: Prints the primary data cache line at `index` (32 bytes to the index) from `base`, by 0x37f30's steps: 0x3260 reads
/// it, 0x38318 prints its tag fields and, when `with_data` is not zero, its 32 bytes. Gives 1 when the index (a signed 64-bit compare) is past the cache
/// (size from 0x2b34), else 0.
#[unsafe(export_name = "rb_fn_3868c")]
#[unsafe(link_section = ".text.fn_3868c")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_line_by_index(index: u64, base: u64, with_data: u64) -> u64 {
    unsafe {
        let lines = (gp_call!(-31232, () -> u64,) as i32 / 32) as i64;
        if (index as i64) >= lines {
            return 1;
        }
        let mut line = core::mem::MaybeUninit::<[u64; 4]>::uninit();
        let line = if with_data != 0 { line.as_mut_ptr() as u64 } else { 0 };
        let tag = gp_call!(-31112, (u64, u64) -> u64, base.wrapping_add(index << 5).wrapping_add(XKPHYS_CCA5), line);
        gp_call!(-31104, (u64, u64, u64), tag, line, 32);
        0
    }
}

/// 0x38a08: The monitor command that flushes by index. With `argc` zero, clears the TLB (0x5c20). Else prints that this is not
/// implemented and pops (and drops) one value from the monitor stack `dev`.
#[unsafe(export_name = "rb_fn_38a08")]
#[unsafe(link_section = ".text.fn_38a08")]
#[inline(never)]
pub unsafe extern "C" fn flush_by_index(dev: u64, argc: u64) {
    unsafe {
        let mut keep = dev;
        core::ptr::write_volatile(&mut keep, dev);
        if argc == 0 {
            return gp_call!(-31024, (),);
        }
        say_a!(4248);
        gp_call!(-31280, (u64) -> u64, core::ptr::read_volatile(&keep));
    }
}


/// 0x38744: Prints every set of the primary data cache with `with_data`: both ways of each (0x3868c), as many sets as
/// the cache size (0x2b34) holds in 32-byte lines, over two ways.
#[unsafe(export_name = "rb_fn_38744")]
#[unsafe(link_section = ".text.fn_38744")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_all_sets(with_data: u64) {
    unsafe {
        let sets = (gp_call!(-31232, () -> u64,) as i32 / 32 / 2) as i64;
        let mut set = 0i64;
        while set < sets {
            gp_call!(-31080, (u64, u64, u64), set as u64, 0, with_data);
            gp_call!(-31080, (u64, u64, u64), set as u64, 1, with_data);
            set += 1;
        }
    }
}


/// 0x35fd4: Reports a secondary cache data failure in the record `rec`: module, CPU, subtest and failing parts, address and way,
/// three rows of words (index bit 3 picks the half) and the failing bits of each difference. Also notes the CPU type in the status block.
#[unsafe(export_name = "rb_fn_35fd4")]
#[unsafe(link_section = ".text.fn_35fd4")]
#[inline(never)]
pub unsafe extern "C" fn report_scache_data_failure(rec: u64) {
    unsafe {
        let cpu = gp_call!(-31424, () -> u64,);
        let status = rd64(g!(-32624)) & 0xF000;
        if status == 0x8000 {
            wr32(g!(-31416) + 30068, 1);
        } else if status == 0x4000 {
            wr32(g!(-31416) + 30064, 1);
        } else {
            let id = gp_call!(-31408, () -> u64,);
            let old = rd32(g!(-31416) + 30056);
            wr32(g!(-31416) + 30056, if (id & 0xFFF0) ^ 0xE30 == 0 { 1 } else { old });
            let rev = gp_call!(-31408, () -> u64,) as i32 >> 8;
            let old = rd32(g!(-31416) + 30060);
            wr32(g!(-31416) + 30060, if rev ^ 0xF == 0 { 1 } else { old });
        }
        let (index, want_lo, want_chk) = (rd64(rec), rd64(rec + 8), rd64(rec + 16));
        let (got_lo, got_chk, got_hi) = (rd64(rec + 24), rd64(rec + 32), rd64(rec + 40));
        let flags = rd32(rec + 52) as u64;
        let head = g!(-31400) + 18492;
        let module = ((rd64(g!(-32488)) >> 43) << 48) as i64 >> 48;
        say!(head);
        say_a!(25696, module, cpu);
        let a = g!(-31400);
        say!(a + 25168, a + 25184, rd64(g!(-31384) + 0xb5cb8 + (((rd32(rec + 48) as i32 as i64) << 3) as u64)));
        let a = g!(-31400);
        if flags & 1 != 0 {
            say!(a + 25168, a + 25752, a + 25760);
        }
        let a = g!(-31400);
        if flags & 2 != 0 {
            say!(a + 25168, a + 25752, a + 25776);
        }
        let a = g!(-31400);
        if flags & 4 != 0 {
            say!(a + 25168, a + 25752, a + 25808);
        }
        say_a!(25200, g!(-31400) + 25240, index, index & 1);
        say!(pb!(1092));
        say_a!(25824, pb!(11232));
        let high = index & 8 != 0;
        let (a, b) = if high { (0, want_lo) } else { (want_lo, 0) };
        let a_ = g!(-31400);
        say!(a_ + 25880, a_ + 25360, index & 0x70, a, b, want_chk);
        let (a, b) = if high { (got_hi, got_lo) } else { (got_lo, got_hi) };
        say!(a_ + 25880, a_ + 25376, index & 0x70, a, b, got_chk);
        let diff = want_lo ^ got_lo;
        let (a, b) = if high { (got_hi, diff) } else { (diff, got_hi) };
        say!(a_ + 25880, a_ + 25392, index & 0x70, a, b, want_chk ^ got_chk);
        say!(pb!(1092));
        let a = g!(-31400);
        say!(a + 25248, a + 25552);
        let mut bit = 0u64;
        while bit < 64 {
            if diff >> bit & 1 != 0 {
                let n = if high { bit } else { bit + 64 };
                say!(a + 25936, n);
                gp_call!(-31368, (u64, u64), n, cpu);
            }
            bit += 1;
        }
        if flags & 2 != 0 {
            let mut bit = 0u64;
            while bit < 64 {
                if got_hi >> bit & 1 != 0 {
                    let n = if high { bit + 64 } else { bit };
                    say!(a + 25936, n);
                    gp_call!(-31368, (u64, u64), n, cpu);
                }
                bit += 1;
            }
        }
        if flags & 4 != 0 {
            let chk = want_chk ^ got_chk;
            let mut bit = 0u64;
            while bit < 11 {
                if chk >> bit & 1 != 0 {
                    say!(a + 25960, bit);
                    gp_call!(-31368, (u64, u64), 128 + bit, cpu);
                }
                bit += 1;
            }
        }
        say!(head);
    }
}

/// 0x56f0: Clears the three cache tag sets, makes the 2048 bytes below `top` the stack, calls 0x68f48 and enters 0x43d70. Does not return.
/// Assembly: it moves `$sp`, so a compiled frame would be left on the old stack.
#[unsafe(export_name = "rb_fn_056f0")]
#[unsafe(link_section = ".text.fn_056f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn switch_stack_and_continue(top: u64) -> ! {
    core::arch::naked_asm!(
        ".set noreorder",
        ".set noat",
        "jal fn_02ef0",
        "daddiu $s6, $a0, -2048",
        "jal fn_02f80",
        "nop",
        "jal fn_02ffc",
        "nop",
        "move $sp, $s6",
        "jal fn_03ac8",
        "move $a0, $s6",
        "lui $a1, 0x9200",
        "li $at, 0xff",
        "dsll $a1, $a1, 16",
        "ori $a1, $a1, 0x160",
        "dsll32 $at, $at, 0",
        "dsll $a1, $a1, 16",
        "ld $a1, 0($a1)",
        "and $a1, $a1, $at",
        "jal fn_68f48",
        "dsrl32 $a1, $a1, 0",
        "lui $a2, 0xc000",
        "li $a0, 0",
        "daddiu $a2, $a2, 0",
        "li $a1, 0xfd",
        "dsll $a2, $a2, 16",
        "daddiu $a2, $a2, 8137",
        "dsll $a2, $a2, 16",
        "daddiu $a2, $a2, -23864",
        "jal fn_43d70",
        "li $a3, 0",
    )
}

/// 0x5010: The reset handler's cache set-up: writes progress codes 0xa, 0xb and 0x2a to the per-processor table while clearing
/// the cache tags, then makes 0xa800000000104000 the stack and calls 0x68f48. Assembly: returns with `$sp` moved, `$ra` kept in `$s6`.
#[unsafe(export_name = "rb_fn_05010")]
#[unsafe(link_section = ".text.fn_05010")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_up_cached_stack() {
    core::arch::naked_asm!(
        ".set noreorder",
        ".set noat",
        "move $s6, $ra",
        "jal fn_05c54",
        "nop",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x20",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x1000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0xc0",
        "b 2f",
        "dsll $k1, $k1, 3",
        "2:",
        "daddu $k0, $k0, $k1",
        "li $k1, 0xa",
        "sd $k1, 0($k0)",
        "jal fn_02ef0",
        "nop",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x20",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x1000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0xc0",
        "b 2f",
        "dsll $k1, $k1, 3",
        "2:",
        "daddu $k0, $k0, $k1",
        "li $k1, 0xb",
        "sd $k1, 0($k0)",
        "jal fn_02f80",
        "nop",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x20",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0x1000",
        "dsll $k0, $k0, 16",
        "ori $k0, $k0, 0xc0",
        "b 2f",
        "dsll $k1, $k1, 3",
        "2:",
        "daddu $k0, $k0, $k1",
        "li $k1, 0x2a",
        "sd $k1, 0($k0)",
        "dmfc1 $v0, $f6",
        "lui $a0, 0xa800",
        "li $at, -17",
        "dsll $a0, $a0, 16",
        "li $a2, 0x8000",
        "lui $a1, 0x10",
        "and $v0, $v0, $at",
        "ori $a0, $a0, 0x10",
        "dmtc1 $v0, $f6",
        "jal fn_030e8",
        "dsll $a0, $a0, 16",
        "dmfc1 $v0, $f0",
        "lui $sp, 0xa800",
        "lui $a0, 0xa800",
        "ori $v0, $v0, 2",
        "lui $at, 0xfffb",
        "dsll $sp, $sp, 16",
        "ori $at, $at, 0xffff",
        "dsll $a0, $a0, 16",
        "ori $sp, $sp, 0x10",
        "ori $a0, $a0, 0x10",
        "dsll $sp, $sp, 16",
        "and $v0, $v0, $at",
        "dsll $a0, $a0, 16",
        "dmtc1 $v0, $f0",
        "ori $sp, $sp, 0x4000",
        "jal fn_03ac8",
        "ori $a0, $a0, 0x4000",
        "lui $a1, 0x9200",
        "li $at, 255",
        "dsll $a1, $a1, 16",
        "ori $a1, $a1, 0x160",
        "dsll32 $at, $at, 0",
        "dsll $a1, $a1, 16",
        "ld $a1, 0($a1)",
        "and $a1, $a1, $at",
        "jal fn_68f48",
        "dsrl32 $a1, $a1, 0",
        "jr $s6",
        "nop",
    )
}

/// 0x3856c: Monitor command that prints the secondary cache. With `flag`, pops a line index from `dev` (0x3d28c) and prints both
/// ways of that line, tags only (0x38464); without, prints every set with its data (0x384dc).
/// Overflow code: 4 bytes over SGI's, whose delay slots hold the work the compiler leaves as nops.
#[unsafe(export_name = "rb_fn_3856c")]
#[unsafe(link_section = ".text.ovf.fn_3856c")]
#[inline(never)]
pub unsafe extern "C" fn print_scache_popped_set(dev: u64, flag: u64) {
    unsafe {
        let pop: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(g!(-31280));
        if flag != 0 {
            let mut index = pop(dev) as i32 as i64 as u64;
            core::ptr::write_volatile(&mut index, index);
            gp_call!(-31096, (u64, u64, u64), index, 0, 0);
            gp_call!(-31096, (u64, u64, u64), core::ptr::read_volatile(&index), 1, 0);
        } else {
            gp_call!(-31072, (u64), 1);
        }
    }
}

/// 0x387d4: Monitor command that prints the primary data cache. With `flag`, pops a line index from `dev` (0x3d28c) and prints
/// both ways of that line, tags only (0x3868c); without, prints every set with its data (0x38744).
/// Overflow code, like 0x3856c.
#[unsafe(export_name = "rb_fn_387d4")]
#[unsafe(link_section = ".text.ovf.fn_387d4")]
#[inline(never)]
pub unsafe extern "C" fn print_dcache_command(dev: u64, flag: u64) {
    unsafe {
        if flag == 0 {
            return gp_call!(-31064, (u64), 1);
        }
        let mut index = gp_call!(-31280, (u64) -> u64, dev) as i32 as i64 as u64;
        core::ptr::write_volatile(&mut index, index);
        gp_call!(-31080, (u64, u64, u64), index, 0, 0);
        gp_call!(-31080, (u64, u64, u64), core::ptr::read_volatile(&index), 1, 0);
    }
}

/// 0x38a8c: Monitor command that clears cache tags by the letters of its argument text (default "s"), popped from `dev` when `flag`
/// is set: s clears the secondary cache and nothing else, else i the instruction cache and d the data cache. Says so when no letter
/// of those was named. Does nothing when the monitor refuses commands in the current mode (mode 2).
#[unsafe(export_name = "rb_fn_38a8c")]
#[unsafe(link_section = ".text.fn_38a8c")]
#[inline(never)]
pub unsafe extern "C" fn clear_cache_tags_command(dev: u64, flag: u64) {
    unsafe {
        let mut text = core::mem::MaybeUninit::<[u8; 32]>::uninit();
        let buf = text.as_mut_ptr() as u64;
        if flag == 0 {
            gp_call!(-30992, (u64, u64), buf, g!(-31400) + 4200);
        } else {
            gp_call!(-31000, (u64, u64), dev, buf);
        }
        if gp_call!(-31016, (u64, u64) -> u64, dev, 2) != 0 {
            return;
        }
        let mut done = true;
        if gp_call!(-30984, (u64, u64) -> u64, buf, b's' as u64) != 0 {
            gp_call!(-31240, (),);
        } else {
            done = gp_call!(-30984, (u64, u64) -> u64, buf, b'i' as u64) != 0;
            if done {
                gp_call!(-31192, (),);
            }
            if gp_call!(-30984, (u64, u64) -> u64, buf, b'd' as u64) != 0 {
                gp_call!(-31216, (),);
                done = true;
            }
        }
        if !done {
            gp_call!(-31392, (u64), g!(-31400) + 4208);
        }
    }
}
