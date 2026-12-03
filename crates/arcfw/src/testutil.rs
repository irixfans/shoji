//! In-memory disks, FAT and ISO builders and a fake machine, for the tests.
use crate::devsvc::RamMap;
use crate::disk::Disk;
use crate::stage::{Platform, Time};
use std::collections::VecDeque;
use std::vec::Vec;

pub struct MemDisk {
    pub ss: u32,
    pub data: Vec<u8>,
    pub reads: usize,
}

impl Disk for MemDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }
    fn sectors(&self) -> u64 {
        self.data.len() as u64 / u64::from(self.ss)
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        assert_eq!(buf.len() % self.ss as usize, 0, "reads are whole sectors");
        let at = (lba * u64::from(self.ss)) as usize;
        buf.copy_from_slice(self.data.get(at..at + buf.len()).ok_or(8u32)?);
        self.reads += 1;
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let at = (lba * u64::from(self.ss)) as usize;
        self.data.get_mut(at..at + buf.len()).ok_or(8u32)?.copy_from_slice(buf);
        Ok(())
    }
}

/// A FAT volume with `clusters` data clusters of `spc` sectors. Each `(path, contents)` becomes a
/// file, with its directories made on the way. With `scatter` the clusters of a file are not
/// consecutive.
pub fn mkfat(bits: u32, clusters: u32, spc: u32, scatter: bool, files: &[(&str, &[u8])]) -> Vec<u8> {
    let (res, root_ents) = if bits == 32 { (32u32, 0u32) } else { (1, 512) };
    let entries = clusters + 2;
    let fatsz = (entries * bits).div_ceil(8).div_ceil(512);
    let root_secs = (root_ents * 32).div_ceil(512);
    let total = res + 2 * fatsz + root_secs + clusters * spc;
    let mut v = std::vec![0u8; total as usize * 512];
    v[11..13].copy_from_slice(&512u16.to_le_bytes());
    v[13] = spc as u8;
    v[14..16].copy_from_slice(&(res as u16).to_le_bytes());
    v[16] = 2;
    v[17..19].copy_from_slice(&(root_ents as u16).to_le_bytes());
    if total < 65536 {
        v[19..21].copy_from_slice(&(total as u16).to_le_bytes());
    } else {
        v[32..36].copy_from_slice(&total.to_le_bytes());
    }
    if bits == 32 {
        v[36..40].copy_from_slice(&fatsz.to_le_bytes());
        v[44..48].copy_from_slice(&2u32.to_le_bytes());
    } else {
        v[22..24].copy_from_slice(&(fatsz as u16).to_le_bytes());
    }
    v[510] = 0x55;
    v[511] = 0xaa;
    let fat_at = (res * 512) as usize;
    let data_at = ((res + 2 * fatsz + root_secs) * 512) as usize;
    let csz = (spc * 512) as usize;
    let mut free: Vec<u32> = (2..2 + clusters).collect();
    if scatter {
        // take every other cluster first, so chains are not runs
        let (a, b): (Vec<_>, Vec<_>) = free.iter().partition(|&&c| c % 2 == 0);
        free = a.into_iter().chain(b).collect();
    }
    let mut free = free.into_iter();
    let set_fat = |v: &mut Vec<u8>, c: u32, val: u32| match bits {
        12 => {
            let at = fat_at + (c + c / 2) as usize;
            let old = u16::from_le_bytes([v[at], v[at + 1]]);
            let new = if c & 1 != 0 { (old & 0xf) | (val as u16) << 4 } else { (old & 0xf000) | val as u16 };
            v[at..at + 2].copy_from_slice(&new.to_le_bytes());
        }
        16 => v[fat_at + 2 * c as usize..][..2].copy_from_slice(&(val as u16).to_le_bytes()),
        _ => v[fat_at + 4 * c as usize..][..4].copy_from_slice(&val.to_le_bytes()),
    };
    let eoc = match bits {
        12 => 0xfff,
        16 => 0xffff,
        _ => 0x0fff_ffff,
    };
    // directories: path prefix -> (first cluster, entries used)
    let mut dirs: Vec<(Vec<u8>, u32, usize)> = Vec::new();
    if bits == 32 {
        dirs.push((Vec::new(), 2, 0));
        free.next(); // cluster 2 is the root
        set_fat(&mut v, 2, eoc);
    } else {
        dirs.push((Vec::new(), 0, 0));
    }
    fn name83(part: &str) -> [u8; 11] {
        let mut n = [b' '; 11];
        let (stem, ext) = part.rsplit_once('.').unwrap_or((part, ""));
        n[..stem.len()].copy_from_slice(stem.to_ascii_uppercase().as_bytes());
        n[8..8 + ext.len()].copy_from_slice(ext.to_ascii_uppercase().as_bytes());
        n
    }
    let add = |v: &mut Vec<u8>, dirs: &mut Vec<(Vec<u8>, u32, usize)>, dir: usize, name: [u8; 11], attr: u8, first: u32, size: u32| {
        let (_, c, used) = &mut dirs[dir];
        let at = if *c == 0 { (res + 2 * fatsz) as usize * 512 + *used * 32 } else { data_at + (*c as usize - 2) * csz + *used * 32 };
        v[at..at + 11].copy_from_slice(&name);
        v[at + 11] = attr;
        v[at + 20..at + 22].copy_from_slice(&((first >> 16) as u16).to_le_bytes());
        v[at + 26..at + 28].copy_from_slice(&(first as u16).to_le_bytes());
        v[at + 28..at + 32].copy_from_slice(&size.to_le_bytes());
        *used += 1;
    };
    for (path, data) in files {
        let parts: Vec<&str> = path.trim_start_matches('\\').split('\\').collect();
        let mut dir = 0;
        let mut prefix = Vec::new();
        for d in &parts[..parts.len() - 1] {
            prefix.extend_from_slice(d.as_bytes());
            prefix.push(b'\\');
            dir = match dirs.iter().position(|(p, _, _)| *p == prefix) {
                Some(i) => i,
                None => {
                    let c = free.next().unwrap();
                    set_fat(&mut v, c, eoc);
                    add(&mut v, &mut dirs, dir, name83(d), 0x10, c, 0);
                    dirs.push((prefix.clone(), c, 0));
                    dirs.len() - 1
                }
            };
        }
        let n = data.len().div_ceil(csz).max(1);
        let cl: Vec<u32> = (0..n).map(|_| free.next().unwrap()).collect();
        for (i, &c) in cl.iter().enumerate() {
            let at = data_at + (c as usize - 2) * csz;
            let part = &data[(i * csz).min(data.len())..((i + 1) * csz).min(data.len())];
            v[at..at + part.len()].copy_from_slice(part);
            set_fat(&mut v, c, cl.get(i + 1).copied().unwrap_or(eoc));
        }
        add(&mut v, &mut dirs, dir, name83(parts[parts.len() - 1]), 0x20, cl[0], data.len() as u32);
    }
    v
}

