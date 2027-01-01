extern "C" {
    fn monitor_stack_top() -> i64;
    fn recomp_monitor_map(node: u64);
}

/// Lights a lamp, maps the monitor over this node's memory, sets the local alias size and returns the top of the
/// monitor's stack.
///
/// # Safety
/// Only the runtime's `monitor_entry` may call it, on a stack in node memory.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_enter() -> u64 {
    const BEDROCK: u64 = 0x9200_0000_0100_0000;
    const LAMPS: u64 = 0x9000_0000_3000_00c0;
    let id = u64::from_be(core::ptr::read_volatile((BEDROCK + 0x60_0000) as usize as *const u64));
    let node = id >> 32 & 0xff;
    let cpu = u64::from_be(core::ptr::read_volatile((BEDROCK + 0x20) as usize as *const u64));
    core::ptr::write_volatile((LAMPS + (node << 33) + cpu * 8) as usize as *mut u64, 0x55u64.to_be());
    recomp_monitor_map(node);
    // asked for before the write: left in the call's delay slot, the write faults under Unicorn
    let top = monitor_stack_top() as u64;
    core::ptr::write_volatile((BEDROCK + 0x28) as usize as *mut u64, 2u64.to_be());
    top
}
