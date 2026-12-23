/// # Safety
/// IP27 start-up only: it overwrites the whole secondary cache, losing dirty lines.
#[no_mangle]
pub unsafe extern "C" fn clear_scache() -> i64 {
    // 128-byte lines per way
    let mut left = ((0x8_0000u32 << (recomp_rt::mfc0::<16>() >> 16 & 7)) >> 8) as i32;
    recomp_rt::mtc0::<28>(0);
    recomp_rt::mtc0::<29>(0);
    recomp_rt::mtc0::<26>(0);
    let mut slot = 0xa800_0000_0000_0000usize;
    loop {
        recomp_rt::cache::<0x0b>(slot);
        recomp_rt::cache::<0x0b>(slot + 1);
        let mut quad = 0;
        while quad < 128 {
            recomp_rt::cache::<0x1f>(slot + quad);
            recomp_rt::cache::<0x1f>(slot + quad + 1);
            quad += 16;
        }
        slot += 128;
        left -= 1;
        if left < 0 {
            break;
        }
    }
    slot as i64
}
