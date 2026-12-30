extern "C" {
    fn write_back_dcache(address: u32, bytes: i32);
}

const COUNT: u32 = 0x3fff;
const END: u32 = 1 << 31;

/// Builds the SCSI DMA chain for `len` bytes at `buffer` in the channel's table, a page at most to a descriptor.
/// Returns the bytes mapped, 0 for a buffer off a word boundary.
///
/// # Safety
/// `channel` is a DMA channel state SGI's allocation made.
#[no_mangle]
pub unsafe extern "C" fn map_scsi_dma(channel: i32, buffer: u32, len: u32) -> u32 {
    let state = channel as usize as *mut u32;
    if buffer & 3 != 0 {
        return 0;
    }
    let table = state.add(5).read_volatile() as usize as *mut u32;
    let mut next = state.add(4).read_volatile();
    state.add(2).write_volatile(0);
    // the bytes to the first page boundary, when the buffer does not start on one
    let lead = if buffer & 0xfff == 0 { 0 } else { (0x1000 - (buffer & 0xfff)).min(len) };
    let most = state.add(3).read_volatile();
    let wanted = u32::from(lead != 0) + (len - lead).div_ceil(0x1000);
    let pages = wanted.min(most);
    let len = if most < wanted { (most - u32::from(lead != 0)) * 0x1000 + lead } else { len };
    let mut physical = buffer & 0x1fff_ffff;
    let mut left = len;
    let mut entry = table;
    for n in 0..pages {
        let bytes = if n == 0 && lead != 0 { lead } else { left.min(0x1000) };
        next = next.wrapping_add(16);
        // whole words: the descriptor's halves and bytes sit elsewhere for a little-endian CPU
        entry.write_volatile(physical);
        entry.add(1).write_volatile(entry.add(1).read_volatile() & !(END | COUNT) | bytes);
        entry.add(2).write_volatile(next);
        physical += bytes;
        left -= bytes;
        entry = entry.add(4);
    }
    entry.add(1).write_volatile(entry.add(1).read_volatile() & !COUNT | END);
    if (0xa87c_7af0 as *const u32).read_volatile() != 0 {
        write_back_dcache(table as usize as u32, (pages * 16) as i32);
    }
    len
}
