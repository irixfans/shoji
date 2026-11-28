//! Milestone 2's proof that the file layer works: read the same files through the PROM and through ntarc's readers,
//! print size and CRC-32 for each, and spot-check unaligned reads and the PROM's status codes. `boot-check` computes
//! the same numbers on the host and compares them with the lines this prints.
use core::fmt::Write;

use crate::arc;
use crate::file::{crc_of, Crc, FatFs, IsoFs, PromFile};
use crate::log::Log;

const CD: &[u8] = b"scsi(0)cdrom(1)fdisk(0)\0";
const ISO_PATH: &str = "\\i386\\m2iso.bin";
const DATA: &str = "m2test.bin";
/// Unaligned offsets and counts, for both sector sizes.
const OFF: u64 = 1001;
const LEN: usize = 3333;

fn crc(b: &[u8]) -> u32 {
    let mut c = Crc::new();
    c.update(b);
    c.finish()
}

/// `parts` joined and NUL-terminated in `buf`; the string without the NUL.
fn join<'a>(buf: &'a mut [u8; 160], parts: &[&str]) -> &'a [u8] {
    let mut n = 0;
    for p in parts {
        buf[n..n + p.len()].copy_from_slice(p.as_bytes());
        n += p.len();
    }
    buf[n] = 0;
    &buf[..=n]
}

fn text(nul_terminated: &[u8]) -> &str {
    core::str::from_utf8(&nul_terminated[..nul_terminated.len() - 1]).unwrap_or("?")
}

/// `loader` is the loader's own ARC path (argv[0]); the data file is expected beside it. True if everything matched.
pub fn run(out: &mut Log, loader: &str) -> bool {
    let mut ok = true;
    let (Some(dev_end), Some(dir_end)) = (loader.find('\\'), loader.rfind('\\')) else {
        let _ = write!(out, "m2 argv[0] has no path\r\n");
        return false;
    };
    let (mut b1, mut b2, mut b3) = ([0u8; 160], [0u8; 160], [0u8; 160]);
    let dev = join(&mut b1, &[&loader[..dev_end]]);
    let prom_path = join(&mut b2, &[&loader[..=dir_end], DATA]);
    let fat_path = join(&mut b3, &[&loader[dev_end..=dir_end], DATA]);
    let fat_path = &fat_path[..fat_path.len() - 1];

    let mut prom = match PromFile::open(prom_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = write!(out, "m2 prom open failed, status {e}\r\n");
            return false;
        }
    };
    let mut fat = match FatFs::mount(dev) {
        Ok(f) => f,
        Err(e) => {
            let _ = write!(out, "m2 fat mount failed, status {e}\r\n");
            return false;
        }
    };
    let Ok(mut ff) = fat.open(fat_path) else {
        let _ = write!(out, "m2 fat open failed\r\n");
        return false;
    };
    let mut iso = match IsoFs::mount(CD) {
        Ok(f) => f,
        Err(e) => {
            let _ = write!(out, "m2 iso mount failed, status {e}\r\n");
            return false;
        }
    };
    let Ok(imf) = iso.open(ISO_PATH.as_bytes()) else {
        let _ = write!(out, "m2 iso open failed\r\n");
        return false;
    };

    let c_prom = crc_of(prom.size, |o, b| match prom.read_at(o, b) {
        (arc::ESUCCESS, n) => Ok(n),
        (e, _) => Err(e),
    });
    let c_fat = crc_of(ff.size, |o, b| fat.read_at(&mut ff, o, b));
    let c_iso = crc_of(imf.size, |o, b| iso.read_at(&imf, o, b));
    let _ = write!(out, "m2 prom {} {:08x} {}\r\n", prom.size, c_prom.unwrap_or(0), text(prom_path));
    let _ = write!(out, "m2 fat {} {:08x} {}\r\n", ff.size, c_fat.unwrap_or(0), text(prom_path));
    let _ = write!(out, "m2 iso {} {:08x} {}{}\r\n", imf.size, c_iso.unwrap_or(0), text(CD), ISO_PATH);
    ok &= c_prom.is_ok() && c_prom == c_fat && prom.size == ff.size && c_iso.is_ok();

    // the same unaligned range three ways; the count and status are what the PROM returned
    let mut a = [0u8; LEN];
    let (st, n) = prom.read_at(OFF, &mut a);
    let _ = write!(out, "m2 spot prom {OFF} {LEN} {st} {n} {:08x}\r\n", crc(&a[..n]));
    let mut b = [0u8; LEN];
    let r = fat.read_at(&mut ff, OFF, &mut b);
    let _ = write!(out, "m2 spot fat {OFF} {LEN} {} {} {:08x}\r\n", r.err().unwrap_or(0), r.unwrap_or(0), crc(&b[..r.unwrap_or(0)]));
    ok &= st == arc::ESUCCESS && n == LEN && r == Ok(LEN) && a == b;
    let r = iso.read_at(&imf, OFF, &mut b);
    let _ = write!(out, "m2 spot iso {OFF} {LEN} {} {} {:08x}\r\n", r.err().unwrap_or(0), r.unwrap_or(0), crc(&b[..r.unwrap_or(0)]));
    ok &= r == Ok(LEN);

    // a read that runs past the end of a file: short count, status 0
    let (st, n) = prom.read_at(prom.size - 100, &mut a[..300]);
    let _ = write!(out, "m2 spot eof {} 300 {st} {n} {:08x}\r\n", prom.size - 100, crc(&a[..n]));
    ok &= st == arc::ESUCCESS && n == 100;

    // raw device handles: any offset and count; a read that runs past the end is status 17, count 0
    for (tag, fid, off, len, size) in [("raw", fat.fid(), OFF, 77, fat.bytes()), ("cd", iso.fid(), 20 * 2048 + 5, 3001, iso.bytes())] {
        arc::seek(fid, off);
        let (st, n) = arc::read(fid, &mut a[..len]);
        let _ = write!(out, "m2 spot {tag} {off} {len} {st} {n} {:08x}\r\n", crc(&a[..n]));
        ok &= st == arc::ESUCCESS && n == len;
        arc::seek(fid, size - 100);
        let (st, n) = arc::read(fid, &mut a[..300]);
        let _ = write!(out, "m2 spot {tag}-end {} 300 {st} {n}\r\n", size - 100);
        ok &= st == arc::PAST_END && n == 0;
    }

    // a missing file, and a read-write open of a FAT file (the status is printed, not judged: it differed between disks)
    let mut b4 = [0u8; 160];
    let missing = join(&mut b4, &[&loader[..=dir_end], "nosuch.bin"]);
    let e_missing = arc::open(missing, 0).err().unwrap_or(0);
    let e_rw = match arc::open(prom_path, 2) {
        Ok(f) => {
            arc::close(f);
            0
        }
        Err(e) => e,
    };
    let _ = write!(out, "m2 status missing {e_missing} rw {e_rw}\r\n");
    ok &= e_missing == ntarc::status::ENOENT;

    let _ = write!(out, "m2 result {}\r\n", if ok { "ok" } else { "FAIL" });
    ok
}
