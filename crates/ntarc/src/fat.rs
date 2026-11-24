//! A read-only FAT12, FAT16 and FAT32 reader over a byte range of a disk, enough to open
//! `\os\winnt40\osloader.exe` and everything the loader then reads. Short names only: NT's own
//! files are 8.3, and long-name entries are skipped.
use crate::disk::{read_bytes, Disk, MAX_SECTOR};
use crate::status::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    F12,
    F16,
    F32,
}

pub struct Vol {
    base: u64,
    csz: u32,
    fat_off: u64,
    root_off: u64,
    root_ents: u32,
    root_cluster: u32,
    data_off: u64,
    kind: Kind,
    /// One 512-byte window of the FAT, so a chain walk does not read a sector per link.
    win_off: u64,
    win: [u8; 512],
}

#[derive(Clone, Copy, Debug)]
pub struct Ent {
    /// 0 for the FAT12/16 root directory.
    pub first: u32,
    pub size: u32,
    pub dir: bool,
    /// The cluster at chain index `hint.0`, kept so a sequential reader does not re-walk the chain.
    hint: (u32, u32),
}

fn le16(b: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([b[0], b[1]]))
}
fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl Vol {
    /// The all-zero volume, for static storage.
    pub const EMPTY: Vol = Vol { base: 0, csz: 0, fat_off: 0, root_off: 0, root_ents: 0, root_cluster: 0, data_off: 0, kind: Kind::F12, win_off: 0, win: [0; 512] };

    /// Mount the volume at byte offset `base`; `ENODEV` if it is not FAT with 512-byte sectors.
    pub fn mount(d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], base: u64) -> Result<Vol, u32> {
        let mut b = [0u8; 512];
        if read_bytes(d, base, &mut b, s)? != 512 || b[510] != 0x55 || b[511] != 0xaa {
            return Err(ENODEV);
        }
        let bps = le16(&b[11..]);
        let spc = u32::from(b[13]);
        let (res, nfat, root_ents) = (le16(&b[14..]), u32::from(b[16]), le16(&b[17..]));
        let total = if le16(&b[19..]) != 0 { le16(&b[19..]) } else { le32(&b[32..]) };
        let fatsz = if le16(&b[22..]) != 0 { le16(&b[22..]) } else { le32(&b[36..]) };
        if bps != 512 || !spc.is_power_of_two() || fatsz == 0 || nfat == 0 || total == 0 {
            return Err(ENODEV);
        }
        let root_secs = (root_ents * 32).div_ceil(bps);
        let meta = res + nfat * fatsz + root_secs;
        if total <= meta {
            return Err(ENODEV);
        }
        let clusters = (total - meta) / spc;
        let kind = if clusters < 4085 {
            Kind::F12
        } else if clusters < 65525 {
            Kind::F16
        } else {
            Kind::F32
        };
        let sec = u64::from(bps);
        Ok(Vol {
            base,
            csz: spc * bps,
            fat_off: u64::from(res) * sec,
            root_off: u64::from(res + nfat * fatsz) * sec,
            root_ents,
            root_cluster: if kind == Kind::F32 { le32(&b[44..]) } else { 0 },
            data_off: u64::from(meta) * sec,
            kind,
            win_off: u64::MAX,
            win: [0; 512],
        })
    }

    pub fn base(&self) -> u64 {
        self.base
    }

    fn fat_byte(&mut self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], at: u64) -> Result<u8, u32> {
        let w = at & !511;
        if self.win_off != w {
            let mut buf = [0u8; 512];
            if read_bytes(d, self.base + self.fat_off + w, &mut buf, s)? != 512 {
                return Err(EIO);
            }
            self.win = buf;
            self.win_off = w;
        }
        Ok(self.win[(at & 511) as usize])
    }

    fn next(&mut self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], c: u32) -> Result<u32, u32> {
        match self.kind {
            Kind::F16 => {
                let at = u64::from(c) * 2;
                Ok(u32::from(self.fat_byte(d, s, at)?) | u32::from(self.fat_byte(d, s, at + 1)?) << 8)
            }
            Kind::F32 => {
                let at = u64::from(c) * 4;
                let mut v = 0u32;
                for i in 0..4 {
                    v |= u32::from(self.fat_byte(d, s, at + i)?) << (8 * i);
                }
                Ok(v & 0x0fff_ffff)
            }
            Kind::F12 => {
                let at = u64::from(c) + u64::from(c) / 2;
                let v = u32::from(self.fat_byte(d, s, at)?) | u32::from(self.fat_byte(d, s, at + 1)?) << 8;
                Ok(if c & 1 != 0 { v >> 4 } else { v & 0xfff })
            }
        }
    }

    fn is_end(&self, c: u32) -> bool {
        c < 2
            || c >= match self.kind {
                Kind::F12 => 0xff7,
                Kind::F16 => 0xfff7,
                Kind::F32 => 0x0fff_fff7,
            }
    }

    pub fn root(&self) -> Ent {
        match self.kind {
            Kind::F32 => Ent { first: self.root_cluster, size: u32::MAX, dir: true, hint: (0, self.root_cluster) },
            _ => Ent { first: 0, size: self.root_ents * 32, dir: true, hint: (0, 0) },
        }
    }

    /// Read from a file or directory at byte offset `off`; returns the count, short at the end.
    pub fn read(&mut self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], e: &mut Ent, off: u64, buf: &mut [u8]) -> Result<usize, u32> {
        let len = if e.size == u32::MAX { u64::MAX } else { u64::from(e.size) };
        let n = buf.len().min(len.saturating_sub(off).min(usize::MAX as u64) as usize);
        if n == 0 {
            return Ok(0);
        }
        if e.first == 0 && e.dir {
            return read_bytes(d, self.base + self.root_off + off, &mut buf[..n], s);
        }
        let csz = u64::from(self.csz);
        let want = (off / csz) as u32;
        let (mut idx, mut c) = if e.hint.0 <= want && e.hint.1 != 0 { e.hint } else { (0, e.first) };
        while idx < want {
            if self.is_end(c) {
                return Ok(0);
            }
            c = self.next(d, s, c)?;
            idx += 1;
        }
        let (mut done, mut o) = (0usize, off % csz);
        while done < n && !self.is_end(c) {
            // extend over clusters that follow each other on disk, so one read serves the run
            let (first_c, first_idx) = (c, idx);
            let (mut last, mut run) = (c, 1u64);
            let succ = loop {
                if done as u64 + run * csz - o >= n as u64 {
                    break None;
                }
                let nx = self.next(d, s, last)?;
                if self.is_end(nx) || nx != last + 1 {
                    break Some(nx);
                }
                last = nx;
                run += 1;
            };
            let take = ((run * csz - o) as usize).min(n - done);
            let at = self.base + self.data_off + u64::from(first_c - 2) * csz + o;
            if read_bytes(d, at, &mut buf[done..done + take], s)? != take {
                return Err(EIO);
            }
            done += take;
            o = 0;
            idx = first_idx + run as u32;
            match succ {
                Some(nx) => c = nx,
                None => {
                    e.hint = (idx - 1, last);
                    break;
                }
            }
        }
        Ok(done)
    }

    fn find(&mut self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], dir: &mut Ent, name: &[u8; 11]) -> Result<Option<Ent>, u32> {
        let mut off = 0u64;
        loop {
            let mut r = [0u8; 32];
            if self.read(d, s, dir, off, &mut r)? != 32 || r[0] == 0 {
                return Ok(None);
            }
            off += 32;
            if r[0] == 0xe5 || r[11] == 0x0f || r[11] & 0x08 != 0 {
                continue; // deleted, long-name part, volume label
            }
            if r[..11].eq_ignore_ascii_case(name) {
                let hi = if self.kind == Kind::F32 { le16(&r[20..]) << 16 } else { 0 };
                let first = le16(&r[26..]) | hi;
                let dir = r[11] & 0x10 != 0;
                // a directory's size field is zero: its length is its chain
                return Ok(Some(Ent { first, size: if dir { u32::MAX } else { le32(&r[28..]) }, dir, hint: (0, first) }));
            }
        }
    }

    /// Resolve `\dir\dir\name`.
    pub fn lookup(&mut self, d: &mut dyn Disk, s: &mut [u8; MAX_SECTOR], path: &[u8]) -> Result<Ent, u32> {
        let mut cur = self.root();
        for part in path.split(|&c| c == b'\\' || c == b'/').filter(|p| !p.is_empty()) {
            let mut n = [b' '; 11];
            let (stem, ext) = match part.iter().rposition(|&c| c == b'.') {
                Some(i) if i > 0 => (&part[..i], &part[i + 1..]),
                _ => (part, &part[..0]),
            };
            if stem.len() > 8 || ext.len() > 3 {
                return Err(ENOENT);
            }
            n[..stem.len()].copy_from_slice(stem);
            n[8..8 + ext.len()].copy_from_slice(ext);
            if !cur.dir {
                return Err(ENOTDIR);
            }
            cur = self.find(d, s, &mut cur, &n)?.ok_or(ENOENT)?;
        }
        Ok(cur)
    }
}
