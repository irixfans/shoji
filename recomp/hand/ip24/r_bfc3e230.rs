/// Returns the address its caller goes on at, which `delay_us` reads the running segment from.
///
/// # Safety
/// None beyond the call.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn caller_address() -> u32 {
    recomp_rt::return_address()
}
