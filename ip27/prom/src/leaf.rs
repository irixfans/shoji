//! Leaf routines: small functions whose role is not established yet. Offsets of every function:
//! subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8};

/// A doubleword of SGI's global-pointer table.
macro_rules! gp_slot {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// The node register window: a node's registers sit at this base plus the node number shifted up 32 bits.
const NODE_WINDOW: u64 = 0x9200_0000_0000_0000;

/// A 16-bit node number, sign-extended and shifted into the node field of an address.
fn node_field(x: u64) -> u64 {
    ((x as u16 as i16 as i64) as u64) << 32
}



/// 0x2e664: `(dev)`: pops a word and calls the helper at 0x2e7a4 with it for ways 0 and 1, flag 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e664")]
#[unsafe(link_section = ".text.ovf.fn_2e664")]
pub unsafe extern "C" fn pop_and_set_pair_a(dev: u64, _rec: u64) -> u64 {
    unsafe {
        let v = names::pop_word(dev) as i32 as i64 as u64;
        names::read_print_icache_line_at(v, 0, 1);
        names::read_print_icache_line_at(v, 1, 1)
    }
}

/// 0x2e6a8: `(dev)`: pops a word and calls the helper at 0x2e864 with it for ways 0 and 1, flag 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e6a8")]
#[unsafe(link_section = ".text.ovf.fn_2e6a8")]
pub unsafe extern "C" fn pop_and_set_pair_b(dev: u64, _rec: u64) -> u64 {
    unsafe {
        let v = names::pop_word(dev) as i32 as i64 as u64;
        names::read_print_dcache_line_at(v, 0, 1);
        names::read_print_dcache_line_at(v, 1, 1)
    }
}

/// 0x2e760: `(dev)`: pops a word and calls the helper at 0x2e6ec with it for ways 0 and 1, flag 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e760")]
#[unsafe(link_section = ".text.ovf.fn_2e760")]
pub unsafe extern "C" fn pop_and_clear_pair(dev: u64, _rec: u64) -> u64 {
    unsafe {
        let v = names::pop_word(dev) as i32 as i64 as u64;
        names::read_print_secondary_line_at(v, 0, 0);
        names::read_print_secondary_line_at(v, 1, 0)
    }
}

/// 0x2ea68: `(dev)`: pops an index and prints its instruction cache line in both ways, with data.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ea68")]
#[unsafe(link_section = ".text.ovf.fn_2ea68")]
pub unsafe extern "C" fn pop_and_print_icache_ways(dev: u64, _rec: u64) -> u64 {
    unsafe {
        let v = names::pop_word(dev) as i32 as i64 as u64;
        names::read_print_icache_line(v, 0, 1);
        names::read_print_icache_line(v, 1, 1)
    }
}

/// 0x2ed08: `(dev, flag)`: with a zero flag calls 0x2ec84 with 1; otherwise pops a word and calls 0x2ec14 for both ways.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ed08")]
#[unsafe(link_section = ".text.ovf.fn_2ed08")]
pub unsafe extern "C" fn pop_ways_unless_zero(dev: u64, flag: u64) -> u64 {
    unsafe {
        if flag == 0 {
            return names::dump_all_secondary_cache(1);
        }
        let v = names::pop_word(dev) as i32 as i64 as u64;
        names::read_print_secondary_line(v, 0, 0);
        names::read_print_secondary_line(v, 1, 0)
    }
}

/// 0x2f94c: `(_, rec)`: prints the word at the record's offset in the local node's register window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f94c")]
#[unsafe(link_section = ".text.ovf.fn_2f94c")]
pub unsafe extern "C" fn print_local_hub_word(_dev: u64, rec: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c();
        let addr = rd64(rec + 8) | (node << 32).wrapping_add(NODE_WINDOW);
        let value = rd32(addr) as i32 as i64 as u64;
        names::print_register_value(gp_slot!(-32432).wrapping_add(30248), rec, addr, value, 2)
    }
}

