extern "C" {
    fn cache_decode_config(config: u32);
    fn copy_cache_ops(count: i32);
    fn icache_invalidate_aliases(address: u32);
    fn dcache_flush_aliases(address: u32);
    fn flush_all_caches();
    fn dcache_holds_addr(address: u32) -> i32;
    fn cache_op_noop();
}

/// # Safety
/// Start-up code on an RM7000 O2 only: it sets up the caches underneath its caller.
#[no_mangle]
pub unsafe extern "C" fn init_caches(_unread: i32) {
    use core::ptr::{read_volatile, write_volatile};

    #[inline(never)]
    unsafe extern "C" fn uncached_body() {
        recomp_rt::mtc0::<29>(0);
        recomp_rt::mtc0::<28>(0);
        recomp_rt::nop();
        // the secondary cache is on only while its tags are cleared
        recomp_rt::mtc0::<16>(recomp_rt::mfc0::<16>() | 8);
        recomp_rt::nop();
        let mut address = 0x8000_0000usize;
        while address != 0x8004_0000 {
            recomp_rt::cache::<0x0b>(address);
            address += 32;
        }
        recomp_rt::mtc0::<16>(recomp_rt::mfc0::<16>() & !8);
        recomp_rt::nop();
    }

    let word = |address: u32| address as *mut u32;
    cache_decode_config(recomp_rt::mfc0::<16>());
    write_volatile(word(0x8106_006c), read_volatile(word(0x8106_0034)) >> 2);
    // uncached, so that the cache being cleared does not hold the code doing it
    let uncached = uncached_body as *const () as usize | 0x2000_0000;
    core::mem::transmute::<usize, unsafe extern "C" fn()>(uncached)();

    // tertiary cache off
    recomp_rt::mtc0::<16>(recomp_rt::mfc0::<16>() & !0x1000);
    recomp_rt::nop();
    let config = recomp_rt::mfc0::<16>();
    if config & 1 << 31 == 0 {
        write_volatile(word(0x8106_0040), 0x4_0000);
        write_volatile(word(0x8106_0050), 32);
    }
    if config & 1 << 17 == 0 {
        let size = 0x8_0000 << (config >> 20 & 3);
        write_volatile(word(0x8106_0038), size);
        write_volatile(word(0x8106_003c), size);
        write_volatile(word(0x8106_004c), 32);
        write_volatile(word(0x8106_005c), 31);
        write_volatile(word(0x8107_2130), 31);
        write_volatile(word(0x8106_0070), 0);
    }
    copy_cache_ops(20);
    for n in 0..10 {
        write_volatile(word(0x8106_00c8 + 4 * n), cache_op_noop as *const () as u32);
    }
    write_volatile(word(0x8106_0078), icache_invalidate_aliases as *const () as u32);
    write_volatile(word(0x8106_00a0), dcache_flush_aliases as *const () as u32);
    write_volatile(word(0x8106_00f0), flush_all_caches as *const () as u32);
    write_volatile(word(0x8106_00f4), dcache_holds_addr as *const () as u32);
}
