//! The hub (node controller) subsystem (see subsystems.tsv): node register addresses and tables, the pending-bit drain, a random
//! value from CP0 Random, the register block reads, a directory entry printer and the PLL report. Scenarios are in tools/promdiff/scenarios_ip35_hub_1.py.

use core::arch::{asm, naked_asm};

use crate::hw::{rd32, rd64, rd8, wr64, wr8};

/// `ld gp[slot]`: a pointer or constant the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// The address of a word of each string pool, as the PROM forms it: the mapped flash window plus a pool offset.
const POOL: u64 = 0xC000_0000_1FC7_6FA8;
const NAMES: u64 = 0xC000_0000_1FC6_EFA8;

unsafe extern "C" {
    fn fn_03a20() -> u64;
    fn fn_040e0(microseconds: u64);
    fn fn_65108(node: u64, name: u64, flags: u64) -> u64;
    fn fn_17268() -> i64;
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_64198(dst: u64, len: u64);
    fn fn_63114(node: u64, out: u64);
    fn fn_632c0(node: u64, out: u64);
    fn fn_633c4(node: u64, key: u64);
    fn fn_634c0(node: u64, out: u64);
    fn fn_63598(node: u64, out: u64);
    fn fn_636b0(node: u64, out: u64);
    fn fn_63810(node: u64, out: u64);
    fn fn_67518(s: u64) -> u64;
    fn fn_675a0(s: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_697ec(node: u64, name: u64, out: u64, default: u64, a4: u64) -> u64;
    fn fn_675f4(out: u64, fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
}

/// CP0 Random's low 6 bits; the mask is in the asm so the compiler keeps SGI's `andi` and `dsll` and not a mask constant.
#[inline(always)]
unsafe fn random_low6() -> u64 {
    let v: u64;
    unsafe { asm!("mfc0 {v}, $1", "andi {v}, {v}, 0x3f", v = out(reg) v, options(nomem, nostack)) };
    v
}

/// 0x42cc: A varying value: bits 23:12 of the doubleword at 0x92000000017a0000 and CP0 Random's low 6 bits above them,
/// exclusive-or the doubleword at 0x9200000001030100.
#[unsafe(export_name = "rb_fn_042cc")]
#[unsafe(link_section = ".text.fn_042cc")]
#[inline(never)]
pub unsafe extern "C" fn hub_random() -> u64 {
    unsafe {
        let lo = (rd64(0x9200_0000_017A_0000) >> 12) & 0xFFF;
        let hi = random_low6() << 12;
        (lo | hi) ^ rd64(0x9200_0000_0103_0100)
    }
}

/// 0x4438: 0x43f0 for the node number in bits 38:32 of the doubleword at 0x9200000001600000 and the doubleword at
/// 0x9200000001000020 as the index.
/// SGI's registers (`$a0`, `$a1` and 0x43f0's): its callers are frameless assembly. A jump, not a call: 0x43f0 answers to our caller.
#[unsafe(export_name = "rb_fn_04438")]
#[unsafe(link_section = ".text.fn_04438")]
#[unsafe(naked)]
pub unsafe extern "C" fn local_block_addr() -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $a0, 0x9200",
        "dsll $a0, $a0, 0x10",
        "ori $a0, $a0, 0x160",
        "dsll $a0, $a0, 0x10",
        "ld $a0, 0($a0)",
        "dsrl32 $a0, $a0, 0x0",
        "andi $a0, $a0, 0x7f",
        "lui $a1, 0x9200",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x100",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x20",
        "ld $a1, 0($a1)",
        "j fn_043f0",
        "nop",
    )
}

