/// Returns the pinning state in $f6 without loading the caller's code, up to `_end`, into the instruction cache.
///
/// # Safety
/// Kernel mode, with the FPU enabled.
#[no_mangle]
pub unsafe extern "C" fn prom_copy_window_loop(_end: u64) -> u64 {
    // real caches need the code pinned for the callers' secondary cache tests; QEMU models none
    recomp_rt::dmfc1::<6>()
}
