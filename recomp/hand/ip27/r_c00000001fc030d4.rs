/// # Safety
/// IP27 start-up only, with the primary caches unused: it overwrites the instruction cache.
#[no_mangle]
pub unsafe extern "C" fn test_icache_arrays() -> i64 {
    extern "C" {
        static g_c00000001fc74b30: u32;
    }
    const BASE: usize = 0xa800_0000_0000_0000;
    // rows of six words: the tag test's TagHi and TagLo, then the data test's ECC (2), TagHi (4) and TagLo (5)
    let table = core::ptr::addr_of!(g_c00000001fc74b30);
    let word = |row: usize, n: usize| core::ptr::read_volatile(table.add(6 * row + n));
    let sets = ((0x1000u32 << (recomp_rt::mfc0::<16>() >> 29)) >> 7) as i32;

    let mut row = 0;
    while row < 4 {
        let (hi, lo) = (word(row, 0), word(row, 1));
        recomp_rt::mtc0::<29>(hi);
        recomp_rt::mtc0::<28>(lo);
        let (mut left, mut slot) = (sets, BASE);
        loop {
            recomp_rt::cache::<0x08>(slot);
            recomp_rt::cache::<0x08>(slot + 1);
            slot += 64;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        let (mut left, mut slot) = (sets, BASE);
        loop {
            recomp_rt::cache::<0x04>(slot);
            if recomp_rt::mfc0::<29>() != hi || recomp_rt::mfc0::<28>() != lo {
                return 11;
            }
            recomp_rt::cache::<0x04>(slot + 1);
            if recomp_rt::mfc0::<29>() != hi || recomp_rt::mfc0::<28>() != lo {
                return 12;
            }
            slot += 64;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        row += 1;
    }

    let mut row = 0;
    while row < 4 {
        let (hi, lo, ecc) = (word(row, 4), word(row, 5), word(row, 2));
        recomp_rt::mtc0::<29>(hi);
        recomp_rt::mtc0::<28>(lo);
        recomp_rt::mtc0::<26>(ecc);
        let (mut left, mut slot) = (sets, BASE);
        loop {
            let mut words = 16;
            loop {
                recomp_rt::cache::<0x1c>(slot);
                recomp_rt::cache::<0x1c>(slot + 1);
                recomp_rt::cache::<0x18>(slot);
                if recomp_rt::mfc0::<29>() != hi || recomp_rt::mfc0::<28>() != lo || recomp_rt::mfc0::<26>() != ecc {
                    return 9;
                }
                recomp_rt::cache::<0x18>(slot + 1);
                if recomp_rt::mfc0::<29>() != hi || recomp_rt::mfc0::<28>() != lo || recomp_rt::mfc0::<26>() != ecc {
                    return 10;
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
