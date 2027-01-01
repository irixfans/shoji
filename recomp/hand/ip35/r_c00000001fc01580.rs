extern "C" {
    fn start_node_timer();
    fn run_prom_main();
}

/// The IP35 reset routine's two Rust halves, called by the runtime's reset entry with a stack in the data cache:
/// phase 0 maps the PROM, starts the node and returns 0; phase 1 runs through the TLB and does not return.
///
/// # Safety
/// Only the runtime's `reset_entry` may call it.
#[no_mangle]
pub unsafe extern "C" fn recomp_reset(phase: u64, status: u64, _unused: u64) -> u64 {
    // the Bedrock's registers and the flash's words, uncached
    const HUB: usize = 0x9200_0000_0100_0000;
    const FLASH: usize = 0x9000_0000_1800_0060;
    const LAMPS: usize = 0x9000_0000_1000_00c0;
    let read = |address: usize| u64::from_be(core::ptr::read_volatile(address as *const u64));
    let write = |address: usize, v: u64| core::ptr::write_volatile(address as *mut u64, v.to_be());
    let flash = |address: usize| u32::from_be(core::ptr::read_volatile(address as *const u32));
    // progress, in the register SGI's writes and on the node's lamps
    let led = |code: u64| {
        let slice = read(HUB + 0x20) as usize;
        write(HUB + 0x108 + 8 * (slice & 1), code);
        write(LAMPS + 8 * slice, code);
    };
    let stop = |code: u64| -> ! {
        led(code);
        loop {
            recomp_rt::nop();
        }
    };

    if phase != 0 {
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
    if status & 0x18_0000 != 0 {
        stop(0xb4);
    }
    write(HUB + 0x79_0010, 0);
    led(0x5f);
    // the low half and bits 24:16 of the mode word must have taken
    if (flash(FLASH + 4) ^ recomp_rt::mfc0::<16>()) & 0x01ff_ffff != 0 {
        stop(0xb4);
    }
    write(HUB + 0x60_8000, u64::MAX);
    write(HUB + 0x60_8008, 0);
    write(HUB + 0x60_8010, read(HUB + 0x60_8010) & 0xffff_f000_0fff_fff8 | 7);
    led(0x5d);
    led(3);
    write(HUB + 0x28, 1);
    led(0x35);
    start_node_timer();
    led(0x36);
    let low = u64::from(flash(FLASH + 44)) | u64::from(flash(FLASH + 60)) << 8;
    write(HUB + 0x7a_0008, read(HUB + 0x7a_0008) & 0xffff_0000_0000_0000 | 0x0000_ffff_0c02_0000 | low);
    0
}
