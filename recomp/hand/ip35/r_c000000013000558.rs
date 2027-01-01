extern "C" {
    static recomp_image_end: u8;
    static recomp_bss_end: u8;
}

/// Zeroes everything above the image, SGI's variables and ours, takes the exception vectors and keeps what a restart of
/// the monitor reads.
///
/// # Safety
/// The caller's stack lies inside the image.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_clear(stack: u64) {
    // above the image, so no symbol of SGI's data names them
    const RESTART_MAGIC: usize = 0xc000_0000_13a7_a460;
    const SAVED_STACK: usize = 0xc000_0000_1397_0b80;
    let start = core::ptr::addr_of!(recomp_image_end) as usize;
    let end = core::ptr::addr_of!(recomp_bss_end) as usize;
    core::ptr::write_bytes(start as *mut u8, 0, end - start);
    // no fault buffer in what was just cleared, nor the CPU PROM's, is armed
    recomp_rt::dmtc1::<1>(0);
    recomp_rt::install_vectors();
    core::ptr::write_volatile(RESTART_MAGIC as *mut u32, 0xfeed_dead);
    core::ptr::write_volatile(SAVED_STACK as *mut u64, stack);
}
