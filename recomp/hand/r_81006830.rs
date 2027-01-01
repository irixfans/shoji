extern "C" {
    fn dcache_init_tag(address: i32);
}

/// # Safety
/// R10000 only, with interrupts off: the lines at `address` lose their contents.
#[no_mangle]
pub unsafe extern "C" fn scache_init_tag(address: i32) {
    let line = address as usize;
    dcache_init_tag(address);
    // address bit 0 picks the way
    recomp_rt::cache::<0x03>(line + 1);
    recomp_rt::cache::<0x03>(line);
    recomp_rt::mtc0::<29>(0x8000_0000);
    recomp_rt::mtc0::<28>(((address as u32 & 0x1fff_ffff) >> 18 << 13) | 0xc00 | (address as u32 & 0x3000));
    recomp_rt::cache::<0x0b>(line);
}
