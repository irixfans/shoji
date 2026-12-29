//! SGI's libc string and memory routines. RAM stores are compared, so they
//! keep the stock order and width: everything goes through the volatile accessors in `ram`,
//! whose partial-word stores are the only assembly.

use ram::{head_copy, head_zero, lbu, lhu, lw, sb, sh, sw, Quiet};

/// Character classes and case swaps (0x8105f200, 0x202 bytes). Byte c + 1 is
/// the class of character c: 1 upper, 2 lower, 4 digit, 8 space, 0x10
/// punctuation, 0x20 control, 0x40 blank, 0x80 hex digit. Byte c + 0x102 is c
/// with its case swapped, or c itself.
pub static CTYPE: [u8; 0x202] = [
    0x00, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x28, 0x28, 0x28, 0x28, 0x28, 0x20,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x48, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x84, 0x84, 0x84, 0x84, 0x84, 0x84, 0x84, 0x84, 0x84, 0x84, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
    0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02,
    0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x10, 0x10, 0x10, 0x10,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
    0x20, 0x40, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
    0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
    0x01, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02,
    0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02, 0x02,
    0x02, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
    0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d,
    0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d,
    0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d,
    0x3e, 0x3f, 0x40, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d,
    0x6e, 0x6f, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x5b, 0x5c, 0x5d,
    0x5e, 0x5f, 0x60, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d,
    0x4e, 0x4f, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x7b, 0x7c, 0x7d,
    0x7e, 0x7f, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8d,
    0x8e, 0x8f, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9d,
    0x9e, 0x9f, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad,
    0xae, 0xaf, 0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb, 0xbc, 0xbd,
    0xbe, 0xbf, 0xe0, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xeb, 0xec, 0xed,
    0xee, 0xef, 0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xd7, 0xf8, 0xf9, 0xfa, 0xfb, 0xfc, 0xfd,
    0xfe, 0xdf, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xcb, 0xcc, 0xcd,
    0xce, 0xcf, 0xd0, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xf7, 0xd8, 0xd9, 0xda, 0xdb, 0xdc, 0xdd,
    0xde, 0xff,
];

/// Class byte of character `c` (-1 for end of file); 0 outside that range.
pub fn ctype_flags(c: i32) -> u32 {
    CTYPE.get(c.wrapping_add(1) as usize).copied().unwrap_or(0) as u32
}

/// Case-folds an upper-case letter through the swap table; anything else is
/// returned unchanged. (The stock name says upper; the table maps upper to lower.)
// Stays a call as in SGI's: resetenv's flash timing depends on the instruction count of the compares.
#[inline(never)]
pub fn to_upper_via_table(c: i32) -> i32 {
    if ctype_flags(c) & 1 != 0 { CTYPE[(c + 0x102) as usize] as i32 } else { c }
}

/// 0 when the strings are equal ignoring case, else the difference of the
/// first differing folded characters.
pub fn strcasecmp(s1: *const u8, s2: *const u8) -> i32 {
    let (a, b) = (s1 as u32, s2 as u32);
    let mut i = 0;
    loop {
        let c1 = to_upper_via_table(lbu(a + i) as i32);
        let c2 = to_upper_via_table(lbu(b + i) as i32);
        if c1 != c2 {
            return c1 - c2;
        }
        if lbu(a + i) == 0 {
            return 0;
        }
        i += 1;
    }
}

/// `strcasecmp` limited to `n` characters; `n <= 0` compares equal.
pub fn strncasecmp(s1: *const u8, s2: *const u8, n: i32) -> i32 {
    let (a, b) = (s1 as u32, s2 as u32);
    let mut i = 0;
    while (i as i32) < n {
        let c1 = to_upper_via_table(lbu(a + i) as i32);
        let c2 = to_upper_via_table(lbu(b + i) as i32);
        if c1 != c2 {
            return c1 - c2;
        }
        if lbu(a + i) == 0 {
            return 0;
        }
        i += 1;
    }
    0
}

