//! Sector devices, and the byte-granular reads ARC's `Read` and `Seek` promise on them.
use crate::status::*;

/// A sector-addressed disk or CD. `buf` lengths are whole sectors.
pub trait Disk {
    fn sector_size(&self) -> u32;
    fn sectors(&self) -> u64;
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32>;
    fn write(&mut self, _lba: u64, _buf: &[u8]) -> Result<(), u32> {
        Err(EROFS)
    }
}

pub fn bytes(d: &dyn Disk) -> u64 {
    d.sectors() * u64::from(d.sector_size())
}

/// The largest sector the stage handles (a CD's).
pub const MAX_SECTOR: usize = 2048;

/// Read `out.len()` bytes at byte offset `off`, clamped to the end of the disk; returns the count.
/// The aligned middle goes straight into `out`, the ragged ends through `scratch`.
pub fn read_bytes(d: &mut dyn Disk, off: u64, out: &mut [u8], scratch: &mut [u8; MAX_SECTOR]) -> Result<usize, u32> {
    let ss = u64::from(d.sector_size());
    let end = bytes(d);
    if off >= end || out.is_empty() {
        return Ok(0);
    }
    let n = out.len().min((end - off) as usize);
    let (mut pos, mut done) = (off, 0usize);
    while done < n {
        let in_sec = (pos % ss) as usize;
        let left = n - done;
        if in_sec != 0 || (left as u64) < ss {
            let sec = &mut scratch[..ss as usize];
            d.read(pos / ss, sec)?;
            let take = left.min(ss as usize - in_sec);
            out[done..done + take].copy_from_slice(&sec[in_sec..in_sec + take]);
            done += take;
            pos += take as u64;
        } else {
            let whole = left / ss as usize * ss as usize;
            d.read(pos / ss, &mut out[done..done + whole])?;
            done += whole;
            pos += whole as u64;
        }
    }
    Ok(n)
}

/// Write by read-modify-write of the ragged ends; returns the count (clamped to the disk).
pub fn write_bytes(d: &mut dyn Disk, off: u64, data: &[u8], scratch: &mut [u8; MAX_SECTOR]) -> Result<usize, u32> {
    let ss = u64::from(d.sector_size());
    let end = bytes(d);
    if off >= end || data.is_empty() {
        return Ok(0);
    }
    let n = data.len().min((end - off) as usize);
    let (mut pos, mut done) = (off, 0usize);
    while done < n {
        let in_sec = (pos % ss) as usize;
        let left = n - done;
        if in_sec != 0 || (left as u64) < ss {
            let sec = &mut scratch[..ss as usize];
            d.read(pos / ss, sec)?;
            let take = left.min(ss as usize - in_sec);
            sec[in_sec..in_sec + take].copy_from_slice(&data[done..done + take]);
            d.write(pos / ss, sec)?;
            done += take;
            pos += take as u64;
        } else {
            let whole = left / ss as usize * ss as usize;
            d.write(pos / ss, &data[done..done + whole])?;
            done += whole;
            pos += whole as u64;
        }
    }
    Ok(n)
}

/// A byte range of a disk: a partition, or the whole device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    pub start: u64,
    pub len: u64,
}

/// The most partitions `mbr_partitions` reports: four primaries at most, and logical drives after them.
pub const MAX_PARTITIONS: usize = 8;

fn extended(typ: u8) -> bool {
    matches!(typ, 0x05 | 0x0f | 0x85)
}

/// ARC `partition(n)` on an MBR disk, numbered as NT numbers them: the primary partitions in table order, then the
/// logical drives of the first extended partition in chain order. The extended partition itself is not one. Empty
/// slots are `None`.
pub fn mbr_partitions(d: &mut dyn Disk, scratch: &mut [u8; MAX_SECTOR]) -> Result<[Option<Extent>; MAX_PARTITIONS], u32> {
    let mut out = [None; MAX_PARTITIONS];
    let mut mbr = [0u8; 512];
    if read_bytes(d, 0, &mut mbr, scratch)? != 512 || mbr[510] != 0x55 || mbr[511] != 0xaa {
        return Ok(out);
    }
    let entry = |sec: &[u8; 512], i: usize| {
        let e = &sec[446 + 16 * i..462 + 16 * i];
        (e[4], u64::from(u32::from_le_bytes([e[8], e[9], e[10], e[11]])), u64::from(u32::from_le_bytes([e[12], e[13], e[14], e[15]])))
    };
    let (mut n, mut ext) = (0, None);
    for i in 0..4 {
        let (typ, start, len) = entry(&mbr, i);
        if typ == 0 || len == 0 {
            continue;
        }
        if extended(typ) {
            ext = ext.or(Some(start));
        } else {
            out[n] = Some(Extent { start: start * 512, len: len * 512 });
            n += 1;
        }
    }
    // each extended boot record holds one logical drive (relative to itself) and the link to the next (relative to the
    // extended partition's start)
    let Some(ext) = ext else { return Ok(out) };
    let mut ebr = ext;
    while n < MAX_PARTITIONS {
        let mut sec = [0u8; 512];
        if read_bytes(d, ebr * 512, &mut sec, scratch)? != 512 || sec[510] != 0x55 || sec[511] != 0xaa {
            break;
        }
        let (typ, start, len) = entry(&sec, 0);
        if typ != 0 && len != 0 {
            out[n] = Some(Extent { start: (ebr + start) * 512, len: len * 512 });
            n += 1;
        }
        let (typ, next, _) = entry(&sec, 1);
        if !extended(typ) || next == 0 {
            break;
        }
        ebr = ext + next;
    }
    Ok(out)
}
