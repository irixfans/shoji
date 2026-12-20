//! Leaf routines that the earlier packages kept as SGI's instructions, now in Rust: record and string helpers, a bit setter, a
//! zeroing loop and the CP0 reads that name a cache size. Each is checked against SGI's by the differential harness
//! (scenarios_io6.py, group r). Spec: docs/research/specs/spec-io6prom-i.md.

#![allow(dead_code)]

use core::arch::asm;

use crate::hw::{gl, rd16, rd16s, rd32s, rd64, rd8, sx, wr32, wr64, wr8};

const GLOBALS_D: u64 = 0xc000_0000_11ec_5070;
const GLOBALS_E: u64 = 0xc000_0000_11eb_d070;
const HUB_REG_20: u64 = 0x9200_0000_0100_0020;
const COUNTER: u64 = 0x9200_0000_0103_0100;

// 0x2a870: the word at offset 28 of a record, sign-extended.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a870")]
#[unsafe(link_section = ".text.ovf.fn_2a870")]
pub unsafe extern "C" fn word_28(p: u64) -> u64 { unsafe { sx(rd32s(p + 28)) } }

// 0x7ec30: does nothing; a stand-in for a hook this build has no use for.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7ec30")]
#[unsafe(link_section = ".text.fn_7ec30")]
pub unsafe extern "C" fn nothing() {}

// 0x6160c: the byte at an index (taken as 32 bits) into a table, or 0 for no table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6160c")]
#[unsafe(link_section = ".text.ovf.fn_6160c")]
pub unsafe extern "C" fn table_byte(table: u64, index: u64) -> u64 {
    unsafe { if table == 0 { 0 } else { rd8(table + (index as u32 as u64)) as u64 } }
}

// 0x47f54: where a character first occurs in a string, the end mark included when the character is 0; 0 when it does not.
#[inline(never)]
#[unsafe(export_name = "rb_fn_47f54")]
#[unsafe(link_section = ".text.ovf.fn_47f54")]
pub unsafe extern "C" fn str_first(s: u64, c: u64) -> u64 {
    unsafe {
        let mut p = s;
        loop {
            let b = rd8(p);
            if c == b as u64 {
                return p;
            }
            if b == 0 {
                return 0;
            }
            p += 1;
        }
    }
}

// 0x7140c: where a character first occurs before the end mark of a string (the mark itself never matches); 0 when it does not.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7140c")]
#[unsafe(link_section = ".text.ovf.fn_7140c")]
pub unsafe extern "C" fn str_find(s: u64, c: u64) -> u64 {
    unsafe {
        let mut p = s;
        let mut b = rd8(p);
        if b == 0 {
            return 0;
        }
        loop {
            if c == b as u64 {
                return p;
            }
            b = rd8(p + 1);
            if b == 0 {
                return 0;
            }
            p += 1;
        }
    }
}

// 0x6e180: clears three fields of the monitor's global block, a word, a doubleword and a word, in that order.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6e180")]
#[unsafe(link_section = ".text.ovf.fn_6e180")]
pub unsafe extern "C" fn clear_fields_a() {
    unsafe {
        wr32(GLOBALS_D + 2264, 0);
        wr64(GLOBALS_D + 2256, 0);
        wr32(GLOBALS_D + 2248, 0);
    }
}

// 0x6e450: clears four doublewords of another block of the monitor's globals.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6e450")]
#[unsafe(link_section = ".text.ovf.fn_6e450")]
pub unsafe extern "C" fn clear_fields_b() {
    unsafe {
        wr64(GLOBALS_E + 11888, 0);
        wr64(GLOBALS_E + 11896, 0);
        wr64(GLOBALS_E + 11872, 0);
        wr64(GLOBALS_E + 11880, 0);
    }
}

// 0x72e50: sets the bit (byte at +24 of the record) + 10 in a 32-bit mask and stores it where the third argument points.
#[inline(never)]
#[unsafe(export_name = "rb_fn_72e50")]
#[unsafe(link_section = ".text.ovf.fn_72e50")]
pub unsafe extern "C" fn set_slot_bit(rec: u64, out: u64, _unused: u64, mask: u64) {
    unsafe {
        let bit = (rd8(rec + 24) as u32).wrapping_add(10);
        wr32(out, (mask as u32) | (1u32 << (bit & 31)));
    }
}

