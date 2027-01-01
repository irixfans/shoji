extern "C" {
    fn cache_decode_config(config: u32);
    fn copy_cache_ops(count: i32);
    fn cache_flush_l1();
    fn dcache_tag_match();
    fn cache_op_noop();
}

/// # Safety
/// Start-up code on an O2 only: it sets up the caches underneath its caller.
#[no_mangle]
pub unsafe extern "C" fn cache_init_maybe_sc(_unread: i32) {
    use core::ptr::{read_volatile, write_volatile};

    let word = |address: u32| address as *mut u32;
    // kept across the call: the decoder leaves its argument alone and it is used again here
    let config = recomp_rt::mfc0::<16>();
    cache_decode_config(config);
    // both primary caches are two-way
    let data_way = read_volatile(word(0x8106_0034)) >> 1;
    let instruction_way = read_volatile(word(0x8106_0030)) >> 1;
    write_volatile(word(0x8106_0060), data_way);
    write_volatile(word(0x8106_0064), instruction_way);
    // SC clear: a secondary cache is there; size codes above 2 are not sizes
    let code = config >> 20 & 3;
    if config & 1 << 17 == 0 && code <= 2 {
        let size = 0x8_0000 << code;
        write_volatile(word(0x8106_0038), size);
        write_volatile(word(0x8106_003c), size);
        write_volatile(word(0x8106_004c), 32);
        write_volatile(word(0x8106_005c), 31);
        write_volatile(word(0x8107_2130), 31);
    }
    copy_cache_ops(20);
    for n in 0..10 {
        write_volatile(word(0x8106_00c8 + 4 * n), cache_op_noop as *const () as u32);
    }
    write_volatile(word(0x8106_00f0), cache_flush_l1 as *const () as u32);
    write_volatile(word(0x8106_00f4), dcache_tag_match as *const () as u32);
    write_volatile(word(0x8106_0070), 0);
}