/// 0x2fa78: `(_, rec)`: prints the value the table lookup gives, at the record's offset.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fa78")]
#[unsafe(link_section = ".text.ovf.fn_2fa78")]
pub unsafe extern "C" fn print_table_value(_dev: u64, rec: u64) -> u64 {
    unsafe {
        let table = gp_slot!(-32432).wrapping_add(30216);
        let value = names::combine_register_fields(table);
        names::print_register_value(table, rec, rd64(rec + 8), value, 1)
    }
}

/// 0x2fac0: `(dev, rec)`: pops a value and prints it at the record's offset, flag 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fac0")]
#[unsafe(link_section = ".text.fn_2fac0")]
pub unsafe extern "C" fn pop_and_print_value(dev: u64, rec: u64) -> u64 {
    unsafe {
        let value = names::pop_word(dev);
        names::print_register_value(gp_slot!(-32432).wrapping_add(30216), rec, rd64(rec + 8), value, 0)
    }
}

/// 0x2fb00: `(dev, rec)`: pops a node number and prints the doubleword at the record's offset in that node.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fb00")]
#[unsafe(link_section = ".text.fn_2fb00")]
pub unsafe extern "C" fn pop_and_print_node_word(dev: u64, rec: u64) -> u64 {
    unsafe {
        let v = names::pop_word(dev);
        let addr = rd64(rec + 8)
            .wrapping_add(node_field(v))
            .wrapping_add(gp_slot!(-30856));
        let value = rd64(addr);
        names::print_register_value(gp_slot!(-32432).wrapping_add(30184), rec, addr, value, 3)
    }
}

/// 0x2fb58: `(_, rec)`: prints the doubleword at the record's offset from the base in the global pointer table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fb58")]
#[unsafe(link_section = ".text.fn_2fb58")]
pub unsafe extern "C" fn print_record_doubleword(_dev: u64, rec: u64) -> u64 {
    unsafe {
        let addr = rd64(rec + 8).wrapping_add(gp_slot!(-30576));
        let value = rd64(addr);
        names::print_register_value(gp_slot!(-32432).wrapping_add(30184), rec, addr, value, 2)
    }
}

/// 0x2fc78: `(_, rec)`: prints the table lookup's value at the record's offset from the base, flag 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fc78")]
#[unsafe(link_section = ".text.ovf.fn_2fc78")]
pub unsafe extern "C" fn print_table_value_at_base(_dev: u64, rec: u64) -> u64 {
    unsafe {
        let table = gp_slot!(-32432).wrapping_add(30184);
        let value = names::combine_register_fields(table);
        let addr = rd64(rec + 8).wrapping_add(gp_slot!(-30576));
        names::print_register_value(table, rec, addr, value, 1)
    }
}

/// 0x3294c: `()`: the byte that the address in FP register 4 points at.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3294c")]
#[unsafe(link_section = ".text.fn_3294c")]
pub unsafe extern "C" fn read_byte_at_f4() -> u64 {
    unsafe { rd8(names::get_f4()) as u64 }
}

/// 0x32bdc: `(_, out, node)`: stores the node's register at +0x208 into `out`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32bdc")]
#[unsafe(link_section = ".text.fn_32bdc")]
pub unsafe extern "C" fn read_node_reg_208(_dev: u64, out: u64, node: u64) {
    unsafe { wr64(out, rd64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(520))) }
}

/// 0x32bfc: `(_, src, node)`: writes the doubleword at `src` to the node's register at +0x200.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32bfc")]
#[unsafe(link_section = ".text.fn_32bfc")]
pub unsafe extern "C" fn write_node_reg_200(_dev: u64, src: u64, node: u64) {
    unsafe {
        let v = rd64(src);
        wr64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(512), v)
    }
}

/// 0x32c1c: `(_, src, node)`: writes the doubleword at `src` to the node's register at +0x230.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32c1c")]
#[unsafe(link_section = ".text.fn_32c1c")]
pub unsafe extern "C" fn write_node_reg_230(_dev: u64, src: u64, node: u64) {
    unsafe {
        let v = rd64(src);
        wr64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(560), v)
    }
}

/// 0x32c3c: `(_, src, node)`: writes the doubleword at `src` to the node's register at +0x228.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32c3c")]
#[unsafe(link_section = ".text.fn_32c3c")]
pub unsafe extern "C" fn write_node_reg_228(_dev: u64, src: u64, node: u64) {
    unsafe {
        let v = rd64(src);
        wr64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(552), v)
    }
}

