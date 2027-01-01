/// # Safety
/// Reads only its own return address.
#[inline(never)]
#[no_mangle]
pub unsafe extern "C" fn get_ra() -> u32 {
    recomp_rt::return_address()
}
