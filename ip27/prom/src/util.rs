//! util subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::read_volatile;
use crate::hw::{rd32, rd64, rd8, wr32, wr64, wr8};

/// Reserve unused stack so this frame is as large as SGI's: SGI's flash probe reads a stale stack
/// word, so its callees' frames must land where they do in the stock run (see the spec).
macro_rules! frame_pad {
    ($n:literal) => {{
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        asm!("# {0}", in(reg) pad.as_mut_ptr(), options(nostack));
    }};
}

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// The low 32 bits of `x`, zero-extended (SGI's dsll32/dsrl32 pair).
#[inline(always)]
fn zext32(x: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("dsll32 {r}, {x}, 0", "dsrl32 {r}, {r}, 0", r = out(reg) r, x = in(reg) x, options(nomem, nostack, preserves_flags, pure)) };
    r
}

const GOT_LOCK: i64 = -29824; // MD_PERF_CNT0 (0x21_0010): SGI uses bit 15 as the I2C controller's lock

/// One entry of the PROM's pointer table, addressed from SGI's global pointer: a register address
/// or the start of a text block. Read in place, as SGI's code does.
#[inline(always)]
unsafe fn got<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}



/// 0x03e30: parity (xor of all 64 bits) of `x`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03e30")]
#[unsafe(link_section = ".text.fn_03e30")]
pub unsafe extern "C" fn parity64(x: u64) -> u64 {
    let mut x = x;
    x ^= x >> 32;
    x ^= x >> 16;
    x ^= x >> 8;
    x ^= x >> 4;
    x ^= x >> 2;
    x ^= x >> 1;
    x & 1
}

/// 0x3e68: number of set bits in `x`, by clearing the lowest one each pass.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03e68")]
#[unsafe(link_section = ".text.fn_03e68")]
pub unsafe extern "C" fn count_bits(mut x: u64) -> u64 {
    let mut n = 0;
    while x != 0 {
        x &= x - 1;
        n += 1;
        unsafe { asm!("/* {0} */", inout(reg) x, options(nomem, nostack)) } // keeps LLVM from turning the loop into ctpop
    }
    n
}

/// 0x3e8c: index of the lowest set bit of `x`, 64 when none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_03e8c")]
#[unsafe(link_section = ".text.fn_03e8c")]
pub unsafe extern "C" fn lowest_bit(x: u64) -> u64 {
    let mut i = 0;
    while i < 64 && x >> i & 1 == 0 {
        i += 1;
        unsafe { asm!("/* {0} */", inout(reg) i, options(nomem, nostack)) } // keeps LLVM from turning the loop into cttz
    }
    i
}

// 0x03ebc: sum of the bytes of a 1 KiB block (128 doublewords at a0), two 16-bit lanes per add.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03ebc")]
#[unsafe(link_section = ".text.fn_03ebc")]
pub unsafe extern "C" fn block_byte_sum(block: *const u64) -> u64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "# leasm: raw", // a sum of bytes has no order
        "lui $a2, 0x00ff",
        "li $a3, 128", // doublewords left
        "ori $a2, $a2, 0x00ff",
        "li $v0, 0",
        "dsll $a2, $a2, 16",
        "ori $a2, $a2, 0x00ff",
        "dsll $a2, $a2, 16",
        "ori $a2, $a2, 0x00ff", // a2 = 0x00ff00ff00ff00ff, the even bytes' mask
        "1:",
        "ld $t4, 0($a0)",
        "addiu $a3, $a3, -1",
        "daddiu $a0, $a0, 8",
        "and $t5, $t4, $a2",
        "daddu $v0, $v0, $t5",
        "dsrl $t5, $t4, 8",
        "and $t5, $t5, $a2",
        "bnez $a3, 1b",
        "daddu $v0, $v0, $t5",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x3f08: `(a, b)`: greatest common divisor by Euclid's rule; the choice of which operand to reduce compares signed, the remainder is unsigned.
