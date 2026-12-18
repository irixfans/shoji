//! The Win32 half of a chip's audio DLL. `sgiaudio` holds the message logic over its `Sys` trait; this is `Sys` over kernel32 for the user-mode
//! images `maceaud.dll`, `hal2.dll` and `rad1.dll`, which differ only in the name of the kernel driver they install. Transfers are overlapped
//! writes and reads on one I/O completion port, so a thread of ours completes them whatever the program's thread is doing.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::{null, null_mut};

pub use sgiaudio;
use sgiaudio::wave::{finish, WaveHdr};
use sgiaudio::{Cb, Client, Dir, Sys};

type Handle = *mut c_void;

extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn DeviceIoControl(h: Handle, code: u32, input: *const u8, in_len: u32, out: *mut u8, out_len: u32, returned: *mut u32, overlapped: *mut Overlapped) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetLastError() -> u32;
    fn ReadFile(h: Handle, data: *mut u8, len: u32, done: *mut u32, overlapped: *mut Overlapped) -> i32;
    fn WriteFile(h: Handle, data: *const u8, len: u32, done: *mut u32, overlapped: *mut Overlapped) -> i32;
    fn GetOverlappedResult(h: Handle, overlapped: *mut Overlapped, done: *mut u32, wait: i32) -> i32;
    fn CreateEventW(security: *mut c_void, manual: i32, initial: i32, name: *const u16) -> Handle;
    fn CreateIoCompletionPort(file: Handle, port: Handle, key: usize, threads: u32) -> Handle;
    fn GetQueuedCompletionStatus(port: Handle, bytes: *mut u32, key: *mut usize, overlapped: *mut *mut Overlapped, ms: u32) -> i32;
    fn CreateThread(security: *mut c_void, stack: u32, start: unsafe extern "system" fn(*mut c_void) -> u32, param: *mut c_void, flags: u32, id: *mut u32) -> Handle;
    fn GetProcessHeap() -> Handle;
    fn HeapAlloc(heap: Handle, flags: u32, size: u32) -> *mut c_void;
    fn HeapFree(heap: Handle, flags: u32, p: *mut c_void) -> i32;
    fn Sleep(ms: u32);
    fn InterlockedIncrement(p: *mut u32) -> i32;
    fn InterlockedDecrement(p: *mut u32) -> i32;
    fn OpenSCManagerW(machine: *const u16, database: *const u16, access: u32) -> Handle;
    fn CreateServiceW(
        scm: Handle, name: *const u16, display: *const u16, access: u32, service_type: u32, start: u32, error: u32, binary: *const u16,
        group: *const u16, tag: *mut u32, deps: *const u16, account: *const u16, password: *const u16,
    ) -> Handle;
    fn OpenServiceW(scm: Handle, name: *const u16, access: u32) -> Handle;
    fn DeleteService(h: Handle) -> i32;
    fn CloseServiceHandle(h: Handle) -> i32;
    fn DriverCallback(callback: u32, flags: u32, device: u32, msg: u32, user: u32, p1: u32, p2: u32) -> i32;
}

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const HEAP_ZERO_MEMORY: u32 = 8;
const ERROR_IO_PENDING: u32 = 997;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
const INVALID_HANDLE: Handle = -1isize as Handle;
/// `DCB_NOSWITCH`: the callback needs no stack switch
const DCB_NOSWITCH: u32 = 8;
const CALLBACK_TYPEMASK: u32 = 0x7_0000;

#[repr(C)]
struct Overlapped {
    internal: u32,
    internal_high: u32,
    offset: u32,
    offset_high: u32,
    event: Handle,
}

/// A transfer in flight: the `OVERLAPPED` the completion port hands back, the header, and a tag the completion thread checks.
#[repr(C)]
struct Pending {
    ov: Overlapped,
    magic: u32,
    hdr: usize,
}

const MAGIC: u32 = 0x5347_4941;

/// The completion port and its thread, made when the first device opens, and the spin lock (over `InterlockedIncrement`) that guards making them.
/// The tag is nonzero so the linker puts the statics in .data: LINK32 2.42 builds .bss images the loader cannot map.
#[allow(dead_code)]
struct Globals {
    tag: u32,
    lock: u32,
    port: Handle,
}