/// 0x1728c: Stores 0xffffffff as a doubleword at +504 of node `node`'s register window (0x9200000001c00000 plus the
/// node number shifted left 33).
#[unsafe(export_name = "rb_fn_1728c")]
#[unsafe(link_section = ".text.fn_1728c")]
#[inline(never)]
pub unsafe extern "C" fn set_node_word_ones(node: u64) {
    unsafe {
        let ones: u64;
        asm!("addiu {v}, $zero, -1", "dsrl32 {v}, {v}, 0", v = out(reg) ones, options(nomem, nostack));
        // Empty asm so the compiler keeps the offset in the store, as SGI's does, and not in the address constant.
        let mut base = 0x9200_0000_01C0_0000u64.wrapping_add(node << 33);
        asm!("/* {0} */", inout(reg) base, options(nomem, nostack, pure));
        wr64(base + 504, ones);
    }
}

/// 0x58218: Sets bit 8 of the doubleword at +296 of node `node`'s register window and writes it twice, waiting 10000
/// counts (0x40e0) after each write.
#[unsafe(export_name = "rb_fn_58218")]
#[unsafe(link_section = ".text.fn_58218")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_set_bit8(node: u64) {
    unsafe {
        let reg = (g!(-32432i32)).wrapping_add(node << 33).wrapping_add(296);
        let v = rd64(reg) | 0x100;
        wr64(reg, v);
        fn_040e0(10000);
        wr64(reg, v);
        fn_040e0(10000);
    }
}

/// 0x3999c: The address of processor interface register `offset` on node `node`: the register window's base plus
/// `offset` plus the node number shifted left 33, and 0x200000 more when `second` is non-zero. An address outside the
/// window (checked on the bits the node number does not take) prints a message with `second` and is returned as it is.
#[unsafe(export_name = "rb_fn_3999c")]
#[unsafe(link_section = ".text.fn_3999c")]
#[inline(never)]
pub unsafe extern "C" fn check_pi_register(offset: u64, node: u64, second: u64) -> u64 {
    unsafe {
        let base = g!(-32680i32);
        let addr = base.wrapping_add(offset.wrapping_add(node << 33));
        if addr & g!(-32296i32) != base {
            fn_680cc(g!(-31400i32).wrapping_add(800), second);
            return addr;
        }
        if second != 0 { addr + 0x20_0000 } else { addr }
    }
}

/// 0x172b4: Of the eight doublewords from +776 of node `node`'s register window (0x9200000001c00000 plus the node
/// number shifted left 33), clears each that has bit 63 set and bits 31:24 equal to `key`, then writes its index with
/// bit 4 set to the doubleword at +904 and waits for bit 4 to clear.
#[unsafe(export_name = "rb_fn_172b4")]
#[unsafe(link_section = ".text.fn_172b4")]
#[inline(never)]
pub unsafe extern "C" fn clear_node_entries_with_tag(node: u64, key: u64) {
    unsafe {
        let win = 0x9200_0000_01C0_0000u64.wrapping_add(node << 33);
        for i in 0..8u64 {
            let e = rd64(win + 776 + i * 8);
            if e >> 63 != 0 && (e >> 24) & 0xFF == key {
                wr64(win + 776 + i * 8, 0);
                wr64(win + 904, i | 0x10);
                while rd64(win + 904) & 0x10 != 0 {}
            }
        }
    }
}

/// 0x2c1ec: For the running processor (its node from 0x6b5d0, its number from 0x17268: bit 0 picks the register set, bit 1
/// adds 0x200000), polls the pending register (+0x430, or +0x450 for an odd number) of the interrupt window until it
/// reads zero, each round reading the register after it, writing all ones to the one after that and to +0x400.
#[unsafe(export_name = "rb_fn_2c1ec")]
#[unsafe(link_section = ".text.fn_2c1ec")]
#[inline(never)]
pub unsafe extern "C" fn drain_pending_bits() {
    unsafe {
        let node = fn_6b5d0() as i16 as i64 as u64;
        let cpu = fn_17268() as u64;
        let mut base = g!(-32680i32).wrapping_add(node << 33);
        if cpu & 2 != 0 {
            base += 0x20_0000;
        }
        let pending = base + if cpu & 1 != 0 { 0x450 } else { 0x430 };
        if rd64(pending) == 0 {
            return;
        }
        loop {
            rd64(pending + 0x10);
            wr64(pending + 8, u64::MAX);
            let left = rd64(pending);
            wr64(base + 0x400, u64::MAX);
            if left == 0 {
                return;
            }
        }
    }
}

