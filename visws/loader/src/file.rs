//! Reading a file three ways: by name through the PROM (it serves FAT volumes), and by our own FAT and ISO 9660 readers
//! over a raw device handle (the PROM does not serve the CD). Nothing is allocated: callers stream through a stack buffer.
use ntarc::disk::MAX_SECTOR;
use ntarc::{fat, iso};

use crate::arc;
use crate::disk::ArcDisk;

/// A file the PROM opened by name.
pub struct PromFile {
    fid: u32,
    pub size: u64,
}

impl PromFile {
    /// Open the NUL-terminated ARC path read-only. The size comes from the open file's information record.
    pub fn open(path: &[u8]) -> Result<Self, u32> {
        let fid = arc::open(path, 0)?;
        let size = match arc::file_info(fid) {
            Ok([start, end, _]) => end - start,
            Err(e) => {
                arc::close(fid);
                return Err(e);
            }
        };
        Ok(PromFile { fid, size })
    }

    /// The ARC status and count of a read at byte offset `off`.
    pub fn read_at(&mut self, off: u64, buf: &mut [u8]) -> (u32, usize) {
        match arc::seek(self.fid, off) {
            arc::ESUCCESS => arc::read(self.fid, buf),
            e => (e, 0),
        }
    }
}

impl Drop for PromFile {
    fn drop(&mut self) {
        arc::close(self.fid);
    }
}

/// A FAT volume on a raw partition handle.
pub struct FatFs {
    disk: ArcDisk,
    vol: fat::Vol,
    scratch: [u8; MAX_SECTOR],
}

pub struct FatFile {
    ent: fat::Ent,
    pub size: u64,
}

impl FatFs {
    /// Mount the volume that starts at the beginning of the device `path` names (a `partition(n)` handle).
    pub fn mount(path: &[u8]) -> Result<Self, u32> {
        let mut disk = ArcDisk::open(path, 512)?;
        let mut scratch = [0; MAX_SECTOR];
        let vol = fat::Vol::mount(&mut disk, &mut scratch, 0)?;
        Ok(FatFs { disk, vol, scratch })
    }

    /// The raw handle and size in bytes of the partition under the volume.
    pub fn fid(&self) -> u32 {
        self.disk.fid()
    }

    pub fn bytes(&self) -> u64 {
        self.disk.bytes()
    }

    pub fn open(&mut self, path: &[u8]) -> Result<FatFile, u32> {
        let ent = self.vol.lookup(&mut self.disk, &mut self.scratch, path)?;
        Ok(FatFile { ent, size: u64::from(ent.size) })
    }

    pub fn read_at(&mut self, f: &mut FatFile, off: u64, buf: &mut [u8]) -> Result<usize, u32> {
        self.vol.read(&mut self.disk, &mut self.scratch, &mut f.ent, off, buf)
    }
}

/// An ISO 9660 volume on the raw CD handle.
pub struct IsoFs {
    disk: ArcDisk,
    vol: iso::Iso,
    scratch: [u8; MAX_SECTOR],
}

pub struct IsoFile {
    ent: iso::Ent,
    pub size: u64,
}

impl IsoFs {
    pub fn mount(path: &[u8]) -> Result<Self, u32> {
        let mut disk = ArcDisk::open(path, 2048)?;
        let mut scratch = [0; MAX_SECTOR];
        let vol = iso::Iso::mount(&mut disk, &mut scratch)?;
        Ok(IsoFs { disk, vol, scratch })
    }

    pub fn fid(&self) -> u32 {
        self.disk.fid()
    }

    pub fn bytes(&self) -> u64 {
        self.disk.bytes()
    }

    pub fn open(&mut self, path: &[u8]) -> Result<IsoFile, u32> {
        let ent = self.vol.lookup(&mut self.disk, &mut self.scratch, path)?;
        Ok(IsoFile { ent, size: u64::from(ent.size) })
    }

    pub fn read_at(&mut self, f: &IsoFile, off: u64, buf: &mut [u8]) -> Result<usize, u32> {
        self.vol.read(&mut self.disk, &mut self.scratch, &f.ent, off, buf)
    }
}

const fn table() -> [u32; 256] {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static CRC_TABLE: [u32; 256] = table();

/// CRC-32 (IEEE 802.3, as zlib's `crc32`) over everything `Crc::update` is given.
pub struct Crc(u32);

impl Crc {
    pub fn new() -> Self {
        Crc(!0)
    }

    pub fn update(&mut self, data: &[u8]) {
        for &b in data {
            self.0 = CRC_TABLE[(self.0 as u8 ^ b) as usize] ^ (self.0 >> 8);
        }
    }

    pub fn finish(&self) -> u32 {
        !self.0
    }
}

/// CRC-32 of `size` bytes, read in 4 KiB pieces by `read(offset, buf)`, which must return the count it filled.
pub fn crc_of(size: u64, mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, u32>) -> Result<u32, u32> {
    let mut buf = [0u8; 4096];
    let (mut crc, mut off) = (Crc::new(), 0u64);
    while off < size {
        let want = buf.len().min((size - off) as usize);
        let n = read(off, &mut buf[..want])?;
        if n != want {
            return Err(ntarc::status::EIO);
        }
        crc.update(&buf[..n]);
        off += n as u64;
    }
    Ok(crc.finish())
}