/// Appends `src` (and its NUL) after the end of `dst`, one byte store at a time.
pub fn strcat(dst: *mut u8, src: *const u8) -> *mut u8 {
    let mut d = dst as u32;
    while lbu(d) != 0 {
        d += 1;
    }
    copy_string(d, src as u32);
    dst
}

/// Difference of the first differing bytes, or 0.
pub fn strcmp(s1: *const u8, s2: *const u8) -> i32 {
    let (a, b) = (s1 as u32, s2 as u32);
    let mut i = 0;
    loop {
        let (c1, c2) = (lbu(a + i), lbu(b + i));
        if c1 != c2 {
            return c1 as i32 - c2 as i32;
        }
        if c1 == 0 {
            return 0;
        }
        i += 1;
    }
}

fn copy_string(mut d: u32, mut s: u32) {
    loop {
        let c = lbu(s);
        sb(d, c);
        d += 1;
        s += 1;
        if c == 0 {
            return;
        }
    }
}

/// Copies `src` and its NUL to `dst`, one byte store at a time.
pub fn strcpy(dst: *mut u8, src: *const u8) -> *mut u8 {
    copy_string(dst as u32, src as u32);
    dst
}

/// Length of the string (the stock routine at 0x81046cc4 has no SGI name).
pub fn strlen_046cc4(s: *const u8) -> u32 {
    let a = s as u32;
    let mut n = 0;
    while lbu(a + n) != 0 {
        n += 1;
    }
    n
}

/// A copy of `s` in a fresh heap block; null when the heap is full.
pub fn strdup(s: *const u8) -> *mut u8 {
    let n = strlen_046cc4(s);
    let p = crate::malloc_heap::malloc(n + 1);
    if p.is_null() {
        return p;
    }
    strcpy(p, s);
    p
}

/// First occurrence of `needle` in `hay`; `hay` itself for an empty or null
/// needle, null when absent.
pub fn unlisted_code_046d3c(hay: *const u8, needle: *const u8) -> *const u8 {
    let (h, n) = (hay as u32, needle as u32);
    if n == 0 || lbu(n) == 0 {
        return hay;
    }
    let mut at = h;
    while lbu(at) != 0 {
        let mut k = 0;
        while lbu(n + k) != 0 && lbu(at + k) == lbu(n + k) {
            k += 1;
        }
        if lbu(n + k) == 0 {
            return at as usize as *const u8;
        }
        at += 1;
    }
    core::ptr::null()
}

/// Difference of the first differing bytes within `n`, or 0.
pub fn strncmp(s1: *const u8, s2: *const u8, n: i32) -> i32 {
    let (a, b) = (s1 as u32, s2 as u32);
    let mut i = 0;
    while (i as i32) < n {
        let (c1, c2) = (lbu(a + i), lbu(b + i));
        if c1 != c2 {
            return c1 as i32 - c2 as i32;
        }
        if c1 == 0 {
            return 0;
        }
        i += 1;
    }
    0
}

/// Copies at most `n` bytes of `src`, then pads with NULs up to `n`.
pub fn strncpy(dst: *mut u8, src: *const u8, n: i32) -> *mut u8 {
    let (mut d, mut s) = (dst as u32, src as u32);
    let mut i = 0;
    while i < n {
        let c = lbu(s);
        sb(d, c);
        d += 1;
        s += 1;
        i += 1;
        if c == 0 {
            break;
        }
    }
    while i < n {
        sb(d, 0);
        d += 1;
        i += 1;
    }
    dst
}

/// Appends at most `n` bytes of `src` to `dst` and a NUL. Like the stock
/// routine it stores the byte after the last one it keeps, then overwrites it.
pub fn libc_string_mem_fn_0473d4(dst: *mut u8, src: *const u8, n: i32) -> *mut u8 {
    let mut d = dst as u32;
    let mut s = src as u32;
    while lbu(d) != 0 {
        d += 1;
    }
    let mut left = n;
    let mut c = lbu(s);
    sb(d, c);
    d += 1;
    s += 1;
    if c == 0 {
        return dst;
    }
    loop {
        left -= 1;
        if left < 0 {
            sb(d - 1, 0);
            return dst;
        }
        c = lbu(s);
        d += 1;
        s += 1;
        sb(d - 1, c);
        if c == 0 {
            return dst;
        }
    }
}

