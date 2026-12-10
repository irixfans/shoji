//! proftest.exe: profiles its own busy loop on `ProfileTime` and reports the hits the buckets took, then whether any came after
//! the stop. Started from the Run key after logon; the lines go to D:\proftest.txt, and a white bar above the taskbar says it is done.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::hint::black_box;
use core::ptr::null_mut;

type Handle = *mut c_void;

extern "C" {
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
    fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn WriteFile(h: Handle, data: *const u8, len: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    fn FlushFileBuffers(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn GetDeviceCaps(hdc: Handle, index: i32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SelectObject(hdc: Handle, obj: Handle) -> Handle;
    fn PatBlt(hdc: Handle, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    fn GdiFlush() -> i32;
    fn NtCreateProfile(handle: *mut isize, process: isize, base: *const u8, size: u32, bucket_shift: u32, buffer: *mut u32, buffer_size: u32,
        source: u32, affinity: u32) -> i32;
    fn NtStartProfile(handle: isize) -> i32;
    fn NtStopProfile(handle: isize) -> i32;
    fn NtQuerySystemTime(time: *mut i64) -> i32;
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, current_thread: u8, was: *mut u8) -> i32;
}

const BUCKETS: usize = 512;
/// 16-byte buckets over two pages: four bytes of buffer for each.
const SHIFT: u32 = 4;
const RANGE: u32 = 0x2000;
/// 100 ns units.
const SPAN: i64 = 20_000_000;
const SE_SYSTEM_PROFILE_PRIVILEGE: u32 = 11;
const GENERIC_WRITE: u32 = 0x4000_0000;
const CREATE_ALWAYS: u32 = 2;
const PATCOPY: u32 = 0x00F0_0021;

/// The report's lines, in a buffer on the stack (no `.bss`).
struct Report {
    b: [u8; 400],
    n: usize,
}

impl Report {
    fn text(&mut self, s: &[u8]) -> &mut Report {
        for &c in s {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
        self
    }
    fn hex(&mut self, v: u32) -> &mut Report {
        for i in (0..8).rev() {
            self.text(&[b"0123456789abcdef"[(v >> (4 * i) & 15) as usize]]);
        }
        self
    }
    fn dec(&mut self, mut v: u32) -> &mut Report {
        let mut d = [0u8; 10];
        let mut i = d.len();
        loop {
            i -= 1;
            d[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.text(&d[i..])
    }
    fn line(&mut self) {
        self.text(b"\r\n");
    }
}

/// Burns CPU for `span` in this function's own code; the clock is read rarely so that the PC stays here.
#[inline(never)]
fn spin(span: i64) -> u32 {
    let (mut x, mut t0, mut t) = (1u32, 0i64, 0i64);
    unsafe { NtQuerySystemTime(&mut t0) };
    while t - t0 < span {
        for _ in 0..200_000 {
            x = black_box(x.wrapping_mul(3).wrapping_add(1));
        }
        unsafe { NtQuerySystemTime(&mut t) };
    }
    x
}

fn hits(buf: &[u32; BUCKETS]) -> u32 {
    let mut sum = 0u32;
    for b in buf {
        sum = sum.wrapping_add(unsafe { core::ptr::read_volatile(b) });
    }
    sum
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    // let the logon finish and the shell's own painting settle first
    Sleep(10_000);
    let mut r = Report { b: [0; 400], n: 0 };
    let mut was = 0u8;
    RtlAdjustPrivilege(SE_SYSTEM_PROFILE_PRIVILEGE, 1, 0, &mut was);
    let mut buf = [0u32; BUCKETS];
    let mut h = 0isize;
    let base = (spin as *const () as usize & !0xfff) as *const u8;
    // the current process (-1), ProfileTime (0), the one processor
    let st = NtCreateProfile(&mut h, -1, base, RANGE, SHIFT, buf.as_mut_ptr(), (BUCKETS * 4) as u32, 0, 1);
    r.text(b"PROFTEST: create status ").hex(st as u32).line();
    if st >= 0 {
        let st = NtStartProfile(h);
        r.text(b"PROFTEST: start status ").hex(st as u32).line();
        black_box(spin(SPAN));
        let st = NtStopProfile(h);
        let stopped = hits(&buf);
        r.text(b"PROFTEST: stop status ").hex(st as u32).line();
        r.text(b"PROFTEST: hits ").dec(stopped).line();
        black_box(spin(SPAN / 10));
        r.text(if hits(&buf) != stopped { b"PROFTEST: hits after stop" } else { b"PROFTEST: no hits after stop" }).line();
    }
    r.text(b"PROFTEST: done").line();
    let f = CreateFileA(b"D:\\proftest.txt\0".as_ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, null_mut());
    let mut w = 0u32;
    WriteFile(f, r.b.as_ptr(), r.n as u32, &mut w, null_mut());
    FlushFileBuffers(f);
    CloseHandle(f);
    // the host waits for this bar (100 by 10 above the taskbar, as stopdesk.exe's) before it reads the file
    let hdc = GetDC(null_mut());
    SelectObject(hdc, CreateSolidBrush(0xFF_FF_FF));
    PatBlt(hdc, GetDeviceCaps(hdc, 8) - 124, GetDeviceCaps(hdc, 10) - 39, 100, 10, PATCOPY);
    GdiFlush();
    Sleep(600_000);
    ExitProcess(0)
}

// No C runtime is linked: the compiler's block fills and copies call these.
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = c as u8;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = *src.add(i);
    }
    dst
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
