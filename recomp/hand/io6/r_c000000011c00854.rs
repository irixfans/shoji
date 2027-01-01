/// Maps the monitor's six megabytes over `node`'s memory, where that node's CPU PROM loaded it. SGI's returns through
/// the mapped alias of its caller; ours just returns.
///
/// # Safety
/// Replaces the TLB entries the monitor runs through.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_map(node: u64) {
    const LOAD: u64 = 0xc000_0000_11c0_0000;
    const MEMORY: u64 = 0x01c0_0000;
    // 1 MB pages, cacheable, writable, global
    recomp_rt::mtc0::<5>(0x1f_ffff);
    recomp_rt::mtc0::<21>(0);
    let mut low = (((node << 32 | MEMORY) >> 6) & 0x3_ffff_ffc0) | 0x2f;
    for n in 0..3u64 {
        recomp_rt::mtc0::<0>(59 - n as u32);
        recomp_rt::dmtc0::<10>(LOAD + n * 0x20_0000);
        recomp_rt::dmtc0::<2>(low);
        recomp_rt::dmtc0::<3>(low + 0x4000);
        recomp_rt::tlbwi();
        low += 0x8000;
    }
    recomp_rt::dmtc0::<10>(0);
}