/// 0x32c5c: `(_, src, node)`: writes the doubleword at `src` to the node's register at +0x220.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32c5c")]
#[unsafe(link_section = ".text.fn_32c5c")]
pub unsafe extern "C" fn write_node_reg_220(_dev: u64, src: u64, node: u64) {
    unsafe {
        let v = rd64(src);
        wr64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(544), v)
    }
}

/// 0x32c7c: `(_, out, node)`: stores the node's register at +0x218 into `out`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32c7c")]
#[unsafe(link_section = ".text.fn_32c7c")]
pub unsafe extern "C" fn read_node_reg_218(_dev: u64, out: u64, node: u64) {
    unsafe { wr64(out, rd64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(536))) }
}

/// 0x32c9c: `(_, src, node)`: writes the doubleword at `src` to the node's register at +0x210.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32c9c")]
#[unsafe(link_section = ".text.fn_32c9c")]
pub unsafe extern "C" fn write_node_reg_210(_dev: u64, src: u64, node: u64) {
    unsafe {
        let v = rd64(src);
        wr64(gp_slot!(-30856).wrapping_add(node_field(node)).wrapping_add(528), v)
    }
}

/// 0x3310c: `(name)`: the word at +8 of the record `fn_33078` finds for `name`, or 0 when there is none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3310c")]
#[unsafe(link_section = ".text.ovf.fn_3310c")]
pub unsafe extern "C" fn read_named_record_word(name: u64) -> u64 {
    unsafe {
        let rec = names::find_record_by_name(name);
        if rec != 0 { rd32(rec + 8) as i32 as i64 as u64 } else { 0 }
    }
}

/// 0x3313c: `(key)`: the address in the table at the 24-byte entry whose key word is `key`, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3313c")]
#[unsafe(link_section = ".text.ovf.fn_3313c")]
pub unsafe extern "C" fn find_record_base(key: u64) -> u64 {
    unsafe {
        let mut e = gp_slot!(-32392);
        if rd64(e.wrapping_sub(16224)) == 0 {
            return 0;
        }
        let mut base = gp_slot!(-32408);
        loop {
            if rd64(e.wrapping_sub(16240)) != 0 && rd32(e.wrapping_sub(16232)) as i32 as i64 as u64 == key {
                return base.wrapping_add(0x5c090);
            }
            let more = rd64(e.wrapping_sub(16200));
            e = e.wrapping_add(24);
            base = base.wrapping_add(24);
            if more == 0 {
                return 0;
            }
        }
    }
}

/// 0x37910: `()`: runs the keyed-field lookup on an empty list, which sets nothing, and returns 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37910")]
#[unsafe(link_section = ".text.fn_37910")]
pub unsafe extern "C" fn probe_empty_keyed_list() -> u64 {
    unsafe {
        let mut list = MaybeUninit::<[u8; 1024]>::uninit();
        let mut out = MaybeUninit::<[u8; 32]>::uninit();
        let l = list.as_mut_ptr() as u64;
        let o = out.as_mut_ptr() as u64;
        wr8(l, 0);
        wr8(o, 0);
        names::find_keyed_field(l, gp_slot!(-31184).wrapping_add(19672), (o as *mut u8));
        1
    }
}

/// 0x3810c: `()`: the doubleword at +64 of the address in FP register 3.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3810c")]
#[unsafe(link_section = ".text.fn_3810c")]
pub unsafe extern "C" fn read_fp3_pointer_word() -> u64 {
    unsafe { rd64(names::get_f3().wrapping_add(64)) }
}

/// 0x3812c: `()`: waits on object 0 until its check passes, with no deadline.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3812c")]
#[unsafe(link_section = ".text.fn_3812c")]
pub unsafe extern "C" fn wait_object_no_deadline() -> u64 {
    unsafe { names::poll_object_until_ready(0) }
}



