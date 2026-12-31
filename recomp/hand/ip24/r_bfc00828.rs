extern "C" {
    fn set_prom_stack();
}

/// Zeroes PROM RAM, 0x88740000 to 0x88800000, between two write-backs of the caches. The caller's stack must be outside it.
///
/// # Safety
/// Kernel mode, on an Indy; nothing uses PROM RAM afterwards without setting it up again.
#[no_mangle]
pub unsafe extern "C" fn wipe_prom_ram() {
    unsafe fn write_back_caches() {
        let config = recomp_rt::mfc0::<16>();
        // Index Writeback Invalidate: the secondary cache, or the two primaries
        if config & 0x2_0000 == 0 {
            for line in (0x8800_0000..0x8840_0000_u32).step_by(64) {
                recomp_rt::cache::<0x03>(line as usize);
            }
        } else {
            for line in (0..0x1000_u32 << (config >> 6 & 7)).step_by(16) {
                recomp_rt::cache::<0x01>((0x8800_0000 | line) as usize);
            }
            for line in (0..0x1000_u32 << (config >> 9 & 7)).step_by(16) {
                recomp_rt::cache::<0x00>((0x8800_0000 | line) as usize);
            }
        }
    }

    write_back_caches();
    for line in (0x8874_0000..0x8880_0000_u32).step_by(4) {
        core::ptr::write_volatile(line as *mut u32, 0);
    }
    write_back_caches();
    set_prom_stack();
}
