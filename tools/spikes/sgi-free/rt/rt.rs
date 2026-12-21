//! Runtime of the lifted code: the register file, the guest-order memory accessors and the call into SGI's own code.
//! Words in guest memory are big endian whatever the CPU's order (the rule of ip32/prom/README.md, "Little-endian build").
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

#[repr(C)]
pub struct Regs {
    pub r: [u64; 32],
    pub hi: u64,
    pub lo: u64,
    pub nsp: u32,
    pub target: u32,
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
/// An instruction the lifter does not translate (the lifted routine stops here).
#[inline(never)]
pub unsafe fn unsupported(_word: u32) -> ! {
    asm!("break 7", options(noreturn))
}
#[inline(always)]
pub unsafe fn ld8(a: u32) -> u8 {
    read_volatile(a as usize as *const u8)
}
#[inline(always)]
pub unsafe fn ld16(a: u32) -> u16 {
    u16::from_be(read_volatile(a as usize as *const u16))
}
#[inline(always)]
pub unsafe fn ld32(a: u32) -> u32 {
    u32::from_be(read_volatile(a as usize as *const u32))
}
#[inline(always)]
pub unsafe fn ld64(a: u32) -> u64 {
    u64::from_be(read_volatile(a as usize as *const u64))
}
#[inline(always)]
pub unsafe fn st8(a: u32, v: u8) {
    write_volatile(a as usize as *mut u8, v)
}
#[inline(always)]
pub unsafe fn st16(a: u32, v: u16) {
    write_volatile(a as usize as *mut u16, v.to_be())
}
#[inline(always)]
pub unsafe fn st32(a: u32, v: u32) {
    write_volatile(a as usize as *mut u32, v.to_be())
}
#[inline(always)]
pub unsafe fn st64(a: u32, v: u64) {
    write_volatile(a as usize as *mut u64, v.to_be())
}
/// lwl: the bytes from `a` to the end of its word fill the register from the top; the others stay (big-endian numbering).
pub unsafe fn lwl(a: u32, cur: u64) -> u64 {
    let mut v = cur as u32;
    for i in 0..(4 - (a & 3)) {
        let sh = 24 - 8 * i;
        v = (v & !(0xFF << sh)) | ((ld8(a + i) as u32) << sh);
    }
    sx32(v)
}
pub unsafe fn lwr(a: u32, cur: u64) -> u64 {
    let mut v = cur as u32;
    for j in 0..=(a & 3) {
        let sh = 8 * j;
        v = (v & !(0xFF << sh)) | ((ld8(a - j) as u32) << sh);
    }
    sx32(v)
}
pub unsafe fn swl(a: u32, v: u64) {
    for i in 0..(4 - (a & 3)) {
        st8(a + i, (v as u32 >> (24 - 8 * i)) as u8);
    }
}
pub unsafe fn swr(a: u32, v: u64) {
    for j in 0..=(a & 3) {
        st8(a - j, (v as u32 >> (8 * j)) as u8);
    }
}

extern "C" {
    /// Runs SGI's code at `target` with the register file in `g` and puts the registers back (a callee of the lifted routine).
    pub fn guest_call_raw(g: *mut Regs, target: u32);
}
#[inline(never)]
pub unsafe fn guest_call(g: &mut Regs, target: u32) {
    guest_call_raw(g as *mut Regs, target)
}
static mut GCR: u32 = 0;