/// First byte equal to `c` (all 32 bits compared), the NUL included; null if absent.
pub fn strchr(s: *const u8, c: i32) -> *const u8 {
    let mut a = s as u32;
    loop {
        let ch = lbu(a);
        if c == ch as i32 {
            return a as usize as *const u8;
        }
        if ch == 0 {
            return core::ptr::null();
        }
        a += 1;
    }
}

/// Last byte equal to `c`, the NUL included; null if absent.
pub fn libc_string_mem_fn_04747c(s: *const u8, c: i32) -> *const u8 {
    let mut a = s as u32;
    let mut last = 0u32;
    loop {
        let ch = lbu(a);
        if c == ch as i32 {
            last = a;
        }
        if ch == 0 {
            return last as usize as *const u8;
        }
        a += 1;
    }
}

/// 0 when the first `n` bytes of `a` and `b` are equal, else 1. The stock
/// routine misreads misaligned buffers; its callers pass aligned ones.
pub fn memcpy_words(a: *const u8, b: *const u8, n: i32) -> u32 {
    let (x, y) = (a as u32, b as u32);
    let mut i = 0;
    while (i as i32) < n {
        if lbu(x + i) != lbu(y + i) {
            return 1;
        }
        i += 1;
    }
    0
}

/// The routine at 0x810461a0, five arguments, calls through an object's
/// method table to draw a range of cells; it belongs to the graphics console.
pub fn libc_string_mem_fn_0461a0(_a: u32, _b: u32, _c: u32, _d: u32, _e: u32) -> u32 {
    #[cfg(target_arch = "mips")]
    crate::unreached("libc_string_mem_fn_0461a0");
    #[cfg(not(target_arch = "mips"))]
    unreachable!()
}

/// The routine at 0x8104629c, three arguments, builds a cell description and
/// calls through an object's method table; graphics console as well.
pub fn libc_string_mem_fn_04629c(_a: u32, _b: u32, _c: u32) -> u32 {
    #[cfg(target_arch = "mips")]
    crate::unreached("libc_string_mem_fn_04629c");
    #[cfg(not(target_arch = "mips"))]
    unreachable!()
}

/// Copies `n` bytes from `src` to `dst`, overlap allowed (note the argument order). The word loops
/// run only when both ends share their alignment; their loads and stores are batched as SGI's are,
/// because the order and width of the stores is what the machine sees.
#[inline(never)]
pub fn memmove(src: *const u8, dst: *mut u8, n: u32) {
    let _quiet = Quiet::new();
    let (mut s, mut d, mut n) = (src as u32, dst as u32, n as i32);
    if n == 0 || s == d {
        return;
    }
    if (d as i32) < (s as i32) || (d as i32) >= (s.wrapping_add(n as u32) as i32) {
        if n >= 16 && s & 3 == d & 3 {
            if s & 3 != 0 {
                let k = 4 - (d & 3);
                head_copy(s, d, k);
                (s, d, n) = (s + k, d + k, n - k as i32);
            }
            while n >= 16 {
                let w = [lw(s), lw(s + 4), lw(s + 8), lw(s + 12)];
                n -= 16;
                s += 16;
                d += 16;
                for (i, v) in w.into_iter().enumerate() {
                    sw(d - 16 + 4 * i as u32, v);
                }
            }
        }
        let end = s + n as u32;
        while n != 0 && s != end {
            sb(d, lbu(s));
            s += 1;
            d += 1;
        }
        return;
    }
    // Overlapping with dst above src: copy from the top down.
    s += n as u32;
    d += n as u32;
    if n >= 16 && s & 3 == d & 3 {
        match s & 3 {
            0 => {}
            1 => {
                let b = lbu(s - 1);
                (s, d, n) = (s - 1, d - 1, n - 1);
                sb(d, b);
            }
            2 => {
                let h = lhu(s - 2);
                (s, d, n) = (s - 2, d - 2, n - 2);
                sh(d, h);
            }
            _ => {
                let (b, h) = (lbu(s - 1), lhu(s - 3));
                (s, d, n) = (s - 3, d - 3, n - 3);
                sb(d + 2, b);
                sh(d, h);
            }
        }
        while n >= 32 {
            let w: [u32; 8] = core::array::from_fn(|i| lw(s - 4 - 4 * i as u32));
            (s, d, n) = (s - 32, d - 32, n - 32);
            for (i, v) in w.into_iter().enumerate() {
                sw(d + 28 - 4 * i as u32, v);
            }
        }
        while n >= 16 {
            let w: [u32; 4] = core::array::from_fn(|i| lw(s - 4 - 4 * i as u32));
            (s, d, n) = (s - 16, d - 16, n - 16);
            for (i, v) in w.into_iter().enumerate() {
                sw(d + 12 - 4 * i as u32, v);
            }
        }
        while n >= 4 {
            let v = lw(s - 4);
            (s, d, n) = (s - 4, d - 4, n - 4);
            sw(d, v);
        }
    }
    while n != 0 {
        s -= 1;
        d -= 1;
        n -= 1;
        sb(d, lbu(s));
    }
}