static mut G: Globals = Globals { tag: MAGIC, lock: 0, port: null_mut() };

/// `\\.\WaveOut<dev>` or `\\.\WaveIn<dev>`, NUL-terminated.
fn device_name(dir: Dir, dev: u32, buf: &mut [u16; 24]) -> *const u16 {
    let mut n = 0;
    for c in b"\\\\.\\" {
        buf[n] = *c as u16;
        n += 1;
    }
    for c in if dir == Dir::Out { &b"WaveOut"[..] } else { &b"WaveIn"[..] } {
        buf[n] = *c as u16;
        n += 1;
    }
    let mut digits = [0u8; 10];
    let (mut d, mut v) = (0, dev);
    loop {
        digits[d] = b'0' + (v % 10) as u8;
        d += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    while d > 0 {
        d -= 1;
        buf[n] = digits[d] as u16;
        n += 1;
    }
    buf[n] = 0;
    buf.as_ptr()
}

/// The questions' handle: read access, no overlap, as `mmdrv.dll` opens the device to ask.
unsafe fn open_to_ask(dir: Dir, dev: u32) -> Handle {
    let mut name = [0u16; 24];
    let h = CreateFileW(device_name(dir, dev, &mut name), GENERIC_READ, FILE_SHARE_WRITE, null_mut(), OPEN_EXISTING, 0, null_mut());
    if h == INVALID_HANDLE {
        null_mut()
    } else {
        h
    }
}

unsafe fn heap_alloc(size: usize) -> *mut c_void {
    HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, size as u32)
}

/// The completion thread: each finished write or read becomes `finish`, which marks the header and calls the program back.
unsafe extern "system" fn completion_thread(_: *mut c_void) -> u32 {
    loop {
        let (mut bytes, mut key, mut ov) = (0u32, 0usize, null_mut::<Overlapped>());
        GetQueuedCompletionStatus(G.port, &mut bytes, &mut key, &mut ov, u32::MAX);
        if ov.is_null() {
            Sleep(10);
            continue;
        }
        let p = ov.cast::<Pending>();
        // a control call's packet would carry a stack OVERLAPPED, which the low bit of its event stops the port from queueing
        if key == 0 || (*p).magic != MAGIC {
            continue;
        }
        let hdr = (*p).hdr as *mut WaveHdr;
        HeapFree(GetProcessHeap(), 0, p.cast());
        finish(&mut Win32, key as *mut Client, hdr, bytes);
    }
}

/// Makes the completion port and thread once; a second opener waits for the first.
unsafe fn ensure_port() -> bool {
    let lock = core::ptr::addr_of_mut!(G.lock);
    while InterlockedIncrement(lock) != 1 {
        InterlockedDecrement(lock);
        Sleep(1);
    }
    if G.port.is_null() {
        let port = CreateIoCompletionPort(INVALID_HANDLE, null_mut(), 0, 0);
        if !port.is_null() {
            G.port = port;
            let t = CreateThread(null_mut(), 0, completion_thread, null_mut(), 0, null_mut());
            if t.is_null() {
                CloseHandle(port);
                G.port = null_mut();
            } else {
                CloseHandle(t);
            }
        }
    }
    let ok = !G.port.is_null();
    InterlockedDecrement(lock);
    ok
}

pub struct Win32;

impl Sys for Win32 {
    fn probe(&mut self, dir: Dir, dev: u32) -> bool {
        unsafe {
            let h = open_to_ask(dir, dev);
            if !h.is_null() {
                CloseHandle(h);
            }
            !h.is_null()
        }
    }

    fn ask(&mut self, dir: Dir, dev: u32, code: u32, input: &[u8], output: &mut [u8]) -> Result<u32, u32> {
        unsafe {
            let h = open_to_ask(dir, dev);
            if h.is_null() {
                return Err(GetLastError());
            }
            let mut n = 0u32;
            let ok = DeviceIoControl(h, code, input.as_ptr(), input.len() as u32, output.as_mut_ptr(), output.len() as u32, &mut n, null_mut());
            let err = GetLastError();
            CloseHandle(h);
            if ok != 0 {
                Ok(n)
            } else {
                Err(err)
            }
        }
    }

