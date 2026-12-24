/// Maps the PROM window to the copy in `node`'s RAM, cached, as ASID 4.
///
/// # Safety
/// Kernel mode, from the PROM in the boot flash.
#[no_mangle]
pub unsafe extern "C" fn map_window_node_ram(node: i64) {
    // the node sits from bit 32 of a physical address; the frame number from bit 6 of EntryLo
    let lo = |base: u64| ((((node as u64) << 32 | base) >> 6) | 0x2e) as i64;
    crate::routines::write_window_entry(59, 4, lo(0x1a0_0000), lo(0x1b0_0000));
}
