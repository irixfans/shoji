//! The RAM disk: a raw image with an MBR, placed in RAM by the emulator.
use crate::board::RAMDISK_PHYS;
use crate::cpu::{kseg1, Global};

#[derive(Clone, Copy)]
pub struct Part {
    pub start: u32,
    pub len: u32,
}

static SIZE: Global<u32> = Global::new(0);
static PARTS: Global<[Part; 4]> = Global::new([Part { start: 0, len: 0 }; 4]);

fn base() -> *mut u8 {
    kseg1(RAMDISK_PHYS) as *mut u8
}

pub fn read(off: u32, buf: &mut [u8]) {
    unsafe { core::ptr::copy_nonoverlapping(base().add(off as usize), buf.as_mut_ptr(), buf.len()) }
}

pub fn write(off: u32, buf: &[u8]) {
    unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), base().add(off as usize), buf.len()) }
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Read the partition table. The disk size is the end of the last partition;
/// returns false when there is no MBR at the RAM disk address.
pub fn init() -> bool {
    let mut mbr = [0u8; 512];
    read(0, &mut mbr);
    if mbr[510] != 0x55 || mbr[511] != 0xaa {
        return false;
    }
    let mut end = 512;
    for i in 0..4 {
        let e = &mbr[446 + 16 * i..462 + 16 * i];
        let (start, len) = (le32(&e[8..]), le32(&e[12..]));
        if e[4] != 0 && len != 0 {
            PARTS.m()[i] = Part { start: start * 512, len: len * 512 };
            end = end.max((start + len) * 512);
        }
    }
    // A disk bigger than RAM is loaded in part; the MBR's bytes 0x1b0.. say how much, so the
    // memory map does not reserve the rest.
    let loaded = le32(&mbr[0x1b0..]);
    *SIZE.m() = if loaded != 0 { end.min(loaded) } else { end };
    true
}

pub fn size() -> u32 {
    *SIZE.m()
}

/// ARC `partition(n)`: 0 is the whole disk, 1..=4 the MBR entries in order.
pub fn partition(n: u32) -> Option<Part> {
    match n {
        0 if size() != 0 => Some(Part { start: 0, len: size() }),
        1..=4 => {
            let p = PARTS.m()[n as usize - 1];
            (p.len != 0).then_some(p)
        }
        _ => None,
    }
}