/// 0xb700: Reads the hub register blocks of node `node` (-1: the local block, or the 0x1200000 block when bit 1 of the
/// doubleword at +32 of the local block is set) into the record `rec`, at +8 and, when bit 0 of the word at +12 of `ctx`
/// is set, at +632: the limits (two blocks, 0x63810), the port status, node, port word, node status and selector blocks,
/// then the counters, keyed by `rec`'s word at +1268 and the node number.
#[unsafe(export_name = "rb_fn_0b700")]
#[unsafe(link_section = ".text.fn_0b700")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_blocks(node: u64, rec: u64, ctx: u64) {
    unsafe {
        let out = if rd32(ctx + 12) & 1 != 0 { rec + 632 } else { rec };
        let limits = out + 104;
        let first = out + 8;
        let local = node == u64::MAX;
        let hub = if local { 0x9200_0000_0100_0000u64 } else { 0x9200_0000_0180_0000u64.wrapping_add(node << 33) };
        let local_second_only = local && rd64(hub + 32) & 2 != 0;
        if local_second_only {
            fn_58948(first, 0, 96);
        } else {
            fn_63810(hub, first);
        }
        if local && !local_second_only {
            fn_58948(limits, 0, 96);
        } else {
            fn_63810(hub + 0x20_0000, limits);
        }
        fn_636b0(hub, out + 288);
        fn_63598(hub, out + 376);
        fn_634c0(hub, out + 584);
        fn_632c0(hub, out + 200);
        fn_63114(hub, out + 256);
        let key = (rd32(rec + 1268) as i32 as i64 as u64).wrapping_add(((hub >> 33) & 0x7F) << 33);
        fn_633c4(hub, (key & 0xFF_FFFF_FFFF) | ((-53i64 as u64) << 57));
    }
}

/// The variable name buffer and the two value buffers of 0x35760, kept together as SGI's frame does.
#[repr(C)]
struct Buffers {
    name: [u8; 32],
    value: [u8; 64],
    disable: [u8; 64],
}

/// 0x35760: Prints the PLL statistics table: a heading, then for each of the four processors A to D the total count and
/// the warning count (the numeric variables whose names end in the letter, 0x697ec) and whether the variable that
/// disables it is set.
#[unsafe(export_name = "rb_fn_35760")]
#[unsafe(link_section = ".text.fn_35760")]
#[inline(never)]
pub unsafe extern "C" fn report_pll_status() {
    unsafe {
        // Opaque, so each text is one add off a register rather than an address built each time.
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(pure, nomem, nostack, preserves_flags));
        let mut names = NAMES;
        asm!("/* {0} */", inout(reg) names, options(pure, nomem, nostack, preserves_flags));
        let mut b = core::mem::MaybeUninit::<Buffers>::uninit();
        let name = b.as_mut_ptr() as u64;
        let value = name + 32;
        let disable = name + 96;
        fn_680cc(pool + 5312);
        fn_680cc(pool + 5336, pool + 5368, pool + 5376, pool + 5392, names + 10024);
        for letter in b'A'..b'E' {
            let letter = letter as u64;
            fn_675c8(name, names + 9656);
            wr8(name + fn_675a0(name) - 1, letter as u8);
            fn_697ec(fn_6b5d0(), name, value, names + 3488, 0);
            let total = fn_67518(value);
            fn_675c8(name, pool + 5264);
            wr8(name + fn_675a0(name) - 1, letter as u8);
            fn_64198(disable, 64);
            fn_697ec(fn_6b5d0(), name, disable, 0, 0);
            fn_675c8(name, names + 4632);
            wr8(name + fn_675a0(name) - 1, letter as u8);
            fn_697ec(fn_6b5d0(), name, value, names + 3488, 0);
            let warnings = fn_67518(value);
            let state = if rd8(disable) == 0 { pool + 5432 } else { pool + 5440 };
            fn_680cc(pool + 5400, letter, total, warnings, state, disable);
        }
    }
}

