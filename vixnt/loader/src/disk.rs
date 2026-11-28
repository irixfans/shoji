//! A raw PROM device handle (a partition, a whole disk or the CD) as an ntarc `Disk`, so ntarc's FAT and ISO 9660
//! readers run on it. The PROM takes any byte offset and count on these handles (observed), so no bounce buffer.
use ntarc::disk::Disk;
use ntarc::status::EIO;

use crate::arc;

pub struct ArcDisk {
    fid: u32,
    ss: u32,
    sectors: u64,
}

impl ArcDisk {
    /// Open the NUL-terminated device path read-only. `sector_size` is the medium's (512 for a disk, 2048 for the CD).
    pub fn open(path: &[u8], sector_size: u32) -> Result<Self, u32> {
        let fid = arc::open(path, 0)?;
        let sectors = match arc::file_info(fid) {
            Ok([start, end, _]) if end > start => (end - start) / u64::from(sector_size),
            _ => u64::from(u32::MAX),
        };
        Ok(ArcDisk { fid, ss: sector_size, sectors })
    }

    pub fn fid(&self) -> u32 {
        self.fid
    }

    pub fn bytes(&self) -> u64 {
        self.sectors * u64::from(self.ss)
    }
}

impl Drop for ArcDisk {
    fn drop(&mut self) {
        arc::close(self.fid);
    }
}

impl Disk for ArcDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }

    fn sectors(&self) -> u64 {
        self.sectors
    }

    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        match arc::seek(self.fid, lba * u64::from(self.ss)) {
            arc::ESUCCESS => {}
            e => return Err(e),
        }
        match arc::read(self.fid, buf) {
            (arc::ESUCCESS, n) if n == buf.len() => Ok(()),
            (arc::ESUCCESS, _) => Err(EIO),
            (e, _) => Err(e),
        }
    }
}