/// SGI's instructions: the Rust is 4 bytes over the range, and the next function starts right after it.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03f08")]
#[unsafe(link_section = ".text.fn_03f08")]
pub unsafe extern "C" fn gcd() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "L03f08_3f08:",
        "bne $4,$0,L03f08_3f18",
        "sll $0,$0,0x0",
        "jr $31",
        "or $2,$5,$0",
        "L03f08_3f18:",
        "bne $5,$0,L03f08_3f28",
        "sll $0,$0,0x0",
        "jr $31",
        "or $2,$4,$0",
        "L03f08_3f28:",
        "slt $1,$4,$5",
        "beq $1,$0,L03f08_3f44",
        "sll $0,$0,0x0",
        "ddivu $0,$5,$4",
        "mfhi $5",
        "beq $0,$0,L03f08_3f08",
        "sll $0,$0,0x0",
        "L03f08_3f44:",
        "ddivu $0,$4,$5",
        "or $4,$5,$0",
        "mfhi $5",
        "beq $0,$0,L03f08_3f08",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x5e88: returns -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05e88")]
#[unsafe(link_section = ".text.fn_05e88")]
pub unsafe extern "C" fn unsupported_a() -> i64 {
    -1
}

/// 0x5e90: returns -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05e90")]
#[unsafe(link_section = ".text.fn_05e90")]
pub unsafe extern "C" fn unsupported_b() -> i64 {
    -1
}

/// 0x5e98: returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05e98")]
#[unsafe(link_section = ".text.fn_05e98")]
pub unsafe extern "C" fn supported_zero() -> i64 {
    0
}

/// 0x5ea0: returns, doing nothing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05ea0")]
#[unsafe(link_section = ".text.fn_05ea0")]
pub unsafe extern "C" fn noop_hook() {}

/// 0x611c: returns -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_0611c")]
#[unsafe(link_section = ".text.fn_0611c")]
pub unsafe extern "C" fn unsupported_c() -> i64 {
    -1
}

/// 0x6598: `(q)`: pops a byte from the 128-byte ring at `q` + 4 (write index +132, read index +136), or -1 when empty.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06598")]
#[unsafe(link_section = ".text.fn_06598")]
pub unsafe extern "C" fn ring_get(q: u64) -> i64 {
    unsafe {
        let r = rd32(q + 136) as i32;
        if rd32(q + 132) as i32 == r {
            return -1;
        }
        let b = rd8(q.wrapping_add(r as i64 as u64) + 4);
        wr32(q + 136, ((r + 1) % 128) as u32);
        b as i64
    }
}

/// 0x65dc: `()`: 0x6598 of what 0x4010 gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_065dc")]
#[unsafe(link_section = ".text.fn_065dc")]
pub unsafe extern "C" fn current_ring_get() -> u64 {
    unsafe { names::ring_get_06598(names::get_f5()) }
}

/// 0x16b98: `(p)`: the 32-bit word at `p`, sign-extended, loaded in the return's delay slot (Rust is 12 bytes against SGI's 8).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_16b98")]
#[unsafe(link_section = ".text.fn_16b98")]
pub unsafe extern "C" fn load_word() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $ra",
        "lw $v0, 0($a0)",
        ".set pop",
    )
}

