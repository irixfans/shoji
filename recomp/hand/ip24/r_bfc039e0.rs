/// Sets serial channel B to 9600 baud, 8 bits, no parity.
///
/// # Safety
/// Kernel mode, on an Indy.
#[no_mangle]
pub unsafe extern "C" fn setup_serial_console() {
    const COMMAND: usize = 0xbfbd_9830 ^ if cfg!(target_endian = "big") { 3 } else { 0 };
    // the Z8530 needs a recovery time before each write
    let put = |b: u8| {
        for _ in 0..100 {
            recomp_rt::nop();
        }
        core::ptr::write_volatile(COMMAND as *mut u8, b);
    };
    let setup: [(u8, u8); 10] =
        [(9, 0xc0), (4, 0x44), (3, 0xc0), (5, 0xe2), (11, 0x50), (12, 10), (13, 0), (14, 1), (3, 0xc1), (5, 0xea)];
    for (register, value) in setup {
        put(register);
        put(value);
    }
}
