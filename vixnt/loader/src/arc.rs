//! The PROM's firmware vector: stdcall entries, reached through the pointer the system parameter
//! block holds at 0x1020 (the PROM's own loaders re-read it before every call).
use core::fmt;

const SPB_VECTOR: *const *const u32 = 0x1020 as *const _;
const GET_PEER: usize = 9;
const GET_CHILD: usize = 10;
const GET_CONFIG: usize = 12;
const MEMORY_DESCRIPTOR: usize = 18;
const RELATIVE_TIME: usize = 21;
const OPEN: usize = 23;
const CLOSE: usize = 24;
const READ: usize = 25;
const WRITE: usize = 27;
const SEEK: usize = 28;
const GET_ENV: usize = 30;
const GET_FILE_INFO: usize = 32;

pub use ntarc::status::{EIO, ENODEV, ENOENT, ENOEXEC, ENOMEM, ESUCCESS};
/// What a `Read` that runs past the end of a raw device returns, with a count of 0 (observed, PROM 1.1005).
pub const PAST_END: u32 = 17;
/// The console output the PROM opens for a client; no `Open` needed.
pub const STDOUT: u32 = 1;

fn slot(n: usize) -> usize {
    unsafe { *(*SPB_VECTOR).add(n) as usize }
}

/// Bytes written, or the ARC status.
pub fn write(fid: u32, buf: &[u8]) -> Result<u32, u32> {
    let f: extern "system" fn(u32, *const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(WRITE)) };
    let mut n = 0;
    match f(fid, buf.as_ptr(), buf.len() as u32, &mut n) {
        ESUCCESS => Ok(n),
        e => Err(e),
    }
}

/// The value of an environment variable; `name` is NUL-terminated. The PROM keeps the `;` that
/// separates the entries of a multi-valued variable.
pub fn getenv(name: &[u8]) -> Option<&'static str> {
    let f: extern "system" fn(*const u8) -> *const u8 = unsafe { core::mem::transmute(slot(GET_ENV)) };
    let p = f(name.as_ptr());
    (!p.is_null()).then(|| unsafe { cstr(p) })
}

/// Open the NUL-terminated ARC `path`; `mode` 0 is read-only. The file id, or the ARC status.
pub fn open(path: &[u8], mode: u32) -> Result<u32, u32> {
    let f: extern "system" fn(*const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(OPEN)) };
    let mut id = 0;
    match f(path.as_ptr(), mode, &mut id) {
        ESUCCESS => Ok(id),
        e => Err(e),
    }
}

pub fn close(fid: u32) -> u32 {
    let f: extern "system" fn(u32) -> u32 = unsafe { core::mem::transmute(slot(CLOSE)) };
    f(fid)
}

/// The ARC status and the byte count the PROM stored; both matter, as a failed raw read still copies bytes.
pub fn read(fid: u32, buf: &mut [u8]) -> (u32, usize) {
    let f: extern "system" fn(u32, *mut u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(READ)) };
    let mut n = 0;
    let st = f(fid, buf.as_mut_ptr(), buf.len() as u32, &mut n);
    (st, n as usize)
}

/// Absolute seek; the PROM reports a position past the end on the next `Read`, not here.
pub fn seek(fid: u32, pos: u64) -> u32 {
    let f: extern "system" fn(u32, *const [u32; 2], u32) -> u32 = unsafe { core::mem::transmute(slot(SEEK)) };
    f(fid, &[pos as u32, (pos >> 32) as u32], 0)
}

/// Start, end and current position of an open file, from the ARC `FILE_INFORMATION` record.
pub fn file_info(fid: u32) -> Result<[u64; 3], u32> {
    let f: extern "system" fn(u32, *mut [u32; 20]) -> u32 = unsafe { core::mem::transmute(slot(GET_FILE_INFO)) };
    let mut b = [0u32; 20];
    match f(fid, &mut b) {
        ESUCCESS => Ok([0, 2, 4].map(|i| u64::from(b[i]) | u64::from(b[i + 1]) << 32)),
        e => Err(e),
    }
}

/// Seconds on the PROM's clock, counted from an arbitrary start.
pub fn relative_time() -> u32 {
    let f: extern "system" fn() -> u32 = unsafe { core::mem::transmute(slot(RELATIVE_TIME)) };
    f()
}

/// One ARC memory descriptor; `kind` uses the loader's numbering (2 is free), which this PROM reports already.
#[repr(C)]
pub struct MemDesc {
    pub kind: u32,
    pub base_page: u32,
    pub pages: u32,
}

/// Every descriptor in the PROM's list, in the order it returns them.
pub fn memory_descriptors() -> impl Iterator<Item = &'static MemDesc> {
    let f: extern "system" fn(*const MemDesc) -> *const MemDesc = unsafe { core::mem::transmute(slot(MEMORY_DESCRIPTOR)) };
    let mut prev: *const MemDesc = core::ptr::null();
    core::iter::from_fn(move || {
        prev = f(prev);
        unsafe { prev.as_ref() }
    })
}

/// One component of the PROM's configuration tree (the ARC `CONFIGURATION_COMPONENT`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Component {
    pub class: u32,
    pub kind: u32,
    pub flags: u32,
    pub version: u16,
    pub revision: u16,
    pub key: u32,
    pub affinity: u32,
    pub config_len: u32,
    pub id_len: u32,
    pub id: *const u8,
}

/// The first child of `c`, or the root for `None`.
pub fn child(c: Option<&'static Component>) -> Option<&'static Component> {
    let f: extern "system" fn(*const Component) -> *const Component = unsafe { core::mem::transmute(slot(GET_CHILD)) };
    unsafe { f(c.map_or(core::ptr::null(), |c| c)).as_ref() }
}

pub fn peer(c: &'static Component) -> Option<&'static Component> {
    let f: extern "system" fn(*const Component) -> *const Component = unsafe { core::mem::transmute(slot(GET_PEER)) };
    unsafe { f(c).as_ref() }
}

/// Copy the component's configuration data (`config_len` bytes) to `buf`.
pub fn config_data(c: &Component, buf: *mut u8) -> u32 {
    let f: extern "system" fn(*mut u8, *const Component) -> u32 = unsafe { core::mem::transmute(slot(GET_CONFIG)) };
    f(buf, c)
}

/// A NUL-terminated string from the PROM.
pub unsafe fn cstr(p: *const u8) -> &'static str {
    let mut n = 0;
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        core::str::from_utf8(core::slice::from_raw_parts(p, n)).unwrap_or("?")
    }
}

pub struct Console(pub u32);

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write(self.0, s.as_bytes()).map(drop).map_err(|_| fmt::Error)
    }
}