/// 0x1a828: `(buf, v)`: writes the nine letters of bits 10:2 of `v` (a '-' for a clear bit), then 'E', a digit from bits 1:0 and a NUL into `buf`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1a828")]
#[unsafe(link_section = ".text.fn_1a828")]
pub unsafe extern "C" fn flag_string() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "addiu $12, $0, -1",
        "addiu $13, $0, 45",
        "addiu $11, $0, 1",
        "or $7, $4, $0",
        "ld $9, -32696($28)",
        "addiu $8, $0, 8",
        "sra $10, $5, 0x2",
        "addiu $2, $0, 69",
        "sb $2, 9($4)",
        "andi $1, $5, 0x3",
        "addiu $1, $1, 48",
        "beq $0, $0, .Lbc_1a870",
        "sb $1, 10($4)",
        ".Lbc_1a85c:",
        "lbu $3, 11096($9)",
        "sb $3, 8($7)",
        ".Lbc_1a864:",
        "daddiu $7, $7, -1",
        "beq $8, $12, .Lbc_1a888",
        "daddiu $9, $9, -1",
        ".Lbc_1a870:",
        "sllv $5, $11, $8",
        "and $5, $10, $5",
        "bne $5, $0, .Lbc_1a85c",
        "addiu $8, $8, -1",
        "beq $0, $0, .Lbc_1a864",
        "sb $13, 8($7)",
        ".Lbc_1a888:",
        "jr $31",
        "sb $0, 11($4)",
        ".set pop",
    )
}

/// 0x1bb4c: `(list)`: removes the 112-byte record with the largest key from the list, compacts the rest and hands the removed record to 0x5aea4.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1bb4c")]
#[unsafe(link_section = ".text.fn_1bb4c")]
pub unsafe extern "C" fn take_largest() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -144",
        "sd $16, 104($29)",
        "sd $31, 112($29)",
        "jal fn_5ad4c",
        "or $16, $4, $0",
        "lw $4, 0($16)",
        "slti $1, $4, 2",
        "sd $18, 120($29)",
        "or $7, $16, $0",
        "addiu $8, $0, 1",
        "sd $17, 128($29)",
        "bne $1, $0, .Lbc_1bc3c",
        "addiu $11, $4, -1",
        "dsll $10, $11, 0x3",
        "dsubu $10, $10, $11",
        "or $17, $16, $0",
        "dsll $10, $10, 0x4",
        "ld $9, 8($16)",
        "or $18, $0, $0",
        "daddu $10, $10, $16",
        ".Lbc_1bb9c:",
        "ld $12, 120($7)",
        "sltu $12, $12, $9",
        "beq $12, $0, .Lbc_1bbc4",
        "daddiu $7, $7, 112",
        "dsll $17, $8, 0x3",
        "dsubu $17, $17, $8",
        "dsll $17, $17, 0x4",
        "daddu $17, $16, $17",
        "or $18, $8, $0",
        "ld $9, 8($17)",
        ".Lbc_1bbc4:",
        "bne $7, $10, .Lbc_1bb9c",
        "addiu $8, $8, 1",
        "sltu $24, $2, $9",
        "beq $24, $0, .Lbc_1bbe4",
        "addiu $6, $0, 104",
        ".Lbc_1bbd8:",
        "jal fn_5ad88",
        "dsubu $4, $9, $2",
        ".Lbc_1bbe0:",
        "addiu $6, $0, 104",
        ".Lbc_1bbe4:",
        "daddiu $5, $17, 16",
        "jal fn_549dc",
        "daddiu $4, $29, 0",
        "lw $8, 0($16)",
        "addiu $8, $8, -1",
        "daddiu $5, $17, 120",
        "subu $7, $8, $18",
        "daddiu $4, $17, 8",
        "dsll $6, $7, 0x3",
        "sw $8, 0($16)",
        "dsubu $6, $6, $7",
        "jal fn_549dc",
        "dsll $6, $6, 0x4",
        "addiu $5, $0, 1",
        "jal fn_5aea4",
        "daddiu $4, $29, 0",
        "ld $31, 112($29)",
        "ld $16, 104($29)",
        "ld $18, 120($29)",
        "ld $17, 128($29)",
        "jr $31",
        "daddiu $29, $29, 144",
        ".Lbc_1bc3c:",
        "ld $9, 8($16)",
        "sltu $10, $2, $9",
        "or $18, $0, $0",
        "bne $10, $0, .Lbc_1bbd8",
        "or $17, $16, $0",
        "or $17, $16, $0",
        "beq $0, $0, .Lbc_1bbe0",
        "or $18, $0, $0",
        ".set pop",
    )
}

