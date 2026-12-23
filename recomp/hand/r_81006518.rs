/// # Safety
/// R10000 only, interrupts off and the cache sizes set up: it invalidates without writing back.
#[no_mangle]
pub unsafe extern "C" fn cache_flush_by_index() {
    #[inline(never)]
    unsafe extern "C" fn uncached_body() {
        let word = |address: u32| core::ptr::read_volatile(address as *const u32);
        // index bit 0 picks the way; the barrier (0x14) holds back speculation
        #[inline(always)]
        unsafe fn walk<const OP: u8>(size: u32, line: u32) {
            let mut offset = size.wrapping_sub(line) as i32;
            loop {
                let index = 0x8000_0000 | offset as usize;
                offset = offset.wrapping_sub(line as i32);
                recomp_rt::cache::<OP>(index);
                recomp_rt::cache::<OP>(index + 1);
                recomp_rt::cache::<0x14>(index);
                if offset < 0 {
                    break;
                }
            }
        }
        walk::<0x00>(word(0x8106_0064), word(0x8106_0044));
        walk::<0x01>(word(0x8106_0060), word(0x8106_0048));
        if word(0x8106_0068) != 0 {
            walk::<0x03>(word(0x8106_0068), word(0x8106_004c));
        }
    }
    // uncached, so that the caches being invalidated do not hold the code doing it
    let uncached = uncached_body as *const () as usize | 0x2000_0000;
    recomp_rt::cache::<0x14>(uncached);
    core::mem::transmute::<usize, unsafe extern "C" fn()>(uncached)();
}