    fn alloc(&mut self) -> *mut Client {
        unsafe { heap_alloc(core::mem::size_of::<Client>()).cast() }
    }

    fn free(&mut self, c: *mut Client) {
        unsafe { HeapFree(GetProcessHeap(), 0, c.cast()) };
    }

    fn open(&mut self, c: &mut Client) -> Result<(), u32> {
        unsafe {
            if !ensure_port() {
                return Err(ERROR_NOT_ENOUGH_MEMORY);
            }
            let mut name = [0u16; 24];
            let h = CreateFileW(
                device_name(c.dir, c.dev, &mut name), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, null_mut(), OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED, null_mut(),
            );
            if h == INVALID_HANDLE {
                return Err(GetLastError());
            }
            // the client's address is the key every completion of this handle carries
            if CreateIoCompletionPort(h, G.port, c as *mut Client as usize, 0).is_null() {
                let e = GetLastError();
                CloseHandle(h);
                return Err(e);
            }
            c.handle = h as usize;
            Ok(())
        }
    }

    fn control(&mut self, c: &Client, code: u32, input: &[u8], output: &mut [u8]) -> Result<u32, u32> {
        unsafe {
            let ev = CreateEventW(null_mut(), 1, 0, null());
            if ev.is_null() {
                return Err(GetLastError());
            }
            // the low bit of the event keeps this call's completion off the port, whose thread knows only transfers
            let mut ov = Overlapped { internal: 0, internal_high: 0, offset: 0, offset_high: 0, event: (ev as usize | 1) as Handle };
            let h = c.handle as Handle;
            let mut n = 0u32;
            let mut ok = DeviceIoControl(h, code, input.as_ptr(), input.len() as u32, output.as_mut_ptr(), output.len() as u32, &mut n, &mut ov);
            let mut err = 0;
            if ok == 0 {
                err = GetLastError();
                if err == ERROR_IO_PENDING {
                    ok = GetOverlappedResult(h, &mut ov, &mut n, 1);
                    err = if ok != 0 { 0 } else { GetLastError() };
                }
            }
            CloseHandle(ev);
            if ok != 0 {
                Ok(n)
            } else {
                Err(err)
            }
        }
    }

    fn close(&mut self, c: &mut Client) {
        unsafe { CloseHandle(c.handle as Handle) };
        c.handle = 0;
    }

    fn transfer(&mut self, c: &Client, hdr: *mut WaveHdr) -> Result<(), u32> {
        unsafe {
            let p = heap_alloc(core::mem::size_of::<Pending>()).cast::<Pending>();
            if p.is_null() {
                return Err(ERROR_NOT_ENOUGH_MEMORY);
            }
            (*p).magic = MAGIC;
            (*p).hdr = hdr as usize;
            let mut done = 0u32;
            let ok = if c.dir == Dir::Out {
                WriteFile(c.handle as Handle, (*hdr).data, (*hdr).length, &mut done, &mut (*p).ov)
            } else {
                ReadFile(c.handle as Handle, (*hdr).data, (*hdr).length, &mut done, &mut (*p).ov)
            };
            if ok == 0 {
                let e = GetLastError();
                if e != ERROR_IO_PENDING {
                    HeapFree(GetProcessHeap(), 0, p.cast());
                    return Err(e);
                }
            }
            Ok(())
        }
    }

    fn adjust(&mut self, counter: *mut u32, delta: i32) {
        unsafe {
            if delta > 0 {
                InterlockedIncrement(counter);
            } else {
                InterlockedDecrement(counter);
            }
        }
    }

    fn notify(&mut self, cb: Cb, msg: u32, param: usize) {
        unsafe { DriverCallback(cb.callback, (cb.flags & CALLBACK_TYPEMASK) >> 16 | DCB_NOSWITCH, cb.hwave, msg, cb.instance, param as u32, 0) };
    }

