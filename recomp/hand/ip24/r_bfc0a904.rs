/// Word `word` of the CPU board's EEPROM, a 93CS56 on a memory controller register.
///
/// # Safety
/// Kernel mode, on an Indy.
#[no_mangle]
pub unsafe extern "C" fn read_cpu_eeprom(word: i32) -> u32 {
    const REGISTER: usize = 0xbfa0_0030 + if cfg!(target_endian = "big") { 4 } else { 0 };
    const SELECT: u32 = 0x02;
    const CLOCK: u32 = 0x04;
    const TO_PART: u32 = 0x08;
    const FROM_PART: u32 = 0x10;
    let put = |v: u32| {
        core::ptr::write_volatile(REGISTER as *mut u32, v);
        for _ in 0..100 {
            recomp_rt::nop();
        }
    };
    let get = || core::ptr::read_volatile(REGISTER as *const u32);
    let idle = get() & !(SELECT | CLOCK | TO_PART);
    put(idle);
    put(idle | SELECT);
    // start bit, opcode 10, eight address bits
    let command = 0x600 | (word as u32 & 0xff);
    let mut bit = 11;
    while bit > 0 {
        bit -= 1;
        let v = idle | SELECT | if command >> bit & 1 != 0 { TO_PART } else { 0 };
        put(v);
        put(v | CLOCK);
    }
    let mut value = 0;
    for _ in 0..16 {
        put(idle | SELECT);
        put(idle | SELECT | CLOCK);
        value = value << 1 | u32::from(get() & FROM_PART != 0);
    }
    put(idle);
    value
}
