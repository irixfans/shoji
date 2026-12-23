/// # Safety
/// `address` must be a mapped instruction line, with the cache sizes set up.
#[no_mangle]
pub unsafe extern "C" fn icache_fill_block(address: core::ffi::c_int) {
    #[inline(never)]
    unsafe extern "C" fn fill(address: u32) {
        // the primary instruction cache's line size, as the cache set-up leaves it
        let line = core::ptr::read_volatile(0x8106_0044 as *const u32);
        let index = address & line.wrapping_neg();
        recomp_rt::mtc0::<29>(0);
        recomp_rt::cache::<0x00>(index as usize);
        let mut done = 0;
        loop {
            recomp_rt::mtc0::<28>(core::ptr::read_volatile((index.wrapping_add(done) | 0xa000_0000) as *const u32));
            recomp_rt::cache::<0x1c>(index.wrapping_add(done) as usize);
            done += 4;
            if done >= line {
                break;
            }
        }
        recomp_rt::mtc0::<28>(((address << 3) >> 15 << 8) | 0x48);
        recomp_rt::cache::<0x08>(index as usize);
    }
    // uncached, so that filling cannot replace the code that fills; jumps inside stay uncached
    let uncached = fill as *const () as usize | 0x2000_0000;
    core::mem::transmute::<usize, unsafe extern "C" fn(u32)>(uncached)(address as u32);
}