/// 0x1c3f8: `(p)`: stores a zero word at `p`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1c3f8")]
#[unsafe(link_section = ".text.fn_1c3f8")]
pub unsafe extern "C" fn clear_word() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "jr $31",
        "sw $0, 0($4)",
        ".set pop",
    )
}

/// 0x1d984: `(x)`: reverses the order of the hexadecimal digits of `x` (0 for 0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1d984")]
#[unsafe(link_section = ".text.fn_1d984")]
pub unsafe extern "C" fn reverse_nibbles(mut x: u64) -> u64 {
    let mut r = 0;
    while x != 0 {
        r = (r << 4) | (x & 0xf);
        x >>= 4;
    }
    r
}

/// 0x1ea9c: `(p)`: steps the word at `p` by one, wrapping to 0 after 521. Both stores happen, as SGI's does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ea9c")]
#[unsafe(link_section = ".text.fn_1ea9c")]
pub unsafe extern "C" fn step_wrap(p: *mut i32) {
    let v = unsafe { p.read_volatile() };
    unsafe { p.write_volatile(v.wrapping_add(1)) };
    if v >= 521 {
        unsafe { p.write_volatile(0) };
    }
}

/// 0x20070: `(q, v)`: pushes `v` into a queue of words kept after a half-word count at `q`, then wraps the count to 10 bits, keeping its sign.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_20070")]
#[unsafe(link_section = ".text.fn_20070")]
pub unsafe extern "C" fn queue_push() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lh $3,0($4)",
        "dsll $2,$3,0x2",
        "addiu $3,$3,1",
        "sh $3,0($4)",
        "daddu $2,$4,$2",
        "sw $5,4($2)",
        "lh $1,0($4)",
        "sra $2,$1,0x1f",
        "xor $1,$1,$2",
        "subu $1,$1,$2",
        "andi $1,$1,0x3ff",
        "xor $1,$1,$2",
        "subu $1,$1,$2",
        "jr $31",
        "sh $1,0($4)",
        ".set pop",
    )
}

/// 0x200ac: `(n, map)`: 1 when bit `n` of the bitmap of doublewords at `map` is clear, 0 when it is set or `n` is -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_200ac")]
#[unsafe(link_section = ".text.fn_200ac")]
pub unsafe extern "C" fn bit_clear(n: i32, map: *const u64) -> u64 {
    if n == -1 {
        return 0;
    }
    let word = unsafe { map.offset((n / 64) as isize).read() };
    let sh = (n % 64) as u32 & 63;
    (((word & (1u64 << sh)) >> sh) == 0) as u64
}

/// 0x200fc: `(q)`: the word of the queue at `q` the half at +2 picks, and steps that half to 10 bits, keeping its sign.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_200fc")]
#[unsafe(link_section = ".text.fn_200fc")]
pub unsafe extern "C" fn queue_pop() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lh $2,2($4)",
        "addiu $5,$2,1",
        "dsll32 $1,$5,0x10",
        "dsra32 $1,$1,0x10",
        "sra $3,$1,0x1f",
        "xor $1,$1,$3",
        "dsll $2,$2,0x2",
        "subu $1,$1,$3",
        "sh $5,2($4)",
        "daddu $2,$4,$2",
        "andi $1,$1,0x3ff",
        "lw $2,4($2)",
        "xor $1,$1,$3",
        "subu $1,$1,$3",
        "jr $31",
        "sh $1,2($4)",
        ".set pop",
    )
}

/// 0x2013c: `(q)`: 1 when the halves at +0 and +2 are equal (the queue is empty), else 0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2013c")]
#[unsafe(link_section = ".text.fn_2013c")]
pub unsafe extern "C" fn queue_is_empty() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lh $3,2($4)",
        "lh $2,0($4)",
        "xor $2,$2,$3",
        "jr $31",
        "sltiu $2,$2,1",
        ".set pop",
    )
}

