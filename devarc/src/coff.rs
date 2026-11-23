//! Loader for the MIPS little-endian ECOFF images NT's loaders are shipped as.
use crate::arc::status::*;
use crate::board::{RAMDISK_PHYS, RAM_BYTES};
use crate::cpu::kseg1;

pub struct Image {
    pub entry: u32,
    pub low: u32,
    pub high: u32, // end of the last section, as a virtual address
}

fn le16(b: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([b[0], b[1]]))
}
fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

const MIPSEL: [u32; 2] = [0x162, 0x166];
const MIPSEB: [u32; 2] = [0x160, 0x163];
const PROGRAM_FLOOR: u32 = 0x0006_0000; // above the firmware's own RAM

/// Place each section at its link address (masked to physical), zeroing bss.
/// `rd(offset, buf)` reads the file.
pub fn load(rd: &mut dyn FnMut(u32, &mut [u8]) -> usize) -> Result<Image, u32> {
    let mut h = [0u8; 20 + 56 + 40 * 12];
    let got = rd(0, &mut h);
    if got < 20 {
        return Err(ENOEXEC);
    }
    let magic = le16(&h);
    if MIPSEB.contains(&magic) {
        crate::p!("devarc: file loaded but not executed: opposite endian\n");
        return Err(ENOEXEC);
    }
    let (nscn, opt) = (le16(&h[2..]) as usize, le16(&h[16..]) as usize);
    if !MIPSEL.contains(&magic) || opt < 40 || 20 + opt + 40 * nscn > got {
        return Err(ENOEXEC);
    }
    let entry = le32(&h[20 + 16..]);
    let mut img = Image { entry, low: u32::MAX, high: 0 };
    for i in 0..nscn {
        let s = &h[20 + opt + 40 * i..];
        let (vaddr, size, ptr, flags) = (le32(&s[12..]), le32(&s[16..]), le32(&s[20..]), le32(&s[36..]));
        let is_bss = flags & 0x80 != 0;
        let loadable = flags & 0x160 != 0 && ptr != 0 && !is_bss; // text, data, rdata
        if size == 0 || !(loadable || is_bss) {
            continue;
        }
        let phys = vaddr & 0x1fff_ffff;
        if phys < PROGRAM_FLOOR || phys + size > RAMDISK_PHYS.min(RAM_BYTES) {
            crate::p!("devarc: section {:#x}+{:#x} outside free RAM\n", vaddr, size);
            return Err(ENOMEM);
        }
        let dst = unsafe { core::slice::from_raw_parts_mut(kseg1(phys) as *mut u8, size as usize) };
        if is_bss {
            dst.fill(0);
        } else if rd(ptr, dst) != size as usize {
            return Err(EIO);
        }
        img.low = img.low.min(vaddr);
        img.high = img.high.max(vaddr + size);
    }
    if img.low == u32::MAX {
        return Err(ENOEXEC);
    }
    Ok(img)
}
