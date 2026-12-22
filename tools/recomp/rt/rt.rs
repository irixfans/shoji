//! Runtime of the lifted code: the register file, the guest-order memory accessors and the call into SGI's own code.
//! Words in guest memory are big endian whatever the CPU's order (the rule of ip32/prom/README.md, "Little-endian build").
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

pub use crate::abi::{wx, Addr, Word};

#[repr(C)]
pub struct Regs {
    pub r: [u64; 32],
    pub hi: u64,
    pub lo: u64,
    pub nsp: Addr,
    pub target: Addr,
}

static mut FPR: [u64; 32] = [0; 32];
pub unsafe fn fpr_get(n: u32) -> u64 {
    (*core::ptr::addr_of!(FPR))[n as usize]
}
pub unsafe fn fpr_lo(n: u32) -> u64 {
    fpr_get(n) as u32 as i32 as i64 as u64
}
pub unsafe fn fpr_set(n: u32, v: u64) {
    (*core::ptr::addr_of_mut!(FPR))[n as usize] = v;
}
pub unsafe fn fpr_set_lo(n: u32, v: u64) {
    fpr_set(n, (fpr_get(n) & !0xFFFF_FFFF) | (v & 0xFFFF_FFFF));
}

/// A caller leaves a register the callee reads in the register file.
pub unsafe fn rfset<const N: usize>(g: &mut Regs, v: Word) {
    g.r[N] = wx(v);
}
pub unsafe fn fpr_lo32(n: u32) -> u32 {
    fpr_get(n) as u32
}
/// The double an o32 image keeps in an even/odd pair: the even register is the low word.
pub unsafe fn fpr_pair(n: u32) -> u64 {
    (fpr_get(n + 1) << 32) | (fpr_get(n) & 0xFFFF_FFFF)
}
pub unsafe fn fpr_set_pair(n: u32, v: u64) {
    fpr_set_lo(n, v);
    fpr_set_lo(n + 1, v >> 32);
}

