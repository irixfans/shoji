/// Stores the 36-bit tag `tag` for the secondary cache line at index `index`, whose low bit names the way.
///
/// # Safety
/// Kernel mode: the line's tag is overwritten.
#[no_mangle]
pub unsafe extern "C" fn store_scache_tag_36(index: u64, tag: u64) {
    recomp_rt::mtc0::<28>(tag as u32);
    recomp_rt::mtc0::<29>((tag >> 32) as u32 & 0xf);
    recomp_rt::cache::<0x0b>(index.wrapping_add(0xa800_0000_0000_0000) as usize);
}