/// Zeroes `n` bytes at `dst`; nothing for `n <= 0`. A short head up to the word boundary goes in
/// one partial-word store, then 32-byte blocks, words and bytes.
#[inline(never)]
pub fn memset_zero(dst: *mut u8, n: i32) {
    let _quiet = Quiet::new();
    let (mut d, mut n) = (dst as u32, n);
    if n >= 12 {
        let k = d.wrapping_neg() & 3;
        n -= k as i32;
        if k != 0 {
            head_zero(d, k);
            d += k;
        }
        let blocks = n & -32;
        n -= blocks;
        for _ in 0..blocks / 32 {
            for i in 0..8 {
                sw(d + 4 * i, 0);
            }
            d += 32;
        }
        let words = n & -4;
        n -= words;
        for _ in 0..words / 4 {
            sw(d, 0);
            d += 4;
        }
    }
    while n > 0 {
        sb(d, 0);
        d += 1;
        n -= 1;
    }
}

/// Volatile RAM access by 32-bit address, shared by the libc-core modules.
/// Host tests swap in a simulated RAM that logs every store.
pub mod ram {
    #[cfg(not(test))]
    mod imp {
        #[inline(always)]
        pub fn lbu(a: u32) -> u32 {
            unsafe { core::ptr::read_volatile(a as usize as *const u8) as u32 }
        }
        #[inline(always)]
        pub fn lw(a: u32) -> u32 {
            crate::be::Be::be(unsafe { core::ptr::read_volatile(a as usize as *const u32) })
        }
        #[inline(always)]
        pub fn sb(a: u32, v: u32) {
            unsafe { core::ptr::write_volatile(a as usize as *mut u8, v as u8) }
        }
        #[inline(always)]
        pub fn sw(a: u32, v: u32) {
            unsafe { core::ptr::write_volatile(a as usize as *mut u32, crate::be::Be::be(v)) }
        }
        /// A word in the CPU's own order, for memory only the firmware reads.
        #[inline(always)]
        pub fn lw_native(a: u32) -> u32 {
            unsafe { core::ptr::read_volatile(a as usize as *const u32) }
        }
        #[inline(always)]
        pub fn sw_native(a: u32, v: u32) {
            unsafe { core::ptr::write_volatile(a as usize as *mut u32, v) }
        }
        /// Host tests only: keeps the routine's own stores out of the log a caller's recorded vectors compare.
        pub struct Quiet;
        impl Quiet {
            #[inline(always)]
            pub fn new() -> Self {
                Quiet
            }
        }

