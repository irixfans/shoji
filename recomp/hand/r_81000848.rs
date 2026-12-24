extern "C" {
    fn boot_tune(which: u32);
    fn run_startup();
    fn boot_firmware();
    fn stop_machine();
    fn power_off_machine(arg: u32);
    fn restart_machine();
    fn reboot_machine();
}

/// # Safety
/// Firmware start-up state only. An action from 0 to 7 does not return.
#[no_mangle]
pub unsafe extern "C" fn run_boot_action(action: i32) {
    match action {
        0 | 1 | 7 => {
            if action != 7 {
                boot_tune(0);
            }
            run_startup();
            boot_firmware();
        }
        2 => boot_firmware(),
        3..=5 => {
            boot_tune(1);
            match action {
                3 => stop_machine(),
                4 => power_off_machine(0),
                _ => restart_machine(),
            }
        }
        6 => reboot_machine(),
        _ => return,
    }
    loop {
        core::hint::spin_loop();
    }
}