    fn sleep(&mut self, ms: u32) {
        unsafe { Sleep(ms) };
    }

    #[cfg(feature = "trace")]
    fn refused(&mut self, dir: Dir, dev: u32, err: u32) {
        unsafe { trace::line(&[6, (dir == Dir::In) as u32, dev, err, 0]) };
    }
}

#[cfg(feature = "trace")]
mod trace {
    extern "system" {
        fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut core::ffi::c_void, disposition: u32, flags: u32, template: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn SetFilePointer(h: *mut core::ffi::c_void, low: i32, high: *mut i32, method: u32) -> u32;
    }
    use super::{CloseHandle, WriteFile};

    /// One line of hex words: the entry point, the message, the device, the parameters and the result.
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
        let h = CreateFileA(b"D:\\sgiaudio.log\0".as_ptr(), 0x4000_0000, 3, core::ptr::null_mut(), 4, 0, core::ptr::null_mut());
        if h as isize != -1 {
            SetFilePointer(h, 0, core::ptr::null_mut(), 2);
            let mut w = 0u32;
            WriteFile(h, b.as_ptr(), n as u32, &mut w, core::ptr::null_mut());
            CloseHandle(h);
        }
    }
}

/// Runs one of the four message entry points and, in a trace build, logs it.
#[inline(always)]
unsafe fn traced(entry: u32, dev: u32, msg: u32, p2: usize, f: impl FnOnce(&mut Win32) -> u32) -> u32 {
    let rc = f(&mut Win32);
    #[cfg(feature = "trace")]
    trace::line(&[entry, msg, dev, p2 as u32, rc]);
    #[cfg(not(feature = "trace"))]
    let _ = (entry, dev, msg, p2);
    rc
}

pub unsafe fn wod(dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
    traced(1, dev, msg, p2, |s| sgiaudio::wave::wod_message(s, dev, msg, user, p1, p2))
}

pub unsafe fn wid(dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
    traced(2, dev, msg, p2, |s| sgiaudio::wave::wid_message(s, dev, msg, user, p1, p2))
}

pub unsafe fn aux(dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
    traced(3, dev, msg, p2, |s| sgiaudio::aux::aux_message(s, dev, msg, user, p1, p2))
}

pub unsafe fn mxd(names: (&'static str, &'static str), extras: sgiaudio::mixer::Extras, dev: u32, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
    traced(4, dev, msg, p2, |s| sgiaudio::mixer::mxd_message_with(s, names, extras, dev, msg, inst, p1, p2))
}

/// Appends `s` to `buf` at `n` as UTF-16 and returns the new length.
fn put(buf: &mut [u16], n: usize, s: &[u8]) -> usize {
    for (i, c) in s.iter().enumerate() {
        buf[n + i] = *c as u16;
    }
    n + s.len()
}

/// Opens the service control manager and runs `f` with it and the chip's service name as UTF-16.
unsafe fn with_scm(service: &[u8], f: impl FnOnce(Handle, &[u16; 16])) {
    let scm = OpenSCManagerW(null(), null(), 0xf003f);
    if scm.is_null() {
        return;
    }
    let mut svc = [0u16; 16];
    put(&mut svc, 0, service);
    f(scm, &svc);
    CloseServiceHandle(scm);
}

/// `DRV_INSTALL`: the Add button has copied this DLL to system32 and the kernel driver beside it to system32\drivers; the service is the DLL's
/// to make, as the stock sound DLLs make theirs. An existing service is left as it is.
unsafe fn install(scm: Handle, svc: &[u16; 16], service: &[u8]) {
    let (mut bin, mut group) = ([0u16; 64], [0u16; 8]);
    let n = put(&mut bin, 0, b"System32\\drivers\\");
    let n = put(&mut bin, n, service);
    put(&mut bin, n, b".sys");
    put(&mut group, 0, b"Base");
    // SERVICE_KERNEL_DRIVER, SERVICE_SYSTEM_START, SERVICE_ERROR_NORMAL
    let h = CreateServiceW(scm, svc.as_ptr(), svc.as_ptr(), 0xf01ff, 1, 1, 1, bin.as_ptr(), group.as_ptr(), null_mut(), null(), null(), null());
    if !h.is_null() {
        CloseServiceHandle(h);
    }
}

