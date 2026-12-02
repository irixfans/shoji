//! Leaf routines with no subsystem module yet (subsystems.tsv): table and string addresses, a table entry reader
//! and a no-op, a routine that reports to the console and table routines by gp slot. Scenarios:
//! tools/promdiff/scenarios_ip35_leaf_r8.py, _r9.py and _r10.py.

use core::arch::{asm, naked_asm};

use crate::hw::{rd16, rd32, rd64, wr8, wr32, wr64};

macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// 0x1b5b8: The address of a table in the string pool (flash 0x7da58).
#[unsafe(export_name = "rb_fn_1b5b8")]
#[unsafe(link_section = ".text.fn_1b5b8")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_a() -> u64 {
    0xC000_0000_1FC7_DA58
}

/// 0x1b5d8: The address of a table in the string pool (flash 0x7da70).
#[unsafe(export_name = "rb_fn_1b5d8")]
#[unsafe(link_section = ".text.fn_1b5d8")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_b() -> u64 {
    0xC000_0000_1FC7_DA70
}

/// 0x1b5f8: The address of a table in the string pool (flash 0x7da98).
#[unsafe(export_name = "rb_fn_1b5f8")]
#[unsafe(link_section = ".text.fn_1b5f8")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_c() -> u64 {
    0xC000_0000_1FC7_DA98
}

/// 0x1b618: The address of a table in the string pool (flash 0x7dab8).
#[unsafe(export_name = "rb_fn_1b618")]
#[unsafe(link_section = ".text.fn_1b618")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_d() -> u64 {
    0xC000_0000_1FC7_DAB8
}

/// 0x1b638: The address of a table in the string pool (flash 0x7dad0).
#[unsafe(export_name = "rb_fn_1b638")]
#[unsafe(link_section = ".text.fn_1b638")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_e() -> u64 {
    0xC000_0000_1FC7_DAD0
}

/// 0x1b658: The address of a table in the string pool (flash 0x7daf0).
#[unsafe(export_name = "rb_fn_1b658")]
#[unsafe(link_section = ".text.fn_1b658")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_f() -> u64 {
    0xC000_0000_1FC7_DAF0
}

/// 0x1b678: The address of a table in the string pool (flash 0x7db18).
#[unsafe(export_name = "rb_fn_1b678")]
#[unsafe(link_section = ".text.fn_1b678")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_g() -> u64 {
    0xC000_0000_1FC7_DB18
}

/// 0x1b698: The address of a table in the string pool (flash 0x7db38).
#[unsafe(export_name = "rb_fn_1b698")]
#[unsafe(link_section = ".text.fn_1b698")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_h() -> u64 {
    0xC000_0000_1FC7_DB38
}

/// 0x1b6b8: The address of a table in the string pool (flash 0x7db50).
#[unsafe(export_name = "rb_fn_1b6b8")]
#[unsafe(link_section = ".text.fn_1b6b8")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_i() -> u64 {
    0xC000_0000_1FC7_DB50
}

/// 0x1b6d8: The address of a table in the string pool (flash 0x7db68), made from the high half of `$v0` at entry
/// (the routine has no `lui` of its own for it). Rust cannot read `$v0` on entry, so this is assembly.
#[unsafe(export_name = "rb_fn_1b6d8")]
#[unsafe(link_section = ".text.fn_1b6d8")]
#[unsafe(naked)]
pub unsafe extern "C" fn pool_table_address_j() {
    naked_asm!(
        ".set noreorder",
        "lui $v1, 0x1fc7",
        "daddiu $v1, $v1, 0x6fa8",
        "dsll32 $v0, $v0, 0",
        "dadd $v0, $v0, $v1",
        "jr $ra",
        "daddiu $v0, $v0, 0x6bc0",
    )
}

/// 0x1b6f4: The address of a table in the string pool (flash 0x7db88).
#[unsafe(export_name = "rb_fn_1b6f4")]
#[unsafe(link_section = ".text.fn_1b6f4")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_k() -> u64 {
    0xC000_0000_1FC7_DB88
}

/// 0x1b9d4: Does nothing.
#[unsafe(export_name = "rb_fn_1b9d4")]
#[unsafe(link_section = ".text.fn_1b9d4")]
#[inline(never)]
pub unsafe extern "C" fn do_nothing() {}

/// 0x1b9dc: The 64-bit word of table entry `entry & 7`. Bit 12 of `entry` picks one of two tables 64 bytes apart.
#[unsafe(export_name = "rb_fn_1b9dc")]
#[unsafe(link_section = ".text.fn_1b9dc")]
#[inline(never)]
pub unsafe extern "C" fn read_table_entry(entry: u64) -> u64 {
    let base = 0xC000_0000_1FD5_A958u64 + ((entry & 7) << 3);
    let back = if entry & 0x1000 != 0 { 0x7f28 } else { 0x7f68 };
    unsafe { rd64(base.wrapping_sub(back)) }
}

