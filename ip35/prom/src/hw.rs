//! Device and coprocessor access shared by every module. Each helper is one instruction of the
//! width its name says, so a translated routine keeps SGI's request order and widths.

use core::arch::asm;

macro_rules! rd {
    ($name:ident, $t:ty) => {
        /// Volatile load of this width.
        #[inline(always)]
        pub unsafe fn $name(addr: u64) -> $t {
            unsafe { core::ptr::read_volatile(addr as *const $t) }
        }
    };
}
macro_rules! wr {
    ($name:ident, $t:ty) => {
        /// Volatile store of this width.
        #[inline(always)]
        pub unsafe fn $name(addr: u64, v: $t) {
            unsafe { core::ptr::write_volatile(addr as *mut $t, v) }
        }
    };
}
rd!(rd8, u8);
rd!(rd16, u16);
rd!(rd32, u32);
rd!(rd64, u64);
wr!(wr8, u8);
wr!(wr16, u16);
wr!(wr32, u32);
wr!(wr64, u64);

/// `mfc0 reg, sel` (32-bit read, sign-extended).
#[macro_export]
macro_rules! mfc0 {
    ($reg:literal, $sel:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("mfc0 {v}, $", $reg, ", ", $sel), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
    ($reg:literal) => { $crate::mfc0!($reg, 0) };
}
/// `dmfc0 reg, sel`.
#[macro_export]
macro_rules! dmfc0 {
    ($reg:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("dmfc0 {v}, $", $reg), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
}
/// `dmfc1 reg, $f<n>`: the 64-bit read of a floating-point register; Rust has no way to name one.
#[macro_export]
macro_rules! dmfc1 {
    ($reg:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("dmfc1 {v}, $f", $reg), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
}
/// `mtc0 value, reg`.
#[macro_export]
macro_rules! mtc0 {
    ($reg:literal, $v:expr) => {
        unsafe { core::arch::asm!(concat!("mtc0 {v}, $", $reg), v = in(reg) ($v) as u64, options(nomem, nostack)) }
    };
}
/// `dmtc0 value, reg`.
#[macro_export]
macro_rules! dmtc0 {
    ($reg:literal, $v:expr) => {
        unsafe { core::arch::asm!(concat!("dmtc0 {v}, $", $reg), v = in(reg) ($v) as u64, options(nomem, nostack)) }
    };
}

/// `cache OP, 0(addr)`.
#[macro_export]
macro_rules! cache_op {
    ($op:literal, $addr:expr) => {
        unsafe { core::arch::asm!(concat!("cache ", $op, ", 0({a})"), a = in(reg) ($addr) as u64, options(nostack)) }
    };
}

/// `sync`.
#[inline(always)]
pub fn sync() {
    unsafe { asm!("sync", options(nostack)) }
}
