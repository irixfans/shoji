extern "C" {
    fn size_secondary_cache() -> i32;
    fn read_cpu_eeprom(word: i32) -> u32;
}

/// Records the cache and line sizes in SGI's variables, with interrupts off.
///
/// # Safety
/// Start-up, from the PROM in the boot flash, once memory is up.
#[no_mangle]
pub unsafe extern "C" fn record_cache_sizes() {
    #[inline(never)]
    unsafe extern "C" fn record() {
        let status = recomp_rt::mfc0::<12>();
        recomp_rt::mtc0::<12>(status & !1);
        let config = recomp_rt::mfc0::<16>();
        let set = |address: usize, value: u32| core::ptr::write_volatile(address as *mut u32, value);
        let primary = |field: u32| 0x1000u32 << (config >> field & 7);
        let secondary_line = |bytes: u32| {
            set(0xa87c_7aec, bytes);
            set(0xa87c_7af8, bytes - 1);
            set(0xa874_7500, bytes - 1);
        };
        let primary_line = |bytes: u32| {
            set(0xa87c_7adc, bytes);
            set(0xa87c_7ae4, bytes);
            set(0xa87c_7afc, bytes - 1);
            set(0xa87c_7b00, bytes - 1);
        };
        set(0xa87c_7ad8, primary(9));
        set(0xa87c_7ae0, primary(6));
        primary_line(16);
        secondary_line(128);
        let secondary = size_secondary_cache() as u32;
        set(0xa87c_7ae8, secondary);
        if secondary == 0 {
            secondary_line(16);
            set(0xa87c_7b08, 0);
            // R4600, R4700 and R5000: an outer cache the EEPROM describes
            if matches!(recomp_rt::mfc0::<15>() >> 8 & 0xff, 0x20 | 0x21 | 0x23) {
                let size = read_cpu_eeprom(0x11) << 12;
                set(0xa87c_7af4, size);
                if size != 0 {
                    secondary_line(32);
                }
                set(0xa87c_7b08, primary(6) / 2);
                primary_line(32);
            }
        }
        recomp_rt::mtc0::<12>(status);
    }
    // the probe stores cache tags, so none of this may be fetched through the cache
    let uncached = record as *const () as usize & 0x1fff_ffff | 0xa000_0000;
    let record: unsafe extern "C" fn() = core::mem::transmute(uncached);
    record()
}
