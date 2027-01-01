extern "C" {
    fn monitor_stack_top() -> i64;
}

/// Lights the node's lamps, maps the monitor's six megabytes over node memory, sets the local alias size and returns
/// the top of the monitor's stack. SGI's returns through the mapped alias of its caller; ours just returns.
///
/// The argument is the node number translated callers pass; it is read again here.
///
/// # Safety
/// Replaces the TLB entries the monitor runs through.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_map(_node: u64) -> u64 {
    const LOAD: u64 = 0xc000_0000_11c0_0000;
    // node memory the monitor was loaded into, and the Hub's registers, both within the node's window
    const MEMORY: u64 = 0x01c0_0000;
    const HUB: u64 = 0x9200_0000_0100_0000;
    const WHICH_LEDS: u64 = 0x9000_0000_3000_0090;
    let id = u64::from_be(core::ptr::read_volatile((HUB + 0x60_0000) as usize as *const u64));
    let near = (id & 0xff00) << 24;
    let wide = core::ptr::read_volatile((WHICH_LEDS + near) as usize as *const u32) != 0;
    let (lamps, stride) = if wide { (0xa2_00a0, 0x20) } else { (0xa2_0050, 8) };
    let lamps = (HUB + near + lamps) as usize;
    core::ptr::write_volatile(lamps as *mut u64, 0x55u64.to_be());
    core::ptr::write_volatile((lamps + stride) as *mut u64, 0xaau64.to_be());

    // 1 MB pages, cacheable, writable, global
    recomp_rt::mtc0::<5>(0x1f_ffff);
    recomp_rt::mtc0::<21>(0);
    let mut low = (((near | MEMORY) >> 6) & 0x3_ffff_ffc0) | 0x2f;
    for n in 0..3u64 {
        recomp_rt::mtc0::<0>(59 - n as u32);
        recomp_rt::dmtc0::<10>(LOAD + n * 0x20_0000);
        recomp_rt::dmtc0::<2>(low);
        recomp_rt::dmtc0::<3>(low + 0x4000);
        recomp_rt::tlbwi();
        low += 0x8000;
    }
    recomp_rt::dmtc0::<10>(0);
    // asked for before the write: left in the call's delay slot, the write faults under Unicorn
    let top = monitor_stack_top() as u64;
    core::ptr::write_volatile((HUB + 0x28) as usize as *mut u64, 2u64.to_be());
    top
}