/// 0x15b0c: Prints one directory entry `w` in the formatted-output buffer `out`: the premium layout when `premium` is
/// non-zero, else the standard one. Bits 1:0 pick the layout of the pointer fields (and the state name, index 1 for 0, 2
/// for 2 and 3, bits 4:2 for 1, from the table at flash 0x140518). SGI's report for an unknown value is not rebuilt: two bits cannot hold one.
#[unsafe(export_name = "rb_fn_15b0c")]
#[unsafe(link_section = ".text.fn_15b0c")]
#[inline(never)]
pub unsafe extern "C" fn print_directory_entry(out: u64, premium: u64, w: u64) {
    unsafe {
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(pure, nomem, nostack, preserves_flags));
        let kind = w & 3;
        let state = match kind {
            0 => 1,
            1 => (w >> 2) & 7,
            _ => 2,
        };
        let name = rd64(0xC000_0000_1FD4_0518 + state * 8);
        let loc = (w >> 38) & 1;
        if premium != 0 {
            match kind {
                0 | 1 => {
                    let ptr2 = (((w >> 54) & 7) << 5) | ((w >> 43) & 0x1F);
                    let ptr = (((w >> 22) & 7) << 8) | ((w >> 8) & 0xFF);
                    fn_675f4(out, pool + 16576, name, loc, (w >> 5) & 7, (w >> 40) & 7, ptr2, ptr);
                }
                2 => {
                    let vec1 = (((w >> 24) & 0xFF) << 8) | ((w >> 8) & 0xFF);
                    let tag1 = (((w >> 22) & 3) << 3) | ((w >> 2) & 7);
                    if (w << 24) as i64 >= 0 {
                        fn_675f4(out, pool + 16696, name, loc, vec1, tag1);
                    } else {
                        let vec2 = (((w >> 56) & 0xFF) << 8) | ((w >> 40) & 0xFF);
                        let tag2 = (((w >> 54) & 3) << 3) | ((w >> 5) & 7);
                        fn_675f4(out, pool + 16632, name, loc, vec1, tag1, vec2, tag2);
                    }
                }
                _ => {
                    let row = (((w >> 40) & 0xFF) << 8) | ((w >> 8) & 0xFF);
                    let col = (((w >> 49) & 0x3FF) << 22) | (((w >> 16) & 0xFFFF) << 6) | ((w >> 2) & 0x3F);
                    fn_675f4(out, pool + 16736, name, loc, row, col);
                }
            }
        } else {
            let loc = (w >> 22) & 1;
            match kind {
                0 | 1 => {
                    let ptr = (w >> 8) & 0xFF;
                    fn_675f4(out, pool + 16816, name, loc, (w >> 5) & 7, (w >> 24) & 7, (w >> 27) & 0x1F, ptr);
                }
                2 => {
                    let vec1 = (w >> 8) & 0xFF;
                    let tag1 = (w >> 2) & 7;
                    if (w << 40) as i64 >= 0 {
                        fn_675f4(out, pool + 16928, name, loc, vec1, tag1);
                    } else {
                        fn_675f4(out, pool + 16872, name, loc, vec1, tag1, (w >> 24) & 0xFF, (w >> 5) & 7);
                    }
                }
                _ => {
                    let vec = (((w >> 24) & 0xFF) << 8) | ((w >> 8) & 0xFF);
                    fn_675f4(out, pool + 16968, name, loc, vec);
                }
            }
        }
    }
}

