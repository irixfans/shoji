//! The user's microcode array, read with `Zw` calls at PASSIVE_LEVEL and handed to `odsy::ucode::load`, then to the HAL for its STOP-screen
//! takeback. Only a board our own stage started (the display node is there) needs it: a boot PROM leaves the board with its built-in program loaded.
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;

use mmio::Io;
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use odsy::ucode::{load, LoadError, ARRAY_LEN, PATH, READ_LEN};
use odsy::Window;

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

// Not in the bindings' kernel subset; build.sh adds them to the import library.
extern "C" {
    /// Our HALs' private export (`hal-extra.def`): keeps the verified array for the takeback. Non-zero when it took it.
    fn HalSetDisplayMicrocode(array: *const u8, len: u32) -> u8;
    #[allow(clippy::too_many_arguments)]
    fn ZwCreateFile(
        handle: *mut *mut c_void, access: u32, attributes: *mut ObjectAttributes, io: *mut IoStatusBlock, allocation: *mut i64,
        file_attributes: u32, share: u32, disposition: u32, options: u32, ea: *mut c_void, ea_length: u32,
    ) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn ZwReadFile(
        handle: *mut c_void, event: *mut c_void, apc: *mut c_void, apc_context: *mut c_void, io: *mut IoStatusBlock, buffer: *mut c_void,
        length: u32, offset: *mut i64, key: *mut u32,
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

const PATH_CHARS: usize = PATH.len();

const fn widen(s: &str) -> [u16; PATH_CHARS] {
    let b = s.as_bytes();
    let mut o = [0u16; PATH_CHARS];
    let mut i = 0;
    while i < PATH_CHARS {
        o[i] = b[i] as u16;
        i += 1;
    }
    o
}

/// Reads the file at [`PATH`] into `buf` and returns the bytes it got.
unsafe fn read_file(buf: &mut [u8]) -> Option<usize> {
    let mut path = widen(PATH);
    let mut name = UnicodeString { length: (PATH_CHARS * 2) as u16, maximum_length: (PATH_CHARS * 2) as u16, buffer: path.as_mut_ptr() };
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
    if ZwCreateFile(&mut handle, ACCESS_READ, &mut oa, &mut io, null_mut(), 0, SHARE_READ, OPEN, SYNCHRONOUS_NON_DIRECTORY, null_mut(), 0) < 0 {
        return None;
    }
    let mut got = 0usize;
    let mut ok = true;
    while got < buf.len() {
        let st = ZwReadFile(handle, null_mut(), null_mut(), null_mut(), &mut io, buf.as_mut_ptr().add(got).cast(), (buf.len() - got) as u32, null_mut(), null_mut());
        if st == STATUS_END_OF_FILE {
            break;
        }
        if st < 0 {
            ok = false;
            break;
        }
        if io.information == 0 {
            break;
        }
        got += io.information as usize;
    }
    ZwClose(handle);
    ok.then_some(got)
}

/// Loads the array when the board needs it and gives the HAL the same bytes, which stay in non-paged memory for good because a bug
/// check has no file system. A missing or wrong file leaves the board as the stage started it, and the driver goes on.
pub unsafe fn load_array<B: Io>(bus: &mut B, win: &Window) {
    if vp::VideoPortGetCurrentIrql() != 0 {
        return;
    }
    let p = nk::ExAllocatePool(nk::_POOL_TYPE_NonPagedPool, READ_LEN as u32);
    if p.is_null() {
        return;
    }
    let buf = &mut *(p as *mut [u8; READ_LEN]);
    // a refusal changes nothing on the board, so there is nothing to report
    let loaded: Result<(), LoadError> = load(bus, win, buf, |b| read_file(b));
    // the HAL checks the bytes again, and keeps only an array it accepts
    if loaded.is_ok() && HalSetDisplayMicrocode(p as *const u8, ARRAY_LEN as u32) != 0 {
        return;
    }
    nk::ExFreePool(p);
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<UnicodeString>() == 8);
    assert!(size_of::<ObjectAttributes>() == 24);
    assert!(size_of::<IoStatusBlock>() == 8);
};