/// An MBR disk with one partition per volume, each starting on a 64-sector boundary.
pub fn mkdisk(vols: &[&[u8]]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut at = 64u32;
    for v in vols {
        starts.push((at, (v.len() / 512) as u32));
        at += (v.len() / 512) as u32;
        at = at.div_ceil(64) * 64;
    }
    let mut d = std::vec![0u8; at as usize * 512];
    for (i, (s, n)) in starts.iter().enumerate() {
        d[446 + 16 * i + 4] = 6;
        d[446 + 16 * i + 8..][..4].copy_from_slice(&s.to_le_bytes());
        d[446 + 16 * i + 12..][..4].copy_from_slice(&n.to_le_bytes());
        d[*s as usize * 512..][..vols[i].len()].copy_from_slice(vols[i]);
    }
    d[510] = 0x55;
    d[511] = 0xaa;
    d
}

/// An MBR disk as `arcinst` leaves one: a primary partition, then an extended partition whose logical drives sit behind a chain
/// of extended boot records (each drive 64 sectors after its record, the next record after the drive).
pub fn mkdisk_ext(primary: &[u8], logicals: &[&[u8]]) -> Vec<u8> {
    let sectors = |v: &[u8]| (v.len() / 512) as u32;
    let ext = (64 + sectors(primary)).div_ceil(64) * 64;
    let mut at = ext;
    let mut recs = Vec::new();
    for v in logicals {
        recs.push((at, 64 + sectors(v)));
        at = (at + 64 + sectors(v)).div_ceil(64) * 64;
    }
    let mut d = std::vec![0u8; at as usize * 512];
    let put = |d: &mut Vec<u8>, sec: u32, i: usize, typ: u8, start: u32, n: u32| {
        let o = sec as usize * 512 + 446 + 16 * i;
        d[o + 4] = typ;
        d[o + 8..][..4].copy_from_slice(&start.to_le_bytes());
        d[o + 12..][..4].copy_from_slice(&n.to_le_bytes());
        d[sec as usize * 512 + 510] = 0x55;
        d[sec as usize * 512 + 511] = 0xaa;
    };
    put(&mut d, 0, 0, 6, 64, sectors(primary));
    d[64 * 512..][..primary.len()].copy_from_slice(primary);
    put(&mut d, 0, 1, 5, ext, at - ext);
    for (k, ((rec, _), v)) in recs.iter().zip(logicals).enumerate() {
        put(&mut d, *rec, 0, 6, 64, sectors(v));
        d[(*rec as usize + 64) * 512..][..v.len()].copy_from_slice(v);
        if let Some((next, _)) = recs.get(k + 1) {
            put(&mut d, *rec, 1, 5, next - ext, 0);
        }
    }
    d
}

