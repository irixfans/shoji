extern "C" {
    fn start_over(mode: i32) -> !;
    fn prom_monitor();
    fn close_devices();
}

/// ARCS EnterInteractiveMode: from the PROM with its RAM set up, the monitor on a fresh stack; else start over.
///
/// # Safety
/// Kernel mode, on an Indy. It does not return; translated callers type it as returning a word.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn enter_interactive_mode() -> u32 {
    use core::ptr::{read_volatile, write_volatile};

    const TOP: u32 = 0xa87f_fff0;

    unsafe extern "C" fn monitor(_: i32, _: i32) {
        write_volatile(0xa874_0e40 as *mut u32, TOP);
        prom_monitor();
        start_over(5);
    }

    // the flash, or the RAM a packed image's routines run from
    let from = recomp_rt::return_address() & 0x1fff_ffff;
    let in_prom = (0x1fc0_0000..0x1fc8_0000).contains(&from) || (0x0868_0000..0x0872_0000).contains(&from);
    if in_prom && read_volatile(0xa87c_7ad0 as *const u32) == 0xfeed_dead {
        if read_volatile(0xa874_0dc8 as *const u32) == 0 {
            recomp_rt::run_on_stack(TOP, monitor, 0, 0)
        }
        close_devices();
    }
    start_over(5)
}
