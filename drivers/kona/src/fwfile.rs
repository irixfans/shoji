//! The firmware files of the user's IRIX install through the kernel's file calls, which `HwFindAdapter` may make at
//! PASSIVE_LEVEL (shared spike S3). The directory is a registry value; nothing is bundled.
use core::ffi::c_void;
use core::ptr::null_mut;

use kona::fw::{self, File, Files, ReadFault};
use nt_bindings::videoport as vp;

type Handle = *mut c_void;

#[repr(C)]
struct Unicode {
    len: u16,
    max: u16,
    buf: *mut u16,
}
#[repr(C)]
struct ObjAttr {
    length: u32,
    root: Handle,
    name: *mut Unicode,
    attr: u32,
    sd: *mut c_void,
    sqos: *mut c_void,
}
#[repr(C)]
struct IoStatus {
    status: i32,
    info: u32,
}
/// FILE_STANDARD_INFORMATION: allocation size, end of file (both 64-bit), link count, delete-pending and directory bytes.
#[repr(C)]
struct StandardInfo {
    allocation: [u32; 2],
    eof: [u32; 2],
    links: u32,
    flags: u32,
}

// Not in the bindings' kernel subset; build.sh adds them to the import library.
extern "C" {
    #[allow(clippy::too_many_arguments)]
    fn ZwCreateFile(
        h: *mut Handle, access: u32, oa: *mut ObjAttr, iosb: *mut IoStatus, alloc: *mut i64, attrs: u32, share: u32, disp: u32,
        opts: u32, ea: *mut c_void, ea_len: u32,
    ) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn ZwReadFile(
        h: Handle, event: Handle, apc: *mut c_void, ctx: *mut c_void, iosb: *mut IoStatus, buf: *mut c_void, len: u32,
        offset: *mut i64, key: *mut u32,
    ) -> i32;
    fn ZwQueryInformationFile(h: Handle, iosb: *mut IoStatus, info: *mut c_void, len: u32, class: u32) -> i32;
    fn ZwClose(h: Handle) -> i32;
}

const OBJ_CASE_INSENSITIVE: u32 = 0x40;
const FILE_READ_DATA: u32 = 1;
const SYNCHRONIZE: u32 = 0x10_0000;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const FILE_SHARE_READ: u32 = 1;
const FILE_OPEN: u32 = 1;
const FILE_NON_DIRECTORY_FILE: u32 = 0x40;
const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x20;
const FILE_STANDARD_INFORMATION: u32 = 5;

const PATH_MAX: usize = 260;
pub const DIR_MAX: usize = 200;

const fn widen<const N: usize>(s: &[u8; N]) -> [u16; N] {
    let mut o = [0u16; N];
    let mut i = 0;
    while i < N {
        o[i] = s[i] as u16;
        i += 1;
    }
    o
}

/// The service key's value naming the directory the files are in.
const DIR_VALUE: [u16; 18] = widen(b"FirmwareDirectory\0");
/// Where disk preparation puts firmware and format files when the value is absent (shared spike S3).
const DEFAULT_DIR: &[u8] = b"\\SystemRoot\\System32";

struct DirBuf {
    buf: [u16; DIR_MAX],
    n: usize,
    found: bool,
}

unsafe extern "C" fn dir_callback(_e: vp::PVOID, ctx: vp::PVOID, _name: vp::PWSTR, data: vp::PVOID, len: u32) -> vp::VP_STATUS {
    let d = &mut *(ctx as *mut DirBuf);
    let src = data as *const u16;
    let mut n = 0;
    while n < (len as usize / 2).min(DIR_MAX) && src.add(n).read_unaligned() != 0 {
        d.buf[n] = src.add(n).read_unaligned();
        n += 1;
    }
    d.n = n;
    d.found = n != 0;
    vp::NO_ERROR as i32
}

/// The directory to read from: the registry value, else the default. Returns its length in `out`.
pub unsafe fn directory(e: vp::PVOID, out: &mut [u16; DIR_MAX]) -> usize {
    let mut d = DirBuf { buf: [0; DIR_MAX], n: 0, found: false };
    let mut name = DIR_VALUE;
    vp::VideoPortGetRegistryParameters(e, name.as_mut_ptr(), 0, Some(dir_callback), (&mut d as *mut DirBuf).cast());
    if !d.found {
        for (o, c) in d.buf.iter_mut().zip(DEFAULT_DIR) {
            *o = *c as u16;
        }
        d.n = DEFAULT_DIR.len();
    }
    out[..d.n].copy_from_slice(&d.buf[..d.n]);
    d.n
}

/// The four files open for reading. A file that is missing fails the whole set before the pipe is touched.
pub struct Set {
    handles: [Handle; 4],
    lens: [u32; 4],
}

fn slot(f: File) -> usize {
    File::ALL.iter().position(|&x| x == f).unwrap_or(0)
}

impl Set {
    /// Opens every file under `dir`; `Err` names the first one that could not be opened or sized.
    pub unsafe fn open(dir: &[u16]) -> Result<Set, File> {
        let mut s = Set { handles: [null_mut(); 4], lens: [0; 4] };
        for f in File::ALL {
            let mut path = [0u16; PATH_MAX];
            let n = fw::path(dir, f, &mut path).ok_or(f)?;
            let mut name = Unicode { len: (n * 2) as u16, max: (n * 2 + 2) as u16, buf: path.as_mut_ptr() };
            let mut oa = ObjAttr { length: 24, root: null_mut(), name: &mut name, attr: OBJ_CASE_INSENSITIVE, sd: null_mut(), sqos: null_mut() };
            let mut iosb = IoStatus { status: 0, info: 0 };
            let mut h: Handle = null_mut();
            let st = ZwCreateFile(
                &mut h, FILE_READ_DATA | SYNCHRONIZE, &mut oa, &mut iosb, null_mut(), FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_OPEN,
                FILE_NON_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT, null_mut(), 0,
            );
            if st < 0 {
                return Err(f);
            }
            s.handles[slot(f)] = h;
            let mut info = StandardInfo { allocation: [0; 2], eof: [0; 2], links: 0, flags: 0 };
            let q = ZwQueryInformationFile(h, &mut iosb, (&mut info as *mut StandardInfo).cast(), 24, FILE_STANDARD_INFORMATION);
            // a file over 4 GiB is not a firmware file
            if q < 0 || info.eof[1] != 0 {
                return Err(f);
            }
            s.lens[slot(f)] = info.eof[0];
        }
        Ok(s)
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        for h in self.handles {
            if !h.is_null() {
                unsafe { ZwClose(h) };
            }
        }
    }
}

impl Files for Set {
    fn len(&mut self, f: File) -> u32 {
        self.lens[slot(f)]
    }

    fn read_at(&mut self, f: File, off: u32, buf: &mut [u8]) -> Result<(), ReadFault> {
        let mut iosb = IoStatus { status: 0, info: 0 };
        let mut at = off as i64;
        let st = unsafe {
            ZwReadFile(
                self.handles[slot(f)], null_mut(), null_mut(), null_mut(), &mut iosb, buf.as_mut_ptr().cast(), buf.len() as u32, &mut at,
                null_mut(),
            )
        };
        if st < 0 || iosb.info as usize != buf.len() {
            return Err(ReadFault);
        }
        Ok(())
    }
}