/// 0x381b8: `(arg)`: calls 0x370cc with `arg`, 0x36ffc with -1 and `arg`, then 0x36fa4 with the gp table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_381b8")]
#[unsafe(link_section = ".text.ovf.fn_381b8")]
pub unsafe extern "C" fn debug_register_setup(arg: u64) -> u64 {
    unsafe {
        names::enable_symbol_lookup(arg);
        names::use_alternate_register_set(u64::MAX, arg);
        names::find_debug_table(gp_slot!(-31168))
    }
}

/// 0x38ee8: `(dev, index)`: zeroes the doubleword at +0x50 of the entry for `dev` and `index`, then calls 0x5ab98.
#[inline(never)]
#[unsafe(export_name = "rb_fn_38ee8")]
#[unsafe(link_section = ".text.fn_38ee8")]
pub unsafe extern "C" fn clear_slot_word_and_report(dev: u64, index: u64) -> u64 {
    unsafe {
        let base = gp_slot!(-30856).wrapping_add(dev << 32).wrapping_add(index << 3);
        wr64(base.wrapping_add(0x50), 0);
        names::write_node_indexed_register(dev, index, 0x86)
    }
}

/// 0x39048: `()`: calls 0x3f98 and then the routine at +0x10 of the object it returns.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39048")]
#[unsafe(link_section = ".text.fn_39048")]
pub unsafe extern "C" fn call_f3_handler() -> u64 {
    unsafe {
        let obj = names::get_f3();
        let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(obj + 0x10));
        f()
    }
}

/// 0x39f9c: `(key)`: returns the halfword of the first of eight records whose byte is `key`, else 0x20.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39f9c")]
#[unsafe(link_section = ".text.ovf.fn_39f9c")]
pub unsafe extern "C" fn lookup_word_by_byte_key(key: u64) -> u64 {
    unsafe {
        let base = gp_slot!(-31176).wrapping_add(0x60000);
        for i in 0..8u64 {
            let e = base.wrapping_add(4 * i);
            if rd8(e + 0x3570) as u64 == key {
                return rd16(e + 0x3572) as u64;
            }
        }
        0x20
    }
}

/// 0x39fdc: `(rec)`: clears bit 0 of the byte at +9 of the record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39fdc")]
#[unsafe(link_section = ".text.fn_39fdc")]
pub unsafe extern "C" fn clear_record_flag_bit(rec: u64) {
    unsafe { wr8(rec + 9, rd8(rec + 9) & 0xfe) }
}

/// 0x3ab30: `(code)`: calls the handler in the table for codes -124 to -100, else 0x18a18 with `code`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ab30")]
#[unsafe(link_section = ".text.ovf.fn_3ab30")]
pub unsafe extern "C" fn dispatch_error_text(code: u64) -> u64 {
    unsafe {
        let idx = (code as u32).wrapping_add(124) as i32 as i64 as u64;
        if idx < 25 {
            let f = rd64(gp_slot!(-31128).wrapping_add(idx << 3));
            let h: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(f);
            return h(code);
        }
        names::i2c_error_text(code)
    }
}

/// 0x3ac20: `(a, b)`: calls 0x3a980 with the table in gp slot -31120, then `a` and `b`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ac20")]
#[unsafe(link_section = ".text.fn_3ac20")]
pub unsafe extern "C" fn read_board_identity_a(a: u64, b: u64) -> u64 {
    unsafe { names::read_board_identity(gp_slot!(-31120), a, b) }
}

/// 0x3ac48: `(a, b)`: calls 0x3a980 with the table in gp slot -31112, then `a` and `b`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ac48")]
#[unsafe(link_section = ".text.fn_3ac48")]
pub unsafe extern "C" fn read_board_identity_b(a: u64, b: u64) -> u64 {
    unsafe { names::read_board_identity(gp_slot!(-31112), a, b) }
}

/// 0x3c8a8: `(table, index)`: returns the signed halfword at `index` if negative, else the byte at +0x2c of record `index`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c8a8")]
#[unsafe(link_section = ".text.fn_3c8a8")]
pub unsafe extern "C" fn read_entry_byte_by_index(table: u64, index: u64) -> u64 {
    unsafe {
        let i = rd16(index) as i16 as i64;
        if i < 0 {
            return i as u64;
        }
        rd8(table.wrapping_add((i as u64) << 9) + 0x2c) as u64
    }
}

