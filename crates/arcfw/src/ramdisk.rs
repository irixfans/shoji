//! A disk the emulator placed in RAM: a raw image with an MBR, 512-byte sectors.
use crate::disk::Disk;
use crate::status::*;

/// Bytes 0x1b0.. of the MBR: how much of the image the loader put in RAM, for a disk bigger than RAM.
const LOADED_AT: usize = 0x1b0;

pub struct RamDisk {
    mem: &'static mut [u8],
    bytes: u64,
}

impl RamDisk {
    /// The disk at the start of `mem`, or `None` without an MBR signature. Its size is the end of the
    /// last partition, or the loaded size the MBR records when that is smaller.
    pub fn probe(mem: &'static mut [u8]) -> Option<RamDisk> {
        if mem.len() < 512 || mem[510] != 0x55 || mem[511] != 0xaa {
            return None;
        }
        let le32 = |at: usize| u64::from(u32::from_le_bytes([mem[at], mem[at + 1], mem[at + 2], mem[at + 3]]));
        let mut end = 512;
        for i in 0..4 {
            let e = 446 + 16 * i;
            let (start, len) = (le32(e + 8), le32(e + 12));
            if mem[e + 4] != 0 && len != 0 {
                end = end.max((start + len) * 512);
            }
        }
        let loaded = le32(LOADED_AT);
        let bytes = if loaded != 0 { end.min(loaded) } else { end };
        Some(RamDisk { bytes: bytes.min(mem.len() as u64) / 512 * 512, mem })
    }

    /// The image's length in bytes: what the memory list must keep out of NT's free memory.
    pub fn len(&self) -> u64 {
        self.bytes
    }

    pub fn is_empty(&self) -> bool {
        self.bytes == 0
    }
}

impl Disk for RamDisk {
    fn sector_size(&self) -> u32 {
        512
    }
    fn sectors(&self) -> u64 {
        self.bytes / 512
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let at = lba.checked_mul(512).filter(|&a| a + buf.len() as u64 <= self.bytes).ok_or(EIO)?;
        buf.copy_from_slice(&self.mem[at as usize..at as usize + buf.len()]);
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let at = lba.checked_mul(512).filter(|&a| a + buf.len() as u64 <= self.bytes).ok_or(EIO)?;
        self.mem[at as usize..at as usize + buf.len()].copy_from_slice(buf);
        Ok(())
    }
}
