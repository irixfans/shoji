extern "C" {
    fn recomp_monitor_map(node: u64);
    fn set_own_module(module: i64);
}

/// Sets the module number of the node it was launched on, then sends the processor back to wait for a launch.
///
/// # Safety
/// Only the CPU PROM's launch may enter it, with the launching node's number and the module number as the global pointer.
#[no_mangle]
pub unsafe extern "C" fn launched_set_module(node: u64) -> ! {
    const WAIT_FOR_LAUNCH: usize = 0xffff_ffff_bfc0_0010;
    let module = recomp_rt::read_global();
    recomp_monitor_map(node);
    set_own_module(module as i64);
    core::mem::transmute::<usize, unsafe extern "C" fn() -> !>(WAIT_FOR_LAUNCH)()
}
