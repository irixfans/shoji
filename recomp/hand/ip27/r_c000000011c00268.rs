extern "C" {
    fn monitor_stack_top() -> i64;
    fn recomp_monitor_map(node: u64);
}

/// Lights the node's lamps, maps the monitor over this node's memory, sets the local alias size and returns the top of the
/// monitor's stack.
///
/// # Safety
/// Only the runtime's `monitor_entry` may call it, on a stack in node memory.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_enter() -> u64 {
    const HUB: u64 = 0x9200_0000_0100_0000;
    const WHICH_LEDS: u64 = 0x9000_0000_3000_0090;
    let id = u64::from_be(core::ptr::read_volatile((HUB + 0x60_0000) as usize as *const u64));
    let node = id >> 8 & 0xff;
    let near = node << 32;
    let wide = core::ptr::read_volatile((WHICH_LEDS + near) as usize as *const u32) != 0;
    let (lamps, stride) = if wide { (0xa2_00a0, 0x20) } else { (0xa2_0050, 8) };
    let lamps = (HUB + near + lamps) as usize;
    core::ptr::write_volatile(lamps as *mut u64, 0x55u64.to_be());
    core::ptr::write_volatile((lamps + stride) as *mut u64, 0xaau64.to_be());
    recomp_monitor_map(node);
    // asked for before the write: left in the call's delay slot, the write faults under Unicorn
    let top = monitor_stack_top() as u64;
    core::ptr::write_volatile((HUB + 0x28) as usize as *mut u64, 2u64.to_be());
    top
}
