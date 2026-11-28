//! Loader for the little-endian MIPS ECOFF images NT's loaders are shipped as (OMAGIC, linked at
//! a KSEG0 address). It is where ARC `Load` ends up.
use crate::status::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image {
    pub entry: u32,
    pub low: u32,
    /// End of the last section, as a virtual address.
    pub high: u32,
}

fn le16(b: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([b[0], b[1]]))
}
fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

const MIPSEL: [u32; 2] = [0x162, 0x166];
const MIPSEB: [u32; 2] = [0x160, 0x163];

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    /// A big-endian image: loaded firmware is little-endian, so this one is refused, not run.
    OppositeEndian,
    Status(u32),
}

impl LoadError {
    pub fn status(&self) -> u32 {
        match self {
            LoadError::OppositeEndian => ENOEXEC,
            LoadError::Status(s) => *s,
        }
    }
}

/// Where a program comes from and goes to.
pub trait Source {
    /// Read the file at `off`; returns the count.
    fn read(&mut self, off: u32, buf: &mut [u8]) -> Result<usize, u32>;
    /// Writable RAM at a physical address, or `None` if it is not free for the program.
    fn window(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]>;
}

/// Place each section at its link address (masked to physical), zeroing bss.
pub fn load(src: &mut dyn Source) -> Result<Image, LoadError> {
    let mut h = [0u8; 20 + 56 + 40 * 12];
    let got = src.read(0, &mut h).map_err(LoadError::Status)?;
    if got < 20 {
        return Err(LoadError::Status(ENOEXEC));
    }
    let magic = le16(&h);
    if MIPSEB.contains(&magic) {
        return Err(LoadError::OppositeEndian);
    }
    let (nscn, opt) = (le16(&h[2..]) as usize, le16(&h[16..]) as usize);
    if !MIPSEL.contains(&magic) || opt < 40 || 20 + opt + 40 * nscn > got {
        return Err(LoadError::Status(ENOEXEC));
    }
    let mut img = Image { entry: le32(&h[20 + 16..]), low: u32::MAX, high: 0 };
    for i in 0..nscn {
        let s = &h[20 + opt + 40 * i..];
        let (vaddr, size, ptr, flags) = (le32(&s[12..]), le32(&s[16..]), le32(&s[20..]), le32(&s[36..]));
        let is_bss = flags & 0x80 != 0;
        let loadable = flags & 0x160 != 0 && ptr != 0 && !is_bss; // text, data, rdata
        if size == 0 || !(loadable || is_bss) {
            continue;
        }
        let dst = src.window(vaddr & 0x1fff_ffff, size).ok_or(LoadError::Status(ENOMEM))?;
        if is_bss {
            dst.fill(0);
        } else if src.read(ptr, dst).map_err(LoadError::Status)? != size as usize {
            return Err(LoadError::Status(EIO));
        }
        img.low = img.low.min(vaddr);
        img.high = img.high.max(vaddr + size);
    }
    if img.low == u32::MAX {
        return Err(LoadError::Status(ENOEXEC));
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// A one-section little-endian image: text at `vaddr` holding `data`.
    fn image(magic: u16, vaddr: u32, data: &[u8]) -> Vec<u8> {
        let mut f = std::vec![0u8; 20 + 56 + 40];
        f[0..2].copy_from_slice(&magic.to_le_bytes());
        f[2..4].copy_from_slice(&1u16.to_le_bytes());
        f[16..18].copy_from_slice(&56u16.to_le_bytes());
        f[20 + 16..20 + 20].copy_from_slice(&(vaddr + 4).to_le_bytes());
        let s = 20 + 56;
        f[s + 12..s + 16].copy_from_slice(&vaddr.to_le_bytes());
        f[s + 16..s + 20].copy_from_slice(&(data.len() as u32).to_le_bytes());
        let n = f.len() as u32;
        f[s + 20..s + 24].copy_from_slice(&n.to_le_bytes());
        f[s + 36..s + 40].copy_from_slice(&0x20u32.to_le_bytes());
        f.extend_from_slice(data);
        f
    }

    struct Src<'a> {
        f: &'a [u8],
        p: *mut u8,
    }
    impl Source for Src<'_> {
        fn read(&mut self, off: u32, b: &mut [u8]) -> Result<usize, u32> {
            let n = b.len().min(self.f.len().saturating_sub(off as usize));
            b[..n].copy_from_slice(&self.f[off as usize..off as usize + n]);
            Ok(n)
        }
        fn window(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
            (phys >= 0x10 && phys + len <= 0x100).then(|| unsafe { core::slice::from_raw_parts_mut(self.p.add(phys as usize), len as usize) })
        }
    }

    fn run(f: &[u8]) -> (Result<Image, LoadError>, Vec<u8>) {
        let ram: &'static mut [u8] = std::vec![0u8; 0x100].leak();
        let p = ram.as_mut_ptr();
        let r = load(&mut Src { f, p });
        (r, unsafe { core::slice::from_raw_parts(p, 0x100) }.to_vec())
    }

    #[test]
    fn a_section_lands_at_its_link_address_masked_to_physical() {
        let (r, ram) = run(&image(0x166, 0x8000_0020, &[1, 2, 3, 4, 5]));
        assert_eq!(r, Ok(Image { entry: 0x8000_0024, low: 0x8000_0020, high: 0x8000_0025 }));
        assert_eq!(&ram[0x20..0x25], &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_big_endian_image_is_refused_not_run() {
        assert_eq!(run(&image(0x160, 0x8000_0020, &[1])).0, Err(LoadError::OppositeEndian));
    }

    #[test]
    fn a_section_outside_free_ram_is_enomem() {
        assert_eq!(run(&image(0x166, 0x8000_0000, &[1])).0, Err(LoadError::Status(ENOMEM)));
    }
}