        #[inline(always)]
        pub fn lhu(a: u32) -> u32 {
            unsafe { core::ptr::read_volatile(a as usize as *const u16) as u32 }
        }
        #[inline(always)]
        pub fn sh(a: u32, v: u32) {
            unsafe { core::ptr::write_volatile(a as usize as *mut u16, v as u16) }
        }
        /// Copies the `k` bytes (1 to 3) from `s` to the end of its word to `d`, as one partial-word store.
        #[inline(always)]
        pub fn head_copy(s: u32, d: u32, k: u32) {
            #[cfg(all(target_arch = "mips", target_endian = "big"))]
            unsafe {
                let _ = k;
                core::arch::asm!("lwl {t}, 0({s})", "swl {t}, 0({d})", s = in(reg) s, d = in(reg) d, t = out(reg) _, options(nostack));
            }
            #[cfg(not(all(target_arch = "mips", target_endian = "big")))]
            for i in 0..k {
                sb(d + i, lbu(s + i));
            }
        }
        /// Zeroes the `k` bytes (1 to 3) from `d` to the end of its word, as one partial-word store.
        #[inline(always)]
        pub fn head_zero(d: u32, k: u32) {
            #[cfg(all(target_arch = "mips", target_endian = "big"))]
            unsafe {
                let _ = k;
                core::arch::asm!("swl $0, 0({d})", d = in(reg) d, options(nostack));
            }
            #[cfg(not(all(target_arch = "mips", target_endian = "big")))]
            for i in 0..k {
                sb(d + i, 0);
            }
        }

        /// A stack buffer addressed through the accessors above, word-aligned for `lw` and `sw`.
        #[repr(align(4))]
        pub struct Scratch<const N: usize>([u8; N]);

        impl<const N: usize> Scratch<N> {
            pub fn new() -> Self {
                Self([0; N])
            }
            pub fn addr(&mut self) -> u32 {
                self.0.as_mut_ptr() as usize as u32
            }
        }

        /// Text for the console through the stdio module.
        pub fn console_message(msg: &'static [u8]) {
            #[cfg(target_arch = "mips")]
            #[allow(unused_unsafe)]
            unsafe {
                crate::libc_stdio::printf_console(msg.as_ptr());
            }
            #[cfg(not(target_arch = "mips"))]
            let _ = msg;
        }
    }

    #[cfg(test)]
    pub mod imp {
        use std::cell::{Cell, RefCell};
        use std::collections::HashMap;

        #[derive(Default)]
        pub struct Sim {
            pub mem: HashMap<u32, u8>,
            /// Every store, in order: (width, address, value).
            pub stores: Vec<(u8, u32, u32)>,
            pub messages: Vec<Vec<u8>>,
        }

        thread_local!(pub static SIM: RefCell<Sim> = RefCell::new(Sim::default()));
        thread_local!(static NEXT_SCRATCH: Cell<u32> = const { Cell::new(0x7ff0_0000) });

        pub fn reset() {
            SIM.with(|s| *s.borrow_mut() = Sim::default());
            NEXT_SCRATCH.with(|n| n.set(0x7ff0_0000));
        }
        pub fn poke(a: u32, bytes: &[u8]) {
            SIM.with(|s| {
                for (i, b) in bytes.iter().enumerate() {
                    s.borrow_mut().mem.insert(a.wrapping_add(i as u32), *b);
                }
            });
        }
        pub fn peek(a: u32, n: usize) -> Vec<u8> {
            SIM.with(|s| (0..n).map(|i| *s.borrow().mem.get(&a.wrapping_add(i as u32)).unwrap_or(&0)).collect())
        }
        pub fn take_stores() -> Vec<(u8, u32, u32)> {
            SIM.with(|s| std::mem::take(&mut s.borrow_mut().stores))
        }
        pub fn take_messages() -> Vec<Vec<u8>> {
            SIM.with(|s| std::mem::take(&mut s.borrow_mut().messages))
        }
        pub fn lbu(a: u32) -> u32 {
            peek(a, 1)[0] as u32
        }
        pub fn lw(a: u32) -> u32 {
            u32::from_be_bytes(peek(a, 4).try_into().unwrap())
        }
        pub fn sb(a: u32, v: u32) {
            poke(a, &[v as u8]);
            SIM.with(|s| s.borrow_mut().stores.push((1, a, v & 0xff)));
        }
        pub fn sw(a: u32, v: u32) {
            poke(a, &v.to_be_bytes());
            SIM.with(|s| s.borrow_mut().stores.push((4, a, v)));
        }
        thread_local!(static LITTLE_CPU: Cell<bool> = const { Cell::new(false) });

