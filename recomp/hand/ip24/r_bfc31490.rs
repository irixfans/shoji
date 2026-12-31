/// How far 8254 counter 2 counts down from 10000 over a short delay; some boards get a constant instead.
///
/// # Safety
/// Kernel mode, on an Indy.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn counter_delay() -> u32 {
    use core::ptr::{read_volatile, write_volatile};

    const LITTLE: bool = cfg!(target_endian = "little");
    let from = recomp_rt::return_address();
    // a write and the read that sees it out of the CPU
    #[inline(never)]
    unsafe fn put(port: *mut u8, value: u8) {
        write_volatile(port, value);
        read_volatile(if LITTLE { 0xbfa0_0000_u32 } else { 0xbfa0_0004 } as *const u32);
    }
    loop {
        let mut count = 0;
        let mut base = 0;
        for _ in 0..2 {
            // the IOC's system ID
            let id = read_volatile(0xbfbd_9858_u32 as *const u32);
            base = 0xbfbd_9030_u32;
            if id & 0x20 != 0 {
                if id & 0x1e < 4 {
                    return if from & 0xa000_0000 == 0xa000_0000 { 0x12c } else { 0x14 };
                }
                base = 0xbfbd_98b0;
            }
            let lane = if LITTLE { 3 } else { 0 };
            let control = ((base + 0xf) ^ lane) as *mut u8;
            let counter = ((base + 0xb) ^ lane) as *mut u8;
            put(control, 0xb4);
            put(counter, 0x10);
            put(counter, 0x27);
            for _ in 0..=0x200 {
                recomp_rt::nop();
            }
            put(control, 0x80);
            let low = read_volatile(counter);
            count = u32::from(low) | u32::from(read_volatile(counter)) << 8;
        }
        put(((base + 0xf) ^ if LITTLE { 3 } else { 0 }) as *mut u8, 0xb8);
        if count <= 10000 {
            return 10000 - count;
        }
    }
}
