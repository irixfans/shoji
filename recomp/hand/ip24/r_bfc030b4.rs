extern "C" {
    fn audio_alloc(size: i32) -> i32;
    fn read_nvram_string(offset: i32, length: i32) -> *mut u8;
    fn parse_number(text: *mut u8, value: *mut u32) -> *mut u8;
    fn wait_audio_dma(first: i32, second: i32, tries: i32);
    fn setup_hal2();
    fn enable_audio_output();
    fn start_audio_dma(descriptors: u32, loops: u8, channel: i32);
    fn build_audio_descriptors(descriptors: *mut u32, samples: u32, bytes: i32);
}

/// Decodes `length` bytes of IMA ADPCM, high nibble first, into two 32-bit samples a byte.
#[inline(never)]
unsafe extern "C" fn decode(data: *const u8, length: u32, out: *mut i32) {
    const STEPS: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97,
        107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
        876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428,
        4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350,
        22385, 24623, 27086, 29794, 32767,
    ];
    const MOVES: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
    let (mut predictor, mut index) = (0i32, 0i32);
    for n in 0..length as usize * 2 {
        let byte = core::ptr::read_volatile(data.add(n / 2));
        let nibble = if n & 1 == 0 { byte >> 4 } else { byte & 15 };
        let step = STEPS[index as usize];
        let magnitude = (nibble & 7) as usize;
        index = (index + MOVES[magnitude]).clamp(0, 88);
        let change = ((magnitude as i32 * step) >> 2) + (step >> 3);
        let change = if nibble & 8 != 0 { -change } else { change };
        predictor = (predictor + change).clamp(-0x8000, 0x7fff);
        core::ptr::write_volatile(out.add(n), predictor << 8);
    }
}

/// Plays start-up tune 0, 1 or 2, unless there is no audio or the volume is 0.
///
/// # Safety
/// Kernel mode, on an Indy, with the caches and memory up and the tunes at their place in the PROM.
#[no_mangle]
pub unsafe extern "C" fn play_startup_tune(tune: i32) {
    core::ptr::write_volatile(0xa874_0008 as *mut u32, 0xa880_0010);
    let samples = audio_alloc(2_000_000) as u32;
    let descriptors = audio_alloc(0x960) as u32;
    core::ptr::write_volatile(0xa874_0004 as *mut u32, descriptors);
    // HAL2 revision register: bit 15 means no audio
    if core::ptr::read_volatile(0xbfbd_8020 as *const u32) & 0x8000 != 0 {
        return;
    }
    let mut volume = 0;
    // the casts take whatever types the translator gave these two: its pointers can be integers or void
    parse_number(read_nvram_string(0xe8, 3) as usize as *mut _, (&mut volume as *mut u32).cast());
    if volume == 0 {
        return;
    }
    let (data, length): (usize, usize) = match tune {
        0 => (0x9fc5_5ac0, 0x9fc6_0ebc),
        1 => (0x9fc6_0ec0, 0x9fc6_a030),
        2 => {
            wait_audio_dma(1, 2, 3000);
            (0x9fc6_a034, 0x9fc6_db30)
        }
        _ => return,
    };
    setup_hal2();
    core::ptr::write_volatile(0xbfbd_8804 as *mut u32, volume);
    core::ptr::write_volatile(0xbfbd_8800 as *mut u32, volume);
    let length = core::ptr::read_volatile(length as *const u32);
    // from the flash's cached alias: uncached fetches would hold the tune back
    let cached = decode as *const () as usize & 0x1fff_ffff | 0x8000_0000;
    let cached: unsafe extern "C" fn(*const u8, u32, *mut i32) = core::mem::transmute(cached);
    cached(data as *const u8, length, samples as *mut i32);
    build_audio_descriptors(descriptors as *mut u32, samples, length as i32 * 8);
    enable_audio_output();
    start_audio_dma(descriptors, 0, 1);
    start_audio_dma(descriptors, 0, 2);
    if tune != 0 {
        wait_audio_dma(1, 2, 3000);
    }
}
