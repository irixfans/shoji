/// Writes `length` bytes at the cached address `address` back from the secondary cache, by evicting each line.
///
/// # Safety
/// Kernel mode, once memory is up; the range and its 4 MiB aliases from 0x08000000 must be memory.
#[no_mangle]
pub unsafe extern "C" fn flush_secondary_range(address: i32, length: i32) {
    let address = address as u32;
    let end = address.wrapping_add(length as u32);
    let mut line = address & !0x7f;
    loop {
        core::ptr::read_volatile(line as *const u32);
        // the largest secondary cache is 4 MiB: this line shares the index
        let mut other = line ^ 0x40_0000;
        if other < 0x8800_0000 {
            other |= 0x8800_0000;
        }
        core::ptr::read_volatile(other as *const u32);
        // Hit Invalidate, secondary: the line just loaded, so nothing is lost
        recomp_rt::cache::<0x13>(other as usize);
        line += 0x80;
        if line >= end {
            break;
        }
    }
}
