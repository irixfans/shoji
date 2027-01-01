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
            let mut line = 0x8800_0000;
            while line < 0x8840_0000 {
                recomp_rt::cache::<0x03>(line);
                line += 64;
            }
        } else {
            let mut line = 0x8800_0000;
            while line < 0x8800_0000 + (0x1000 << (config >> 6 & 7)) {
                recomp_rt::cache::<0x01>(line);
                line += 16;
            }
            line = 0x8800_0000;
            while line < 0x8800_0000 + (0x1000 << (config >> 9 & 7)) {
                recomp_rt::cache::<0x00>(line);
                line += 16;
            }
        }
    }

    write_back_caches();
    let mut word = 0x8874_0000_u32;
    while word < 0x8880_0000 {
        core::ptr::write_volatile(word as *mut u32, 0);
        word += 4;
    }
    write_back_caches();
    set_prom_stack();
}
