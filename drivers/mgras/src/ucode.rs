//! `IOCTL_LOAD_UCODE`: reads the user's microcode files with `Zw` calls (PASSIVE_LEVEL, checked) and hands them to `mgras::loader`.
//! A refusal comes back in the reply with status success, because the I/O manager drops the output buffer of an error status.
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;
use core::slice;

use mgras::kx::Kx;
use mgras::loader::{load_ucode, Buffers, Files, LoadReply, Request, UcodeState, BLOCKS_BUFFER_BYTES, GE_BUFFER_BYTES, HQ_BUFFER_BYTES, LISTING_BUFFER_BYTES, MAX_DIR_CHARS, PROBE_BUFFER_BYTES};
use mgras::ucode::Outcome;
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use port_core::nt::out_buf;

use crate::{stall, DevExt};

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root_directory: *mut c_void,
    object_name: *mut UnicodeString,
    attributes: u32,
    security_descriptor: *mut c_void,
    security_quality_of_service: *mut c_void,
}

#[repr(C)]
struct IoStatusBlock {
    status: i32,
    information: u32,
}

extern "C" {
    fn ZwCreateFile(
        handle: *mut *mut c_void,
        access: u32,
        attributes: *mut ObjectAttributes,
        io: *mut IoStatusBlock,
        allocation: *mut i64,
        file_attributes: u32,
        share: u32,
        disposition: u32,
        options: u32,
        ea: *mut c_void,
        ea_length: u32,
    ) -> i32;
    fn ZwReadFile(
        handle: *mut c_void,
        event: *mut c_void,
        apc: *mut c_void,
        apc_context: *mut c_void,
        io: *mut IoStatusBlock,
        buffer: *mut c_void,
        length: u32,
        offset: *mut i64,
        key: *mut u32,
    ) -> i32;
    fn ZwClose(handle: *mut c_void) -> i32;
}

/// FILE_GENERIC_READ, FILE_SHARE_READ, FILE_OPEN, and a synchronous open of a file that is not a directory.
const ACCESS_READ: u32 = 0x0012_0089;
const SHARE_READ: u32 = 1;
const OPEN: u32 = 1;
const SYNCHRONOUS_NON_DIRECTORY: u32 = 0x20 | 0x40;
const OBJ_CASE_INSENSITIVE: u32 = 0x40;
const STATUS_END_OF_FILE: i32 = 0xC000_0011u32 as i32;
const READ_CHUNK: usize = 64 * 1024;

struct NtFiles;

impl Files for NtFiles {
    fn read(&mut self, path: &[u16], buf: &mut [u8]) -> Result<usize, u32> {
        unsafe {
            let mut name = UnicodeString { length: (path.len() * 2) as u16, maximum_length: (path.len() * 2) as u16, buffer: path.as_ptr() as *mut u16 };
            let mut oa = ObjectAttributes {
                length: size_of::<ObjectAttributes>() as u32,
                root_directory: null_mut(),
                object_name: &mut name,
                attributes: OBJ_CASE_INSENSITIVE,
                security_descriptor: null_mut(),
                security_quality_of_service: null_mut(),
            };
            let mut io = IoStatusBlock { status: 0, information: 0 };
            let mut handle: *mut c_void = null_mut();
            let st = ZwCreateFile(&mut handle, ACCESS_READ, &mut oa, &mut io, null_mut(), 0, SHARE_READ, OPEN, SYNCHRONOUS_NON_DIRECTORY, null_mut(), 0);
            if st < 0 {
                return Err(st as u32);
            }
            let mut got = 0usize;
            let mut result = Ok(());
            while got < buf.len() {
                let want = (buf.len() - got).min(READ_CHUNK);
                let st = ZwReadFile(handle, null_mut(), null_mut(), null_mut(), &mut io, buf.as_mut_ptr().add(got).cast(), want as u32, null_mut(), null_mut());
                if st == STATUS_END_OF_FILE {
                    break;
                }
                if st < 0 {
                    result = Err(st as u32);
                    break;
                }
                if io.information == 0 {
                    break;
                }
                got += io.information as usize;
            }
            ZwClose(handle);
            result.map(|()| got)
        }
    }
}

/// A pool block freed when it goes out of scope.
struct Pool(*mut u8, usize);

impl Pool {
    unsafe fn new(bytes: usize) -> Option<Pool> {
        let p = nk::ExAllocatePool(nk::_POOL_TYPE_PagedPool, bytes as u32);
        (!p.is_null()).then(|| Pool(p.cast(), bytes))
    }

    unsafe fn bytes<'a>(&self) -> &'a mut [u8] {
        slice::from_raw_parts_mut(self.0, self.1)
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        unsafe { nk::ExFreePool(self.0.cast()) }
    }
}