/// 0x20150: `(q)`: clears the halves at +0 and +2 and fills the words from +4 to +4096 with -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_20150")]
#[unsafe(link_section = ".text.fn_20150")]
pub unsafe extern "C" fn queue_clear() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $6,$4,$0",
        "sh $0,0($4)",
        "addiu $8,$0,-1",
        "daddiu $7,$4,4096",
        "sh $0,2($4)",
        "L20150_20164:",
        "daddiu $6,$6,4",
        "bne $6,$7,L20150_20164",
        "sw $8,0($6)",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x2321c: `(q, out)`: takes the entry the byte at `q`+1 names (24 bytes each from `q`+8), steps that byte (stored twice) and copies the entry's
/// word, doubleword and doubleword to `out` at +0, +8 and +16.
#[unsafe(export_name = "rb_fn_2321c")]
#[unsafe(link_section = ".text.fn_2321c")]
#[unsafe(naked)]
pub unsafe extern "C" fn ring_take() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lbu $a2, 1($a0)",
        "dsll $v1, $a2, 0x2",
        "dsubu $v1, $v1, $a2",
        "dsll $v1, $v1, 0x3",
        "daddu $v1, $a0, $v1",
        "lw $at, 8($v1)",
        "ld $v0, 16($v1)",
        "addiu $a2, $a2, 1",
        "sb $a2, 1($a0)",
        "ld $v1, 24($v1)",
        "sb $a2, 1($a0)",
        "sd $v1, 16($a1)",
        "sd $v0, 8($a1)",
        "jr $ra",
        "sw $at, 0($a1)",
        ".set pop",
    )
}

/// 0x23258: `(q)`: 1 when the bytes at `q` and `q`+1 are equal, else 0.
#[unsafe(export_name = "rb_fn_23258")]
#[unsafe(link_section = ".text.fn_23258")]
#[unsafe(naked)]
pub unsafe extern "C" fn ring_empty() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lbu $v1, 1($a0)",
        "lbu $v0, 0($a0)",
        "xor $v0, $v0, $v1",
        "jr $ra",
        "sltiu $v0, $v0, 1",
        ".set pop",
    )
}

/// 0x234f8: `(q)`: clears the bytes at `q` and `q`+1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_234f8")]
#[unsafe(link_section = ".text.fn_234f8")]
pub unsafe extern "C" fn ring_clear() {
    naked_asm!(".set push", ".set noreorder", ".set noat", "sb $0,0($4)", "jr $31", "sb $0,1($4)", ".set pop")
}

/// 0x23884: `(w, n, v)`: `w` with the nibble `n` (taken modulo 16) replaced by `v` shifted into place (not masked to a nibble).
#[unsafe(export_name = "rb_fn_23884")]
#[unsafe(link_section = ".text.fn_23884")]
#[unsafe(naked)]
pub unsafe extern "C" fn nibble_set() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sll $v1, $a1, 0x2",
        "addiu $v0, $zero, 15",
        "dsllv $v0, $v0, $v1",
        "nor $v0, $v0, $zero",
        "dsllv $v1, $a2, $v1",
        "and $v0, $a0, $v0",
        "jr $ra",
        "or $v0, $v0, $v1",
        ".set pop",
    )
}

/// 0x238a4: `(w, n)`: nibble `n` (modulo 16) of `w`.
#[unsafe(export_name = "rb_fn_238a4")]
#[unsafe(link_section = ".text.fn_238a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn nibble_get() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "sll $v0, $a1, 0x2",
        "dsrlv $v0, $a0, $v0",
        "jr $ra",
        "andi $v0, $v0, 0xf",
        ".set pop",
    )
}

/// 0x238b4: `(w, n)`: the low `n` nibbles of `w`; 0 for `n` of 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_238b4")]
#[unsafe(link_section = ".text.fn_238b4")]
pub unsafe extern "C" fn nibbles_low(w: u64, n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    w & (u64::MAX >> (64u64.wrapping_sub(n << 2) & 63))
}