/// A level-1 ISO 9660 image with the given files, each under its directories.
pub fn mkiso(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut v = std::vec![0u8; 40 * 2048];
    let rec = |id: &[u8], lba: u32, size: u32, dir: bool| {
        let mut r = std::vec![0u8; 33 + id.len() + (id.len() + 1) % 2];
        r[0] = r.len() as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[25] = if dir { 2 } else { 0 };
        r[32] = id.len() as u8;
        r[33..33 + id.len()].copy_from_slice(id);
        r
    };
    // layout: sector 17 root, 18 MIPS dir, files from 20
    let mut next = 20u32;
    let mut root = Vec::new();
    let mut sub = Vec::new();
    for (path, data) in files {
        let (dir, name) = path.trim_start_matches('\\').split_once('\\').unwrap();
        let lba = next;
        next += data.len().div_ceil(2048).max(1) as u32;
        v[lba as usize * 2048..][..data.len()].copy_from_slice(data);
        let id = std::format!("{}.;1", name.to_ascii_uppercase());
        sub.extend(rec(id.as_bytes(), lba, data.len() as u32, false));
        let _ = dir;
    }
    root.extend(rec(b"MIPS", 18, 2048, true));
    v[17 * 2048..][..root.len()].copy_from_slice(&root);
    v[18 * 2048..][..sub.len()].copy_from_slice(&sub);
    let p = 16 * 2048;
    v[p] = 1;
    v[p + 1..p + 6].copy_from_slice(b"CD001");
    let r = rec(&[0], 17, 2048, true);
    v[p + 156..p + 156 + r.len()].copy_from_slice(&r);
    v
}

pub struct Fake {
    pub disks: Vec<MemDisk>,
    pub out: Vec<u8>,
    pub input: VecDeque<u8>,
    pub ms: u64,
    pub ram: &'static mut [u8],
}

impl Fake {
    pub fn new(disks: Vec<MemDisk>) -> Fake {
        Fake { disks, out: Vec::new(), input: VecDeque::new(), ms: 0, ram: std::vec![0u8; 8 << 20].leak() }
    }
}

impl Platform for Fake {
    fn put(&mut self, b: u8) {
        self.out.push(b);
    }
    fn get(&mut self) -> Option<u8> {
        self.input.pop_front()
    }
    fn millis(&mut self) -> u64 {
        self.ms += 5;
        self.ms
    }
    fn ndisks(&self) -> usize {
        self.disks.len()
    }
    fn disk(&mut self, i: usize) -> &mut dyn Disk {
        &mut self.disks[i]
    }
    fn ram_map(&mut self) -> RamMap {
        RamMap { ram_pages: (self.ram.len() >> 12) as u32, extra_first: 0, extra_pages: 0 }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        let (a, n) = (phys as usize, len as usize);
        (a + n <= self.ram.len()).then(|| unsafe { core::slice::from_raw_parts_mut(self.ram.as_mut_ptr().add(a), n) })
    }
    fn rtc(&mut self) -> Option<Time> {
        Some(Time { year: 2026, month: 11, day: 24, hour: 1, minute: 2, second: 3 })
    }
}