/// 0x27ba8: The address of a string in the string pool, from the base in the global pointer table (slot -31512).
#[unsafe(export_name = "rb_fn_27ba8")]
#[unsafe(link_section = ".text.fn_27ba8")]
#[inline(never)]
pub unsafe extern "C" fn string_address_a() -> u64 {
    g!(-31512) + 24544
}

/// 0x27bb4: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27bb4")]
#[unsafe(link_section = ".text.fn_27bb4")]
#[inline(never)]
pub unsafe extern "C" fn string_address_b() -> u64 {
    g!(-31496) + 27872
}

/// 0x27bc0: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27bc0")]
#[unsafe(link_section = ".text.fn_27bc0")]
#[inline(never)]
pub unsafe extern "C" fn string_address_c() -> u64 {
    g!(-31496) + 27888
}

/// 0x27bcc: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27bcc")]
#[unsafe(link_section = ".text.fn_27bcc")]
#[inline(never)]
pub unsafe extern "C" fn string_address_d() -> u64 {
    g!(-31496) + 27912
}

/// 0x27bd8: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27bd8")]
#[unsafe(link_section = ".text.fn_27bd8")]
#[inline(never)]
pub unsafe extern "C" fn string_address_e() -> u64 {
    g!(-31496) + 27968
}

/// 0x27be4: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27be4")]
#[unsafe(link_section = ".text.fn_27be4")]
#[inline(never)]
pub unsafe extern "C" fn string_address_f() -> u64 {
    g!(-31496) + 27992
}

/// 0x27bf0: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27bf0")]
#[unsafe(link_section = ".text.fn_27bf0")]
#[inline(never)]
pub unsafe extern "C" fn string_address_g() -> u64 {
    g!(-31496) + 28024
}

/// 0x27bfc: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27bfc")]
#[unsafe(link_section = ".text.fn_27bfc")]
#[inline(never)]
pub unsafe extern "C" fn string_address_h() -> u64 {
    g!(-31496) + 28048
}

/// 0x27c08: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27c08")]
#[unsafe(link_section = ".text.fn_27c08")]
#[inline(never)]
pub unsafe extern "C" fn string_address_i() -> u64 {
    g!(-31496) + 28064
}

/// 0x27c14: The address of a string in the string pool (slot -31496).
#[unsafe(export_name = "rb_fn_27c14")]
#[unsafe(link_section = ".text.fn_27c14")]
#[inline(never)]
pub unsafe extern "C" fn string_address_j() -> u64 {
    g!(-31496) + 28096
}

/// 0x2cfa8: Gathers the node words of a local byte, then prints a header line. Returns what the print returns.
#[unsafe(export_name = "rb_fn_2cfa8")]
#[unsafe(link_section = ".text.fn_2cfa8")]
#[inline(never)]
pub unsafe extern "C" fn report_node_words(a0: u64) -> u64 {
    let node = unsafe { fn_6b5d0(a0) };
    unsafe { fn_55b34(node, 0) };
    unsafe { fn_680cc(g!(-31496) + 6328) }
}

/// 0x2dbb8: Copies the text of the table row for a byte to `dst`. Returns what the copy returns.
#[unsafe(export_name = "rb_fn_2dbb8")]
#[unsafe(link_section = ".text.fn_2dbb8")]
#[inline(never)]
pub unsafe extern "C" fn copy_row_text_for_byte(dst: u64, byte: u64) -> u64 {
    let row = unsafe { fn_69728(byte & 0xFF) };
    unsafe { fn_675c8(dst, row) }
}

/// 0x303f4: Hands the console writer at flash 0x3c9ac to 0x29548 with a zero second argument. Returns zero.
#[unsafe(export_name = "rb_fn_303f4")]
#[unsafe(link_section = ".text.fn_303f4")]
#[inline(never)]
pub unsafe extern "C" fn install_console_writer(a0: u64, a1: u64) -> u64 {
    unsafe { fn_29548(fn_3c9ac as usize as u64, 0, a0, a1) };
    0
}

/// 0x331f0: The address of a table in the string pool (flash 0x74f88).
#[unsafe(export_name = "rb_fn_331f0")]
#[unsafe(link_section = ".text.fn_331f0")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_l() -> u64 {
    0xC000_0000_1FC6_EFA8 + 0x5FE0
}

/// 0x33210: The address of a table in the string pool (flash 0x847e8).
#[unsafe(export_name = "rb_fn_33210")]
#[unsafe(link_section = ".text.fn_33210")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_m() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5840
}

/// 0x33230: The address of a table in the string pool, made from the low word of `$v0` at entry plus flash 0x7efa8 and
/// 0x5858. Rust cannot read `$v0` on entry, so this is assembly.
#[unsafe(export_name = "rb_fn_33230")]
#[unsafe(link_section = ".text.fn_33230")]
#[unsafe(naked)]
pub unsafe extern "C" fn pool_table_address_w() {
    naked_asm!(
        ".set noreorder",
        "lui $v1, 0x1fc8",
        "daddiu $v0, $v0, 0",
        "daddiu $v1, $v1, -4184",
        "dsll32 $v0, $v0, 0",
        "dadd $v0, $v0, $v1",
        "jr $ra",
        "daddiu $v0, $v0, 22616",
    )
}

