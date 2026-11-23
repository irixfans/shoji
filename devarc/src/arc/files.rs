//! Open files: the console, RAM disk partitions and FAT files on them.
use super::status::*;
use crate::console;
use crate::cpu::Global;
use crate::disk::{self, Part};
use crate::fat::{Ent, Vol};
use crate::{board, mem, tree};

/// repr(u32) keeps Free's tag zero, so the zeroed .bss table starts all free.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    Free,
    ConsoleIn,
    ConsoleOut,
    Partition(Part),
    File(Vol, Ent),
}

#[derive(Clone, Copy)]
struct File {
    kind: Kind,
    pos: u64,
}

const FREE: File = File { kind: Kind::Free, pos: 0 };
const MAX_FILES: usize = 16;
static FILES: Global<[File; MAX_FILES]> = Global::new([FREE; MAX_FILES]);

fn files() -> &'static mut [File; MAX_FILES] {
    FILES.m()
}

/// ARC gives programs console ids 0 (in) and 1 (out) before they run; the NT
/// loaders hard-code them.
pub fn init() {
    files()[0].kind = Kind::ConsoleIn;
    files()[1].kind = Kind::ConsoleOut;
}

fn get(id: u32) -> Result<&'static mut File, u32> {
    match files().get_mut(id as usize) {
        Some(f) if !matches!(f.kind, Kind::Free) => Ok(f),
        _ => Err(EBADF),
    }
}

pub fn open(path: &[u8], mode: u32) -> Result<u32, u32> {
    let kind = if mem::find(path, b"console").is_some() || path.starts_with(b"serial") {
        // Programs get the ids they were pre-opened with, as the Jazz firmware answers.
        return Ok(if mem::find(path, b"key").is_some() || mode == 0 { 0 } else { 1 });
    } else {
        let (dev, used) = tree::resolve(path);
        if dev == 0 || !tree::is_disk(dev) {
            return Err(ENOENT);
        }
        let rest = &path[used..];
        let (n, file) = match mem::find(rest, b"partition(") {
            Some(0) => {
                let close = rest.iter().position(|&c| c == b')').ok_or(EINVAL)?;
                (mem::parse_dec(&rest[10..close]).ok_or(EINVAL)?, &rest[close + 1..])
            }
            _ if rest.is_empty() => (0, rest),
            _ => return Err(ENOENT),
        };
        let part = disk::partition(n).ok_or(ENOENT)?;
        if file.is_empty() {
            Kind::Partition(part)
        } else {
            let vol = Vol::mount(part.start).ok_or(ENOENT)?;
            let ent = vol.lookup(file).ok_or(ENOENT)?;
            Kind::File(vol, ent)
        }
    };
    let slot = files().iter().skip(2).position(|f| matches!(f.kind, Kind::Free)).ok_or(EMFILE)? + 2;
    files()[slot] = File { kind, pos: 0 };
    Ok(slot as u32)
}

pub fn close(id: u32) -> u32 {
    if id < 2 {
        return ESUCCESS; // the console stays open
    }
    match get(id) {
        Ok(f) => {
            f.kind = Kind::Free;
            ESUCCESS
        }
        Err(e) => e,
    }
}

pub fn read_status(id: u32) -> u32 {
    match get(id) {
        Ok(File { kind: Kind::ConsoleIn, .. }) => if board::rx_ready() { ESUCCESS } else { EAGAIN },
        Ok(_) => ESUCCESS,
        Err(e) => e,
    }
}

/// Read up to `buf.len()` bytes at the current position; returns the count.
pub fn read(id: u32, buf: &mut [u8]) -> Result<usize, u32> {
    let f = get(id)?;
    let n = match f.kind {
        Kind::ConsoleIn => {
            buf[0] = board::get_blocking();
            let mut n = 1;
            while n < buf.len() && board::rx_ready() {
                buf[n] = board::get_blocking();
                n += 1;
            }
            return Ok(n);
        }
        Kind::Partition(p) => {
            let n = buf.len().min((p.len as u64).saturating_sub(f.pos) as usize);
            disk::read(p.start + f.pos as u32, &mut buf[..n]);
            n
        }
        Kind::File(vol, ent) => vol.read(&ent, f.pos as u32, buf),
        _ => return Err(EBADF),
    };
    f.pos += n as u64;
    Ok(n)
}

/// A read at an absolute file offset that leaves the position alone (for Load).
pub fn read_at(id: u32, off: u32, buf: &mut [u8]) -> usize {
    let Ok(f) = get(id) else { return 0 };
    match f.kind {
        Kind::File(vol, ent) => vol.read(&ent, off, buf),
        _ => 0,
    }
}

pub fn write(id: u32, buf: &[u8]) -> Result<usize, u32> {
    let f = get(id)?;
    match f.kind {
        Kind::ConsoleOut | Kind::ConsoleIn => {
            buf.iter().for_each(|&b| console::put_arc(b));
            Ok(buf.len())
        }
        Kind::Partition(p) => {
            let n = buf.len().min((p.len as u64).saturating_sub(f.pos) as usize);
            disk::write(p.start + f.pos as u32, &buf[..n]);
            f.pos += n as u64;
            Ok(n)
        }
        _ => Err(EROFS),
    }
}

pub fn seek(id: u32, offset: i64, mode: u32) -> u32 {
    let f = match get(id) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let pos = match mode {
        0 => offset,
        1 => f.pos as i64 + offset,
        _ => return EINVAL,
    };
    let limit = match f.kind {
        Kind::Partition(p) => i64::from(p.len),
        Kind::File(_, e) => i64::from(e.size),
        _ => return EINVAL,
    };
    if pos < 0 || pos > limit {
        return EINVAL;
    }
    f.pos = pos as u64;
    ESUCCESS
}

/// What GetFileInformation reports.
pub struct Info {
    pub start: u64,
    pub end: u64,
    pub cur: u64,
}

pub fn info(id: u32) -> Result<Info, u32> {
    let f = get(id)?;
    match f.kind {
        Kind::Partition(p) => Ok(Info { start: p.start as u64, end: (p.start + p.len) as u64, cur: f.pos }),
        Kind::File(_, e) => Ok(Info { start: 0, end: e.size as u64, cur: f.pos }),
        _ => Err(EINVAL),
    }
}
