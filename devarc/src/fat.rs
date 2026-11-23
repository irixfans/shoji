//! A read-only FAT12/16 reader, enough to load the boot loader by path.
use crate::disk;

#[derive(Clone, Copy)]
pub struct Vol {
    base: u32,
    bps: u32,
    spc: u32,
    fat_off: u32,
    root_off: u32,
    root_ents: u32,
    data_off: u32,
    fat16: bool,
}

#[derive(Clone, Copy)]
pub struct Ent {
    pub first: u32, // 0 for the root directory
    pub size: u32,
    pub dir: bool,
}

fn le16(b: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([b[0], b[1]]))
}
fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl Vol {
    pub fn mount(base: u32) -> Option<Vol> {
        let mut b = [0u8; 512];
        disk::read(base, &mut b);
        let bps = le16(&b[11..]);
        let spc = u32::from(b[13]);
        let (res, nfat, root_ents) = (le16(&b[14..]), u32::from(b[16]), le16(&b[17..]));
        let total = if le16(&b[19..]) != 0 { le16(&b[19..]) } else { le32(&b[32..]) };
        let fatsz = le16(&b[22..]);
        if bps != 512 || spc == 0 || fatsz == 0 || nfat == 0 {
            return None; // not FAT12/16
        }
        let root_secs = (root_ents * 32).div_ceil(bps);
        let data_secs = total - res - nfat * fatsz - root_secs;
        let clusters = data_secs / spc;
        Some(Vol {
            base,
            bps,
            spc,
            fat_off: res * bps,
            root_off: (res + nfat * fatsz) * bps,
            root_ents,
            data_off: (res + nfat * fatsz + root_secs) * bps,
            fat16: clusters >= 4085,
        })
    }

    fn next(&self, c: u32) -> u32 {
        let mut b = [0u8; 2];
        if self.fat16 {
            disk::read(self.base + self.fat_off + c * 2, &mut b);
            le16(&b)
        } else {
            disk::read(self.base + self.fat_off + c + c / 2, &mut b);
            let v = le16(&b);
            if c & 1 != 0 { v >> 4 } else { v & 0xfff }
        }
    }

    fn is_end(&self, c: u32) -> bool {
        c < 2 || c >= if self.fat16 { 0xfff8 } else { 0xff8 }
    }

    pub fn root(&self) -> Ent {
        Ent { first: 0, size: self.root_ents * 32, dir: true }
    }

    /// Read from a file or directory at byte offset `off`; returns bytes read.
    pub fn read(&self, e: &Ent, off: u32, buf: &mut [u8]) -> usize {
        let len = if e.dir && e.first != 0 { u32::MAX } else { e.size };
        let n = buf.len().min(len.saturating_sub(off) as usize);
        if e.first == 0 && e.dir {
            disk::read(self.base + self.root_off + off, &mut buf[..n]);
            return n;
        }
        let csz = self.spc * self.bps;
        let mut c = e.first;
        for _ in 0..off / csz {
            if self.is_end(c) {
                return 0;
            }
            c = self.next(c);
        }
        let mut done = 0;
        let mut o = off % csz;
        while done < n && !self.is_end(c) {
            let take = (n - done).min((csz - o) as usize);
            disk::read(self.base + self.data_off + (c - 2) * csz + o, &mut buf[done..done + take]);
            done += take;
            o = 0;
            c = self.next(c);
        }
        done
    }

    fn find(&self, dir: &Ent, name: &[u8; 11]) -> Option<Ent> {
        let mut off = 0;
        loop {
            let mut d = [0u8; 32];
            if self.read(dir, off, &mut d) != 32 || d[0] == 0 {
                return None;
            }
            off += 32;
            if d[0] == 0xe5 || d[11] == 0x0f || d[11] & 0x08 != 0 {
                continue; // deleted, long-name part, volume label
            }
            if d[..11].eq_ignore_ascii_case(name) {
                return Some(Ent {
                    first: le16(&d[26..]) | (le16(&d[20..]) << 16),
                    size: le32(&d[28..]),
                    dir: d[11] & 0x10 != 0,
                });
            }
        }
    }

    /// Resolve `\dir\dir\name` (8.3 names).
    pub fn lookup(&self, path: &[u8]) -> Option<Ent> {
        let mut cur = self.root();
        for part in path.split(|&c| c == b'\\' || c == b'/').filter(|p| !p.is_empty()) {
            let mut n = [b' '; 11];
            let (stem, ext) = match part.iter().rposition(|&c| c == b'.') {
                Some(i) if i > 0 => (&part[..i], &part[i + 1..]),
                _ => (part, &part[..0]),
            };
            if stem.len() > 8 || ext.len() > 3 {
                return None;
            }
            n[..stem.len()].copy_from_slice(stem);
            n[8..8 + ext.len()].copy_from_slice(ext);
            if !cur.dir {
                return None;
            }
            cur = self.find(&cur, &n)?;
        }
        Some(cur)
    }
}
