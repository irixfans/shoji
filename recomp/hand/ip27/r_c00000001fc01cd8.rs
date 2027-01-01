extern "C" {
    fn init_i2c_controller();
    fn start_node_timer();
    fn run_prom_main();
}

/// The IP27 reset routine's two Rust halves, which the runtime's reset entry calls with a stack in the data cache.
/// Phase 0 maps the PROM and starts the node, returning whether to test the primary caches; phase 1 takes those
/// results, runs through the TLB and does not return.
///
/// # Safety
/// Only the runtime's `reset_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_reset(phase: u64, first: u64, second: u64) -> u64 {
    // the Hub's registers and the flash words, uncached
    const HUB: usize = 0x9200_0000_0100_0000;
    const MODE: usize = 0x9000_0000_1000_0064;
    const WHICH_LEDS: usize = 0x9000_0000_1000_0090;
    let read = |address: usize| u64::from_be(core::ptr::read_volatile(address as *const u64));
    let write = |address: usize, v: u64| core::ptr::write_volatile(address as *mut u64, v.to_be());
    let flash = |address: usize| u32::from_be(core::ptr::read_volatile(address as *const u32));
    // progress, in the CPU's error stack register and on the node's lamps
    let led = |code: u64| {
        let slice = read(HUB + 0x20) as usize;
        write(HUB + 0x108 + 8 * slice, code);
        let lamps = match flash(WHICH_LEDS) {
            0 => HUB + 0x22_0050 + 8 * slice,
            _ => HUB + 0x22_0080 + 32 * slice,
        };
        write(lamps, code);
    };
    let stop = |code: u64| -> ! {
        led(code);
        loop {
            recomp_rt::nop();
        }
    };

    if phase != 0 {
        if first != 0 {
            stop(0x83);
        }
        if second != 0 {
            stop(0x84);
        }
        led(0x2b);
        run_prom_main();
        stop(0x97);
    }

    // disarm the fault buffer: $f1 holds what power-on left
    recomp_rt::dmtc1::<1>(0);

    // every TLB entry invalid, then entry 62 maps the flash's two megabytes, uncached, at SGI's addresses
    recomp_rt::mtc0::<5>(0);
    recomp_rt::dmtc0::<10>(0xc000_0000_0000_0000);
    recomp_rt::dmtc0::<2>(0);
    recomp_rt::dmtc0::<3>(0);
    let mut entry = 64;
    while entry > 0 {
        entry -= 1;
        recomp_rt::mtc0::<0>(entry);
        recomp_rt::tlbwi();
    }
    recomp_rt::mtc0::<5>(0x1f_e000);
    recomp_rt::mtc0::<6>(0);
    recomp_rt::mtc0::<21>(0);
    recomp_rt::dmtc0::<10>(0xc000_0000_1fc0_0001);
    recomp_rt::dmtc0::<2>(0x7f_0012);
    recomp_rt::dmtc0::<3>(0x7f_4012);
    recomp_rt::mtc0::<0>(62);
    recomp_rt::tlbwi();

    // a soft reset or NMI has its own way in, which is not written
    if first & 0x18_0000 != 0 {
        stop(0xb4);
    }
    let (mode, config) = (flash(MODE), recomp_rt::mfc0::<16>());
    // the low half and bits 24:16 must have taken
    if (mode ^ config) & 0x01ff_ffff != 0 {
        stop(0xb4);
    }
    write(HUB + 0x22_0000, 0x1c);
    write(HUB + 0x22_0008, 0xc0);
    write(HUB + 0x60_0100, u64::MAX);
    // the first start after power on resets the node once, and marks that it has
    if read(HUB + 0x420) != 0x5273_7430 {
        write(HUB + 0x420, 0x5273_7430);
        recomp_rt::sync();
        write(HUB + 0x60_0008, 0x81);
        stop(0xa6);
    }
    led(0x5d);
    init_i2c_controller();
    led(3);
    write(HUB + 0x28, 1);
    led(0x35);
    start_node_timer();
    led(0x36);
    let skip = read(HUB + 0x418);
    u64::from(skip & 0x0fff_0000 != 0x0ead_0000 || skip & 0x100 == 0)
}