        /// The byte order `lw_native` and `sw_native` model; big-endian unless a test asks.
        pub fn set_little_cpu(on: bool) {
            LITTLE_CPU.with(|l| l.set(on));
        }
        fn native(v: u32) -> u32 {
            if LITTLE_CPU.with(|l| l.get()) { v.swap_bytes() } else { v }
        }
        pub fn lw_native(a: u32) -> u32 {
            native(lw(a))
        }
        pub fn sw_native(a: u32, v: u32) {
            sw(a, native(v));
        }
        thread_local!(static TRACE_MEM: Cell<bool> = const { Cell::new(false) });

        /// Logs `memmove` and `memset_zero`'s own stores for the tests of those two.
        pub fn trace_mem(on: bool) {
            TRACE_MEM.with(|t| t.set(on));
        }

        /// Drops the stores made while it lived, unless `trace_mem` is on: the recorded vectors of the callers
        /// leave those stores out.
        pub struct Quiet(usize);
        impl Quiet {
            pub fn new() -> Self {
                Quiet(SIM.with(|s| s.borrow().stores.len()))
            }
        }
        impl Drop for Quiet {
            fn drop(&mut self) {
                if !TRACE_MEM.with(|t| t.get()) {
                    SIM.with(|s| s.borrow_mut().stores.truncate(self.0));
                }
            }
        }

        pub fn lhu(a: u32) -> u32 {
            u16::from_be_bytes(peek(a, 2).try_into().unwrap()) as u32
        }
        pub fn sh(a: u32, v: u32) {
            poke(a, &(v as u16).to_be_bytes());
            SIM.with(|s| s.borrow_mut().stores.push((2, a, v & 0xffff)));
        }
        /// One store of `k` bytes, as the partial-word store on the machine.
        pub fn head_copy(s: u32, d: u32, k: u32) {
            let bytes = peek(s, k as usize);
            poke(d, &bytes);
            let v = bytes.iter().fold(0u32, |v, b| v << 8 | *b as u32);
            SIM.with(|s| s.borrow_mut().stores.push((k as u8, d, v)));
        }
        pub fn head_zero(d: u32, k: u32) {
            poke(d, &vec![0; k as usize]);
            SIM.with(|s| s.borrow_mut().stores.push((k as u8, d, 0)));
        }

