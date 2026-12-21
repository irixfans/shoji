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

#[inline(always)]
pub fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}
pub fn add_ov(a: u32, b: u32) -> u32 {
    match (a as i32).checked_add(b as i32) { Some(v) => v as u32, None => unsafe { unsupported(0xADD0) } }
}
pub fn sub_ov(a: u32, b: u32) -> u32 {
    match (a as i32).checked_sub(b as i32) { Some(v) => v as u32, None => unsafe { unsupported(0x5B00) } }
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
/// An instruction the lifter does not translate (the lifted routine stops here).
#[inline(never)]
pub unsafe fn unsupported(_word: u32) -> ! {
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
