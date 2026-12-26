/// Copies `count` bytes of the clock chip's battery-backed RAM from `offset` to `out`, then a 0 byte.
/// Returns what SGI's leaves in v0: past the last register read the second time.
///
/// # Safety
/// Kernel mode, on an Indy; `out` has room for `count` bytes and the 0.
#[no_mangle]
pub unsafe extern "C" fn read_clock_ram(offset: i32, count: i32, out: *mut u8) -> *mut u32 {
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
    // the second round addresses the registers from 0xbfbe0000
    let past = if count > 0 { ram.wrapping_add(count).wrapping_sub(0x40) } else { ram };
    past as *mut u32
}
