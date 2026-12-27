//! highmem.exe: reads the host's pattern file (D:\highmem.bin) uncached into 640 MiB of committed memory and compares. With 1 GiB fitted, at least
//! 384 MiB of that buffer is above the 256 MiB KSEG0 reaches, so the disk's DMA lands there. The report goes to D:\highmem.txt.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::{null_mut, read_volatile, write_volatile};

type Handle = *mut c_void;

extern "C" {
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
    fn VirtualAlloc(addr: *mut c_void, size: u32, kind: u32, protect: u32) -> *mut c_void;
    fn GlobalMemoryStatus(status: *mut [u32; 8]);
    fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn ReadFile(h: Handle, data: *mut u8, len: u32, read: *mut u32, overlapped: *mut c_void) -> i32;
    fn WriteFile(h: Handle, data: *const u8, len: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    fn SetFilePointer(h: Handle, distance: i32, high: *mut i32, from: u32) -> u32;
    fn FlushFileBuffers(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn GetDeviceCaps(hdc: Handle, index: i32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SelectObject(hdc: Handle, obj: Handle) -> Handle;
    fn PatBlt(hdc: Handle, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    fn GdiFlush() -> i32;
}

const MIB: usize = 1 << 20;
const BUFFER: usize = 640 * MIB;
const FILE: usize = 32 * MIB;
const CHUNK: usize = MIB;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const NO_BUFFERING: u32 = 0x2000_0000;
const PATCOPY: u32 = 0x00F0_0021;

/// The file's word at byte `off`, as `boot` writes it: distinct in every word, so a transfer to the wrong place shows.
fn pattern(off: usize) -> u32 {
    (off as u32 >> 2).wrapping_mul(0x9E37_79B1) ^ 0x5A5A_0000
}

/// The report's lines, in a buffer on the stack (no `.bss`).
struct Report {
    b: [u8; 512],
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

unsafe fn run(r: &mut Report) {
    let mut mem = [0u32; 8];
    mem[0] = 32;
    GlobalMemoryStatus(&mut mem);
    r.text(b"HIGHMEM: total phys ").dec(mem[2] >> 10).text(b" KiB").line();
    // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE
    let buf = VirtualAlloc(null_mut(), BUFFER as u32, 0x3000, 4) as *mut u8;
    if buf.is_null() {
        r.text(b"HIGHMEM: no buffer").line();
        return;
    }
    // every page gets a frame before any transfer
    for off in (0..BUFFER).step_by(4096) {
        write_volatile(buf.add(off) as *mut u32, 0);
    }
    // the host put the file there: one the guest wrote would cross the same DMA path twice and hide a byte-order fault
    let name = b"D:\\highmem.bin\0".as_ptr();
    let f = CreateFileA(name, GENERIC_READ, 0, null_mut(), OPEN_EXISTING, NO_BUFFERING, null_mut());
    let mut reads = 0;
    for window in (0..BUFFER).step_by(FILE) {
        SetFilePointer(f, 0, null_mut(), 0);
        for base in (0..FILE).step_by(CHUNK) {
            let mut n = 0;
            if ReadFile(f, buf.add(window + base), CHUNK as u32, &mut n, null_mut()) != 0 && n as usize == CHUNK {
                reads += 1;
            }
        }
    }
    CloseHandle(f);
    r.text(b"HIGHMEM: reads ").dec(reads).text(b" of ").dec((BUFFER / CHUNK) as u32).line();
    // compared only now, so a transfer that lands in another window shows too
    let mut bad = 0u32;
    for off in (0..BUFFER).step_by(4) {
        if read_volatile(buf.add(off) as *const u32) != pattern(off % FILE) {
            bad = bad.saturating_add(1);
        }
    }
    r.text(b"HIGHMEM: mismatches ").dec(bad).line();
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    // let the logon finish and the shell's own painting settle first
    Sleep(10_000);
    let mut r = Report { b: [0; 512], n: 0 };
    run(&mut r);
    r.text(b"HIGHMEM: done").line();
    let f = CreateFileA(b"D:\\highmem.txt\0".as_ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, null_mut());
    let mut w = 0u32;
    WriteFile(f, r.b.as_ptr(), r.n as u32, &mut w, null_mut());
    FlushFileBuffers(f);
    CloseHandle(f);
    // the host waits for this bar (100 by 10 above the taskbar, as proftest.exe's) before it reads the file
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
