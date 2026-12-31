extern "C" {
    fn reset_hpc3_channels();
    fn start_audio_transmit();
    fn wipe_prom_ram();
    fn pulse_gio_reset();
    fn build_memory_list(mode: i32);
    fn arm_power_switch();
    fn prom_monitor();
    fn close_devices();
    fn record_cache_sizes();
    fn write_back_whole_dcache();
    fn start_interactive();
}

/// ARCS EnterInteractiveMode: from the PROM with its RAM set up, the monitor on a fresh stack; else start over.
///
/// # Safety
/// Kernel mode, on an Indy. It does not return; translated callers type it as returning a word.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn enter_interactive_mode() -> u32 {
    use core::ptr::{addr_of_mut, read_volatile, write_volatile};
    use recomp_rt::{mtc0, run_on_stack};

    const TOP: u32 = 0xa87f_fff0;
    const INITIAL_STACK: *mut u32 = 0xa874_0e40 as *mut u32;
    // PROM RAM is cleared from here, as the stack we came on may be in it
    static mut SCRATCH: [u64; 512] = [0; 512];

    #[inline(never)]
    unsafe fn start_over() -> ! {
        // SGI's Status while it sets up: the FPU on, boot vectors
        mtc0::<12>(0x3040_0000);
        run_on_stack(addr_of_mut!(SCRATCH) as u32 + 4096 - 32, clear, 0, 0)
    }
    unsafe extern "C" fn monitor(_: i32, _: i32) {
        write_volatile(INITIAL_STACK, TOP);
        prom_monitor();
        start_over();
    }
    unsafe extern "C" fn clear(_: i32, _: i32) {
        reset_hpc3_channels();
        start_audio_transmit();
        wipe_prom_ram();
        run_on_stack(read_volatile(INITIAL_STACK) - 0x1000, rebuild, 0, 0)
    }
    unsafe extern "C" fn rebuild(_: i32, _: i32) {
        pulse_gio_reset();
        build_memory_list(0);
        arm_power_switch();
        prom_monitor();
        mtc0::<12>(0x3040_0000);
        mtc0::<13>(0);
        write_volatile(INITIAL_STACK, TOP);
        // SGI's stack here is the one we are on
        record_cache_sizes();
        write_back_whole_dcache();
        start_interactive();
        loop {
            recomp_rt::nop();
        }
    }

    // the flash, or the RAM a packed image's routines run from
    let from = recomp_rt::return_address() & 0x1fff_ffff;
    let in_prom = (0x1fc0_0000..0x1fc8_0000).contains(&from) || (0x0868_0000..0x0872_0000).contains(&from);
    if in_prom && read_volatile(0xa87c_7ad0 as *const u32) == 0xfeed_dead {
        if read_volatile(0xa874_0dc8 as *const u32) == 0 {
            run_on_stack(TOP, monitor, 0, 0)
        }
        close_devices();
    }
    start_over()
}
