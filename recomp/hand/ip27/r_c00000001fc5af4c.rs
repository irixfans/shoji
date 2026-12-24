/// SGI's restorefault: arms the buffer that was armed before.
///
/// # Safety
/// `old` must be what `arm_fault_return` stored.
#[no_mangle]
pub unsafe extern "C" fn drop_fault_return(old: i64) {
    recomp_rt::sync();
    recomp_rt::dmtc1::<1>(old as u64);
}
