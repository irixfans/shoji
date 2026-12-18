//! What the shim asks the stock PROM's ARCS for: the console, files on the boot device, the
//! environment. A board supplies the call convention (`Arcs`); the staging logic is here.

pub const STDOUT: u32 = 1;

/// The PROM's ARCS as the shim uses it. `path` is NUL-terminated.
pub trait Arcs {
    fn write(&mut self, file: u32, s: &[u8]);
    fn open(&mut self, path: &[u8]) -> Result<u32, u32>;
    /// Opens an existing file for reading and writing (the volume header rewrites a file, never extends it).
    fn open_rw(&mut self, path: &[u8]) -> Result<u32, u32>;
    /// Reads at most `n` bytes to `dst`; returns the count, 0 at the end.
    fn read(&mut self, file: u32, dst: *mut u8, n: u32) -> Result<u32, u32>;
    fn close(&mut self, file: u32);
    /// The value of an environment variable; NUL-terminated in the PROM's memory.
    fn getenv(&mut self, name: &[u8]) -> Option<&'static [u8]>;
}

pub fn print<A: Arcs>(a: &mut A, s: &[u8]) {
    a.write(STDOUT, s);
}

pub fn print_hex<A: Arcs>(a: &mut A, mut v: u32) {
    let mut b = [0u8; 8];
    for d in b.iter_mut().rev() {
        *d = b"0123456789abcdef"[(v & 15) as usize];
        v >>= 4;
    }
    a.write(STDOUT, &b);
}

/// The device part of the program's own path (`dksc(0,1,8)` of `dksc(0,1,8)stub`) plus `name`,
/// NUL-terminated, in `buf`; returns the length including the NUL. With no argv[0] the name stands alone.
pub fn sibling_path(argv0: &[u8], name: &[u8], buf: &mut [u8; 64]) -> usize {
    let dev = argv0.iter().take(48).take_while(|c| **c != 0).enumerate().filter(|(_, c)| **c == b')').map(|(i, _)| i + 1).last().unwrap_or(0);
    buf[..dev].copy_from_slice(&argv0[..dev]);
    buf[dev..dev + name.len()].copy_from_slice(name);
    buf[dev + name.len()] = 0;
    dev + name.len() + 1
}

/// Reads the whole file at `path` to `dst` in `chunk`-byte reads (the PROM's SCSI path takes no
/// more at once); returns its length.
///
/// # Safety
/// `dst` must be writable for the file's length.
pub unsafe fn load<A: Arcs>(a: &mut A, path: &[u8], dst: *mut u8, chunk: u32) -> Option<u32> {
    let id = a.open(path).ok()?;
    let mut total = 0u32;
    let ok = loop {
        match a.read(id, unsafe { dst.add(total as usize) }, chunk) {
            Err(_) => break false,
            Ok(0) => break true,
            Ok(n) => total += n,
        }
    };
    a.close(id);
    ok.then_some(total)
}

/// Reads the file at `path` into `dst` in `chunk`-byte reads and returns its length; a file longer than `dst`, a failed
/// open or a failed read is `None`, with nothing written past `dst`.
pub fn load_into<A: Arcs>(a: &mut A, path: &[u8], dst: &mut [u8], chunk: u32) -> Option<u32> {
    let id = a.open(path).ok()?;
    let mut total = 0usize;
    let ok = loop {
        let room = dst.len() - total;
        // at the end of `dst` one more byte is asked for, so a longer file is told from one that ends there
        let mut probe = 0u8;
        let (to, want) = if room == 0 { (&raw mut probe, 1) } else { (unsafe { dst.as_mut_ptr().add(total) }, room.min(chunk as usize) as u32) };
        match a.read(id, to, want) {
            Err(_) => break false,
            Ok(0) => break true,
            Ok(_) if room == 0 => break false,
            Ok(n) => total += n as usize,
        }
    };
    a.close(id);
    ok.then_some(total as u32)
}

