extern "C" {
    static mut recomp_bss_start: u32;
    static recomp_bss_end: u32;
    fn setup_peripheral_bus();
    fn start_audio_transmit();
    fn setup_scsi();
    fn setup_interrupts();
    fn setup_serial_console();
    fn prom_main();
    fn init_trap_vectors();
}

/// Runs once memory is up: clears `.bss`, runs SGI's device set-up and enters the main routine.
///
/// # Safety
/// Only the runtime's `reset_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_reset() -> ! {
    let mut word = core::ptr::addr_of_mut!(recomp_bss_start);
    while word.cast_const() < core::ptr::addr_of!(recomp_bss_end) {
        core::ptr::write_volatile(word, 0);
        word = word.add(1);
    }
    // the translated routines of a packed image are not there before this, and the set-up below calls some
    recomp_rt::packed::unpack();
    // SGI's main routine clears Status.BEV before it is sure to install these, and a trap before then would be lost
    init_trap_vectors();
    setup_peripheral_bus();
    start_audio_transmit();
    setup_scsi();
    setup_interrupts();
    setup_serial_console();
    // the word the interactive-mode entry takes as proof that the PROM's RAM is set up
    core::ptr::write_volatile(0xa87c_7ad0 as *mut u32, 0xfeed_dead);
    prom_main();
    // it does not return; there is nothing to return to if it does
    loop {
        recomp_rt::nop();
    }
}