unsafe fn run(d: &mut DevExt, req: &Request) -> LoadReply {
    if vp::VideoPortGetCurrentIrql() != 0 {
        return LoadReply::refused(Outcome::WrongIrql);
    }
    // a second load would stall a program that is running; whether that is safe is unknown
    if d.ucode_loaded {
        return LoadReply::refused(Outcome::AlreadyLoaded);
    }
    // an open command would be cut by the stall, and a dead board answers nothing
    if d.acct.is_open() || d.acct.is_dead() {
        return LoadReply::refused(Outcome::BoardBusy);
    }
    let (Some(hq), Some(ge), Some(listing), Some(probe), Some(blocks)) =
        (Pool::new(HQ_BUFFER_BYTES), Pool::new(GE_BUFFER_BYTES), Pool::new(LISTING_BUFFER_BYTES), Pool::new(PROBE_BUFFER_BYTES), Pool::new(BLOCKS_BUFFER_BYTES))
    else {
        return LoadReply::refused(Outcome::OutOfMemory);
    };
    let fifo = d.fifo.assume_init_ref();
    let mut kx = Kx::new(stall, d.mapped);
    let reply = load_ucode(&mut kx, fifo.lane, fifo.base, &mut NtFiles, Buffers { hq: hq.bytes(), ge: ge.bytes(), listing: listing.bytes(), probe: probe.bytes(), blocks: blocks.bytes() }, req);
    d.ucode_loaded = reply.outcome == Outcome::Loaded as u32;
    d.ucode_state.set_after(&reply, blocks.bytes());
    reply
}

/// The request's input is a `mgras::loader::Request`; the reply goes to the output buffer. A malformed request gets a reply too.
pub unsafe fn handle(d: &mut DevExt, r: &vp::VIDEO_REQUEST_PACKET, sb: &mut vp::STATUS_BLOCK) -> vp::VP_STATUS {
    let Some(out) = out_buf::<LoadReply>(r) else { return vp::ERROR_INSUFFICIENT_BUFFER as i32 };
    let input: &[u8] = if r.InputBuffer.is_null() { &[] } else { slice::from_raw_parts(r.InputBuffer.cast(), r.InputBufferLength as usize) };
    *out = match Request::parse(input) {
        Ok(req) => run(d, &req),
        Err(o) => LoadReply::refused(o),
    };
    sb.Information = size_of::<LoadReply>() as u32;
    vp::NO_ERROR as i32
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<UnicodeString>() == 8);
    assert!(size_of::<ObjectAttributes>() == 24);
    assert!(size_of::<IoStatusBlock>() == 8);
};

/// The service key's value naming the microcode directory, and where disk preparation puts the files when it is absent.
const DIR_VALUE: [u16; 19] = widen(b"MicrocodeDirectory\0");
const DEFAULT_DIR: &[u8] = b"\\SystemRoot\\System32\\ucode";

const fn widen<const N: usize>(s: &[u8; N]) -> [u16; N] {
    let mut o = [0u16; N];
    let mut i = 0;
    while i < N {
        o[i] = s[i] as u16;
        i += 1;
    }
    o
}

struct DirBuf {
    buf: [u16; MAX_DIR_CHARS],
    n: usize,
}

unsafe extern "C" fn dir_callback(_e: vp::PVOID, ctx: vp::PVOID, _name: vp::PWSTR, data: vp::PVOID, len: u32) -> vp::VP_STATUS {
    let d = &mut *(ctx as *mut DirBuf);
    let src = data as *const u16;
    let mut n = 0;
    while n < (len as usize / 2).min(MAX_DIR_CHARS) && src.add(n).read_unaligned() != 0 {
        d.buf[n] = src.add(n).read_unaligned();
        n += 1;
    }
    d.n = n;
    vp::NO_ERROR as i32
}

/// The load the display driver's first state query triggers: the files are the user's, copied at install, and the directory comes from the
/// registry or the default. Once only: a refusal is read back in the state and a second try would find the same files.
unsafe fn autoload(e: vp::PVOID, d: &mut DevExt) {
    if d.autoload_tried {
        return;
    }
    d.autoload_tried = true;
    let mut dir = DirBuf { buf: [0; MAX_DIR_CHARS], n: 0 };
    let mut name = DIR_VALUE;
    vp::VideoPortGetRegistryParameters(e, name.as_mut_ptr(), 0, Some(dir_callback), (&mut dir as *mut DirBuf).cast());
    if dir.n == 0 {
        for (o, c) in dir.buf.iter_mut().zip(DEFAULT_DIR) {
            *o = *c as u16;
        }
        dir.n = DEFAULT_DIR.len();
    }
    let mut raw = [0u8; 12 + 2 * MAX_DIR_CHARS];
    let Some(n) = Request::encode(&dir.buf[..dir.n], u32::MAX, &mut raw) else { return };
    if let Ok(req) = Request::parse(&raw[..n]) {
        run(d, &req);
    }
}

/// `IOCTL_UCODE_STATE`: what is running, for the display driver. The first query loads the microcode.
pub unsafe fn state(e: vp::PVOID, d: &mut DevExt, r: &vp::VIDEO_REQUEST_PACKET, sb: &mut vp::STATUS_BLOCK) -> vp::VP_STATUS {
    let Some(out) = out_buf::<UcodeState>(r) else { return vp::ERROR_INSUFFICIENT_BUFFER as i32 };
    autoload(e, d);
    *out = d.ucode_state;
    sb.Information = size_of::<UcodeState>() as u32;
    vp::NO_ERROR as i32
}
