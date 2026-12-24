use recomp_rt::Frame;

/// Every exception vector ends here: reports Cause, the interrupted PC and BadVAddr on serial channel B and stops.
///
/// # Safety
/// Only the runtime's `exception_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_exception(frame: &mut Frame) {
    const COMMAND: usize = 0xbfbd_9830 ^ if cfg!(target_endian = "big") { 3 } else { 0 };
    const DATA: usize = 0xbfbd_9834 ^ if cfg!(target_endian = "big") { 3 } else { 0 };
    let put = |b: u8| {
        while core::ptr::read_volatile(COMMAND as *const u8) & 4 == 0 {}
        core::ptr::write_volatile(DATA as *mut u8, b);
    };
    core::ptr::write_volatile(COMMAND as *mut u8, 5);
    core::ptr::write_volatile(COMMAND as *mut u8, 0x68);
    b"\nshoji: exception".iter().for_each(|&b| put(b));
    for value in [frame.cause, frame.epc, frame.bad_vaddr] {
        put(b' ');
        for shift in (0..8).rev() {
            put(b"0123456789abcdef"[value >> (4 * shift) & 15]);
        }
    }
    put(b'\n');
    loop {
        recomp_rt::nop();
    }
}
