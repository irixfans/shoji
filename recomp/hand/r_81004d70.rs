/// One doubleword load: a device register must not be read twice, or in halves.
///
/// # Safety
/// `from` must be readable as a doubleword.
#[no_mangle]
pub unsafe extern "C" fn read64_halves(from: *const u64) -> u64 {
    recomp_rt::bus_load64(from)
}