// 0x7961c: clears the first two bytes of a table, then the words around its 256 slots of 24 bytes (each slot's fields at +8, +16 and +24).
#[inline(never)]
#[unsafe(export_name = "rb_fn_7961c")]
#[unsafe(link_section = ".text.ovf.fn_7961c")]
pub unsafe extern "C" fn clear_slot_table(p: u64) {
    unsafe {
        wr8(p, 0);
        wr8(p + 1, 0);
        let mut q = p;
        while q != p + 6144 {
            wr32(q + 24, 0);
            wr64(q + 16, 0);
            wr64(q + 8, 0);
            q += 24;
        }
    }
}

// 0x7e730: the doubleword at a fixed register address of the node.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7e730")]
#[unsafe(link_section = ".text.ovf.fn_7e730")]
pub unsafe extern "C" fn node_register_20() -> u64 { unsafe { rd64(HUB_REG_20) } }

// 0x7d940: replaces the CP0 Status register and returns what it held.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7d940")]
#[unsafe(link_section = ".text.fn_7d940")]
pub unsafe extern "C" fn swap_status(new: u64) -> u64 {
    let old: u64;
    unsafe { asm!("mfc0 {o}, $12", "nop", "mtc0 {n}, $12", "nop", o = out(reg) old, n = in(reg) new) };
    old
}