/// 0x3324c: The address of a table in the string pool (flash 0x84820).
#[unsafe(export_name = "rb_fn_3324c")]
#[unsafe(link_section = ".text.fn_3324c")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_n() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5878
}

/// 0x3326c: The address of a table in the string pool (flash 0x84838).
#[unsafe(export_name = "rb_fn_3326c")]
#[unsafe(link_section = ".text.fn_3326c")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_o() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5890
}

/// 0x3328c: The address of a table in the string pool (flash 0x84858).
#[unsafe(export_name = "rb_fn_3328c")]
#[unsafe(link_section = ".text.fn_3328c")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_p() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x58B0
}

/// 0x332ac: The address of a table in the string pool (flash 0x84870).
#[unsafe(export_name = "rb_fn_332ac")]
#[unsafe(link_section = ".text.fn_332ac")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_q() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x58C8
}

/// 0x332cc: The address of a table in the string pool (flash 0x84888).
#[unsafe(export_name = "rb_fn_332cc")]
#[unsafe(link_section = ".text.fn_332cc")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_r() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x58E0
}

/// 0x332ec: The address of a table in the string pool (flash 0x848a8).
#[unsafe(export_name = "rb_fn_332ec")]
#[unsafe(link_section = ".text.fn_332ec")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_s() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5900
}

/// 0x3330c: The address of a table in the string pool (flash 0x848c0).
#[unsafe(export_name = "rb_fn_3330c")]
#[unsafe(link_section = ".text.fn_3330c")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_t() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5918
}

/// 0x3332c: The address of a table in the string pool (flash 0x848d0).
#[unsafe(export_name = "rb_fn_3332c")]
#[unsafe(link_section = ".text.fn_3332c")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_u() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5928
}

/// 0x3334c: The address of a table in the string pool (flash 0x848e8).
#[unsafe(export_name = "rb_fn_3334c")]
#[unsafe(link_section = ".text.fn_3334c")]
#[inline(never)]
pub unsafe extern "C" fn pool_table_address_v() -> u64 {
    0xC000_0000_1FC7_EFA8 + 0x5940
}

/// 0x3c93c: Stores a byte at the cursor of the buffer record in gp slot -30520, then advances the cursor.
#[unsafe(export_name = "rb_fn_3c93c")]
#[unsafe(link_section = ".text.fn_3c93c")]
#[inline(never)]
pub unsafe extern "C" fn append_byte_to_buffer(byte: u64) {
    let record = g!(-30520);
    let cursor = unsafe { rd64(record + 0x5B28) };
    unsafe {
        wr8(cursor, byte as u8);
        wr64(record + 0x5B28, cursor + 1);
    }
}

/// 0x53314: Returns 1 when more of the `count` words at `words` are nonzero than zero, else 0 (0 for no words).
#[unsafe(export_name = "rb_fn_53314")]
#[unsafe(link_section = ".text.fn_53314")]
#[inline(never)]
pub unsafe extern "C" fn nonzero_words_outnumber_zero(count: i64, words: u64) -> u64 {
    let (mut nonzero, mut zero) = (0i64, 0i64);
    for i in 0..count.max(0) as u64 {
        if unsafe { rd32(words + 4 * i) } != 0 {
            nonzero += 1;
        } else {
            zero += 1;
        }
    }
    (zero < nonzero) as u64
}

/// 0x57834: Splits the halfword table entry at `index << 33` (table pointer in gp slot -32000) into two 32-bit outputs.
#[unsafe(export_name = "rb_fn_57834")]
#[unsafe(link_section = ".text.fn_57834")]
#[inline(never)]
pub unsafe extern "C" fn split_table_entry(index: u64, bits_6_15_out: u64, bits_0_5_out: u64) -> u64 {
    let entry = unsafe { rd16(g!(-32000).wrapping_add(index << 33)) } as u32;
    unsafe {
        wr32(bits_0_5_out, entry & 0x3F);
        wr32(bits_6_15_out, (entry >> 6) & 0x3FF);
    }
    0
}

/// 0x6b84c: Counts `$a0` down to zero, a delay loop, so it stays in assembly to keep SGI's pass.
#[unsafe(export_name = "rb_fn_6b84c")]
#[unsafe(link_section = ".text.fn_6b84c")]
#[unsafe(naked)]
pub unsafe extern "C" fn spin_down_count() {
    naked_asm!(
        ".set noreorder",
        "1:",
        "bnez $a0, 1b",
        "daddiu $a0, $a0, -1",
        "jr $ra",
        "nop",
    )
}

unsafe extern "C" {
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0(a0: u64) -> u64;
    fn fn_55b34(node: u64, flag: u64);
    fn fn_69728(code: u64) -> u64;
    fn fn_675c8(dst: u64, src: u64) -> u64;
    fn fn_29548(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    fn fn_3c9ac(c: u64) -> u64;
}
