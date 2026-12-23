/// # Safety
/// Start-up code on an R5000 or R10000 O2 only: the secondary cache must not be in use yet.
#[no_mangle]
pub unsafe extern "C" fn secondary_cache_init(config: i32) {
    #[inline(never)]
    unsafe extern "C" fn uncached_body(config: i32) {
        use core::ptr::write_volatile;

        // SC set: there is no secondary cache
        if config & 1 << 17 != 0 {
            return;
        }
        // the block size Config reports, in words
        let line = 4u32 << (config >> 22 & 3);
        write_volatile(0x8106_004c as *mut u32, line);
        write_volatile(0x8106_005c as *mut u32, line - 1);
        write_volatile(0x8107_2130 as *mut u32, line - 1);
        const BASE: u32 = 0x8000_0000;
        const STEP: u32 = 0x8_0000;
        let base = BASE as usize;
        recomp_rt::mtc0::<29>(0);
        recomp_rt::cache::<0x00>(base);
        recomp_rt::cache::<0x01>(base);
        recomp_rt::cache::<0x03>(base);
        recomp_rt::mtc0::<28>(BASE >> 12 << 8);
        recomp_rt::nop();
        recomp_rt::cache::<0x0b>(base);
        // tag ever higher addresses until one of them lands on index 0 again: that distance is the size
        let mut size = 0;
        loop {
            size += STEP;
            let address = BASE + size;
            let tag = address >> 17 << 13;
            recomp_rt::cache::<0x01>(address as usize);
            recomp_rt::cache::<0x03>(address as usize);
            recomp_rt::mtc0::<28>(tag);
            recomp_rt::nop();
            recomp_rt::cache::<0x0b>(address as usize);
            recomp_rt::cache::<0x07>(base);
            recomp_rt::nop();
            recomp_rt::nop();
            if recomp_rt::mfc0::<28>() >= tag {
                break;
            }
        }
        write_volatile(0x8106_0038 as *mut u32, size);
    }
    // uncached: the secondary cache's tags are not yet set up
    let uncached = uncached_body as *const () as usize | 0x2000_0000;
    core::mem::transmute::<usize, unsafe extern "C" fn(i32)>(uncached)(config);
}
