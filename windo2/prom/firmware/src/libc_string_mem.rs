//! SGI's libc string and memory routines. RAM stores are compared, so they
//! keep the stock order and width: the copy and clear are assembly (partial
//! words), the rest goes through the volatile accessors in `ram`.

#[cfg(target_arch = "mips")]
use core::arch::global_asm;

use ram::{lbu, sb};
#[cfg(not(target_arch = "mips"))]
use ram::sb_quiet;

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

#[cfg(target_arch = "mips")]
unsafe extern "C" {
    /// Copies `n` bytes from `src` to `dst`, overlap allowed (note the argument
    /// order). Word loops when both ends share their alignment, else bytes.
    #[link_name = "fw_memmove"]
    pub safe fn memmove(src: *const u8, dst: *mut u8, n: u32);
    /// Zeroes `n` bytes at `dst`; nothing for `n <= 0`.
    #[link_name = "fw_memset_zero"]
    pub safe fn memset_zero(dst: *mut u8, n: i32);
}

/// Host stand-in with the same effect on memory.
#[cfg(not(target_arch = "mips"))]
pub fn memmove(src: *const u8, dst: *mut u8, n: u32) {
    let (s, d) = (src as u32, dst as u32);
    if s < d && d < s + n {
        for i in (0..n).rev() {
            sb_quiet(d + i, lbu(s + i));
        }
    } else {
        for i in 0..n {
            sb_quiet(d + i, lbu(s + i));
        }
    }
}

/// Zeroes `n` bytes at `dst`; nothing for `n <= 0`.
#[cfg(not(target_arch = "mips"))]
pub fn memset_zero(dst: *mut u8, n: i32) {
    for i in 0..n.max(0) as u32 {
        sb_quiet(dst as u32 + i, 0);
    }
}

// Both routines are SGI's instruction for instruction: the order and width
// of their stores is what the machine sees.
#[cfg(target_arch = "mips")]
global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .text.libc_mem, "ax"
    .globl fw_memmove
    .globl fw_memset_zero
