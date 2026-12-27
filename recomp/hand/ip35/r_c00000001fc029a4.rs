/// Tries one secondary cache line's tag and data with zeros and ones, zeroes the first 513 lines of both ways, leaves a
/// mark in the processor-number register and waits 3,750,000 timer ticks.
///
/// # Safety
/// Start-up only, in kernel mode: it overwrites the secondary cache, losing dirty lines.
#[no_mangle]
pub unsafe extern "C" fn cache_init_mark_deadbeef() {
    const LINE: usize = 0xa800_0000_0000_0000;
    const CPU_NUMBER: usize = 0x9200_0000_0100_0020;
    const COUNT: usize = 0x9200_0000_0103_0100;
    // store then load the tag and two doublewords of one line
    let try_line = || {
        recomp_rt::cache::<0x0b>(LINE);
        recomp_rt::cache::<0x1f>(LINE);
        recomp_rt::cache::<0x1f>(LINE + 8);
        recomp_rt::cache::<0x07>(LINE);
        recomp_rt::cache::<0x1b>(LINE);
        recomp_rt::cache::<0x1b>(LINE + 8);
    };
    let fill = |tag: u32| {
        recomp_rt::mtc0::<28>(tag);
        recomp_rt::mtc0::<29>(tag);
        recomp_rt::mtc0::<26>(tag);
    };

    // only TagLo: SGI leaves TagHi and ECC as it found them here
    recomp_rt::mtc0::<28>(0);
    try_line();
    fill(u32::MAX);
    try_line();
    fill(0);

    let mut slot = LINE;
    while slot <= LINE + 512 * 128 {
        recomp_rt::cache::<0x0b>(slot);
        recomp_rt::cache::<0x0b>(slot + 1);
        let mut quad = 0;
        while quad < 128 {
            recomp_rt::cache::<0x1f>(slot + quad);
            recomp_rt::cache::<0x1f>(slot + quad + 1);
            quad += 16;
        }
        slot += 128;
    }

    core::ptr::write_volatile(CPU_NUMBER as *mut u64, 0xdead_beef_cafe_cafe_u64.to_be());
    let now = || u64::from_be(core::ptr::read_volatile(COUNT as *const u64));
    let until = now().wrapping_add(3_750_000);
    while now() < until {}
}
