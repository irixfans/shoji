use recomp_rt::Frame;

/// Every exception vector ends here: returns 1 from the armed fault buffer's `setjmp`, or reports Cause,
/// the interrupted PC and BadVAddr on serial channel B and stops.
///
/// # Safety
/// Only the runtime's `exception_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_exception(frame: &mut Frame) {
    const COMMAND: usize = 0xbfbd_9830 ^ if cfg!(target_endian = "big") { 3 } else { 0 };
    const DATA: usize = 0xbfbd_9834 ^ if cfg!(target_endian = "big") { 3 } else { 0 };
    // the memory controller's CPU and GIO error status
    const ERRORS: [usize; 2] = if cfg!(target_endian = "big") { [0xbfa0_00ec, 0xbfa0_00fc] } else { [0xbfa0_00e8, 0xbfa0_00f8] };
    const ARMED: *mut u32 = 0xa874_0e94_u32 as *mut u32;
    // not under the boot vectors, where the word may be no memory yet; our missing-routine traps and cache errors are reported
    if frame.status & 0x40_0004 == 0 && frame.cause >> 2 & 31 != 9 {
        let buffer = core::ptr::read_volatile(ARMED) as *const u32;
        if !buffer.is_null() {
            core::ptr::write_volatile(ARMED, 0);
            // a bus error is an interrupt that stays up until these are written
            ERRORS.iter().for_each(|&word| core::ptr::write_volatile(word as *mut u32, 0));
            let saved = |n| core::ptr::read_volatile(buffer.add(n)) as usize;
            for (n, register) in [31, 29, 30, 16, 17, 18, 19, 20, 21, 22, 23].into_iter().enumerate() {
                frame.regs[register] = saved(n);
            }
            frame.regs[2] = 1;
            frame.epc = saved(0);
            return;
        }
    }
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
