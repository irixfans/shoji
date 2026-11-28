//! Device access shared by every module: each helper is one instruction of the width its name says, so a rebuilt
//! routine keeps SGI's request order and widths.

/// Volatile load of a doubleword.
#[inline(always)]
pub unsafe fn rd64(addr: u64) -> u64 {
    unsafe { core::ptr::read_volatile(addr as *const u64) }
}

/// Volatile store of a doubleword.
#[inline(always)]
pub unsafe fn wr64(addr: u64, v: u64) {
    unsafe { core::ptr::write_volatile(addr as *mut u64, v) }
}

/// Volatile load of a byte.
#[inline(always)]
pub unsafe fn rd8(addr: u64) -> u8 {
    unsafe { core::ptr::read_volatile(addr as *const u8) }
}

/// Volatile load of a signed halfword.
#[inline(always)]
pub unsafe fn rd16s(addr: u64) -> i16 {
    unsafe { core::ptr::read_volatile(addr as *const i16) }
}

/// Volatile load of a signed word.
#[inline(always)]
pub unsafe fn rd32s(addr: u64) -> i32 {
    unsafe { core::ptr::read_volatile(addr as *const i32) }
}

/// Volatile store of a byte.
#[inline(always)]
pub unsafe fn wr8(addr: u64, v: u8) {
    unsafe { core::ptr::write_volatile(addr as *mut u8, v) }
}

/// Volatile store of a word.
#[inline(always)]
pub unsafe fn wr32(addr: u64, v: u32) {
    unsafe { core::ptr::write_volatile(addr as *mut u32, v) }
}

/// A 32-bit result as a 64-bit register holds it: sign-extended.
#[inline(always)]
pub fn sx(v: i32) -> u64 {
    v as i64 as u64
}