/// 0x3d0b4: `(a0, a1, a2, a3..a7)`: calls 0x2c104 with `a0` sign-extended, `a1`, `a2` and the stacked `a3` to `a7`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d0b4")]
#[unsafe(link_section = ".text.fn_3d0b4")]
pub unsafe extern "C" fn call_scan_with_stacked_args(
    a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64,
) -> u64 {
    let rest = [a3, a4, a5, a6, a7];
    unsafe { names::scan_and_report(a0 as u16 as i16 as i64 as u64, a1, a2, rest.as_ptr() as u64) }
}

/// 0x3d0f0: `(mode)`: returns table entry +0x3068 for mode 2, +0x3080 for 1, else +0x3098.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d0f0")]
#[unsafe(link_section = ".text.fn_3d0f0")]
pub unsafe extern "C" fn table_for_mode(mode: u64) -> u64 {
    let base = unsafe { gp_slot!(-31216) };
    match mode {
        2 => base.wrapping_add(0x3068),
        1 => base.wrapping_add(0x3080),
        _ => base.wrapping_add(0x3098),
    }
}

/// Reads the byte at register `reg` of `dev` once the id check `check` (0x3d2a8) has passed, else returns `check`.
#[inline(always)]
unsafe fn read_l1_byte(check: i64, dev: u64, reg: u64) -> u64 {
    if check < 0 {
        return check as u64;
    }
    let mut buf = [0u8; 8];
    let r = unsafe { names::read_device_bytes(dev, reg, buf.as_mut_ptr() as u64, 1) };
    if r < 0 {
        return r as u64;
    }
    buf[0] as u64
}

/// 0x3d2ec: `(dev)`: the byte of L1 register 0x70d after the id check.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d2ec")]
#[unsafe(link_section = ".text.ovf.fn_3d2ec")]
pub unsafe extern "C" fn read_l1_reg_70d(dev: u64) -> u64 {
    unsafe { read_l1_byte(names::check_id(dev), dev, 0x70d) }
}

/// 0x3d334: `(dev)`: the byte of L1 register 0x70c after the id check.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d334")]
#[unsafe(link_section = ".text.ovf.fn_3d334")]
pub unsafe extern "C" fn read_l1_reg_70c(dev: u64) -> u64 {
    unsafe { read_l1_byte(names::check_id(dev), dev, 0x70c) }
}

/// 0x3d37c: `(dev)`: the byte of L1 register 0x70b after the id check, the same as 0x3d38c's tail.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d37c")]
#[unsafe(link_section = ".text.ovf.fn_3d37c")]
pub unsafe extern "C" fn read_l1_reg_70b(dev: u64) -> u64 {
    unsafe { read_l1_reg_after_check(names::check_id(dev), dev) }
}

/// 0x3d38c: `(check, dev)`: the tail of 0x3d37c, which reaches here by falling through with the id check in v0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d38c")]
#[unsafe(link_section = ".text.ovf.fn_3d38c")]
pub unsafe extern "C" fn read_l1_reg_after_check(check: i64, dev: u64) -> u64 {
    unsafe { read_l1_byte(check, dev, 0x70b) }
}

/// 0x3d4b4: `(n, words)`: returns 1 when more of the `n` words are nonzero than zero, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d4b4")]
#[unsafe(link_section = ".text.fn_3d4b4")]
pub unsafe extern "C" fn majority_nonzero_words(n: u64, words: u64) -> u64 {
    let n = n as i64;
    let (mut nz, mut z) = (0i64, 0i64);
    for i in 0..n {
        if unsafe { rd32(words.wrapping_add((i as u64) * 4)) } == 0 {
            z += 1;
        } else {
            nz += 1;
        }
    }
    (nz > z) as u64
}

/// 0x3dd44: `(dev)`: sets the low nibble of the word at +0x24 to bits 24 to 27 of `dev`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3dd44")]
#[unsafe(link_section = ".text.fn_3dd44")]
pub unsafe extern "C" fn set_low_nibble_from_address(dev: u64) {
    unsafe {
        let w = rd32(dev + 0x24) & 0xffff_fff0;
        wr32(dev + 0x24, w | ((dev >> 24) & 0xf) as u32);
    }
}

