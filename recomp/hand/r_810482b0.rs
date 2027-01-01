/// Divides one 64-bit number by another, each given as its high and low words.
///
/// # Safety
/// `quotient` and `remainder` must each be valid for writing two words.
#[no_mangle]
pub unsafe extern "C" fn udivmod64_fp(
    quotient: *mut core::ffi::c_void,
    remainder: *mut core::ffi::c_void,
    high: i32,
    low: u32,
    divisor_high: i32,
    divisor_low: u32,
) {
    let join = |high: i32, low: u32| (high as u32 as u64) << 32 | low as u64;
    let divisor = join(divisor_high, divisor_low);
    // bit by bit: Rust's own 64-bit `/` calls __udivdi3, which is SGI's name for this routine's caller
    let (mut q, mut r) = (join(high, low), 0u64);
    for _ in 0..64 {
        r = r << 1 | q >> 63;
        q <<= 1;
        if r >= divisor {
            r -= divisor;
            q |= 1;
        }
    }
    for (to, value) in [(quotient, q), (remainder, r)] {
        // high word first in either byte order, as the callers read it
        core::ptr::write_volatile(to as *mut [u32; 2], [(value >> 32) as u32, value as u32]);
    }
}
