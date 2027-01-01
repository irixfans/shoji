extern "C" {
    static recomp_image_end: u8;
    static recomp_bss_end: u8;
    fn clear_perf_counters();
    fn monitor_main(argument: u64);
}

/// The IO6's start, over this monitor's variables.
///
/// # Safety
/// Only the runtime's `monitor_entry` may call it, on the monitor's stack, which lies inside the image.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_start(argument: u64, top: u64) {
    const RESTART_MAGIC: usize = 0xc000_0000_11f4_cb30;
    const SAVED_STACK: usize = 0xc000_0000_11eb_f948;
    clear_perf_counters();
    let start = core::ptr::addr_of!(recomp_image_end) as usize;
    let end = core::ptr::addr_of!(recomp_bss_end) as usize;
    core::ptr::write_bytes(start as *mut u8, 0, end - start);
    // the CPU PROM's armed fault buffer is not ours
    recomp_rt::dmtc1::<1>(0);
    recomp_rt::install_vectors();
    core::ptr::write_volatile(RESTART_MAGIC as *mut u32, 0xfeed_dead);
    core::ptr::write_volatile(SAVED_STACK as *mut u64, top - 32);
    // SGI passes it one argument; a translation of it declares whatever registers it reads
    let main: unsafe extern "C" fn(u64) = core::mem::transmute(monitor_main as *const ());
    main(argument);
}