/// 0x3c688: Bits 39:32 of the doubleword the pointer at gp-32480 addresses.
#[unsafe(export_name = "rb_fn_3c688")]
#[unsafe(link_section = ".text.fn_3c688")]
#[inline(never)]
pub unsafe extern "C" fn read_register_byte() -> u64 {
    unsafe { (rd64(g!(-32480)) >> 32) & 0xFF }
}

/// 0x35968: When bit 59 of `$f0` is clear, prints a notice and returns. Otherwise prints a heading and, for each of the
/// four processors A to D, deletes three variables (0x65108) whose names are a stem and the letter: the PLL counters.
#[unsafe(export_name = "rb_fn_35968")]
#[unsafe(link_section = ".text.fn_35968")]
#[inline(never)]
pub unsafe extern "C" fn clear_pll_counters() {
    unsafe {
        let mut pool = POOL;
        asm!("/* {0} */", inout(reg) pool, options(pure, nomem, nostack, preserves_flags));
        let mut names = NAMES;
        asm!("/* {0} */", inout(reg) names, options(pure, nomem, nostack, preserves_flags));
        if (fn_03a20() << 4) as i64 >= 0 {
            fn_680cc(pool + 5176);
            return;
        }
        fn_680cc(pool + 5232);
        let stems = [names + 9656, pool + 5264, names + 4632];
        let mut b = core::mem::MaybeUninit::<[u8; 32]>::uninit();
        let name = b.as_mut_ptr() as u64;
        for letter in b'A'..b'E' {
            for stem in stems {
                fn_675c8(name, stem);
                wr8(name + fn_675a0(name) - 1, letter);
                fn_65108(fn_6b5d0(), name, 0);
            }
        }
        fn_680cc(pool + 5280);
    }
}

/// 0x3c564: For processor `cpu`, reads its processor interface register address twice through the function at gp-31280
/// (the second answer is the selector, 0 or 1) and has it written back through the function at gp-30752: an address
/// with the local-node bits set takes the node number the function at gp-30848 gives; an address outside the register
/// window, or a selector of 2 or more, prints a message and is written back unchanged; selector 1 adds 0x200000.
#[unsafe(export_name = "rb_fn_3c564")]
#[unsafe(link_section = ".text.fn_3c564")]
#[inline(never)]
pub unsafe extern "C" fn parse_pi_modifier(cpu: u64) {
    unsafe {
        type Read = unsafe extern "C" fn(u64) -> u64;
        type Write = unsafe extern "C" fn(u64, u64);
        type Print = unsafe extern "C" fn(u64, ...) -> u64;
        type Node = unsafe extern "C" fn() -> u64;
        let first = core::mem::transmute::<u64, Read>(g!(-31280i32))(cpu);
        let mut addr = first;
        let sel = core::mem::transmute::<u64, Read>(g!(-31280i32))(cpu);
        if sel >= 2 {
            core::mem::transmute::<u64, Print>(g!(-31392i32))(g!(-31400i32).wrapping_add(760), sel);
            core::mem::transmute::<u64, Write>(g!(-30752i32))(cpu, first);
            return;
        }
        if first & g!(-32184i32) == g!(-32424i32) {
            let node = core::mem::transmute::<u64, Node>(g!(-30848i32))();
            addr = ((first | 0x80_0000) & g!(-32280i32)) | (node << 33);
        }
        if addr & g!(-32296i32) != g!(-32680i32) {
            core::mem::transmute::<u64, Print>(g!(-31392i32))(g!(-31400i32).wrapping_add(800), sel);
            core::mem::transmute::<u64, Write>(g!(-30752i32))(cpu, addr);
            return;
        }
        let out = if sel == 0 { addr } else { addr.wrapping_add(0x20_0000) };
        core::mem::transmute::<u64, Write>(g!(-30752i32))(cpu, out);
    }
}