/// 0x3ec74: `(a, b)`: calls 0x112c4 with `a`, `b` and a record of the console printf and level 2.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ec74")]
#[unsafe(link_section = ".text.fn_3ec74")]
pub unsafe extern "C" fn print_error_nodes(a: u64, b: u64) -> u64 {
    let rec: [u64; 2] = [crate::code_at!(0x57844, names::console_printf) as u64, 2];
    unsafe { names::walk_error_nodes(a, b, rec.as_ptr() as u64) }
}

/// 0x3ecb8: `()`: calls 0x114fc with a record of the console printf and level 2.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ecb8")]
#[unsafe(link_section = ".text.fn_3ecb8")]
pub unsafe extern "C" fn print_all_error_nodes() -> u64 {
    let rec: [u64; 2] = [crate::code_at!(0x57844, names::console_printf) as u64, 2];
    unsafe { names::walk_error_nodes_quiet(rec.as_ptr() as u64) }
}

/// 0x434d8: `(key)`: returns the 16-byte record of the 14 whose word is `key`, plus 0x64aa0, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_434d8")]
#[unsafe(link_section = ".text.fn_434d8")]
pub unsafe extern "C" fn lookup_code_table_entry(key: u64) -> u64 {
    let b: u64 = 0xc000_0000_1fc7_4cc8;
    for i in 0..14u64 {
        let a = b.wrapping_add(16 * i);
        if unsafe { rd32(a.wrapping_add(0x64aa0)) } as i32 as i64 as u64 == key {
            return a.wrapping_add(0x64aa0);
        }
    }
    0
}

/// 0x46d68: `(table, key)`: returns the index of the first record with flag 1 and doubleword `key` at +0x40, or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46d68")]
#[unsafe(link_section = ".text.fn_46d68")]
pub unsafe extern "C" fn find_record_index(table: u64, key: u64) -> u64 {
    unsafe {
        let n = rd32(table + 8) as i32 as i64;
        if n <= 0 {
            return u64::MAX;
        }
        let end = table.wrapping_add((n as u64) << 9);
        let mut cur = table;
        let mut idx = 0u64;
        loop {
            if rd8(cur + 0x20) == 1 && rd64(cur + 0x40) == key {
                return idx;
            }
            cur = cur.wrapping_add(512);
            idx = idx.wrapping_add(1);
            if cur >= end {
                return u64::MAX;
            }
        }
    }
}

/// 0x46f2c: `(a, b)`: returns `a` OR `b` shifted left by four times what 0x238dc gives for `a`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46f2c")]
#[unsafe(link_section = ".text.ovf.fn_46f2c")]
pub unsafe extern "C" fn or_in_at_nibble_run(a: u64, b: u64) -> u64 {
    unsafe {
        let n = names::nibble_run(a);
        let sh = (((n as u32) << 2) as u64) & 63;
        a | (b << sh)
    }
}

/// The PROM's string pool, as the mapped window shows it.
const POOL_MAPPED: u64 = 0xc000_0000_1fc6_5fe8;

/// The local Hub's flag register, in the node-0 window.
const LOCAL_HUB_FLAG: u64 = NODE_WINDOW + 0x0100_0160;



/// 0x49634: `()`: prints the error nodes between two pool strings and returns what that returns.
#[inline(never)]
#[unsafe(export_name = "rb_fn_49634")]
#[unsafe(link_section = ".text.fn_49634")]
pub unsafe extern "C" fn dump_error_nodes_with_labels() -> u64 {
    unsafe { names::print_error_nodes(POOL_MAPPED + 0x48f8, POOL_MAPPED + 0x4920) }
}

/// 0x4af78: `(table)`: clears byte 40 of each 512-byte record whose byte 32 is 1 and whose word 36 lacks bit 28.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4af78")]
#[unsafe(link_section = ".text.ovf.fn_4af78")]
pub unsafe extern "C" fn clear_stale_entry_flags(table: u64) -> u64 {
    unsafe {
        let n = rd32(table + 8) as i32 as i64;
        let mut last = 0u64;
        for k in 0..n.max(0) as u64 {
            let rec = table.wrapping_add(k << 9);
            last = rd8(rec + 32) as u64;
            if last == 1 && rd32(rec + 36) & 0x1000_0000 == 0 {
                wr8(rec + 40, 0);
            }
        }
        last
    }
}

