//! A read-only ISO 9660 reader (level 1 names, no Joliet or Rock Ridge), for `\mips\setupldr` on
//! NT's CD. Files are contiguous extents, so a read is one disk read.
use crate::disk::{read_bytes, Disk, MAX_SECTOR};
use crate::status::*;

const SECTOR: u64 = 2048;

pub struct Iso {
    root: Ent,
}

#[derive(Clone, Copy, Debug)]
pub struct Ent {
    pub lba: u32,
    pub size: u32,
    pub dir: bool,
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl Iso {
    /// The all-zero volume, for static storage.
    pub const EMPTY: Iso = Iso { root: Ent { lba: 0, size: 0, dir: false } };

    pub fn mount(d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR]) -> Result<Iso, u32> {
        let mut pvd = [0u8; 190];
        if d.sector_size() != SECTOR as u32 || read_bytes(d, 16 * SECTOR, &mut pvd, s)? != pvd.len() {
            return Err(ENODEV);
        }
        if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
            return Err(ENODEV);
        }
        let r = &pvd[156..190];
        Ok(Iso { root: Ent { lba: le32(&r[2..]), size: le32(&r[10..]), dir: true } })
    }

    pub fn read(&self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], e: &Ent, off: u64, buf: &mut [u8]) -> Result<usize, u32> {
        let n = buf.len().min(u64::from(e.size).saturating_sub(off).min(usize::MAX as u64) as usize);
        if n == 0 {
            return Ok(0);
        }
        read_bytes(d, u64::from(e.lba) * SECTOR + off, &mut buf[..n], s)
    }

    /// An identifier matches `name` ignoring case, the `;version` suffix and a bare trailing dot.
    fn same(id: &[u8], name: &[u8]) -> bool {
        let id = id.split(|&c| c == b';').next().unwrap_or(id);
        let id = id.strip_suffix(b".").unwrap_or(id);
        let name = name.strip_suffix(b".").unwrap_or(name);
        id.eq_ignore_ascii_case(name)
    }

    fn find(&self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], dir: &Ent, name: &[u8]) -> Result<Option<Ent>, u32> {
        let mut sec = [0u8; 2048];
        let mut pos = 0u64;
        while pos < u64::from(dir.size) {
            let got = self.read(d, s, dir, pos / SECTOR * SECTOR, &mut sec)?;
            let mut at = 0usize;
            while at < got {
                let len = sec[at] as usize;
                if len == 0 {
                    break; // records do not span sectors; the rest of this one is padding
                }
                let idl = sec[at + 32] as usize;
                let id = &sec[at + 33..at + 33 + idl];
                if Self::same(id, name) {
                    return Ok(Some(Ent { lba: le32(&sec[at + 2..]), size: le32(&sec[at + 10..]), dir: sec[at + 25] & 2 != 0 }));
                }
                at += len;
            }
            pos += SECTOR;
        }
        Ok(None)
    }

    pub fn lookup(&self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], path: &[u8]) -> Result<Ent, u32> {
        let mut cur = self.root;
        for part in path.split(|&c| c == b'\\' || c == b'/').filter(|p| !p.is_empty()) {
            if !cur.dir {
                return Err(ENOTDIR);
            }
            cur = self.find(d, s, &cur, part)?.ok_or(ENOENT)?;
        }
        Ok(cur)
    }
}
