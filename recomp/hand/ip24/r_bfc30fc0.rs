use recomp_rt::{mfc0, mtc0, setjmp};

extern "C" {
    fn save_vectors();
    fn init_trap_vectors();
    fn restore_vectors();
    fn delay_us(microseconds: i32) -> i32;
    fn print_message(format: u32, ...) -> u32;
}

/// Loads `width` bytes (1, 2 or 4) from `address` and returns 1 if that took the armed fault buffer, else 0.
///
/// # Safety
/// Memory is up. `address` is aligned to `width` and safe to load from.
#[no_mangle]
pub unsafe extern "C" fn probe_address(address: u32, width: i32) -> u32 {
    use core::ptr::{read_volatile, write_volatile};

    // the memory controller's CPU error status
    let error = if cfg!(target_endian = "big") { 0xbfa0_00ec_u32 } else { 0xbfa0_00e8 } as *mut u32;
    // the fault buffer word of CPU 0, the Indy's only one
    let armed = 0xa874_0e94_u32 as *mut u32;
    write_volatile(error, 0);
    let before = read_volatile(armed);
    let status = mfc0::<12>();
    // interrupts off but the bus error's
    mtc0::<12>(0x4001);
    save_vectors();
    init_trap_vectors();
    let mut buffer = [0u32; 11];
    let faulted = setjmp(buffer.as_mut_ptr().cast()) != 0;
    if !faulted {
        write_volatile(armed, buffer.as_mut_ptr() as u32);
        match width {
            1 => _ = read_volatile(address as *const u8),
            2 => _ = read_volatile(address as *const u16),
            4 => _ = read_volatile(address as *const u32),
            // SGI's complaint about the width
            _ => _ = print_message(0x9fc5_13b0),
        }
        // a bus error arrives as an interrupt
        delay_us(10);
    }
    restore_vectors();
    mtc0::<12>(status);
    write_volatile(armed, before);
    u32::from(faulted)
}