/// 0x4bcc4: `()`: returns zero.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4bcc4")]
#[unsafe(link_section = ".text.fn_4bcc4")]
pub unsafe extern "C" fn return_zero() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "move $v0, $zero", ".set pop")
}

/// 0x4ec64: `(dev, value)`: if the device at 0x3d2a8 answers, writes `value` as one byte at EEPROM offset 0x708.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ec64")]
#[unsafe(link_section = ".text.ovf.fn_4ec64")]
pub unsafe extern "C" fn write_eeprom_byte_after_check(dev: u64, value: u64) -> u64 {
    unsafe {
        let r = names::check_id(dev, value);
        if r < 0 {
            return r as u64;
        }
        let buf = [value as u8];
        let w = names::eeprom_write(dev, 0x708, buf.as_ptr() as u64, 1);
        if w < 0 { w as u64 } else { 0 }
    }
}

/// 0x4f0d0: `(dev, value)`: if the device at 0x3d2a8 answers, returns the byte at EEPROM offset 0x70a, or the error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4f0d0")]
#[unsafe(link_section = ".text.ovf.fn_4f0d0")]
pub unsafe extern "C" fn read_eeprom_byte_after_check(dev: u64, value: u64) -> u64 {
    unsafe {
        let r = names::check_id(dev, value);
        if r < 0 {
            return r as u64;
        }
        let mut buf = [0u8];
        let rd = names::read_device_bytes(dev, 0x70a, buf.as_mut_ptr() as u64, 1);
        if rd < 0 { rd as u64 } else { buf[0] as u64 }
    }
}

/// 0x5390c: `(dev, a, b, c)`: hub block write at 0x14c2c for the local node, with the same arguments.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5390c")]
#[unsafe(link_section = ".text.ovf.fn_5390c")]
pub unsafe extern "C" fn hub_block_write_local(dev: u64, a: u64, b: u64, c: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c();
        names::hub_block_write(dev, node, a, b, c)
    }
}

/// 0x53954: `(dev, a, b, c)`: hub block read at 0x14ed0 for the local node, with the same arguments.
#[inline(never)]
#[unsafe(export_name = "rb_fn_53954")]
#[unsafe(link_section = ".text.ovf.fn_53954")]
pub unsafe extern "C" fn hub_block_read_local(dev: u64, a: u64, b: u64, c: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c();
        names::hub_block_read(dev, node, a, b, c)
    }
}

/// 0x548fc: `()`: busy-waits 0x40000 passes, stores 0x81 at the pointer in its gp slot, returns that pointer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_548fc")]
#[unsafe(link_section = ".text.fn_548fc")]
pub unsafe extern "C" fn spin_then_store_flag() -> u64 {
    unsafe {
        names::spin_delay(0x40000);
        let p = gp_slot!(-29816);
        wr64(p, 0x81);
        p
    }
}

/// 0x54ecc: `(a0..a7)`: calls 0x2c104 with the local node, a0 and a1, and a pointer to a2..a7 as its argument block.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54ecc")]
#[unsafe(link_section = ".text.ovf.fn_54ecc")]
pub unsafe extern "C" fn report_with_local_node(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c() as u16 as i16 as i64 as u64;
        let rest = [a2, a3, a4, a5, a6, a7];
        names::scan_and_report(node, a0 as i32 as i64 as u64, a1, rest.as_ptr() as u64)
    }
}

/// 0x5aa28: `()`: returns -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5aa28")]
#[unsafe(link_section = ".text.fn_5aa28")]
pub unsafe extern "C" fn return_minus_one() -> u64 {
    naked_asm!(".set push", ".set noreorder", "jr $ra", "li $v0, -1", ".set pop")
}

