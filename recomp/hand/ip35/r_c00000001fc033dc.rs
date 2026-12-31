/// Stores a tag, given as its two words, for the secondary cache line at index address `line`, in way 1 when `way` is
/// not zero.
///
/// # Safety
/// Kernel mode: the line's tag is overwritten.
#[no_mangle]
pub unsafe extern "C" fn store_scache_tag_way(line: u64, lo: u32, hi: u32, way: u64) {
    recomp_rt::mtc0::<28>(lo);
    recomp_rt::mtc0::<29>(hi);
    recomp_rt::cache::<0x0b>(line as usize + (way != 0) as usize);
}
