/// # Safety
/// `index` must be a cached address whose data cache lines may be overwritten.
#[no_mangle]
pub unsafe extern "C" fn claim_dcache_lines(index: u64, physical: u64, bytes: u32) {
    // 32-byte lines: those that fit go to way 0, the rest to way 1
    let way_lines = ((0x1000u32 << (recomp_rt::mfc0::<16>() >> 26 & 7)) >> 6) as i32;
    let lines = (bytes >> 5) as i32;
    let first = if way_lines < lines { way_lines } else { lines };
    let (mut slot, mut physical) = (index as usize, physical);
    let mut way = 0;
    let mut left = first;
    loop {
        while left > 0 {
            let address = physical >> 4 & 0xf_ffff_ff00;
            // folded here: a call would need a stack
            let mut parity = address ^ address >> 32;
            parity ^= parity >> 16;
            parity ^= parity >> 8;
            parity ^= parity >> 4;
            parity ^= parity >> 2;
            parity ^= parity >> 1;
            // state dirty exclusive, and bit 61
            let tag = address | (parity & 1) | 0x2000_0000_0000_00c0;
            recomp_rt::mtc0::<28>(tag as u32);
            recomp_rt::mtc0::<29>((tag >> 32) as u32);
            recomp_rt::cache::<0x09>(slot + way);
            recomp_rt::mtc0::<26>(0);
            recomp_rt::mtc0::<28>(0);
            let end = slot + 32;
            loop {
                recomp_rt::cache::<0x1d>(slot + way);
                slot += 4;
                if slot >= end {
                    break;
                }
            }
            physical += 32;
            left -= 1;
        }
        if way == 1 {
            break;
        }
        way = 1;
        left = lines - first;
    }
}
