extern "C" {
    fn cache_decode_config(config: u32);
    fn secondary_cache_init(config: i32);
    fn copy_cache_ops(count: i32);
    fn cache_flush_all();
    fn cache_tag_match_sc();
}

/// # Safety
/// Start-up code on an O2 only: it sets up the caches underneath its caller.
#[no_mangle]
pub unsafe extern "C" fn cache_init_with_sc(_unread: i32) {
    use core::ptr::write_volatile;

    // the decoder leaves its argument alone, and the secondary cache set-up takes the same word
    let config = recomp_rt::mfc0::<16>() as i32;
    cache_decode_config(config as u32);
    secondary_cache_init(config);
    copy_cache_ops(30);
    write_volatile(0x8106_00f0 as *mut u32, cache_flush_all as *const () as u32);
    write_volatile(0x8106_00f4 as *mut u32, cache_tag_match_sc as *const () as u32);
    write_volatile(0x8106_0070 as *mut u32, 1);
}
