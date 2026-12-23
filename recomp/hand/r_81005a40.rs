/// # Safety
/// Interrupts must be off, and the cache sizes set up: it invalidates without writing back.
#[no_mangle]
pub unsafe extern "C" fn cache_flush_all() {
    #[inline(never)]
    unsafe extern "C" fn uncached_body() {
        let word = |address: u32| core::ptr::read_volatile(address as *const u32);
        let (size, line) = (word(0x8106_0030), word(0x8106_0044));
        let mut offset = size.wrapping_sub(line) as i32;
        while offset >= 0 {
            recomp_rt::cache::<0x00>(0x8000_0000 | offset as usize);
            offset -= line as i32;
        }
        let (size, line) = (word(0x8106_0034), word(0x8106_0048));
        let mut offset = size.wrapping_sub(line) as i32;
        while offset >= 0 {
            recomp_rt::cache::<0x01>(0x8000_0000 | offset as usize);
            offset -= line as i32;
        }
        // a size of 0: no secondary cache
        if word(0x8106_0038) != 0 {
            let (size, line) = (word(0x8106_0038), word(0x8106_004c));
            let mut offset = size.wrapping_sub(line) as i32;
            while offset >= 0 {
                recomp_rt::cache::<0x03>(0x8000_0000 | offset as usize);
                offset -= line as i32;
            }
        }
    }
    // uncached, so that the caches being invalidated do not hold the code doing it
    let uncached = uncached_body as *const () as usize | 0x2000_0000;
    core::mem::transmute::<usize, unsafe extern "C" fn()>(uncached)();
}