/// 0x238dc: `(w)`: 0 when nibble 0 of `w` is 0, else the index of the first zero nibble from 1 up. All sixteen non-zero never ends: the shift wraps at 64.
#[inline(never)]
#[unsafe(export_name = "rb_fn_238dc")]
#[unsafe(link_section = ".text.fn_238dc")]
pub unsafe extern "C" fn nibble_run(w: u64) -> u64 {
    if w & 15 == 0 {
        return 0;
    }
    let mut s = 0u64;
    let mut n = 0u64;
    loop {
        s += 4;
        n += 1;
        if w & (15u64 << (s & 63)) == 0 {
            return n;
        }
    }
}

/// 0x27024: always 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27024")]
#[unsafe(link_section = ".text.fn_27024")]
pub unsafe extern "C" fn always_true() -> u64 {
    1
}

/// 0x2702c: `(x)`: 0 when bits 7:4 of `x` are 5, else bit 0 of `x`-1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2702c")]
#[unsafe(link_section = ".text.fn_2702c")]
pub unsafe extern "C" fn even_unless_5x(x: u64) -> u64 {
    if x & 0xf0 == 0x50 {
        return 0;
    }
    x.wrapping_sub(1) & 1
}

/// 0x2a840: the sum of `len` bytes: single bytes to an 8-byte boundary, 1 KB blocks, single bytes.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2a840")]
#[unsafe(link_section = ".text.fn_2a840")]
pub unsafe extern "C" fn byte_sum(p: u64, len: u64) -> u64 {
    unsafe {
        let mut p = p;
        let mut left = len;
        let mut sum = 0u64;
        // SGI reads the aligned word and shifts the byte to the top.
        let byte = |a: u64| ((((a & !3) as *const u32).read_volatile() << ((a & 3) * 8)) >> 24) as u64;
        while left != 0 && p & 7 != 0 {
            sum += byte(p);
            p += 1;
            left -= 1;
        }
        while left >= 0x400 {
            let v = names::block_byte_sum(p);
            sum += (v & 0xffff) + ((v >> 16) & 0xffff) + ((v >> 32) & 0xffff) + (v >> 48);
            p += 0x400;
            left -= 0x400;
        }
        while left != 0 {
            sum += byte(p);
            p += 1;
            left -= 1;
        }
        sum
    }
}

/// 0x326d0: `(c)`: stores the byte at the PROM's output cursor (a doubleword of its data, gp-32352 plus 28712) and moves the cursor on.
#[inline(never)]
#[unsafe(export_name = "rb_fn_326d0")]
#[unsafe(link_section = ".text.fn_326d0")]
pub unsafe extern "C" fn put_output_byte(c: u64) {
    unsafe {
        let cell = g!(-32352);
        let p = rd64(cell + 28712);
        wr8(p, c as u8);
        wr64(cell + 28712, p + 1);
    }
}

/// 0x326e8: the next byte of a stream of big-endian doublewords: gives the top byte of the word held at gp-32352 plus 28696 and shifts it
/// up one byte, taking the next word from the stream pointer (+28688, moved on by 8) when its count (+28704) has run out.
#[inline(never)]
#[unsafe(export_name = "rb_fn_326e8")]
#[unsafe(link_section = ".text.fn_326e8")]
pub unsafe extern "C" fn next_byte() -> u64 {
    unsafe {
        let cell = g!(-32352);
        let mut count = lw(cell + 28704);
        let mut word = rd64(cell + 28696);
        if count == 0 {
            let p = rd64(cell + 28688);
            word = rd64(p);
            wr64(cell + 28688, p + 8);
            count = 8;
        }
        wr32(cell + 28704, (count - 1) as u32);
        wr64(cell + 28696, word << 8);
        word >> 56
    }
}

