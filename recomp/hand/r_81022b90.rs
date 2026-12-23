/// # Safety
/// `value` replaces CP0 Status, so it can turn interrupts or coprocessors on and off.
#[no_mangle]
pub unsafe extern "C" fn swap_cp0_status(value: i32) -> i32 {
    let old = recomp_rt::mfc0::<12>();
    recomp_rt::mtc0::<12>(value as u32);
    old as i32
}
