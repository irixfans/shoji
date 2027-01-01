extern "C" {
    fn recomp_arc_exit(exit: u64, caller: u64) -> !;
}

/// The ARCS Restart vector slot.
///
/// # Safety
/// Restarts the monitor; only its ARCS vector may call it.
#[no_mangle]
pub unsafe extern "C" fn arc_restart() -> ! {
    recomp_arc_exit(2, 0)
}
