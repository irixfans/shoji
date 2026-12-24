use recomp_rt::Frame;

/// Every exception under the monitor ends here: returns from an armed fault buffer, or reports on the
/// node's lamps and stops.
///
/// # Safety
/// Only the runtime's `exception_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_exception(frame: &mut Frame) {
    const HUB: usize = 0x9200_0000_0100_0000;
    const WHICH_LEDS: usize = 0x9000_0000_3000_0090;
    if recomp_rt::return_from_fault(frame) {
        return;
    }
    let code = recomp_rt::report_fault(frame);
    let (lamps, stride) = match core::ptr::read_volatile(WHICH_LEDS as *const u32) {
        0 => (HUB + 0xa2_0050, 8),
        _ => (HUB + 0xa2_00a0, 0x20),
    };
    core::ptr::write_volatile(lamps as *mut u64, u64::from(code).to_be());
    core::ptr::write_volatile((lamps + stride) as *mut u64, u64::from(code).to_be());
    loop {
        recomp_rt::nop();
    }
}
