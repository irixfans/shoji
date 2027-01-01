extern "C" {
    fn monitor_stack_top() -> i64;
    fn recomp_arc_run(exit: u64);
}

/// Picks the stack a way out of the monitor runs on. The monitor asking for its own menu, with memory still set up,
/// gets it without a restart.
///
/// # Safety
/// `exit` is 0 to 4, or 6 to start over, and `caller` is the address EnterInteractiveMode returns to.
#[no_mangle]
pub unsafe extern "C" fn recomp_arc_exit(exit: u64, caller: u64) -> ! {
    const ENTER: u64 = 4;
    const MENU: u64 = 5;
    // the six megabytes the monitor is mapped at
    const LOAD: u64 = 0xc000_0000_11c0_0000;
    const RESTART_MAGIC: usize = 0xc000_0000_11f5_4a70;
    const NO_MENU: usize = 0xc000_0000_11ec_7b78;
    let top = monitor_stack_top() as u64;
    if exit == ENTER
        && caller.wrapping_sub(LOAD) < 0x60_0000
        && core::ptr::read_volatile(RESTART_MAGIC as *const u32) == 0xfeed_dead
        && core::ptr::read_volatile(NO_MENU as *const u32) == 0
    {
        recomp_rt::run_on_stack(top, recomp_arc_run, MENU);
    }
    recomp_rt::run_on_stack(top - 4128, recomp_arc_run, exit)
}
