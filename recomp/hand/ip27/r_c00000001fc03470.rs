/// # Safety
/// IP27 start-up only: it overwrites the whole primary instruction cache.
#[no_mangle]
pub unsafe extern "C" fn clear_icache() {
    // 64-byte lines per way
    let sets = (0x1000u32 << (recomp_rt::mfc0::<16>() >> 29)) >> 7;
    recomp_rt::mtc0::<28>(0);
    recomp_rt::mtc0::<29>(0);
    recomp_rt::mtc0::<26>(0);
    const BASE: usize = 0xa800_0000_0000_0000;
    let (mut line, mut slot) = (0, BASE);
    loop {
        recomp_rt::cache::<0x08>(slot);
        recomp_rt::cache::<0x08>(slot + 1);
        slot += 64;
        line += 1;
        if line > sets {
            break;
        }
    }
    let (mut left, mut slot) = (sets as i32 * 64, BASE);
    loop {
        recomp_rt::cache::<0x1c>(slot);
        recomp_rt::cache::<0x1c>(slot + 1);
        slot += 4;
        left -= 4;
        if left <= 0 {
            break;
        }
    }
}
