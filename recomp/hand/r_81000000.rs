extern "C" {
    // the end of SGI's data, and what of ours is loaded above its zero-initialised data
    static recomp_image_end: u8;
    static recomp_high_start: u8;
    static recomp_high_end: u8;
    fn early_init(reason: core::ffi::c_int, counter: core::ffi::c_int);
}

/// # Safety
/// Only the previous boot stage may enter it, once: it zeroes RAM and leaves the caller's stack.
#[no_mangle]
pub unsafe extern "C" fn firmware_start(reason: core::ffi::c_int, counter: core::ffi::c_int) -> ! {
    // no calls before the new stack: the stage that entered us leaves no stack to rely on
    let mut word = core::ptr::addr_of!(recomp_image_end) as u32 | 0x2000_0000;
    while word < core::ptr::addr_of!(recomp_high_start) as u32 | 0x2000_0000 {
        core::ptr::write_volatile(word as *mut u32, 0);
        word += 4;
    }
    word = core::ptr::addr_of!(recomp_high_end) as u32 | 0x2000_0000;
    while word < 0xa13f_ffc0 {
        core::ptr::write_volatile(word as *mut u32, 0);
        word += 4;
    }
    // first start, the top of RAM the firmware uses, and no restart yet
    core::ptr::write_volatile(0x8105_4260 as *mut u32, 1);
    core::ptr::write_volatile(0x8106_1830 as *mut u32, 0xa140_0000);
    core::ptr::write_volatile(0x8105_4264 as *mut u32, 0);
    recomp_rt::run_on_stack(0xa13f_c000, early_init, reason, counter)
}
