//! `sgimix.dll`: winmm's mixer driver (`mxdMessage` over the `mixer` value of `Drivers32`) for the SGI wave devices. The logic is in
//! `wave-mixer`; this is the user-mode glue that reaches `\\.\WaveOut0`'s volume the way `mmdrv.dll` does, with a read-only open and
//! one `DeviceIoControl`.
#![no_std]
#![no_builtins]

use core::ffi::c_void;

use wave_mixer::{message, Wave, WAVECAPS_LEN};

type Handle = *mut c_void;

extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn DeviceIoControl(h: Handle, code: u32, input: *const c_void, in_len: u32, out: *mut c_void, out_len: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(h: Handle) -> i32;
}

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_WRITE: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const INVALID_HANDLE: Handle = -1isize as Handle;

/// `CTL_CODE(FILE_DEVICE_SOUND, function, METHOD_BUFFERED, FILE_READ_ACCESS)` of `ntddwave.h`
const fn ctl(func: u32) -> u32 {
    0x1d << 16 | 1 << 14 | func << 2
}
const GET_CAPABILITIES: u32 = ctl(3);
const SET_VOLUME: u32 = ctl(7);
const GET_VOLUME: u32 = ctl(8);

/// `\\.\WaveOut0`
static DEVICE: [u16; 14] = [0x5c, 0x5c, 0x2e, 0x5c, 0x57, 0x61, 0x76, 0x65, 0x4f, 0x75, 0x74, 0x30, 0, 0];

struct WaveOut0;

impl WaveOut0 {
    fn open() -> Option<Handle> {
        let h = unsafe { CreateFileW(DEVICE.as_ptr(), GENERIC_READ, FILE_SHARE_WRITE, core::ptr::null_mut(), OPEN_EXISTING, 0, core::ptr::null_mut()) };
        (h != INVALID_HANDLE && !h.is_null()).then_some(h)
    }

    fn ioctl(code: u32, input: *const c_void, in_len: u32, out: *mut c_void, out_len: u32) -> bool {
        let Some(h) = Self::open() else { return false };
        let mut n = 0u32;
        let ok = unsafe { DeviceIoControl(h, code, input, in_len, out, out_len, &mut n, core::ptr::null_mut()) } != 0;
        unsafe { CloseHandle(h) };
        ok
    }
}

impl Wave for WaveOut0 {
    fn present(&mut self) -> bool {
        match Self::open() {
            Some(h) => {
                unsafe { CloseHandle(h) };
                true
            }
            None => false,
        }
    }

    fn caps(&mut self, out: &mut [u8; WAVECAPS_LEN]) -> bool {
        Self::ioctl(GET_CAPABILITIES, core::ptr::null(), 0, out.as_mut_ptr().cast(), WAVECAPS_LEN as u32)
    }

    fn get_volume(&mut self) -> Option<(u32, u32)> {
        let mut v = [0u32; 2];
        Self::ioctl(GET_VOLUME, core::ptr::null(), 0, v.as_mut_ptr().cast(), 8).then_some((v[0], v[1]))
    }

    fn set_volume(&mut self, left: u32, right: u32) -> bool {
        let v = [left, right];
        Self::ioctl(SET_VOLUME, v.as_ptr().cast(), 8, core::ptr::null_mut(), 0)
    }
}

#[cfg(feature = "trace")]
mod trace {
    extern "system" {
        fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut core::ffi::c_void, disposition: u32, flags: u32, template: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn SetFilePointer(h: *mut core::ffi::c_void, low: i32, high: *mut i32, method: u32) -> u32;
        fn WriteFile(h: *mut core::ffi::c_void, data: *const u8, len: u32, written: *mut u32, overlapped: *mut core::ffi::c_void) -> i32;
        fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
    }

    pub unsafe fn line(words: &[u32]) {
        let mut b = [0u8; 160];
        let mut n = 0;
        for w in words {
            for i in (0..8).rev() {
                let d = ((w >> (4 * i)) & 15) as u8;
                b[n] = if d < 10 { b'0' + d } else { b'a' + d - 10 };
                n += 1;
            }
            b[n] = b' ';
            n += 1;
        }
        b[n - 1] = b'\n';
        let h = CreateFileA(b"D:\\sgimix.log\0".as_ptr(), 0x4000_0000, 3, core::ptr::null_mut(), 4, 0, core::ptr::null_mut());
        if h as isize != -1 {
            SetFilePointer(h, 0, core::ptr::null_mut(), 2);
            let mut w = 0u32;
            WriteFile(h, b.as_ptr(), n as u32, &mut w, core::ptr::null_mut());
            CloseHandle(h);
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn mxdMessage(dev: u32, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
    let rc = message(&mut WaveOut0, dev, msg, inst, p1, p2);
    #[cfg(feature = "trace")]
    {
        // message, device, flags, the result, and the structure's own fields for the three control messages
        let w = |o: usize| if p1 != 0 { (p1 as *const u32).add(o).read_unaligned() } else { 0 };
        match msg {
            5 | 6 | 7 | 8 => trace::line(&[msg, dev, p2 as u32, rc, w(0), w(1), w(2), w(3), w(4), w(5)]),
            _ => trace::line(&[msg, dev, p2 as u32, rc]),
        }
    }
    rc
}

/// `winmm` loads a driver listed in `Drivers32` through `DriverProc`: load, enable and open must succeed.
#[no_mangle]
pub unsafe extern "system" fn DriverProc(_id: usize, _driver: usize, msg: u32, _l1: isize, _l2: isize) -> isize {
    const DRV_LOAD: u32 = 1;
    const DRV_FREE: u32 = 2;
    const DRV_OPEN: u32 = 3;
    const DRV_CLOSE: u32 = 4;
    const DRV_ENABLE: u32 = 5;
    const DRV_DISABLE: u32 = 6;
    matches!(msg, DRV_LOAD | DRV_FREE | DRV_OPEN | DRV_CLOSE | DRV_ENABLE | DRV_DISABLE) as isize
}

#[no_mangle]
pub unsafe extern "system" fn DllEntryPoint(_h: *mut c_void, _reason: u32, _r: *mut c_void) -> i32 {
    1
}

// No C runtime is linked: the compiler's block copies and fills call these.
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    for i in 0..n {
        *(dst as *mut u8).add(i) = *(src as *const u8).add(i);
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, c: i32, n: usize) -> *mut c_void {
    for i in 0..n {
        *(dst as *mut u8).add(i) = c as u8;
    }
    dst
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
