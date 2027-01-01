extern "C" {
    fn reset_hpc3_channels();
    fn start_audio_transmit();
    fn wipe_prom_ram();
    fn pulse_gio_reset();
    fn build_memory_list(mode: i32);
    fn arm_power_switch();
    fn prom_monitor();
    fn show_halt();
    fn record_cache_sizes();
    fn write_back_whole_dcache();
    fn start_interactive();
}

/// The start-over SGI's vectors share: clears PROM RAM, rebuilds it and halts (`mode` 1) or enters the monitor (5).
///
/// # Safety
/// Kernel mode, on an Indy. It does not return.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn start_over(mode: i32) -> ! {
    use core::ptr::{addr_of_mut, read_volatile, write_volatile};
    use recomp_rt::{mtc0, run_on_stack};

    const INITIAL_STACK: *mut u32 = 0xa874_0e40 as *mut u32;
    // PROM RAM is cleared from here, as the stack we came on may be in it
    static mut SCRATCH: [u64; 512] = [0; 512];

    unsafe extern "C" fn clear(mode: i32, _: i32) {
        reset_hpc3_channels();
        start_audio_transmit();
        wipe_prom_ram();
        run_on_stack(read_volatile(INITIAL_STACK) - 0x1000, rebuild, mode, 0)
    }
    unsafe extern "C" fn rebuild(mode: i32, _: i32) {
        pulse_gio_reset();
        build_memory_list(0);
        arm_power_switch();
        if mode == 1 {
            show_halt();
        } else {
            prom_monitor();
        }
        mtc0::<12>(0x3040_0000);
        mtc0::<13>(0);
        write_volatile(INITIAL_STACK, 0xa87f_fff0);
        // SGI's stack here is the one we are on
        record_cache_sizes();
        write_back_whole_dcache();
        start_interactive();
        loop {
            recomp_rt::nop();
        }
    }

    // SGI's Status while it sets up: the FPU on, boot vectors
    mtc0::<12>(0x3040_0000);
    run_on_stack(addr_of_mut!(SCRATCH) as u32 + 4096 - 32, clear, mode, 0)
}
