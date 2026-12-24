/// Maps the PROM window to the copy in RAM, uncached, as ASID 2.
///
/// # Safety
/// Kernel mode, from the PROM in the boot flash.
#[no_mangle]
pub unsafe extern "C" fn map_window_ram_uncached() {
    crate::routines::write_window_entry(61, 2, 0x6_8016, 0x6_c016);
}
