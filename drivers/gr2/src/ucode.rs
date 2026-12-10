//! `IOCTL_CHECK_UCODE`: reads the user's `hq2.bin` and `ge7.bin` with `Zw` calls (PASSIVE_LEVEL, checked) and hands them to
//! `gr2::loader`. A refusal comes back in the reply with status success, because the I/O manager drops the output buffer of an
//! error status.
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;
use core::slice;

use gr2::loader::{check, Buffers, CheckReply, Files, Outcome, Request, GE_BUFFER_BYTES, HQ_BUFFER_BYTES};
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use port_core::nt::out_buf;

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

unsafe fn run(req: &Request) -> CheckReply {
    if vp::VideoPortGetCurrentIrql() != 0 {
        return CheckReply::refused(Outcome::WrongIrql);
    }
    let (Some(hq), Some(ge)) = (Pool::new(HQ_BUFFER_BYTES), Pool::new(GE_BUFFER_BYTES)) else { return CheckReply::refused(Outcome::OutOfMemory) };
    check(&mut NtFiles, Buffers { hq: hq.bytes(), ge: ge.bytes() }, req)
}

/// The request's input is a `gr2::loader::Request`; the reply goes to the output buffer. A malformed request gets a reply too.
pub unsafe fn handle(r: &vp::VIDEO_REQUEST_PACKET, sb: &mut vp::STATUS_BLOCK) -> vp::VP_STATUS {
    let Some(out) = out_buf::<CheckReply>(r) else { return vp::ERROR_INSUFFICIENT_BUFFER as i32 };
    let input: &[u8] = if r.InputBuffer.is_null() { &[] } else { slice::from_raw_parts(r.InputBuffer.cast(), r.InputBufferLength as usize) };
    *out = match Request::parse(input) {
        Ok(req) => run(&req),
        Err(o) => CheckReply::refused(o),
    };
    sb.Information = size_of::<CheckReply>() as u32;
    vp::NO_ERROR as i32
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<UnicodeString>() == 8);
    assert!(size_of::<ObjectAttributes>() == 24);
    assert!(size_of::<IoStatusBlock>() == 8);
};