/// 0x5acd4: `()`: clears bit 0 of the local Hub flag register and returns the new value.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5acd4")]
#[unsafe(link_section = ".text.fn_5acd4")]
pub unsafe extern "C" fn clear_local_hub_flag() -> u64 {
    unsafe {
        let v = rd64(LOCAL_HUB_FLAG) & !1;
        wr64(LOCAL_HUB_FLAG, v);
        v
    }
}

/// 0x5acfc: `()`: sets bit 0 of the local Hub flag register and returns the new value.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5acfc")]
#[unsafe(link_section = ".text.fn_5acfc")]
pub unsafe extern "C" fn set_local_hub_flag() -> u64 {
    unsafe {
        let v = rd64(LOCAL_HUB_FLAG) | 1;
        wr64(LOCAL_HUB_FLAG, v);
        v
    }
}

/// 0x5ad20: `(count)`: writes count times ten, divided by eight, to the local Hub count register.
/// Naked so the return register is left alone, as SGI's routine leaves it.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ad20")]
#[unsafe(link_section = ".text.fn_5ad20")]
pub unsafe extern "C" fn write_scaled_hub_count(count: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "li $a2, 10",
        "lui $a1, 0x9200",
        "dmultu $a0, $a2",
        "dsll $a1, $a1, 16",
        "ori $a1, $a1, 0x103",
        "dsll $a1, $a1, 16",
        "ori $a1, $a1, 0x100",
        "mflo $a0",
        "dsrl $a0, $a0, 3",
        "jr $ra",
        "sd $a0, 0($a1)",
        ".set pop"
    )
}

/// 0x5ae00: `(passes)`: spins on a one-instruction loop; the loop's length is SGI's, so a timed wait keeps its count.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ae00")]
#[unsafe(link_section = ".text.fn_5ae00")]
pub unsafe extern "C" fn spin_passes(passes: u64) {
    naked_asm!(".set push", ".set noreorder", "1: bnez $a0, 1b", "daddiu $a0, $a0, -1", "jr $ra", "nop", ".set pop")
}

/// 0x5ae10: `()`: returns coprocessor 0's EPC.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ae10")]
#[unsafe(link_section = ".text.fn_5ae10")]
pub unsafe extern "C" fn read_epc() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc0 $v0, $14", "jr $ra", "nop", ".set pop")
}

/// 0x5ae1c: `()`: returns coprocessor 0's BadVAddr.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ae1c")]
#[unsafe(link_section = ".text.fn_5ae1c")]
pub unsafe extern "C" fn read_bad_vaddr() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc0 $v0, $8", "jr $ra", "nop", ".set pop")
}

/// 0x5ae28: `()`: returns coprocessor 0's Cause.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ae28")]
#[unsafe(link_section = ".text.fn_5ae28")]
pub unsafe extern "C" fn read_cause() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc0 $v0, $13", "jr $ra", "nop", ".set pop")
}

/// 0x5ae4c: `()`: returns coprocessor 0's XContext.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ae4c")]
#[unsafe(link_section = ".text.fn_5ae4c")]
pub unsafe extern "C" fn read_xcontext() -> u64 {
    naked_asm!(".set push", ".set noreorder", "dmfc0 $v0, $20", "jr $ra", "nop", ".set pop")
}

/// 0x5ae58: `(value)`: writes coprocessor 0's XContext.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5ae58")]
#[unsafe(link_section = ".text.fn_5ae58")]
pub unsafe extern "C" fn write_xcontext(value: u64) {
    naked_asm!(".set push", ".set noreorder", "dmtc0 $a0, $20", "jr $ra", "nop", ".set pop")
}

/// 0x5af2c: `(_, ptr)`: stores FP register 1 at `ptr` when it is set, sets FP register 1 to 1, then tail-calls 0x5ae70 with 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5af2c")]
#[unsafe(link_section = ".text.ovf.fn_5af2c")]
pub unsafe extern "C" fn save_f1_then_save_context(_a0: u64, ptr: u64) -> u64 {
    unsafe {
        if ptr != 0 {
            let f1: u64;
            asm!("dmfc1 {v}, $f1", v = out(reg) f1, options(nostack));
            wr64(ptr, f1);
        }
        asm!("dmtc1 {v}, $f1", v = in(reg) 1u64, options(nostack));
        names::save_context(1)
    }
}
