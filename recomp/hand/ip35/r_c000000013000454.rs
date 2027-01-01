extern "C" {
    fn monitor_stack_top() -> i64;
    fn recomp_arc_exit(exit: u64, caller: u64) -> !;
    fn recomp_monitor_clear(stack: u64);
    fn sn_halt_message();
    fn sn_power_down();
    fn sn_restart();
    fn sn_reboot();
    fn sn_menu();
    fn sn_soft_init(argument: i64);
    fn sn_cache_geometry();
    fn sn_flush_scache();
    fn sn_command_loop();
}

/// Restarts the monitor, does what was asked and, if that returns, ends in the command loop.
///
/// # Safety
/// Only `recomp_arc_exit` and itself may call it, on a stack inside the image.
#[no_mangle]
pub unsafe extern "C" fn recomp_arc_run(exit: u64) {
    const ENTER: u64 = 4;
    const MENU: u64 = 5;
    const AGAIN: u64 = 6;
    const STATUS: u32 = 0x2440_0080;
    const RESTART_MAGIC: usize = 0xc000_0000_13a7_a460;
    const SAVED_STACK: usize = 0xc000_0000_1397_0b80;
    let top = monitor_stack_top() as u64;
    if exit == MENU {
        core::ptr::write_volatile(SAVED_STACK as *mut u64, top);
        sn_menu();
        recomp_rt::run_on_stack(top - 4128, recomp_arc_run, ENTER);
    }
    recomp_rt::mtc0::<12>(STATUS);
    recomp_monitor_clear(top - 32);
    sn_soft_init(0);
    match exit {
        0 => sn_halt_message(),
        1 => sn_power_down(),
        2 => sn_restart(),
        3 => sn_reboot(),
        _ => sn_menu(),
    }
    if exit == AGAIN {
        // as the monitor asking for its menu: any address of its own
        recomp_arc_exit(ENTER, 0xc000_0000_1300_0000);
    }
    recomp_rt::mtc0::<12>(STATUS);
    recomp_rt::mtc0::<13>(0);
    if core::ptr::read_volatile(RESTART_MAGIC as *const u32) != 0xfeed_dead {
        recomp_rt::run_on_stack(top - 4128, recomp_arc_run, AGAIN);
    }
    core::ptr::write_volatile(SAVED_STACK as *mut u64, top);
    sn_cache_geometry();
    sn_flush_scache();
    sn_command_loop();
    loop {
        recomp_rt::nop();
    }
}