        /// Replays recorded stock calls (`prom/tools/libc_core_vectors.py`) through
        /// `dispatch`, checking returns, messages, stores and named memory.
        pub fn run_vectors(text: &str, dispatch: &mut dyn FnMut(&str, &[u32]) -> (u32, u32)) -> usize {
            let hex = |t: &str| u32::from_str_radix(t, 16).unwrap_or_else(|_| panic!("bad number {t:?}"));
            let bytes = |t: &str| -> Vec<u8> { (0..t.len() / 2).map(|i| u8::from_str_radix(&t[2 * i..2 * i + 2], 16).unwrap()).collect() };
            let mut calls = 0;
            for (n, line) in text.lines().enumerate() {
                let n = n + 1;
                let mut it = line.split_whitespace();
                match it.next() {
                    None => {}
                    Some("reset") => reset(),
                    Some("poke") => {
                        let a = hex(it.next().unwrap());
                        poke(a, &bytes(it.next().unwrap_or("")));
                    }
                    Some("call") => {
                        let parts: Vec<&str> = line.split(" | ").collect();
                        let head: Vec<&str> = parts[0].split_whitespace().collect();
                        let args: Vec<u32> = head[2..].iter().map(|t| hex(t)).collect();
                        take_stores();
                        take_messages();
                        let (v0, v1) = dispatch(head[1], &args);
                        let field = |key: &str| parts.iter().find_map(|p| p.strip_prefix(key)).unwrap_or("").trim();
                        let ret: Vec<&str> = field("ret ").split_whitespace().collect();
                        if ret[0] != "-" {
                            assert_eq!(v0, hex(ret[0]), "line {n}: {} return value", head[1]);
                            if ret.len() > 1 {
                                assert_eq!(v1, hex(ret[1]), "line {n}: {} second return word", head[1]);
                            }
                        }
                        let msgs: Vec<Vec<u8>> = field("msgs ").split(',').filter(|m| !m.is_empty()).map(bytes).collect();
                        let got_msgs: Vec<Vec<u8>> = take_messages().into_iter().map(|mut m| { m.pop(); m }).collect();
                        assert_eq!(got_msgs, msgs, "line {n}: {} messages", head[1]);
                        let want: Vec<(u8, u32, u32)> = field("st ")
                            .split_whitespace()
                            .map(|t| {
                                let f: Vec<u32> = t.split(':').map(hex).collect();
                                (f[0] as u8, f[1], f[2])
                            })
                            .collect();
                        let got: Vec<(u8, u32, u32)> = take_stores().into_iter().filter(|s| !(0x7ff0_0000..0x8000_0000).contains(&s.1)).collect();
                        assert_eq!(got, want, "line {n}: {} stores", head[1]);
                        for m in field("mem ").split_whitespace() {
                            let (a, h) = m.split_once(':').unwrap();
                            assert_eq!(peek(hex(a), h.len() / 2), bytes(h), "line {n}: {} memory at {a}", head[1]);
                        }
                        calls += 1;
                    }
                    Some(other) => panic!("line {n}: unknown record {other}"),
                }
            }
            calls
        }

        /// A buffer in the simulated RAM, one per call, never reused.
        pub struct Scratch<const N: usize>(u32);

        impl<const N: usize> Scratch<N> {
            pub fn new() -> Self {
                let a = NEXT_SCRATCH.with(|n| n.replace(n.get() + N as u32 + 16));
                Self(a)
            }
            pub fn addr(&mut self) -> u32 {
                self.0
            }
        }

        pub fn console_message(msg: &'static [u8]) {
            SIM.with(|s| s.borrow_mut().messages.push(msg.to_vec()));
        }
    }

    pub use imp::*;
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: &str = include_str!("../tests/vectors/libc_string_mem.vec");

    fn p(a: u32) -> *const u8 {
        a as usize as *const u8
    }

    fn dispatch(name: &str, a: &[u32]) -> (u32, u32) {
        let r = match name {
            "to_upper_via_table" => to_upper_via_table(a[0] as i32) as u32,
            "strcasecmp" => strcasecmp(p(a[0]), p(a[1])) as u32,
            "strncasecmp" => strncasecmp(p(a[0]), p(a[1]), a[2] as i32) as u32,
            "strcmp" => strcmp(p(a[0]), p(a[1])) as u32,
            "strncmp" => strncmp(p(a[0]), p(a[1]), a[2] as i32) as u32,
            "strlen_046cc4" => strlen_046cc4(p(a[0])),
            "strchr" => strchr(p(a[0]), a[1] as i32) as usize as u32,
            "libc_string_mem_fn_04747c" => libc_string_mem_fn_04747c(p(a[0]), a[1] as i32) as usize as u32,
            "unlisted_code_046d3c" => unlisted_code_046d3c(p(a[0]), p(a[1])) as usize as u32,
            "memcpy_words" => memcpy_words(p(a[0]), p(a[1]), a[2] as i32),
            "strcpy" => strcpy(p(a[0]) as *mut u8, p(a[1])) as usize as u32,
            "strcat" => strcat(p(a[0]) as *mut u8, p(a[1])) as usize as u32,
            "strncpy" => strncpy(p(a[0]) as *mut u8, p(a[1]), a[2] as i32) as usize as u32,
            "libc_string_mem_fn_0473d4" => libc_string_mem_fn_0473d4(p(a[0]) as *mut u8, p(a[1]), a[2] as i32) as usize as u32,
            "strdup" => strdup(p(a[0])) as usize as u32,
            other => panic!("{other}"),
        };
        (r, 0)
    }