/// `DRV_REMOVE`: the Remove button deletes the DLL's registration; the service goes with it.
unsafe fn remove(scm: Handle, svc: &[u16; 16]) {
    let h = OpenServiceW(scm, svc.as_ptr(), 0x10000);
    if !h.is_null() {
        DeleteService(h);
        CloseServiceHandle(h);
    }
}

/// `winmm` loads a driver listed in `Drivers32` through `DriverProc`: load, enable and open must succeed. The Multimedia applet's Add button sends
/// `DRV_INSTALL` and registers the driver only if the answer is not `DRVCNF_CANCEL`; a new driver is found after a restart.
pub unsafe fn driver_proc(service: &[u8], msg: u32) -> isize {
    const DRV_LOAD: u32 = 1;
    const DRV_ENABLE: u32 = 2;
    const DRV_OPEN: u32 = 3;
    const DRV_CLOSE: u32 = 4;
    const DRV_DISABLE: u32 = 5;
    const DRV_FREE: u32 = 6;
    const DRV_CONFIGURE: u32 = 7;
    const DRV_QUERYCONFIGURE: u32 = 8;
    const DRV_INSTALL: u32 = 9;
    const DRV_REMOVE: u32 = 10;
    const DRVCNF_OK: isize = 1;
    const DRVCNF_RESTART: isize = 2;
    let rc = match msg {
        DRV_LOAD | DRV_ENABLE | DRV_OPEN | DRV_CLOSE | DRV_DISABLE | DRV_FREE => DRVCNF_OK,
        // No setup dialog: a query answered 0 leaves the applet's Setup button off, a configure that arrives anyway does nothing.
        DRV_QUERYCONFIGURE => 0,
        DRV_CONFIGURE => DRVCNF_OK,
        DRV_INSTALL => {
            with_scm(service, |scm, svc| install(scm, svc, service));
            DRVCNF_RESTART
        }
        DRV_REMOVE => {
            with_scm(service, |scm, svc| remove(scm, svc));
            DRVCNF_OK
        }
        _ => 0,
    };
    #[cfg(feature = "trace")]
    trace::line(&[5, msg, 0, 0, rc as u32]);
    rc
}

/// The exports of a chip's audio DLL, for the kernel driver of the given service name (`b"maceaud"`) and, optionally, the
/// mixer line's short and long names (`"Speaker", "Speaker/Line Out"`; the default is "Speakers" for both) and a [`sgiaudio::mixer::Extras`]
/// (a second output and recording inputs; none by default).
#[macro_export]
macro_rules! dll {
    ($service:expr) => {
        $crate::dll!($service, "Speakers", "Speakers");
    };
    ($service:expr, $short:expr, $long:expr) => {
        $crate::dll!($service, $short, $long, $crate::sgiaudio::mixer::NO_EXTRAS);
    };
    ($service:expr, $short:expr, $long:expr, $extras:expr) => {
        #[no_mangle]
        pub unsafe extern "system" fn wodMessage(dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
            $crate::wod(dev, msg, user, p1, p2)
        }

        #[no_mangle]
        pub unsafe extern "system" fn widMessage(dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
            $crate::wid(dev, msg, user, p1, p2)
        }

        #[no_mangle]
        pub unsafe extern "system" fn auxMessage(dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
            $crate::aux(dev, msg, user, p1, p2)
        }

        #[no_mangle]
        pub unsafe extern "system" fn mxdMessage(dev: u32, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
            $crate::mxd(($short, $long), $extras, dev, msg, inst, p1, p2)
        }

        #[no_mangle]
        pub unsafe extern "system" fn DriverProc(_id: usize, _driver: usize, msg: u32, _l1: isize, _l2: isize) -> isize {
            $crate::driver_proc($service, msg)
        }

        #[no_mangle]
        pub unsafe extern "system" fn DllEntryPoint(_h: *mut core::ffi::c_void, _reason: u32, _r: *mut core::ffi::c_void) -> i32 {
            1
        }
    };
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
