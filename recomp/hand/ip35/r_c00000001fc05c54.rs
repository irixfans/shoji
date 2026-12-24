/// Maps the PROM window to the flash, uncached and read-only, as ASID 1.
///
/// # Safety
/// Kernel mode, from the PROM in the boot flash.
#[no_mangle]
pub unsafe extern "C" fn map_window_flash() {
    // 1 MB pages; FrameMask clear
    recomp_rt::mtc0::<5>(0x1f_e000);
    recomp_rt::mtc0::<21>(0);
    crate::routines::write_window_entry(62, 1, 0x7f_0012, 0x7f_4012);
}
