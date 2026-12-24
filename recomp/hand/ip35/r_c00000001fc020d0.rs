use recomp_rt::Frame;

/// Every IP35 exception vector ends here: returns from an armed fault buffer, or reports on the
/// node's lamps and stops.
///
/// # Safety
/// Only the runtime's `exception_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_exception(frame: &mut Frame) {
    const HUB: usize = 0x9200_0000_0100_0000;
    const LAMPS: usize = 0x9000_0000_1000_00c0;
    if recomp_rt::return_from_fault(frame) {
        return;
    }
    let code = recomp_rt::report_fault(frame);
    let slice = u64::from_be(core::ptr::read_volatile((HUB + 0x20) as *const u64)) as usize;
    core::ptr::write_volatile((HUB + 0x108 + 8 * (slice & 1)) as *mut u64, u64::from(code).to_be());
    core::ptr::write_volatile((LAMPS + 8 * slice) as *mut u64, u64::from(code).to_be());
    loop {
        recomp_rt::nop();
    }
}
