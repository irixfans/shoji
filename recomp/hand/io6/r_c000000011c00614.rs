extern "C" {
    fn recomp_arc_exit(exit: u64, caller: u64) -> !;
}

/// What the monitor's `init` command runs: the monitor started over.
///
/// # Safety
/// Clears the monitor's RAM; it does not return.
#[no_mangle]
pub unsafe extern "C" fn arc_init() {
    const AGAIN: u64 = 6;
    recomp_arc_exit(AGAIN, 0)
}