    fn run(f: impl FnOnce()) -> Vec<(u8, u32, u32)> {
        ram::imp::trace_mem(true);
        ram::imp::take_stores();
        f();
        ram::imp::trace_mem(false);
        ram::imp::take_stores()
    }

    fn widths(st: &[(u8, u32, u32)]) -> Vec<u8> {
        st.iter().map(|s| s.0).collect()
    }

    #[test]
    fn memmove_matches_a_plain_move_and_keeps_store_widths() {
        for n in 0..70u32 {
            for so in 0..4u32 {
                for delta in -9i32..=9 {
                    ram::imp::reset();
                    let (s, d) = (0x1010 + so, (0x1010 + so).wrapping_add_signed(delta));
                    let pat: Vec<u8> = (0..130).map(|i| (i * 7 + 1) as u8).collect();
                    ram::imp::poke(0x1000, &pat);
                    memmove(p(s), p(d) as *mut u8, n);
                    let mut want = pat.clone();
                    let (a, b) = ((s - 0x1000) as usize, (d - 0x1000) as usize);
                    want.copy_within(a..a + n as usize, b);
                    assert_eq!(ram::imp::peek(0x1000, 130), want, "n={n} src={s:#x} dst={d:#x}");
                }
            }
        }
    }

    #[test]
    fn memmove_forward_store_shapes() {
        ram::imp::reset();
        let st = run(|| memmove(p(0x1000), p(0x2000) as *mut u8, 40));
        assert_eq!(widths(&st), [4; 8].iter().chain([1; 8].iter()).copied().collect::<Vec<_>>());
        ram::imp::reset();
        ram::imp::poke(0x1001, &[1, 2, 3, 4, 5]);
        let st = run(|| memmove(p(0x1001), p(0x2001) as *mut u8, 20));
        assert_eq!(widths(&st), [3, 4, 4, 4, 4, 1]);
        assert_eq!(st[0], (3, 0x2001, 0x010203));
    }

    #[test]
    fn memmove_backward_store_shapes() {
        ram::imp::reset();
        let st = run(|| memmove(p(0x1001), p(0x1005) as *mut u8, 24));
        assert_eq!(widths(&st), [1, 4, 4, 4, 4, 4, 1, 1, 1]);
        ram::imp::reset();
        let st = run(|| memmove(p(0x1000), p(0x1004) as *mut u8, 70));
        assert_eq!(widths(&st), [[2].as_slice(), &[4; 17]].concat());
    }

    #[test]
    fn memset_zero_clears_and_keeps_store_widths() {
        for n in -2..90i32 {
            for o in 0..4u32 {
                ram::imp::reset();
                ram::imp::poke(0xfff, &[0xaa; 130]);
                memset_zero(p(0x1000 + o) as *mut u8, n);
                let mut want = vec![0xaau8; 130];
                for i in 0..n.max(0) as usize {
                    want[1 + o as usize + i] = 0;
                }
                assert_eq!(ram::imp::peek(0xfff, 130), want, "n={n} o={o}");
            }
        }
        ram::imp::reset();
        let st = run(|| memset_zero(p(0x1001) as *mut u8, 50));
        assert_eq!(widths(&st), [[3].as_slice(), &[4; 11], &[1; 3]].concat());
    }

    #[test]
    fn matches_the_stock_routines() {
        assert!(ram::imp::run_vectors(VECTORS, &mut dispatch) > 50);
    }
}