fw_memmove:
        beqz     $6,mm_81040bb0            # 81040ae0
        nop                                # 81040ae4
        beq      $4,$5,mm_81040bb0         # 81040ae8
        slt      $1,$5,$4                  # 81040aec
        bnez     $1,mm_81040b10            # 81040af0
        nop                                # 81040af4
        add      $2,$4,$6                  # 81040af8
        slt      $1,$5,$2                  # 81040afc
        beqz     $1,mm_81040b10            # 81040b00
        nop                                # 81040b04
        b        mm_81040bb8               # 81040b08
        nop                                # 81040b0c
    mm_81040b10:
        slti     $1,$6,16                  # 81040b10
        bnez     $1,mm_81040b90            # 81040b14
        nop                                # 81040b18
        andi     $2,$4,0x3                 # 81040b1c
        andi     $3,$5,0x3                 # 81040b20
        bne      $2,$3,mm_81040b90         # 81040b24
        nop                                # 81040b28
        beqz     $2,mm_81040b50            # 81040b2c
        nop                                # 81040b30
        lwl      $2,0($4)                  # 81040b34
        li       $8,4                      # 81040b38
        sub      $3,$8,$3                  # 81040b3c
        swl      $2,0($5)                  # 81040b40
        addu     $4,$4,$3                  # 81040b44
        addu     $5,$5,$3                  # 81040b48
        subu     $6,$6,$3                  # 81040b4c
    mm_81040b50:
        slti     $1,$6,16                  # 81040b50
        bnez     $1,mm_81040b90            # 81040b54
        nop                                # 81040b58
    mm_81040b5c:
        lw       $2,0($4)                  # 81040b5c
        lw       $3,4($4)                  # 81040b60
        lw       $8,8($4)                  # 81040b64
        lw       $9,12($4)                 # 81040b68
        addiu    $6,$6,-16                 # 81040b6c
        slti     $1,$6,16                  # 81040b70
        addiu    $4,$4,16                  # 81040b74
        addiu    $5,$5,16                  # 81040b78
        sw       $2,-16($5)                # 81040b7c
        sw       $3,-12($5)                # 81040b80
        sw       $8,-8($5)                 # 81040b84
        beqz     $1,mm_81040b5c            # 81040b88
        sw       $9,-4($5)                 # 81040b8c
    mm_81040b90:
        beqz     $6,mm_81040bb0            # 81040b90
        nop                                # 81040b94
        addu     $3,$4,$6                  # 81040b98
    mm_81040b9c:
        lb       $2,0($4)                  # 81040b9c
        addiu    $4,$4,1                   # 81040ba0
        addiu    $5,$5,1                   # 81040ba4
        bne      $4,$3,mm_81040b9c         # 81040ba8
        sb       $2,-1($5)                 # 81040bac
    mm_81040bb0:
        jr       $31                       # 81040bb0
        nop                                # 81040bb4
    mm_81040bb8:
        slti     $1,$6,16                  # 81040bb8
        addu     $4,$4,$6                  # 81040bbc
        bnez     $1,mm_81040bd8            # 81040bc0
        addu     $5,$5,$6                  # 81040bc4
        andi     $2,$4,0x3                 # 81040bc8
        andi     $3,$5,0x3                 # 81040bcc
        beq      $2,$3,mm_81040c08         # 81040bd0
        nop                                # 81040bd4
    mm_81040bd8:
        beqz     $6,mm_81040bb0            # 81040bd8
        nop                                # 81040bdc
        addiu    $4,$4,-1                  # 81040be0
        addiu    $5,$5,-1                  # 81040be4
        subu     $3,$4,$6                  # 81040be8
    mm_81040bec:
        lb       $2,0($4)                  # 81040bec
        addiu    $4,$4,-1                  # 81040bf0
        addiu    $5,$5,-1                  # 81040bf4
        bne      $4,$3,mm_81040bec         # 81040bf8
        sb       $2,1($5)                  # 81040bfc
        jr       $31                       # 81040c00
        nop                                # 81040c04
    mm_81040c08:
        beqz     $2,mm_81040c6c            # 81040c08
        li       $1,3                      # 81040c0c
        beq      $2,$1,mm_81040c50         # 81040c10
        li       $1,2                      # 81040c14
        beq      $2,$1,mm_81040c38         # 81040c18
        nop                                # 81040c1c
        lb       $2,-1($4)                 # 81040c20
        addiu    $4,$4,-1                  # 81040c24
        addiu    $5,$5,-1                  # 81040c28
        addiu    $6,$6,-1                  # 81040c2c
        b        mm_81040c6c               # 81040c30
        sb       $2,0($5)                  # 81040c34
    mm_81040c38:
        lh       $2,-2($4)                 # 81040c38
        addiu    $4,$4,-2                  # 81040c3c
        addiu    $5,$5,-2                  # 81040c40
        addiu    $6,$6,-2                  # 81040c44
        b        mm_81040c6c               # 81040c48
        sh       $2,0($5)                  # 81040c4c
    mm_81040c50:
        lb       $2,-1($4)                 # 81040c50
        lh       $3,-3($4)                 # 81040c54
        addiu    $4,$4,-3                  # 81040c58
        addiu    $5,$5,-3                  # 81040c5c
        addiu    $6,$6,-3                  # 81040c60
        sb       $2,2($5)                  # 81040c64
        sh       $3,0($5)                  # 81040c68
    mm_81040c6c:
        slti     $1,$6,32                  # 81040c6c
        bnez     $1,mm_81040cc8            # 81040c70
        nop                                # 81040c74
        lw       $2,-4($4)                 # 81040c78
        lw       $3,-8($4)                 # 81040c7c
        lw       $8,-12($4)                # 81040c80
        lw       $9,-16($4)                # 81040c84
        lw       $10,-20($4)               # 81040c88
        lw       $11,-24($4)               # 81040c8c
        lw       $12,-28($4)               # 81040c90
        lw       $13,-32($4)               # 81040c94
        addiu    $4,$4,-32                 # 81040c98
        addiu    $5,$5,-32                 # 81040c9c
        addiu    $6,$6,-32                 # 81040ca0
        sw       $2,28($5)                 # 81040ca4
        sw       $3,24($5)                 # 81040ca8
        sw       $8,20($5)                 # 81040cac
        sw       $9,16($5)                 # 81040cb0
        sw       $10,12($5)                # 81040cb4
        sw       $11,8($5)                 # 81040cb8
        sw       $12,4($5)                 # 81040cbc
        b        mm_81040c6c               # 81040cc0
        sw       $13,0($5)                 # 81040cc4
    mm_81040cc8:
        slti     $1,$6,16                  # 81040cc8
        bnez     $1,mm_81040d04            # 81040ccc
        nop                                # 81040cd0
        lw       $2,-4($4)                 # 81040cd4
        lw       $3,-8($4)                 # 81040cd8
        lw       $8,-12($4)                # 81040cdc
        lw       $9,-16($4)                # 81040ce0
        addiu    $4,$4,-16                 # 81040ce4
        addiu    $5,$5,-16                 # 81040ce8
        addiu    $6,$6,-16                 # 81040cec
        sw       $2,12($5)                 # 81040cf0
        sw       $3,8($5)                  # 81040cf4
        sw       $8,4($5)                  # 81040cf8
        b        mm_81040cc8               # 81040cfc
        sw       $9,0($5)                  # 81040d00
    mm_81040d04:
        slti     $1,$6,4                   # 81040d04
        bnez     $1,mm_81040bd8            # 81040d08
        nop                                # 81040d0c
        lw       $2,-4($4)                 # 81040d10
        addiu    $4,$4,-4                  # 81040d14
        addiu    $5,$5,-4                  # 81040d18
        addiu    $6,$6,-4                  # 81040d1c
        b        mm_81040d04               # 81040d20
        sw       $2,0($5)                  # 81040d24

