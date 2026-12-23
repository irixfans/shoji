/// # Safety
/// IP27 start-up only: it overwrites the whole primary data cache, losing dirty lines.
#[no_mangle]
pub unsafe extern "C" fn clear_dcache() {
    // 32-byte lines per way
    let sets = (0x1000u32 << (recomp_rt::mfc0::<16>() >> 26 & 7)) >> 6;
    recomp_rt::mtc0::<28>(0);
    recomp_rt::mtc0::<29>(0x2000_0000);
    recomp_rt::mtc0::<26>(0);
    const BASE: usize = 0xa800_0000_0000_0000;
    let (mut line, mut slot) = (0, BASE);
    loop {
        recomp_rt::cache::<0x09>(slot);
        recomp_rt::cache::<0x09>(slot + 1);
        slot += 32;
        line += 1;
        if line > sets {
            break;
        }
    }
    let (mut left, mut slot) = (sets as i32 * 32, BASE);
    loop {
        recomp_rt::cache::<0x1d>(slot);
        recomp_rt::cache::<0x1d>(slot + 1);
        slot += 4;
        left -= 4;
        if left < 0 {
            break;
        }
    }
}
