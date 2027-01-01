extern "C" {
    fn bring_up_console();
    fn set_up_clock();
    fn main_startup();
}

/// The reset path's Rust half: `units` is the memory's size in units of 32 MiB, 0 on a processor let go later.
///
/// # Safety
/// Only the runtime's `reset_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_reset(units: u64) -> ! {
    if units != 0 {
        bring_up_console();
        core::ptr::write_volatile(0x9000_0000_1f60_0034u64 as *mut u32, 3);
        core::ptr::write_volatile(0x9000_0000_1f60_0044u64 as *mut u32, 0);
        core::ptr::write_volatile(0x9000_0000_1f60_0040u64 as *mut u32, 1);
        core::ptr::write_volatile(0x9000_0000_1f68_0000u64 as *mut u8, 0x30);
        set_up_clock();
        // what SGI's reset leaves in the PROM's RAM: a mark, no memory errors, the top of that RAM and the size in bytes
        core::ptr::write_volatile(0x9000_0000_20fb_8440u64 as *mut u32, 0x0dea_dbed);
        core::ptr::write_volatile(0x9000_0000_20fb_8430u64 as *mut u32, 0);
        core::ptr::write_volatile(0x9000_0000_20f2_54f8u64 as *mut u64, 0x9000_0000_2100_0000);
        core::ptr::write_volatile(0x9000_0000_20f2_5198u64 as *mut u64, units << 25);
    }
    main_startup();
    loop {
        recomp_rt::nop();
    }
}
