/// How far 8254 counter 2 counts down from 10000 over a short delay; some boards get a constant instead.
///
/// # Safety
/// Kernel mode, on an Indy.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn counter_delay() -> u32 {
    use core::ptr::{read_volatile, write_volatile};

    const LITTLE: bool = cfg!(target_endian = "little");
    const LANE: u32 = if LITTLE { 3 } else { 0 };
    let from = recomp_rt::return_address();
    // the IOC's system ID
    let id = read_volatile(0xbfbd_9858_u32 as *const u32);
    let mut base = 0xbfbd_9030_u32;
    if id & 0x20 != 0 {
        if id & 0x1e < 4 {
            return if from & 0xa000_0000 == 0xa000_0000 { 0x12c } else { 0x14 };
        }
        base = 0xbfbd_98b0;
    }
    let control = ((base + 0xf) ^ LANE) as *mut u8;
    let counter = ((base + 0xb) ^ LANE) as *mut u8;
    // the write is out of the CPU when this register answers
    let drain = || _ = read_volatile(if LITTLE { 0xbfa0_0000_u32 } else { 0xbfa0_0004 } as *const u32);
    let put = |port: *mut u8, value: u8| {
        write_volatile(port, value);
        drain();
    };
    loop {
        let mut count = 0;
        for _ in 0..2 {
            put(control, 0xb4);
            put(counter, 0x10);
            put(counter, 0x27);
            // passes of the loop `delay_us` runs on this count, or its delays are off by the difference in cost
            let (mut left, pass) = (0x201, core::hint::black_box(1));
            while left > 0 {
                left -= pass;
            }
            core::hint::black_box(left);
            put(control, 0x80);
            let low = read_volatile(counter);
            count = u32::from(low) | u32::from(read_volatile(counter)) << 8;
        }
        put(control, 0xb8);
        if count <= 10000 {
            return 10000 - count;
        }
    }
}
