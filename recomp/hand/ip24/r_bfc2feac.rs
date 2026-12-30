use core::ffi::c_void;

extern "C" {
    fn write_back_dcache(address: u32, bytes: i32);
    fn prom_panic(message: u32, ...) -> u32;
}

/// Each channel's register pointers, 0x2c bytes apart, the control register's first.
const CONTROL: usize = 0x9fc7_b418;
const ACTIVE: u32 = 1 << 4;
const COUNT: u32 = 0x3fff;

/// Stops a SCSI DMA channel, draining it first when a transfer into memory left `left` bytes over, and leaves the chain
/// where that transfer goes on.
///
/// # Safety
/// `channel` is a DMA channel state SGI's allocation made.
#[no_mangle]
pub unsafe extern "C" fn flush_scsi_dma(channel: *mut c_void, into_memory: i32, mut left: u32) -> u32 {
    let state = channel.cast::<u32>();
    let slot = CONTROL + state.add(1).read_volatile() as usize * 0x2c;
    let control = (slot as *const u32).read_volatile() as usize as *mut u32;
    if into_memory == 0 || left == 0 {
        recomp_rt::bus_write(control, 0);
    } else {
        // flush, leaving the active bit as it is
        recomp_rt::bus_write(control, recomp_rt::bus_read(control) | 0x28);
        let mut polls = 0x200;
        while recomp_rt::bus_read(control) & ACTIVE != 0 && polls != 0 {
            polls -= 1;
        }
        if polls == 0 {
            prom_panic(0x9fc5_0e0c);
        }
    }
    if left == 0 {
        return 0;
    }
    let table = state.add(5).read_volatile() as usize as *mut u32;
    let mut entry = table.add(state.add(2).read_volatile() as usize * 4);
    let first = entry.add(1).read_volatile() & COUNT;
    if first <= left {
        left -= first;
        entry = entry.add(4);
    }
    if left != 0 {
        entry = entry.add((left >> 12) as usize * 4);
        let done = left & 0xfff;
        let word = entry.add(1).read_volatile();
        entry.add(1).write_volatile(word & !COUNT | (word.wrapping_sub(done) & COUNT));
        entry.write_volatile(entry.read_volatile().wrapping_add(done));
        if (0xa87c_7af0 as *const u32).read_volatile() != 0 {
            write_back_dcache(entry as usize as u32, 0x10);
        }
    }
    state.add(2).write_volatile(((entry as usize - table as usize) / 16) as u32);
    0
}