/// The floating-point control and status register is the machine's own, so rounding, the flags and the enabled exceptions are the
/// hardware's. Arithmetic below is ordinary Rust, which compiles to the real instructions.
pub unsafe fn cfc1() -> Word {
    let v: u32;
    asm!("cfc1 {0}, $31", out(reg) v, options(nostack));
    v as i32 as i64 as Word
}
pub unsafe fn ctc1(v: u32) {
    asm!("ctc1 {0}, $31", in(reg) v, options(nostack));
}
pub unsafe fn fcc() -> u32 {
    (cfc1() as u32 >> 23) & 1
}
unsafe fn set_fcc(c: bool) {
    ctc1((cfc1() as u32 & !(1 << 23)) | ((c as u32) << 23));
}
unsafe fn get_s(n: u32) -> f32 {
    f32::from_bits(fpr_get(n) as u32)
}
unsafe fn put_s(n: u32, v: f32) {
    fpr_set_lo(n, v.to_bits() as u64);
}
unsafe fn get_d<const W: bool>(n: u32) -> f64 {
    f64::from_bits(if W { fpr_get(n) } else { fpr_pair(n) })
}
unsafe fn put_d<const W: bool>(n: u32, v: f64) {
    if W { fpr_set(n, v.to_bits()) } else { fpr_set_pair(n, v.to_bits()) }
}
/// add, sub, mul, div, abs, mov, neg (OP 0 to 3, 5 to 7) on singles (FMT 16) or doubles (FMT 17).
pub unsafe fn fp_arith<const FMT: u32, const OP: u32, const W: bool>(fd: u32, fs: u32, ft: u32) {
    if FMT == 16 {
        let (a, b) = (get_s(fs), get_s(ft));
        put_s(fd, match OP { 0 => a + b, 1 => a - b, 2 => a * b, 3 => a / b, 5 => f32::from_bits(a.to_bits() & 0x7FFF_FFFF), 6 => a, _ => -a });
    } else {
        let (a, b) = (get_d::<W>(fs), get_d::<W>(ft));
        put_d::<W>(fd, match OP { 0 => a + b, 1 => a - b, 2 => a * b, 3 => a / b, 5 => f64::from_bits(a.to_bits() & !(1 << 63)), 6 => a, _ => -a });
    }
}
/// c.cond: the condition code bits are unordered, equal, less (1, 2, 4); the result is the flag a following bc1t or bc1f reads.
pub unsafe fn fp_cmp<const FMT: u32, const COND: u32, const W: bool>(fs: u32, ft: u32) {
    let (lt, eq, un) = if FMT == 16 {
        let (a, b) = (get_s(fs), get_s(ft));
        (a < b, a == b, a != a || b != b)
    } else {
        let (a, b) = (get_d::<W>(fs), get_d::<W>(ft));
        (a < b, a == b, a != a || b != b)
    };
    set_fcc((COND & 1 != 0 && un) || (COND & 2 != 0 && eq) || (COND & 4 != 0 && lt));
}
/// cvt.s and cvt.d from a single, double, word or doubleword.
pub unsafe fn fp_to_float<const FROM: u32, const TO: u32, const W: bool>(fd: u32, fs: u32) {
    let d: f64 = match FROM {
        16 => get_s(fs) as f64,
        17 => get_d::<W>(fs),
        20 => fpr_get(fs) as u32 as i32 as f64,
        _ => (if W { fpr_get(fs) } else { fpr_pair(fs) }) as i64 as f64,
    };
    if TO == 16 {
        put_s(fd, match FROM { 16 => get_s(fs), 20 => fpr_get(fs) as u32 as i32 as f32, 21 => (if W { fpr_get(fs) } else { fpr_pair(fs) }) as i64 as f32, _ => d as f32 });
    } else {
        put_d::<W>(fd, d);
    }
}
/// Round to an integral value: MODE 0 nearest even, 1 toward zero, 2 up, 3 down, 4 as the control register says. Never leans on the
/// hardware's own rounding, which is the very mode being applied.
fn integral(x: f64, mode: u32, rm: u32) -> f64 {
    let m = if mode == 4 { rm & 3 } else { mode };
    if !(x.abs() < 4503599627370496.0) {
        return x;
    }
    let t = x as i64 as f64;
    match m {
        1 => t,
        2 => if x > t { t + 1.0 } else { t },
        3 => if x < t { t - 1.0 } else { t },
        _ => {
            let d = x - t;
            let up = if x < 0.0 { -1.0 } else { 1.0 };
            if d.abs() > 0.5 || d.abs() == 0.5 && (t as i64) & 1 != 0 { t + up } else { t }
        }
    }
}
/// round, trunc, ceil, floor and cvt to a word (TO 20) or doubleword (TO 21). An out-of-range value saturates.
pub unsafe fn fp_to_int<const FROM: u32, const TO: u32, const MODE: u32, const W: bool>(fd: u32, fs: u32) {
    let x = if FROM == 16 { get_s(fs) as f64 } else { get_d::<W>(fs) };
    let r = integral(x, MODE, cfc1() as u32);
    if TO == 20 {
        fpr_set_lo(fd, (if r != r { i32::MAX } else { r as i32 }) as u32 as u64);
    } else {
        let v = (if r != r { i64::MAX } else { r as i64 }) as u64;
        if W { fpr_set(fd, v) } else { fpr_set_pair(fd, v) }
    }
}
pub unsafe fn sp_get(g: &mut Regs, frame: Word) -> Word {
    (g.r[29] as Word).wrapping_sub(frame)
}
pub unsafe fn sp_set(g: &mut Regs, v: Word) {
    g.r[29] = wx(v);
}

