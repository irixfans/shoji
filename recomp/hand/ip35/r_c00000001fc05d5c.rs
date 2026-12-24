/// Maps the PROM window to the copy in RAM, cached, as ASID 3.
///
/// # Safety
/// Kernel mode, from the PROM in the boot flash.
#[no_mangle]
pub unsafe extern "C" fn map_window_ram_cached() {
    crate::routines::write_window_entry(60, 3, 0x6_802e, 0x6_c02e);
}
