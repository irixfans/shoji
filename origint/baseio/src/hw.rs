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