#[inline(always)]
pub fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}
pub fn add_ov(a: u32, b: u32) -> u32 {
    match (a as i32).checked_add(b as i32) { Some(v) => v as u32, None => unsafe { add_trap(a, b) } }
}
pub fn sub_ov(a: u32, b: u32) -> u32 {
    match (a as i32).checked_sub(b as i32) { Some(v) => v as u32, None => unsafe { sub_trap(a, b) } }
}
/// On overflow the instruction itself runs, so the core raises the integer overflow exception as it does for SGI's code.
#[cold]
#[inline(never)]
unsafe fn add_trap(a: u32, b: u32) -> u32 {
    let r: u32;
    asm!("add {0}, {1}, {2}", out(reg) r, in(reg) a, in(reg) b, options(nostack));
    r
}
#[cold]
#[inline(never)]
unsafe fn sub_trap(a: u32, b: u32) -> u32 {
    let r: u32;
    asm!("sub {0}, {1}, {2}", out(reg) r, in(reg) a, in(reg) b, options(nostack));
    r
}
pub fn dadd_ov(a: u64, b: u64) -> u64 {
    match (a as i64).checked_add(b as i64) { Some(v) => v as u64, None => unsafe { dadd_trap(a, b) } }
}
pub fn dsub_ov(a: u64, b: u64) -> u64 {
    match (a as i64).checked_sub(b as i64) { Some(v) => v as u64, None => unsafe { dsub_trap(a, b) } }
}
#[cfg(target_pointer_width = "64")]
#[cold]
#[inline(never)]
unsafe fn dadd_trap(a: u64, b: u64) -> u64 {
    let r: u64;
    asm!(".set push", ".set mips64", "dadd {0}, {1}, {2}", ".set pop", out(reg) r, in(reg) a, in(reg) b, options(nostack));
    r
}
#[cfg(target_pointer_width = "64")]
#[cold]
#[inline(never)]
unsafe fn dsub_trap(a: u64, b: u64) -> u64 {
    let r: u64;
    asm!(".set push", ".set mips64", "dsub {0}, {1}, {2}", ".set pop", out(reg) r, in(reg) a, in(reg) b, options(nostack));
    r
}
#[cfg(not(target_pointer_width = "64"))]
unsafe fn dadd_trap(_a: u64, _b: u64) -> u64 {
    unsupported(0xDADD)
}
#[cfg(not(target_pointer_width = "64"))]
unsafe fn dsub_trap(_a: u64, _b: u64) -> u64 {
    unsupported(0xD5B0)
}
/// High word of a 32 by 32 bit product, signed and unsigned.
pub fn mulhs(a: u32, b: u32) -> u32 {
    (((a as i32 as i64) * (b as i32 as i64)) >> 32) as u32
}
pub fn mulhu(a: u32, b: u32) -> u32 {
    (((a as u64) * (b as u64)) >> 32) as u32
}
/// Quotient and remainder as `div` and `divu` leave them in LO and HI; a zero divisor is undefined in the architecture and gives 0.
pub fn divs(a: u32, b: u32) -> u32 {
    if b == 0 { 0 } else { (a as i32).wrapping_div(b as i32) as u32 }
}
pub fn rems(a: u32, b: u32) -> u32 {
    if b == 0 { 0 } else { (a as i32).wrapping_rem(b as i32) as u32 }
}
pub fn divu(a: u32, b: u32) -> u32 {
    if b == 0 { 0 } else { a / b }
}
pub fn remu(a: u32, b: u32) -> u32 {
    if b == 0 { 0 } else { a % b }
}
/// Coprocessor 0, cache, TLB and trap instructions have no Rust spelling: each is one call here.
#[inline(always)]
pub unsafe fn cp0_read<const R: u32, const S: u32>() -> u32 {
    let v: u32;
    asm!(".set push", ".set mips64", ".set noat", "mfc0 {0}, ${1}, {2}", ".set pop", out(reg) v, const R, const S, options(nostack));
    v
}
#[inline(always)]
pub unsafe fn cp0_write<const R: u32, const S: u32>(v: u32) {
    asm!(".set push", ".set mips64", ".set noat", "mtc0 {0}, ${1}, {2}", ".set pop", in(reg) v, const R, const S, options(nostack));
}
#[inline(always)]
pub unsafe fn cache<const OP: u32>(addr: Addr) {
    asm!(".set push", ".set noat", "cache {1}, 0({0})", ".set pop", in(reg) addr, const OP, options(nostack));
}
#[inline(always)]
pub unsafe fn sync() {
    asm!("sync", options(nostack));
}
#[inline(always)]
pub unsafe fn tlbr() {
    asm!("tlbr", options(nostack));
}
#[inline(always)]
pub unsafe fn tlbwi() {
    asm!("tlbwi", options(nostack));
}
#[inline(always)]
pub unsafe fn tlbwr() {
    asm!("tlbwr", options(nostack));
}
#[inline(always)]
pub unsafe fn tlbp() {
    asm!("tlbp", options(nostack));
}
#[inline(always)]
pub unsafe fn syscall() {
    asm!("syscall", options(nostack));
}
#[inline(always)]
pub unsafe fn brk<const C1: u32, const C2: u32>() {
    asm!("break {0}, {1}", const C1, const C2, options(nostack));
}
/// teq, tne, tge, tgeu, tlt and tltu (OP in that order): the test is made here, the trap is the instruction itself.
#[inline(always)]
pub unsafe fn trap<const OP: u32, const CODE: u32>(a: Word, b: Word) {
    let s = |v: Word| ((v as u64) << (64 - Word::BITS)) as i64 >> (64 - Word::BITS);
    let hit = match OP {
        0 => a == b,
        1 => a != b,
        2 => s(a) >= s(b),
        3 => a >= b,
        4 => s(a) < s(b),
        _ => a < b,
    };
    if hit {
        asm!("teq $zero, $zero, {0}", const CODE, options(nostack));
    }
}
pub unsafe fn eret() -> ! {
    asm!("eret", options(noreturn));
}
/// The 64-bit forms of the above: the high doubleword of a product, quotient and remainder.
pub fn dmulhs(a: u64, b: u64) -> u64 {
    (((a as i64 as i128) * (b as i64 as i128)) >> 64) as u64
}
pub fn dmulhu(a: u64, b: u64) -> u64 {
    (((a as u128) * (b as u128)) >> 64) as u64
}
pub fn ddivs(a: u64, b: u64) -> u64 {
    if b == 0 { 0 } else { (a as i64).wrapping_div(b as i64) as u64 }
}
pub fn drems(a: u64, b: u64) -> u64 {
    if b == 0 { 0 } else { (a as i64).wrapping_rem(b as i64) as u64 }
}
pub fn ddivu(a: u64, b: u64) -> u64 {
    if b == 0 { 0 } else { a / b }
}
pub fn dremu(a: u64, b: u64) -> u64 {
    if b == 0 { 0 } else { a % b }
}
#[cfg(target_pointer_width = "64")]
#[inline(always)]
pub unsafe fn dcp0_read<const R: u32, const S: u32>() -> u64 {
    let v: u64;
    asm!(".set push", ".set mips64", ".set noat", "dmfc0 {0}, ${1}, {2}", ".set pop", out(reg) v, const R, const S, options(nostack));
    v
}
#[cfg(target_pointer_width = "64")]
#[inline(always)]
pub unsafe fn dcp0_write<const R: u32, const S: u32>(v: u64) {
    asm!(".set push", ".set mips64", ".set noat", "dmtc0 {0}, ${1}, {2}", ".set pop", in(reg) v, const R, const S, options(nostack));
}
/// An instruction recomp does not translate, named by its address (the lifted routine stops here).
#[inline(never)]
pub unsafe fn unsupported(_at: u32) -> ! {
    asm!("break 7", options(noreturn))
}
#[inline(always)]
pub unsafe fn ld8(a: Addr) -> u8 {
    read_volatile(a as usize as *const u8)
}
#[inline(always)]
pub unsafe fn ld16(a: Addr) -> u16 {
    u16::from_be(read_volatile(a as usize as *const u16))
}
#[inline(always)]
pub unsafe fn ld32(a: Addr) -> u32 {
    u32::from_be(read_volatile(a as usize as *const u32))
}
#[cfg(target_pointer_width = "64")]
#[inline(always)]
pub unsafe fn ld64(a: Addr) -> u64 {
    u64::from_be(read_volatile(a as usize as *const u64))
}
/// A 32-bit target has no 64-bit load, but the guest's `ld` is one bus access (a device sees it as one): do it with `ld`.
#[cfg(target_pointer_width = "32")]
#[inline(always)]
pub unsafe fn ld64(a: Addr) -> u64 {
    let (hi, lo): (u32, u32);
    asm!(".set push", ".set mips3", ".set noat", "ld {t}, 0({a})", "dsrl32 {h}, {t}, 0", "sll {l}, {t}, 0", ".set pop",
         a = in(reg) a, t = out(reg) _, h = out(reg) hi, l = out(reg) lo, options(nostack));
    u64::from_be(((hi as u64) << 32) | lo as u64)
}
#[inline(always)]
pub unsafe fn st8(a: Addr, v: u8) {
    write_volatile(a as usize as *mut u8, v)
}
#[inline(always)]
pub unsafe fn st16(a: Addr, v: u16) {
    write_volatile(a as usize as *mut u16, v.to_be())
}
#[inline(always)]
pub unsafe fn st32(a: Addr, v: u32) {
    write_volatile(a as usize as *mut u32, v.to_be())
}
#[cfg(target_pointer_width = "64")]
#[inline(always)]
pub unsafe fn st64(a: Addr, v: u64) {
    write_volatile(a as usize as *mut u64, v.to_be())
}
#[cfg(target_pointer_width = "32")]
#[inline(always)]
pub unsafe fn st64(a: Addr, v: u64) {
    let v = v.to_be();
    asm!(".set push", ".set mips3", ".set noat", "dsll32 {t}, {h}, 0", "dsll32 {u}, {l}, 0", "dsrl32 {u}, {u}, 0", "or {t}, {t}, {u}",
         "sd {t}, 0({a})", ".set pop", a = in(reg) a, h = in(reg) (v >> 32) as u32, l = in(reg) v as u32, t = out(reg) _, u = out(reg) _,
         options(nostack));
}
static mut LL_ADDR: Addr = 0;
static mut LL_VAL: u64 = 0;
/// ll and sc: the store takes effect only while the word still holds what the load saw, as one atomic compare-and-swap.
pub unsafe fn ll32(a: Addr) -> u32 {
    let v = ld32(a);
    LL_ADDR = a;
    LL_VAL = v as u64;
    v
}
pub unsafe fn sc32(a: Addr, v: u32) -> u32 {
    use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
    let ok = LL_ADDR == a && (*(a as usize as *const AtomicU32)).compare_exchange((LL_VAL as u32).to_be(), v.to_be(), SeqCst, SeqCst).is_ok();
    LL_ADDR = 0;
    ok as u32
}
#[cfg(target_pointer_width = "64")]
pub unsafe fn ll64(a: Addr) -> u64 {
    let v = ld64(a);
    LL_ADDR = a;
    LL_VAL = v;
    v
}
#[cfg(target_pointer_width = "64")]
pub unsafe fn sc64(a: Addr, v: u64) -> u64 {
    use core::sync::atomic::{AtomicU64, Ordering::SeqCst};
    let ok = LL_ADDR == a && (*(a as usize as *const AtomicU64)).compare_exchange(LL_VAL.to_be(), v.to_be(), SeqCst, SeqCst).is_ok();
    LL_ADDR = 0;
    ok as u64
}
/// lwl/lwr/swl/swr and their doubleword forms: the bytes of an unaligned word, in guest (big-endian) order, one byte access each.
pub unsafe fn lwl(a: Addr, cur: u32) -> u32 {
    let mut v = cur;
    for i in 0..(4 - (a & 3) as u32) {
        let sh = 24 - 8 * i;
        v = (v & !(0xFF << sh)) | ((ld8(a + i as Addr) as u32) << sh);
    }
    v
}
pub unsafe fn lwr(a: Addr, cur: u32) -> u32 {
    let mut v = cur;
    for j in 0..=(a & 3) as u32 {
        let sh = 8 * j;
        v = (v & !(0xFF << sh)) | ((ld8(a - j as Addr) as u32) << sh);
    }
    v
}
pub unsafe fn swl(a: Addr, v: u32) {
    for i in 0..(4 - (a & 3) as u32) {
        st8(a + i as Addr, (v >> (24 - 8 * i)) as u8);
    }
}
pub unsafe fn swr(a: Addr, v: u32) {
    for j in 0..=(a & 3) as u32 {
        st8(a - j as Addr, (v >> (8 * j)) as u8);
    }
}
pub unsafe fn ldl(a: Addr, cur: u64) -> u64 {
    let mut v = cur;
    for i in 0..(8 - (a & 7) as u32) {
        let sh = 56 - 8 * i;
        v = (v & !(0xFFu64 << sh)) | ((ld8(a + i as Addr) as u64) << sh);
    }
    v
}
pub unsafe fn ldr(a: Addr, cur: u64) -> u64 {
    let mut v = cur;
    for j in 0..=(a & 7) as u32 {
        let sh = 8 * j;
        v = (v & !(0xFFu64 << sh)) | ((ld8(a - j as Addr) as u64) << sh);
    }
    v
}
pub unsafe fn sdl(a: Addr, v: u64) {
    for i in 0..(8 - (a & 7) as u32) {
        st8(a + i as Addr, (v >> (56 - 8 * i)) as u8);
    }
}
pub unsafe fn sdr(a: Addr, v: u64) {
    for j in 0..=(a & 7) as u32 {
        st8(a - j as Addr, (v >> (8 * j)) as u8);
    }
}

extern "C" {
    /// Runs SGI's code at `target` with the register file in `g` and puts the registers back (a callee of the lifted routine).
    pub fn guest_call_raw(g: *mut Regs, target: Addr);
}
#[inline(never)]
pub unsafe fn guest_call(g: &mut Regs, target: Addr) {
    guest_call_raw(g as *mut Regs, target)
}
static mut GCR: usize = 0;
