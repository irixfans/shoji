extern "C" {
    fn monitor_stack_top() -> i64;
}

/// Lights a lamp, maps the monitor's 24 megabytes over node memory, sets the local alias size and returns the top of
/// the monitor's stack. SGI's returns through the mapped alias of its caller; ours just returns.
///
/// The argument is the node number translated callers pass; it is read again here.
///
/// # Safety
/// Replaces the TLB entries the monitor runs through.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_map(_node: u64) -> u64 {
    const LOAD: u64 = 0xc000_0000_1300_0000;
    const MEMORY: u64 = 0x0300_0000;
    const BEDROCK: u64 = 0x9200_0000_0100_0000;
    const LAMPS: u64 = 0x9000_0000_3000_00c0;
    let id = u64::from_be(core::ptr::read_volatile((BEDROCK + 0x60_0000) as usize as *const u64));
    let near = (id & 0xff_0000_0000) << 1;
    let cpu = u64::from_be(core::ptr::read_volatile((BEDROCK + 0x20) as usize as *const u64));
    core::ptr::write_volatile((LAMPS + near + cpu * 8) as usize as *mut u64, 0x55u64.to_be());

    // 4 MB pages, cacheable, writable, global
    recomp_rt::mtc0::<5>(0x7f_ffff);
    recomp_rt::mtc0::<21>(0);
    let mut low = (((near | MEMORY) >> 6) & 0x3_ffff_ffc0) | 0x2f;
    for n in 0..3u64 {
        recomp_rt::mtc0::<0>(59 - n as u32);
        recomp_rt::dmtc0::<10>(LOAD + n * 0x80_0000);
        recomp_rt::dmtc0::<2>(low);
        recomp_rt::dmtc0::<3>(low + 0x1_0000);
        recomp_rt::tlbwi();
        low += 0x2_0000;
    }
    recomp_rt::dmtc0::<10>(0);
    // asked for before the write: left in the call's delay slot, the write faults under Unicorn
    let top = monitor_stack_top() as u64;
    core::ptr::write_volatile((BEDROCK + 0x28) as usize as *mut u64, 2u64.to_be());
    top
}
