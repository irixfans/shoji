use core::ffi::c_void;
use core::ptr::{null, null_mut};

type Handle = *mut c_void;

/// NT 4.0's DEVMODEA.
#[repr(C)]
#[derive(Clone, Copy)]
struct DevMode {
    name: [u8; 32],
    spec: u16,
    driver: u16,
    size: u16,
    extra: u16,
    fields: u32,
    unused: [u16; 13],
    form: [u8; 32],
    log_pixels: u16,
    bits: u32,
    width: u32,
    height: u32,
    flags: u32,
    hz: u32,
    icm: [u32; 6],
}

const _: () = assert!(core::mem::size_of::<DevMode>() == 148);

extern "C" {
    fn EnumDisplaySettingsA(device: *const u8, index: u32, mode: *mut DevMode) -> i32;
    fn ChangeDisplaySettingsA(mode: *const DevMode, flags: u32) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, hdc: Handle) -> i32;
    fn GetDeviceCaps(hdc: Handle, index: i32) -> i32;
    fn PatBlt(hdc: Handle, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SelectObject(hdc: Handle, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> i32;
    fn GdiFlush() -> i32;
    fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn WriteFile(h: Handle, data: *const u8, len: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    fn FlushFileBuffers(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn VirtualAlloc(addr: *mut c_void, size: u32, kind: u32, protect: u32) -> *mut c_void;
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
}

const PATCOPY: u32 = 0x00F0_0021;
const VK_CONTROL: i32 = 0x11;
/// DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY
const FIELDS: u32 = 0x005C_0000;
const MODES: usize = 16;
const LOG: usize = 4096;

struct Log {
    buf: *mut u8,
    n: usize,
}

impl Log {
    unsafe fn s(&mut self, t: &[u8]) {
        for &b in t {
            if self.n < LOG {
                *self.buf.add(self.n) = b;
                self.n += 1;
            }
        }
    }
    unsafe fn num(&mut self, v: i32) {
        if v < 0 {
            self.s(b"-");
        }
        let mut v = v.unsigned_abs();
        let mut d = [0u8; 10];
        let mut i = 10;
        loop {
            i -= 1;
            d[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.s(&d[i..]);
    }
    unsafe fn mode(&mut self, width: u32, height: u32, bits: u32, hz: u32) {
        self.num(width as i32);
        self.s(b"x");
        self.num(height as i32);
        self.s(b"x");
        self.num(bits as i32);
        self.s(b"@");
        self.num(hz as i32);
    }
    /// Ends the line and rewrites the file, so a run that stops short keeps what it had.
    unsafe fn line(&mut self) {
        self.s(b"\r\n");
        // GENERIC_WRITE, CREATE_ALWAYS, FILE_FLAG_WRITE_THROUGH
        let f = CreateFileA(b"D:\\RAD4MODE.TXT\0".as_ptr(), 0x4000_0000, 0, null_mut(), 2, 0x8000_0000, null_mut());
        let mut w = 0;
        WriteFile(f, self.buf, self.n as u32, &mut w, null_mut());
        FlushFileBuffers(f);
        CloseHandle(f);
    }
}

unsafe fn fill(hdc: Handle, colour: u32, x: i32, y: i32, w: i32, h: i32) {
    let b = CreateSolidBrush(colour);
    let old = SelectObject(hdc, b);
    PatBlt(hdc, x, y, w, h, PATCOPY);
    SelectObject(hdc, old);
    DeleteObject(b);
}

/// The picture the host checks; the corner square's colour names the step.
unsafe fn pattern(step: u32) {
    let hdc = GetDC(null_mut());
    let (w, h) = (GetDeviceCaps(hdc, 8), GetDeviceCaps(hdc, 10));
    // the pointer is not part of the pattern: the host's crop stops 40 lines up
    SetCursorPos(w - 1, h - 1);
    fill(hdc, 0x40_40_40, 0, 0, w, h);
    let mut x = 0;
    while x < w {
        fill(hdc, 0xFF_FF_FF, x, 0, 16, h);
        x += 64;
    }
    let mut y = 32;
    while y < h {
        fill(hdc, 0x00_FF_00, 0, y, w, 8);
        y += 64;
    }
    fill(hdc, 0xFF_00_00 | (step * 20), 0, 0, 64, 64);
    GdiFlush();
    ReleaseDC(null_mut(), hdc);
}

/// Holds the screen until the host has saved it and pressed Ctrl, at most 5 minutes.
unsafe fn hold(step: u32) {
    // the taskbar and icons repaint after a mode change: let them finish before drawing over them
    Sleep(15_000);
    GetAsyncKeyState(VK_CONTROL);
    pattern(step);
    for _ in 0..15_000 {
        if GetAsyncKeyState(VK_CONTROL) as u16 & 0x8001 != 0 {
            return;
        }
        Sleep(20);
    }
}

/// Asks NT for `m` and logs its answer beside the mode the screen DC then reports.
unsafe fn set(log: &mut Log, what: &[u8], m: &DevMode) {
    log.s(what);
    log.s(b" ");
    log.mode(m.width, m.height, m.bits, m.hz);
    let result = ChangeDisplaySettingsA(m, 0);
    let hdc = GetDC(null_mut());
    // HORZRES, VERTRES, BITSPIXEL, VREFRESH
    let now = [8, 10, 12, 116].map(|i| GetDeviceCaps(hdc, i) as u32);
    ReleaseDC(null_mut(), hdc);
    log.s(b" result=");
    log.num(result);
    log.s(b" now=");
    log.mode(now[0], now[1], now[2], now[3]);
    log.line();
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    // let the logon and the shell's own painting finish
    Sleep(30_000);
    // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE; the pages arrive zeroed
    let page = VirtualAlloc(null_mut(), (LOG + MODES * 148) as u32, 0x3000, 4) as *mut u8;
    let mut log = Log { buf: page, n: 0 };
    let modes = page.add(LOG) as *mut DevMode;
    let mut n = 0;
    while n < MODES {
        let m = &mut *modes.add(n);
        m.size = 148;
        if EnumDisplaySettingsA(null(), n as u32, m) == 0 {
            break;
        }
        log.s(b"listed ");
        log.mode(m.width, m.height, m.bits, m.hz);
        log.line();
        n += 1;
    }
    if n != 0 {
        // mode 9, which the driver does not list: NT answers with a listed mode of that size instead
        let mut unlisted = *modes;
        (unlisted.fields, unlisted.bits, unlisted.width, unlisted.height, unlisted.hz) = (FIELDS, 32, 1024, 768, 60);
        set(&mut log, b"unlisted", &unlisted);
    }
    // the first listed mode is the one NT booted in, so it goes last to be a change too
    for step in 1..=n {
        set(&mut log, b"set", &*modes.add(step % n));
        hold(step as u32);
    }
    log.s(b"done");
    log.line();
    ExitProcess(0)
}

// No C runtime is linked: the compiler's block copies and fills call these.
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = *src.add(i);
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = c as u8;
    }
    dst
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