// 0x7dfd0, 0x7dff0 and 0x7e014: the secondary cache size, the instruction cache size and the data cache size in bytes, from CP0 Config.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7dfd0")]
#[unsafe(link_section = ".text.fn_7dfd0")]
pub unsafe extern "C" fn secondary_cache_bytes() -> u64 {
    let cfg: u64;
    unsafe { asm!("mfc0 $2, $16", out("$2") cfg) };
    1u64 << (((cfg & 0x7_0000) >> 16) + 19)
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7dff0")]
#[unsafe(link_section = ".text.fn_7dff0")]
pub unsafe extern "C" fn icache_bytes() -> u64 {
    let cfg: u64;
    unsafe { asm!("mfc0 $2, $16", out("$2") cfg) };
    1u64 << (((cfg & (7 << 29)) >> 29) + 12)
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7e014")]
#[unsafe(link_section = ".text.fn_7e014")]
pub unsafe extern "C" fn dcache_bytes() -> u64 {
    let cfg: u64;
    unsafe { asm!("mfc0 $2, $16", out("$2") cfg) };
    1u64 << (((cfg & 0x1c00_0000) >> 26) + 12)
}

// 0x7d9e0, 0x7e900, 0x7e90c, 0x7e918, 0x7e924, 0x7e930: single CP0 moves (Count, EPC, BadVAddr, Cause, LLAddr read, LLAddr write).
#[inline(never)]
#[unsafe(export_name = "rb_fn_7d9e0")]
#[unsafe(link_section = ".text.fn_7d9e0")]
pub unsafe extern "C" fn cp0_count() -> u64 {
    let v: u64;
    unsafe { asm!("mfc0 {0}, $9", out(reg) v) };
    v
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7e900")]
#[unsafe(link_section = ".text.fn_7e900")]
pub unsafe extern "C" fn cp0_epc() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc0 {0}, $14", out(reg) v) };
    v
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7e90c")]
#[unsafe(link_section = ".text.fn_7e90c")]
pub unsafe extern "C" fn cp0_badvaddr() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc0 {0}, $8", out(reg) v) };
    v
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7e918")]
#[unsafe(link_section = ".text.fn_7e918")]
pub unsafe extern "C" fn cp0_cause() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc0 {0}, $13", out(reg) v) };
    v
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7e924")]
#[unsafe(link_section = ".text.fn_7e924")]
pub unsafe extern "C" fn cp0_lladdr() -> u64 {
    let v: u64;
    unsafe { asm!("dmfc0 {0}, $17", out(reg) v) };
    v
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_7e930")]
#[unsafe(link_section = ".text.fn_7e930")]
pub unsafe extern "C" fn set_cp0_lladdr(v: u64) {
    unsafe { asm!("dmtc0 {0}, $17", in(reg) v) };
}

// 0x3ebd4: from the halfword-scaled word at +104 of a record, four words at +116, +120, +124 and +128 (the base plus 0x100, 0x10000, 0x10100 and 0x20000).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ebd4")]
#[unsafe(link_section = ".text.fn_3ebd4")]
pub unsafe extern "C" fn fill_window_words(rec: u64) {
    unsafe {
        let base = (rd32s(rec + 104) as u32) << 16;
        wr32(rec + 128, base.wrapping_add(0x2_0000));
        wr32(rec + 124, base.wrapping_add(0x1_0100));
        wr32(rec + 120, base.wrapping_add(0x1_0000));
        wr32(rec + 116, base.wrapping_add(0x100));
    }
}

// 0x73960: compares two strings byte by byte and gives the difference of the first bytes that differ (0 for equal strings).
#[inline(never)]
#[unsafe(export_name = "rb_fn_73960")]
#[unsafe(link_section = ".text.ovf.fn_73960")]
pub unsafe extern "C" fn str_diff(a: u64, b: u64) -> u64 {
    unsafe {
        let (mut p, mut q) = (a, b);
        loop {
            let (x, y) = (rd8(p) as i32, rd8(q) as i32);
            if x != y {
                return sx(x - y);
            }
            if x == 0 {
                return 0;
            }
            p += 1;
            q += 1;
        }
    }
}

// 0xb494: a flag byte of the table entry for an index says whether its second byte replaces the index.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0b494")]
#[unsafe(link_section = ".text.ovf.fn_0b494")]
pub unsafe extern "C" fn mapped_index(i: u64) -> u64 {
    unsafe {
        let p = gl(0x11ca, -12984).wrapping_add(i);
        if rd8(p + 18081) & 1 != 0 { rd8(p + 18338) as u64 } else { i }
    }
}

// 0xeadc: the entry of the list at the head word of the pointer table (offset 0x1018) whose key at +48 equals the argument, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0eadc")]
#[unsafe(link_section = ".text.ovf.fn_0eadc")]
pub unsafe extern "C" fn find_by_key(key: u64) -> u64 {
    unsafe {
        let mut e = rd64(0xa800_0000_0000_1000 + 0x18);
        while e != 0 {
            if rd64(e + 48) == key {
                return e;
            }
            e = rd64(e + 24);
        }
        0
    }
}

// 0x46cf8: entry i (below 20) of a table of doublewords in the monitor's data, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46cf8")]
#[unsafe(link_section = ".text.fn_46cf8")]
pub unsafe extern "C" fn table_entry_20(i: u64) -> u64 {
    unsafe { if i < 20 { rd64(gl(0x11cb, 20592) + 0x20_bdc8 + i * 8) } else { 0 } }
}

// 0x7eb6c: the node's real-time counter scaled by 8 and divided by 10.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7eb6c")]
#[unsafe(link_section = ".text.ovf.fn_7eb6c")]
pub unsafe extern "C" fn counter_scaled() -> u64 { unsafe { (rd64(COUNTER) << 3) / 10 } }

// 0x47d80: 31 minus the number of left shifts that move a 32-bit number's top set bit into the sign (0 for 0, 31 when the number is not positive).
#[inline(never)]
#[unsafe(export_name = "rb_fn_47d80")]
#[unsafe(link_section = ".text.ovf.fn_47d80")]
pub unsafe extern "C" fn bit_index(x: u64) -> u64 {
    if x == 0 {
        return 0;
    }
    let mut n = 0i32;
    if (x as i64) > 0 {
        let mut v = x;
        loop {
            v = sx((v as u32 as i32) << 1);
            n += 1;
            if (v as i64) <= 0 {
                break;
            }
        }
    }
    sx(31 - n)
}

// 0x513a0: reads a doubleword of node `x`'s register block, uses it and a word beyond it to find a second doubleword, and tags that with the node number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_513a0")]
#[unsafe(link_section = ".text.ovf.fn_513a0")]
pub unsafe extern "C" fn node_table_word(x: u64) -> u64 {
    unsafe {
        let hi = x << 32;
        let base = hi.wrapping_add((-53i64 as u64) << 57);
        let q = base | (rd64((base | 0x2000) + 72) & 0xff_ffff_ffff);
        let off = sx(rd32s(q + 16));
        rd64(q.wrapping_add(off)) | hi
    }
}

// 0x6f6cc: 1 when the record the globals point to exists and its byte at +112 is 3.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6f6cc")]
#[unsafe(link_section = ".text.ovf.fn_6f6cc")]
pub unsafe extern "C" fn record_kind_is_3() -> u64 {
    unsafe {
        let rec = rd64(gl(0x11f4, 20592) + 24024);
        (rec != 0 && rd8(rec + 112) == 3) as u64
    }
}

// 0xd04: the position (1 to 32) of the lowest set bit of a 32-bit mask, 0 for none; the scan tests the mask against a sign-extended 1 << (n mod 32).
#[inline(never)]
#[unsafe(export_name = "rb_fn_00d04")]
#[unsafe(link_section = ".text.ovf.fn_00d04")]
pub unsafe extern "C" fn lowest_bit(x: u64) -> u64 {
    if x == 0 {
        return 0;
    }
    let mut n = 0u32;
    if x & 1 == 0 {
        loop {
            n += 1;
            if x & sx((1u32 << (n & 31)) as i32) != 0 {
                break;
            }
        }
    }
    (n + 1) as u64
}

// 0x69938: compares up to n bytes of two strings (n taken as 32 bits, none for 0 or below) and gives the difference of the first bytes that differ; stops at an end mark.
#[inline(never)]
#[unsafe(export_name = "rb_fn_69938")]
#[unsafe(link_section = ".text.ovf.fn_69938")]
pub unsafe extern "C" fn str_diff_n(a: u64, b: u64, n: u64) -> u64 {
    unsafe {
        let (mut p, mut q, mut left) = (a, b, n as i32);
        loop {
            left = left.wrapping_sub(1);
            if left < 0 {
                return 0;
            }
            let (x, y) = (rd8(p) as i32, rd8(q) as i32);
            q += 1;
            if x != y {
                return sx(x - y);
            }
            if x == 0 {
                return 0;
            }
            p += 1;
        }
    }
}

// 0x2edb0: 1 when a table of 24-byte entries in the globals (in use while the first word is not 0) holds the key at +16.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2edb0")]
#[unsafe(link_section = ".text.fn_2edb0")]
pub unsafe extern "C" fn table_has_key(key: u64) -> u64 {
    unsafe {
        let mut e = gl(0x11ca, 19784) + 9960;
        if rd32s(e) == 0 {
            return 0;
        }
        loop {
            if rd64(e + 16) == key {
                return 1;
            }
            if rd32s(e + 24) == 0 {
                return 0;
            }
            e += 24;
        }
    }
}

// 0x620a0: a mask of 1 << (halfword at +40 of each of the globals' 32-byte entries, as many as the count word says), stored as a doubleword at +16 of the argument.
#[inline(never)]
#[unsafe(export_name = "rb_fn_620a0")]
#[unsafe(link_section = ".text.ovf.fn_620a0")]
pub unsafe extern "C" fn entry_bit_mask(out: u64) {
    unsafe {
        let g = gl(0x11cb, 20592);
        let count = rd32s(g + 1328);
        let mut mask = 0u64;
        for k in 0..count.max(0) as u64 {
            mask |= sx((1u32 << (rd16s(g + 1368 + 32 * k) as u32 & 31)) as i32);
        }
        wr64(out + 16, mask);
    }
}

// 0x7e18c: index-invalidates the secondary cache by lines of 128 bytes, up to the size half of a word in the globals (twice per line, the second at an odd address).
#[inline(never)]
#[unsafe(export_name = "rb_fn_7e18c")]
#[unsafe(link_section = ".text.fn_7e18c")]
pub unsafe extern "C" fn invalidate_cache() {
    unsafe {
        let start = 21u64 << 59;
        let end = start + ((rd32s(gl(0x11f5, -13376)) as u32 >> 1) as u64);
        let mut p = start;
        loop {
            p += 128;
            let more = p < end;
            asm!("cache 3, -128({0})", in(reg) p);
            asm!("cache 3, -127({0})", in(reg) p);
            if !more {
                break;
            }
        }
    }
}

// 0x7b520: follows a chain of records from the argument for the first whose byte at +5 equals the key; a record's first word is the link (0 ends the chain), made into the next address with the node number kept from the current one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_7b520")]
#[unsafe(link_section = ".text.ovf.fn_7b520")]
pub unsafe extern "C" fn find_in_chain(start: u64, key: u64) -> u64 {
    unsafe {
        let mut p = start;
        if p == 0 {
            return 0;
        }
        loop {
            if rd8(p + 5) as u64 == key {
                return p;
            }
            let link = rd32s(p);
            if link == 0 {
                return 0;
            }
            let node = ((p >> 32) & 0xff) << 32;
            p = (-53i64 as u64) << 57 | (0xff_ffff_ffff & sx(link).wrapping_add(node));
            if p == 0 {
                return 0;
            }
        }
    }
}

// 0x1c830: finds the next free slot (1 to 7, wrapping) after the one the word for entry `i` names, in the table of 8 slots per entry; stores it there and returns slot | i << 3, or 0 when the search comes back to where it began.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c830")]
#[unsafe(link_section = ".text.ovf.fn_1c830")]
pub unsafe extern "C" fn next_free_slot(base: u64, i: u64) -> u64 {
    unsafe {
        let word = base + (i << 2);
        let cur = rd32s(word + 128) as i64;
        let mut s = cur;
        loop {
            s = (s as i32).wrapping_add(1) as i64;
            if 7 < s {
                s = 1;
            }
            if rd64(base + (((s as u64).wrapping_add(i << 3)) << 3) + 192) == 0 {
                wr32(word + 128, s as u32);
                return (s as u64) | sx(((i as u32) << 3) as i32);
            }
            if cur == s {
                return 0;
            }
        }
    }
}

// 0x1f6ec: reverses the bytes of each 32-bit word of a buffer, n / 4 words (n taken as 32 bits).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1f6ec")]
#[unsafe(link_section = ".text.fn_1f6ec")]
pub unsafe extern "C" fn swap_words(buf: u64, n: u64) {
    unsafe {
        let t = if (n as i64) < 0 { sx((n as i32).wrapping_add(3)) } else { n };
        let count = (t as i32) >> 2;
        let mut p = buf;
        for _ in 0..count.max(0) {
            let w = rd32s(p) as u32;
            wr8(p, w as u8);
            wr8(p + 3, (w >> 24) as u8);
            wr8(p + 1, (w >> 8) as u8);
            wr8(p + 2, (w >> 16) as u8);
            p += 4;
        }
    }
}

// 0x6f17c: copies one global doubleword to another and, while a third is 0, points it at a fixed address.
#[inline(never)]
#[unsafe(export_name = "rb_fn_6f17c")]
#[unsafe(link_section = ".text.fn_6f17c")]
pub unsafe extern "C" fn init_pointers() {
    unsafe {
        let g = gl(0x11ec, -12176);
        let cur = rd64(g + 20592);
        let src = rd64(gl(0x11ca, 19784) + 1216);
        wr64(g + 15800, src);
        if cur == 0 {
            wr64(g + 20592, gl(0x11c3, 30464));
        }
    }
}

// 0x738e8: clears a word of the globals and then the doublewords at +8 and +16 of each of 32 16-byte slots of another table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_738e8")]
#[unsafe(link_section = ".text.fn_738e8")]
pub unsafe extern "C" fn clear_slot_pairs() {
    unsafe {
        wr32(gl(0x11eb, 20592) + 12304, 0);
        let t = gl(0x11cb, 20592) + 0x20_0000;
        for k in 1..=32u64 {
            wr64(t + 16 * k + 12304, 0);
            wr64(t + 16 * k + 12296, 0);
        }
    }
}

// 0x763dc: finds a record through a node's register block (as 0x513a0 does), reads the size of a section there, and copies the word at the next 8-byte boundary after it (plus 16) eight bytes up; returns that address.
#[inline(never)]
#[unsafe(export_name = "rb_fn_763dc")]
#[unsafe(link_section = ".text.ovf.fn_763dc")]
pub unsafe extern "C" fn copy_section_word(x: u64) -> u64 {
    unsafe {
        const MASK: u64 = 0xff_ffff_ffff;
        let tag = (-53i64 as u64) << 57;
        let hi = x << 32;
        let base = tag.wrapping_add(hi);
        let q = base | (rd64((base | 0x2000) + 72) & MASK);
        let rec = sx(rd32s(q + 12)).wrapping_add(q);
        let size = sx(rd32s(rec + 16).wrapping_add(7)) & !7u64;
        let p = tag | (MASK & hi.wrapping_add(size).wrapping_add(16));
        wr32(p + 8, rd32s(p) as u32);
        p
    }
}

// 0x49fb8: the address of the first of the five 16-byte slots in the globals that is in use (a positive first word) and carries the halfword tag at +4, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_49fb8")]
#[unsafe(link_section = ".text.fn_49fb8")]
pub unsafe extern "C" fn find_slot_by_tag(tag: u64) -> u64 {
    unsafe {
        let first = gl(0x11cb, 20592) + 0x21_0000 - 12160;
        for k in 0..5u64 {
            let s = first + 16 * k;
            if rd32s(s) > 0 && rd16(s + 4) as u64 == tag {
                return s;
            }
        }
        0
    }
}

// 0x749b4: the byte at an index (32 bits) of the table the globals point to, 0 when there is none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_749b4")]
#[unsafe(link_section = ".text.ovf.fn_749b4")]
pub unsafe extern "C" fn global_table_byte(index: u64) -> u64 {
    unsafe {
        let table = rd64(gl(0x11cb, 20592) + 120);
        if table == 0 { 0 } else { rd8(table + (index as u32 as u64)) as u64 }
    }
}
