extern "C" {
    fn recomp_arc_exit(exit: u64, caller: u64) -> !;
}

/// The ARCS PowerDown vector slot.
///
/// # Safety
/// Restarts the monitor; only its ARCS vector may call it.
#[no_mangle]
pub unsafe extern "C" fn arc_power_down() -> ! {
    recomp_arc_exit(1, 0)
}
