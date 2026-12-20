//! The utility subsystem (see subsystems.tsv): bit and nibble helpers, a 64-word queue, a ring of 24-byte entries, the
//! next-byte reader of a doubleword stream and the timer-driven resume of a saved context. Scenarios are in
//! tools/promdiff/scenarios_ip35_util_1.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd32, rd64, wr16, wr32, wr64, wr8};

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

/// `lh` of `a + OFF` into an `i32`: the compiler's own load of a signed halfword is a `lhu` and two shifts.
#[inline(always)]
unsafe fn rd16s<const OFF: i32>(a: u64) -> i32 {
    unsafe {
        let v: i32;
        #[cfg(target_endian = "big")]
        asm!("lh {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lh_at(a.wrapping_add(OFF as i64 as u64)) as i32;
        }
        v
    }
}

/// `lw` of `a + OFF` into an `i64`, so a returned word needs no extra `sll` to canonicalise it.
#[inline(always)]
unsafe fn rd32s<const OFF: i32>(a: u64) -> i64 {
    unsafe {
        let v: i64;
        #[cfg(target_endian = "big")]
        asm!("lw {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        #[cfg(target_endian = "little")]
        {
            v = crate::hw::lw_at(a.wrapping_add(OFF as i64 as u64)) as i64;
        }
        v
    }
}

/// `lbu` of `a + OFF`; the compiler's volatile byte load adds a redundant `andi`.
#[inline(always)]
unsafe fn rd8z<const OFF: i32>(a: u64) -> u64 {
    unsafe {
        let v: u64;
        asm!("lbu {v}, {o}({a})", v = out(reg) v, a = in(reg) a, o = const OFF, options(readonly, nostack, preserves_flags));
        v
    }
}

/// `addiu v + 1` as an `i32`: the same add in Rust gets an extra `sll` to narrow it.
#[inline(always)]
fn add1(v: u64) -> i32 {
    let n: i32;
    unsafe { asm!("addiu {o}, {i}, 1", o = out(reg) n, i = in(reg) v, options(pure, nomem, nostack)) };
    n
}

unsafe extern "C" {
    fn fn_313dc(node: u64, flags: u64);
    fn fn_64be8(dst: u64, src: u64, n: u64);
    fn fn_6b5d0() -> u64;
    fn fn_6b73c() -> u64;
    fn fn_6b79c(microseconds: u64);
    fn fn_6b8f4(context: u64, value: u64);
}

/// 0x1ec20: Takes the entry with the smallest wake time (the first of equals) from the list at `list`, waits on the timer
/// until that time, removes the entry and resumes its saved context (0x6b8f4, value 1). The list is a count word at +0 and
/// that many 112-byte entries from +8: the wake time in microseconds, then the 104-byte context.
#[unsafe(export_name = "rb_fn_1ec20")]
#[unsafe(link_section = ".text.fn_1ec20")]
#[inline(never)]
pub unsafe extern "C" fn resume_earliest_sleeper(list: u64) {
    unsafe {
        let now = fn_6b73c();
        let count = rd32(list) as i32;
        let mut best = list;
        let mut best_index = 0i32;
        let mut wake = rd64(list + 8);
        let mut e = list;
        let mut i = 1i32;
        while i < count {
            e = e.wrapping_add(112);
            let w = rd64(e + 8);
            if w < wake {
                wake = w;
                best = e;
                best_index = i;
            }
            i += 1;
        }
        if now < wake {
            fn_6b79c(wake - now);
        }
        let mut context = MaybeUninit::<[u64; 13]>::uninit();
        fn_64be8(context.as_mut_ptr() as u64, best + 16, 104);
        let left = (rd32(list) as i32).wrapping_sub(1);
        wr32(list, left as u32);
        fn_64be8(best + 8, best + 120, (left.wrapping_sub(best_index) as i64 as u64).wrapping_mul(112));
        fn_6b8f4(context.as_ptr() as u64, 1);
    }
}

/// 0x20e6c: `w` with nibble `n` (taken modulo 16) replaced by `v` shifted into place, not masked to a nibble.
#[unsafe(export_name = "rb_fn_20e6c")]
#[unsafe(link_section = ".text.fn_20e6c")]
#[inline(never)]
pub unsafe extern "C" fn set_nibble(w: u64, n: u64, v: u64) -> u64 {
    unsafe {
        let s: u32;
        asm!("sll {o}, {i}, 2", o = out(reg) s, i = in(reg) n, options(pure, nomem, nostack));
        let m = 0xFu64 << (s & 63);
        let not_m: u64;
        // `nor` with zero: the compiler spells a 64-bit NOT as a constant and an `xor`.
        asm!("nor {o}, {i}, $zero", o = out(reg) not_m, i = in(reg) m, options(pure, nomem, nostack));
        (w & not_m) | (v << (s & 63))
    }
}

/// 0x21914: Steps the word at `p` by one, storing the stepped value first; 265 and above then store 0 over it.
#[unsafe(export_name = "rb_fn_21914")]
#[unsafe(link_section = ".text.fn_21914")]
#[inline(never)]
pub unsafe extern "C" fn step_counter_wrap(p: u64) {
    unsafe {
        let v = rd32(p) as i32;
        wr32(p, v.wrapping_add(1) as u32);
        if v >= 265 {
            wr32(p, 0);
        }
    }
}

/// A queue is a tail index at +0 and a head index at +2 (halfwords), then 64 words from +4; both indexes wrap modulo 64.
/// 0x23470: Pushes `v` at the tail index, which then moves on.
#[unsafe(export_name = "rb_fn_23470")]
#[unsafe(link_section = ".text.fn_23470")]
#[inline(never)]
pub unsafe extern "C" fn queue_push(q: u64, v: u32) {
    unsafe {
        let t = rd16s::<0>(q) as i64 as u64;
        wr16(q, add1(t) as u16);
        wr32(q.wrapping_add(t << 2) + 4, v);
        wr16(q, (rd16s::<0>(q) % 64) as u16);
    }
}

/// 0x234ac: 1 when bit `n` of the bitmap of doublewords at `map` is clear, 0 when it is set or `n` is -1.
#[unsafe(export_name = "rb_fn_234ac")]
#[unsafe(link_section = ".text.fn_234ac")]
#[inline(never)]
pub unsafe extern "C" fn bit_is_clear(n: i64, map: u64) -> u64 {
    unsafe {
        if n == -1 {
            return 0;
        }
        let k = n as i32;
        let w = rd64(map.wrapping_add(((k / 64) as i64 as u64) << 3));
        ((w >> ((k % 64) as u32 & 63)) & 1 == 0) as u64
    }
}

/// 0x234fc: Takes the word at the head index of the queue `q`; the head then moves on.
#[unsafe(export_name = "rb_fn_234fc")]
#[unsafe(link_section = ".text.fn_234fc")]
#[inline(never)]
pub unsafe extern "C" fn queue_pop(q: u64) -> i64 {
    unsafe {
        let h = rd16s::<2>(q) as i64 as u64;
        wr16(q + 2, add1(h) as u16);
        let v = rd32s::<4>(q.wrapping_add(h << 2));
        wr16(q + 2, (rd16s::<2>(q) % 64) as u16);
        v
    }
}

/// 0x23550: Empties the queue `q`: both indexes 0 and every word -1.
#[unsafe(export_name = "rb_fn_23550")]
#[unsafe(link_section = ".text.fn_23550")]
#[inline(never)]
pub unsafe extern "C" fn queue_clear(q: u64) {
    unsafe {
        wr16(q, 0);
        wr16(q + 2, 0);
        // The store sits in the branch's delay slot, as in SGI's loop; Rust alone needs one more instruction.
        asm!(
            ".set push", ".set noreorder",
            "2: daddiu {p}, {p}, 4", "bne {p}, {end}, 2b", "sw {fill}, 0({p})",
            ".set pop",
            p = inout(reg) q => _, end = in(reg) q + 256, fill = in(reg) -1i32,
            options(nostack)
        );
    }
}

/// 0x26dc4: Copies the entry the byte at `q`+1 indexes (24 bytes each from `q`+8: a word, then two doublewords) to
/// `out`, and steps that byte modulo 128; the byte is stored twice, unmasked then masked.
#[unsafe(export_name = "rb_fn_26dc4")]
#[unsafe(link_section = ".text.fn_26dc4")]
#[inline(never)]
pub unsafe extern "C" fn ring_take(q: u64, out: u64) {
    unsafe {
        let i = rd8z::<1>(q);
        let e = q.wrapping_add(i * 24);
        let w = rd32(e + 8);
        let a = rd64(e + 16);
        let n = add1(i);
        wr8(q + 1, n as u8);
        let b = rd64(e + 24);
        wr8(q + 1, (n & 0x7F) as u8);
        wr64(out + 16, b);
        wr64(out + 8, a);
        wr32(out, w);
    }
}

/// 0x27484: 0 when nibble 0 of `w` is 0, else the index of the first zero nibble from nibble 1 up (no end when there is
/// none: the shift wraps and the loop goes on).
#[unsafe(export_name = "rb_fn_27484")]
#[unsafe(link_section = ".text.fn_27484")]
#[inline(never)]
pub unsafe extern "C" fn first_zero_nibble(w: u64) -> u64 {
    if w & 0xF == 0 {
        return 0;
    }
    let mut s = 0u32;
    let mut n = 0u64;
    loop {
        s += 4;
        n += 1;
        if w & (0xFu64 << (s & 63)) == 0 {
            return n;
        }
    }
}

/// 0x2cf80: Reports the memory ECC errors (0x313dc) of the node whose number the local block gives (0x6b5d0), with flags 0.
#[unsafe(export_name = "rb_fn_2cf80")]
#[unsafe(link_section = ".text.fn_2cf80")]
#[inline(never)]
pub unsafe extern "C" fn report_local_ecc_errors() {
    unsafe { fn_313dc(fn_6b5d0(), 0) }
}

/// 0x3c954: The next byte of a stream of big-endian doublewords. The state is at the block `*(gp - 30520)` points to: the
/// bytes left in the current word (+23328), the word (+23320, shifted up as bytes go out) and the address of the next
/// doubleword (+23312, read when none is left).
#[unsafe(export_name = "rb_fn_3c954")]
#[unsafe(link_section = ".text.fn_3c954")]
#[inline(never)]
pub unsafe extern "C" fn next_stream_byte() -> u64 {
    unsafe {
        let s = g!(-30520);
        let mut left = rd32(s + 23328) as i32;
        let mut w = rd64(s + 23320);
        if left == 0 {
            let p = rd64(s + 23312);
            w = rd64(p);
            left = 8;
            wr64(s + 23312, p + 8);
        }
        wr32(s + 23328, (left - 1) as u32);
        wr64(s + 23320, w << 8);
        w >> 56
    }
}

/// Two zero words (nops) that run on into 0x6b530.
#[used]
#[unsafe(export_name = "rb_fn_6b528")]
#[unsafe(link_section = ".text.fn_6b528")]
pub static PAD_6B528: [u32; 2] = [0; 2];

/// Twelve zero words (nops) that run on into 0x4980.
#[used]
#[unsafe(export_name = "rb_fn_04950")]
#[unsafe(link_section = ".text.fn_04950")]
pub static PAD_04950: [u32; 12] = [0; 12];
