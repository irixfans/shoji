/// Copies `count` bytes of the clock chip's battery-backed RAM from `offset` to `out`, then a 0 byte.
///
/// # Safety
/// Kernel mode, on an Indy; `out` has room for `count` bytes and the 0.
#[no_mangle]
pub unsafe extern "C" fn read_clock_ram(offset: i32, count: i32, out: *mut u8) {
    let ram = (0xbfbe_0100 as *const u32).wrapping_offset(offset as isize);
    let count = count.max(0) as usize;
    for n in 0..count {
        out.add(n).write_volatile(ram.add(n).read_volatile() as u8);
    }
    // SGI reads every register a second time and discards it
    for n in 0..count {
        ram.add(n).read_volatile();
    }
    out.add(count).write_volatile(0);
}
