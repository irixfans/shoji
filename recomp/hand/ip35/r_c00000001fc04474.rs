/// Offers this processor's launch record until another one fills it, then runs the routine it names.
///
/// # Safety
/// Entered by a jump, without a stack: it may make no call. It starts again by a jump too, since a loop around it all
/// keeps more in registers than there are to use without saving any.
#[no_mangle]
pub unsafe extern "C" fn recomp_slave_loop() -> ! {
    const HUB: usize = 0x9200_0000_0100_0000;
    const LAMPS: usize = 0x9000_0000_1000_00c0;
    const MAGIC: u64 = 0xaddb_ead2_addb_ead3;
    let read = |address: usize| u64::from_be(core::ptr::read_volatile(address as *const u64));
    let write = |address: usize, v: u64| core::ptr::write_volatile(address as *mut u64, v.to_be());

    let slice = read(HUB + 0x20);
    let led = |code: u64| write(LAMPS + 8 * slice as usize, code);
    let node = 0x9600_0000_0000_0000 | (read(HUB + 0x160) >> 32 & 0x7f) << 33;
    let directory = (node + 0x2000) as *const u64;
    let offset = core::ptr::read_volatile(directory.add(1));
    let stride = core::ptr::read_volatile(directory.add(5));
    let record = (node + offset + slice * stride) as *mut u64;
    let word = |n: usize| core::ptr::read_volatile(record.add(n));
    let interrupt = 10 + (slice & 1);

    write(HUB + 0x90, interrupt);
    recomp_rt::sync();
    core::ptr::write_volatile(record, MAGIC);
    let mut n = 1;
    while n < 10 {
        core::ptr::write_volatile(record.add(n), 0);
        n += 1;
    }
    let mut lamp = 0x45;
    'wait: loop {
        led(lamp);
        lamp ^= 0x45;
        let mut polls = 20_000;
        while polls > 0 {
            if read(HUB + 0x98) >> interrupt & 1 != 0 {
                break 'wait;
            }
            polls -= 1;
        }
        // the interrupt can be lost
        if word(1) != 0 {
            break;
        }
    }
    led(0x46);
    if word(0) != MAGIC || word(1) == 0 {
        recomp_rt::wait_for_launch();
    }
    let (run, check) = (word(2), word(3));
    core::ptr::write_volatile(record.add(3), 0);
    if check != !run {
        recomp_rt::wait_for_launch();
    }
    led(0x47);
    let (stack, global) = (word(5), word(6));
    recomp_rt::launch(run, word(4), stack, global);
}
