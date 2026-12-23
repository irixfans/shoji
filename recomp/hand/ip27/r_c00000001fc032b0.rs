/// # Safety
/// IP27 start-up only, with the primary caches unused: it overwrites the data cache.
#[no_mangle]
pub unsafe extern "C" fn test_dcache_arrays() -> i64 {
    extern "C" {
        static g_c00000001fc74b90: u32;
    }
    const BASE: usize = 0xa800_0000_0000_0000;
    // rows laid out as the instruction cache test's
    let table = core::ptr::addr_of!(g_c00000001fc74b90);
    let word = |row: usize, n: usize| core::ptr::read_volatile(table.add(6 * row + n));
    let sets = ((0x1000u32 << (recomp_rt::mfc0::<16>() >> 26 & 7)) >> 6) as i32;

    let mut row = 0;
    while row < 4 {
        let (hi, lo) = (word(row, 0), word(row, 1));
        recomp_rt::mtc0::<29>(hi);
        recomp_rt::mtc0::<28>(lo);
        let (mut left, mut slot) = (sets, BASE);
        loop {
            recomp_rt::cache::<0x09>(slot);
            recomp_rt::cache::<0x09>(slot + 1);
            slot += 32;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        let (mut left, mut slot) = (sets, BASE);
        loop {
            recomp_rt::cache::<0x05>(slot);
            if recomp_rt::mfc0::<29>() != hi || recomp_rt::mfc0::<28>() != lo {
                return 3;
            }
            recomp_rt::cache::<0x05>(slot + 1);
            if recomp_rt::mfc0::<29>() != hi || recomp_rt::mfc0::<28>() != lo {
                return 4;
            }
            slot += 32;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        row += 1;
    }

    let mut row = 0;
    while row < 4 {
        let (lo, ecc) = (word(row, 5), word(row, 2));
        recomp_rt::mtc0::<28>(lo);
        recomp_rt::mtc0::<26>(ecc);
        let (mut left, mut slot) = (sets, BASE);
        loop {
            let mut words = 8;
            loop {
                recomp_rt::cache::<0x1d>(slot);
                recomp_rt::cache::<0x1d>(slot + 1);
                recomp_rt::cache::<0x19>(slot);
                if recomp_rt::mfc0::<26>() != ecc || recomp_rt::mfc0::<28>() != lo {
                    return 1;
                }
                recomp_rt::cache::<0x19>(slot + 1);
                if recomp_rt::mfc0::<26>() != ecc || recomp_rt::mfc0::<28>() != lo {
                    return 2;
                }
                slot += 4;
                words -= 1;
                if words <= 0 {
                    break;
                }
            }
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        row += 1;
    }
    0
}
