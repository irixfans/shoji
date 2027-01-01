extern "C" {
    fn clear_perf_counters();
    fn recomp_monitor_clear(stack: u64);
    fn monitor_main(argument: u64);
}

/// Clears what is above the image and starts the monitor.
///
/// # Safety
/// Only the runtime's `monitor_entry` may call it, on the monitor's stack, which lies inside the image.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_start(argument: u64, top: u64) {
    clear_perf_counters();
    recomp_monitor_clear(top - 32);
    // SGI passes it one argument; a translation of it declares whatever registers it reads
    let main: unsafe extern "C" fn(u64) = core::mem::transmute(monitor_main as *const ());
    main(argument);
}
