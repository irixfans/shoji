/// Turns the cache off for kseg0 (Config.K0 = 2).
///
/// # Safety
/// Kernel mode; nothing may rely on a dirty line of kseg0 afterwards.
#[no_mangle]
pub unsafe extern "C" fn uncache_kseg0() {
    recomp_rt::mtc0::<16>(recomp_rt::mfc0::<16>() & !7 | 2);
    // the mode takes some cycles to change
    for _ in 0..4 {
        recomp_rt::nop();
    }
}
