/// The secondary cache's size in bytes, 0 without one.
///
/// # Safety
/// Start-up, run uncached: it overwrites cache tags, and RAM up to 4 MiB past 0x08000000 must be there.
#[no_mangle]
pub unsafe extern "C" fn size_secondary_cache() -> i32 {
    const BASE: usize = 0x8800_0000;
    const FIRST: usize = 0x2_0000;
    const LAST: usize = 0x40_0000;
    // Config.SC
    if recomp_rt::mfc0::<16>() & 1 << 17 != 0 {
        return 0;
    }
    let mut offset = FIRST;
    while offset <= LAST {
        core::ptr::read_volatile((BASE + offset) as *const u32);
        offset <<= 1;
    }
    recomp_rt::mtc0::<28>(0);
    recomp_rt::mtc0::<29>(0);
    recomp_rt::nop();
    // Index Store Tag: primary instruction, primary data, secondary
    recomp_rt::cache::<0x08>(BASE);
    recomp_rt::cache::<0x09>(BASE);
    recomp_rt::cache::<0x0b>(BASE);
    // the tag that reads 0 is the one just stored, so that offset wrapped to index 0
    let mut size = FIRST;
    while size < LAST {
        // Index Load Tag, secondary
        recomp_rt::cache::<0x07>(BASE + size);
        recomp_rt::nop();
        recomp_rt::nop();
        recomp_rt::nop();
        if recomp_rt::mfc0::<28>() == 0 {
            break;
        }
        size <<= 1;
    }
    size as i32
}
