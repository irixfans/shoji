/// # Safety
/// `value` is written to CP0 Cause, so it can raise or clear software interrupts.
#[no_mangle]
pub unsafe extern "C" fn swap_cp0_cause(value: i32) -> i32 {
    let old = recomp_rt::mfc0::<13>();
    recomp_rt::mtc0::<13>(value as u32);
    old as i32
}