fw_memset_zero:
        slti     $1,$5,12                  # 81040d28
        bnez     $1,mz_81040da4            # 81040d2c
        negu     $3,$4                     # 81040d30
        andi     $3,$3,0x3                 # 81040d34
        beqz     $3,mz_81040d48            # 81040d38
        subu     $5,$5,$3                  # 81040d3c
        swl      $0,0($4)                  # 81040d40
        addu     $4,$4,$3                  # 81040d44
    mz_81040d48:
        li       $1,-32                    # 81040d48
        and      $7,$5,$1                  # 81040d4c
        beqz     $7,mz_81040d84            # 81040d50
        subu     $5,$5,$7                  # 81040d54
        addu     $7,$7,$4                  # 81040d58
    mz_81040d5c:
        addiu    $4,$4,32                  # 81040d5c
        sw       $0,-32($4)                # 81040d60
        sw       $0,-28($4)                # 81040d64
        sw       $0,-24($4)                # 81040d68
        sw       $0,-20($4)                # 81040d6c
        sw       $0,-16($4)                # 81040d70
        sw       $0,-12($4)                # 81040d74
        sw       $0,-8($4)                 # 81040d78
        bne      $4,$7,mz_81040d5c         # 81040d7c
        sw       $0,-4($4)                 # 81040d80
    mz_81040d84:
        li       $1,-4                     # 81040d84
        and      $7,$5,$1                  # 81040d88
        beqz     $7,mz_81040da4            # 81040d8c
        subu     $5,$5,$7                  # 81040d90
        addu     $7,$7,$4                  # 81040d94
    mz_81040d98:
        addiu    $4,$4,4                   # 81040d98
        bne      $4,$7,mz_81040d98         # 81040d9c
        sw       $0,-4($4)                 # 81040da0
    mz_81040da4:
        blez     $5,mz_81040dbc            # 81040da4
        nop                                # 81040da8
        addu     $5,$5,$4                  # 81040dac
    mz_81040db0:
        addiu    $4,$4,1                   # 81040db0
        bne      $4,$5,mz_81040db0         # 81040db4
        sb       $0,-1($4)                 # 81040db8
    mz_81040dbc:
        jr       $31                       # 81040dbc
        nop                                # 81040dc0

    "#
);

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
        /// A byte store the host stand-ins for the assembly routines use.
        pub fn sb_quiet(a: u32, v: u32) {
            sb(a, v)
        }

        /// A stack buffer addressed through the accessors above.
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
        pub fn sb_quiet(a: u32, v: u32) {
            poke(a, &[v as u8]);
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

    #[test]
    fn matches_the_stock_routines() {
        assert!(ram::imp::run_vectors(VECTORS, &mut dispatch) > 50);
    }
}