/// A decimal environment variable such as `scsihostid`; 0 when unset or not a number.
pub fn env_number<A: Arcs>(a: &mut A, name: &[u8]) -> u32 {
    let Some(v) = a.getenv(name) else { return 0 };
    v.iter().take_while(|c| c.is_ascii_digit()).fold(0u32, |n, c| n.wrapping_mul(10).wrapping_add(u32::from(c - b'0')))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    struct Fake {
        data: Vec<u8>,
        pos: usize,
        fail_open: bool,
        fail_at: Option<usize>,
        reads: Vec<u32>,
        out: Vec<u8>,
        closed: bool,
    }

    impl Arcs for Fake {
        fn write(&mut self, _: u32, s: &[u8]) {
            self.out.extend_from_slice(s);
        }
        fn open(&mut self, path: &[u8]) -> Result<u32, u32> {
            assert_eq!(*path.last().unwrap(), 0);
            if self.fail_open { Err(14) } else { Ok(3) }
        }
        fn open_rw(&mut self, path: &[u8]) -> Result<u32, u32> {
            self.open(path)
        }
        fn read(&mut self, _: u32, dst: *mut u8, n: u32) -> Result<u32, u32> {
            self.reads.push(n);
            if self.fail_at == Some(self.pos) {
                return Err(8);
            }
            let k = (n as usize).min(self.data.len() - self.pos);
            unsafe { core::ptr::copy_nonoverlapping(self.data[self.pos..].as_ptr(), dst, k) };
            self.pos += k;
            Ok(k as u32)
        }
        fn close(&mut self, _: u32) {
            self.closed = true;
        }
        fn getenv(&mut self, name: &[u8]) -> Option<&'static [u8]> {
            (name == b"scsihostid\0").then_some(b"7\0")
        }
    }

    fn fake(n: usize) -> Fake {
        Fake { data: (0..n).map(|i| i as u8).collect(), pos: 0, fail_open: false, fail_at: None, reads: Vec::new(), out: Vec::new(), closed: false }
    }

    #[test]
    fn load_reads_in_chunks_to_the_end() {
        let mut f = fake(10_000);
        let mut dst = std::vec![0u8; 10_000];
        let n = unsafe { load(&mut f, b"x\0", dst.as_mut_ptr(), 4096) };
        assert_eq!(n, Some(10_000));
        assert_eq!(dst, f.data);
        assert!(f.reads.iter().all(|r| *r == 4096) && f.closed);
    }

    #[test]
    fn load_into_takes_a_file_that_fills_the_buffer_and_refuses_one_that_does_not_fit() {
        let mut f = fake(10_000);
        let mut dst = std::vec![0u8; 10_000];
        assert_eq!(load_into(&mut f, b"x\0", &mut dst, 4096), Some(10_000));
        assert_eq!(dst, f.data);
        let mut f = fake(10_001);
        let mut dst = std::vec![0u8; 10_000];
        assert_eq!(load_into(&mut f, b"x\0", &mut dst, 4096), None);
        assert!(f.closed);
        // no read ever asks for more than the room left
        assert!(f.reads.iter().all(|r| *r <= 4096));
        let mut f = fake(300);
        let mut dst = std::vec![0u8; 10_000];
        assert_eq!(load_into(&mut f, b"x\0", &mut dst, 4096), Some(300));
    }

    #[test]
    fn load_reports_open_and_read_failures_and_closes() {
        let mut f = fake(10);
        f.fail_open = true;
        assert_eq!(unsafe { load(&mut f, b"x\0", core::ptr::NonNull::dangling().as_ptr(), 16) }, None);
        let mut f = fake(5000);
        f.fail_at = Some(4096);
        let mut dst = std::vec![0u8; 5000];
        assert_eq!(unsafe { load(&mut f, b"x\0", dst.as_mut_ptr(), 4096) }, None);
        assert!(f.closed);
    }

    #[test]
    fn sibling_path_takes_the_device_from_argv0() {
        let mut b = [0u8; 64];
        let n = sibling_path(b"dksc(0,1,8)stub\0", b"layer", &mut b);
        assert_eq!(&b[..n], b"dksc(0,1,8)layer\0");
        let n = sibling_path(b"\0", b"layer", &mut b);
        assert_eq!(&b[..n], b"layer\0");
        // the last bracket wins and the path stops at the NUL
        let n = sibling_path(b"a(1)b(2)x\0y)", b"n", &mut b);
        assert_eq!(&b[..n], b"a(1)b(2)n\0");
    }

    #[test]
    fn numbers_from_the_environment() {
        let mut f = fake(0);
        assert_eq!(env_number(&mut f, b"scsihostid\0"), 7);
        assert_eq!(env_number(&mut f, b"other\0"), 0);
    }
}