/// Stores `byte` through the cursor pointer at `cursor` and advances it: the string writer's
/// output callback.
#[unsafe(export_name = "fn_32728")]
#[unsafe(link_section = ".text.fn_32728")]
#[inline(never)]
pub unsafe extern "C" fn put_byte(byte: u64, cursor: u64) -> u64 {
    unsafe {
        let at = rd64(cursor);
        wr64(cursor, at.wrapping_add(1));
        wr8(at, byte as u8);
    }
    0
}

/// Calls the hook function whose pointer lives in the first doubleword the hook-table accessor
/// returns, if it is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37df0")]
#[unsafe(link_section = ".text.fn_37df0")]
pub unsafe extern "C" fn call_hook(a0: u64) {
    unsafe {
        let arg = a0;
        if rd64(names::get_f3()) != 0 {
            let f: unsafe extern "C" fn(u64) = core::mem::transmute(rd64(names::get_f3()));
            f(read_volatile(&arg));
        }
    }
}

/// `p[idx]`, or 0 when `p` is null; `idx` is taken as 32 bits.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c720")]
#[unsafe(link_section = ".text.ovf.fn_3c720")]
pub unsafe extern "C" fn byte_at(p: u64, idx: u64) -> u64 {
    unsafe {
        let mut r = 0;
        if p != 0 {
            r = read_volatile((p + zext32(idx)) as *const u8) as u64;
        }
        r
    }
}

/// 0x546b0: take lock `bit` of `MD_PERF_CNT0` with interrupts off, waiting up to `timeout`
/// microseconds (for ever when 0). Returns 0, or -1 on timeout.
#[unsafe(export_name = "rb_fn_546b0")]
#[unsafe(link_section = ".text.fn_546b0")]
#[inline(never)]
pub unsafe extern "C" fn acquire_lock(bit: u64, timeout: u64) -> i64 {
    unsafe {
        frame_pad!(4);
        let deadline = if timeout != 0 { names::usec_now().wrapping_add(timeout) } else { u64::MAX };
        let mask = 1u64 << (bit & 63);
        let lock = got::<GOT_LOCK>();
        let mut taken = false;
        loop {
            if rd64(lock) & mask != 0 {
                loop {
                    if deadline < names::usec_now() {
                        return -1;
                    }
                    if rd64(lock) & mask == 0 {
                        break;
                    }
                }
            }
            names::slice_pair_wait(0);
            if rd64(lock) & mask == 0 {
                let v = rd64(lock);
                taken = true;
                wr64(lock, v | mask);
            }
            names::clear_slice_pend_level();
            if taken {
                return 0;
            }
        }
    }
}

/// Does nothing and returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5aa30")]
#[unsafe(link_section = ".text.fn_5aa30")]
pub unsafe extern "C" fn return_zero_a() -> u64 {
    0
}

/// Does nothing and returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5aa6c")]
#[unsafe(link_section = ".text.fn_5aa6c")]
pub unsafe extern "C" fn return_zero_b() -> u64 {
    0
}

/// 0x33070: returns -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_33070")]
#[unsafe(link_section = ".text.fn_33070")]
pub unsafe extern "C" fn unsupported_d() -> i64 {
    -1
}

/// 0x5af80: `(list, entry, stack, arg)`: calls `entry(list, arg)` on `stack`, then removes the largest record from `list` (0x1bb4c).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_5af80")]
#[unsafe(link_section = ".text.fn_5af80")]
pub unsafe extern "C" fn run_on_stack_then_take_largest(_list: u64, _entry: u64, _stack: u64, _arg: u64) {
    // Rust has no form that moves the stack pointer to a caller-given stack.
    naked_asm!(
        ".set push",
        ".set noreorder",
        "move $29, $6",
        "move $2, $5",
        "daddiu $29, $29, -16",
        "move $5, $7",
        "jalr $2",
        "sd $4, 0($29)",
        "ld $4, 0($29)",
        "jal fn_1bb4c",
        "daddiu $29, $29, 16",
        "nop",
        ".set pop",
    )
}
