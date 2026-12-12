//! The Win32 program: the scene, its counters and the pointer bars.

use core::ffi::c_void;
use core::ptr::{null, null_mut};

use crate::welcome::{dismiss_welcome, Shell, WELCOME_WAIT_MS};

type Hdc = *mut c_void;
type Handle = *mut c_void;

extern "C" {
    fn GetDC(hwnd: Handle) -> Hdc;
    fn ReleaseDC(hwnd: Handle, hdc: Hdc) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn FindWindowA(class: *const u8, title: *const u8) -> Handle;
    fn PostMessageA(hwnd: Handle, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn PatBlt(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    fn BitBlt(dst: Hdc, x: i32, y: i32, w: i32, h: i32, src: Hdc, sx: i32, sy: i32, rop: u32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SelectObject(hdc: Hdc, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> i32;
    fn TextOutA(hdc: Hdc, x: i32, y: i32, s: *const u8, n: i32) -> i32;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn SetBkColor(hdc: Hdc, color: u32) -> u32;
    fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    fn SetDIBitsToDevice(hdc: Hdc, x: i32, y: i32, w: u32, h: u32, sx: i32, sy: i32, start: u32, lines: u32,
        bits: *const c_void, bmi: *const c_void, usage: u32) -> i32;
    fn GdiFlush() -> i32;
    fn GetDeviceCaps(hdc: Hdc, index: i32) -> i32;
    fn ExtEscape(hdc: Hdc, esc: i32, cbin: i32, pin: *const u8, cbout: i32, pout: *mut u8) -> i32;
    fn VirtualAlloc(addr: *mut c_void, size: u32, kind: u32, protect: u32) -> *mut c_void;
    fn Sleep(ms: u32);
    fn GetCommandLineA() -> *const u8;
    fn ExitProcess(code: u32) -> !;
}

const PATCOPY: u32 = 0x00F0_0021;
const SRCCOPY: u32 = 0x00CC_0020;
const ESC_STATS: i32 = 0x1F01;
const ESC_RESET: i32 = 0x1F02;
const ESC_SAY: i32 = 0x1F03;
const VK_CONTROL: i32 = 0x11;
const WM_CLOSE: u32 = 0x10;
const MEM_COMMIT_RESERVE: u32 = 0x3000;
const PAGE_READWRITE: u32 = 4;

/// One line for the serial console: nothing here may be zero-filled static data (.bss), so it lives on the stack.
struct Out {
    buf: [u8; 640],
    n: usize,
    /// Start of the line being written.
    line: usize,
}

impl Out {
    fn s(&mut self, t: &str) {
        for b in t.bytes() {
            if self.n - self.line < 118 && self.n < self.buf.len() - 2 {
                self.buf[self.n] = b;
                self.n += 1;
            }
        }
    }
    fn kv(&mut self, k: &str, mut v: u32) {
        self.s(" ");
        self.s(k);
        self.s("=");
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
        for &c in &d[i..] {
            self.s(core::str::from_utf8(&[c]).unwrap_or("?"));
        }
    }
}

struct Rng(u32);
impl Rng {
    fn next(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1103515245).wrapping_add(12345);
        (self.0 >> 16) % n
    }
}

#[repr(C)]
struct Dib {
    // BITMAPINFOHEADER then 256 RGBQUADs
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bpp: u16,
    comp: u32,
    image: u32,
    xppm: i32,
    yppm: i32,
    used: u32,
    important: u32,
    colors: [u32; 256],
}

/// The driver's counters since the last part, then a fresh start: writes, reads, hardware fills, copies and text
/// runs, pushes of the mirror and the lane rule.
unsafe fn part(hdc: Hdc, rows: &mut [[u32; 7]; 4], i: usize) {
    GdiFlush();
    let mut s = [0u32; 32];
    if ExtEscape(hdc, ESC_STATS, 0, null(), 128, s.as_mut_ptr() as *mut u8) > 0 {
        rows[i] = [s[6], s[7], s[1], s[2], s[3], s[4], s[8]];
    }
    ExtEscape(hdc, ESC_RESET, 0, null(), 0, null_mut());
}

/// Ends the line. Nothing is sent until `flush`: the Indy's HAL keeps its IRQL raised after the first line it prints.
fn say(o: &mut Out) {
    o.buf[o.n] = b'\n';
    o.n += 1;
    o.line = o.n;
}

unsafe fn flush(hdc: Hdc, o: &mut Out) {
    ExtEscape(hdc, ESC_SAY, o.n as i32, o.buf.as_ptr(), 0, null_mut());
    o.n = 0;
    o.line = 0;
}

/// With `ack` on the command line, each screen the host saves is held until it presses Ctrl, so a slow host cannot see a later step.
unsafe fn acked() -> bool {
    let mut p = GetCommandLineA();
    let mut last = [0u8; 3];
    while *p != 0 {
        last = [last[1], last[2], *p];
        p = p.add(1);
    }
    last[0] == b'a' && last[1] == b'c' && last[2] == b'k'
}

/// Waits for the host's Ctrl press (down, or pressed since the last call), for at most 10 minutes.
unsafe fn wait_ack(on: bool) {
    if !on {
        return;
    }
    for _ in 0..30_000 {
        if GetAsyncKeyState(VK_CONTROL) as u16 & 0x8001 != 0 {
            return;
        }
        Sleep(20);
    }
}

/// The first-logon Welcome box, found by its title.
struct Desktop;
impl Shell for Desktop {
    fn welcome_up(&mut self) -> bool {
        unsafe { !FindWindowA(null(), b"Welcome\0".as_ptr()).is_null() }
    }
    fn close_welcome(&mut self) {
        unsafe {
            let w = FindWindowA(null(), b"Welcome\0".as_ptr());
            if !w.is_null() {
                PostMessageA(w, WM_CLOSE, 0, 0);
            }
        }
    }
    fn sleep(&mut self, ms: u32) {
        unsafe { Sleep(ms) }
    }
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    let ack = acked();
    // let the logon finish and the shell's own painting settle before drawing on top of it
    Sleep(30_000);
    // a Welcome box that opens after the scene would cover part of it and change the screen hash
    dismiss_welcome(&mut Desktop, WELCOME_WAIT_MS);
    GetAsyncKeyState(VK_CONTROL); // forget the Ctrl of the logon keys
    let hdc = GetDC(null_mut());
    let cx = GetDeviceCaps(hdc, 8);
    let cy = GetDeviceCaps(hdc, 10);
    let bpp = GetDeviceCaps(hdc, 12);
    let h = cy - 40; // the taskbar and its clock are kept out of the scene
    // the pointer is part of the screen but not of the scene: park it under the taskbar
    SetCursorPos(cx - 2, cy - 2);
    Sleep(2_000);
    let mut rows = [[0u32; 7]; 4];
    ExtEscape(hdc, ESC_RESET, 0, null(), 0, null_mut());

    // 1: one full-screen 8-bit image, a diagonal gradient through a grey colour table
    let bits = VirtualAlloc(null_mut(), (cx * h) as u32, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut u8;
    for y in 0..h {
        for x in 0..cx {
            *bits.add((y * cx + x) as usize) = (x / 5 + y / 3) as u8;
        }
    }
    let mut dib: Dib = core::mem::zeroed();
    dib.size = 40;
    dib.width = cx;
    dib.height = -h;
    dib.planes = 1;
    dib.bpp = 8;
    dib.used = 256;
    for i in 0..256u32 {
        dib.colors[i as usize] = i | (i << 8) | (i << 16);
    }
    SetDIBitsToDevice(hdc, 0, 0, cx as u32, h as u32, 0, 0, 0, h as u32, bits as *const c_void, &dib as *const _ as *const c_void, 0);
    part(hdc, &mut rows, 0);

    // 2: 1000 solid 64x64 fills in the static colours
    let mut rng = Rng(1);
    let cols = [0x0000_00u32, 0x0000_80, 0x00_80_00, 0x00_80_80, 0x80_00_00, 0x80_00_80, 0x80_80_00, 0xC0_C0_C0, 0x80_80_80,
        0x00_00_FF, 0x00_FF_00, 0x00_FF_FF, 0xFF_00_00, 0xFF_00_FF, 0xFF_FF_00, 0xFF_FF_FF];
    for i in 0..1000u32 {
        let b = CreateSolidBrush(cols[(i % 16) as usize]);
        let old = SelectObject(hdc, b);
        PatBlt(hdc, rng.next((cx - 64) as u32) as i32, rng.next((h - 64) as u32) as i32, 64, 64, PATCOPY);
        SelectObject(hdc, old);
        DeleteObject(b);
    }
    part(hdc, &mut rows, 1);

    // 3: 1000 screen-to-screen copies of 64x64
    for _ in 0..1000 {
        let sx = rng.next((cx - 64) as u32) as i32;
        let sy = rng.next((h - 64) as u32) as i32;
        let dx = rng.next((cx - 64) as u32) as i32;
        let dy = rng.next((h - 64) as u32) as i32;
        BitBlt(hdc, dx, dy, 64, 64, hdc, sx, sy, SRCCOPY);
    }
    part(hdc, &mut rows, 2);

    // 4: 500 lines of text in the system font, white on black
    SetBkMode(hdc, 2);
    SetBkColor(hdc, 0);
    SetTextColor(hdc, 0xFF_FF_FF);
    let text = *b"The quick brown fox jumps 0123";
    for i in 0..500u32 {
        let mut line = text;
        line[27] = b'0' + (i / 100 % 10) as u8;
        line[28] = b'0' + (i / 10 % 10) as u8;
        line[29] = b'0' + (i % 10) as u8;
        TextOutA(hdc, ((i * 37) % (cx as u32 - 260)) as i32, ((i * 16) % (h as u32 - 16)) as i32, line.as_ptr(), 30);
    }
    part(hdc, &mut rows, 3);

    // a white bar above the taskbar tells the host the scene is done
    let white = CreateSolidBrush(0xFF_FF_FF);
    SelectObject(hdc, white);
    PatBlt(hdc, cx - 124, h + 1, 100, 10, PATCOPY);
    GdiFlush();
    wait_ack(ack);
    // the pointer, parked at two known places: once it has settled a coloured bar tells the host to save the screen
    Sleep(6_000);
    for (i, &(x, y, colour)) in [(400, 300, 0x00_00_FF), (1000, 700, 0x00_FF_00)].iter().enumerate() {
        // VC2 takes Y at the next blank and iris recomposes on the write, before it: move twice so the frame shown is settled
        SetCursorPos(x + 8, y);
        Sleep(5_000);
        SetCursorPos(x, y);
        Sleep(8_000);
        SelectObject(hdc, CreateSolidBrush(colour));
        PatBlt(hdc, cx - 244 - 120 * i as i32, h + 1, 100, 10, PATCOPY);
        GdiFlush();
        wait_ack(ack);
        Sleep(8_000);
    }
    // the HAL then takes the screen for the counts
    Sleep(40_000);
    let mut o = Out { buf: [0; 640], n: 0, line: 0 };
    for (i, name) in ["image", "fills", "copies", "text"].iter().enumerate() {
        let r = rows[i];
        o.s("gdi ");
        o.s(name);
        for (k, v) in [("bus_writes", r[0]), ("bus_reads", r[1]), ("hw_fills", r[2]), ("hw_copies", r[3]), ("hw_text_runs", r[4]), ("pushes", r[5])] {
            o.kv(k, v);
        }
        say(&mut o);
    }
    let mut s = [0u32; 32];
    ExtEscape(hdc, ESC_STATS, 0, null(), 128, s.as_mut_ptr() as *mut u8);
    o.s("gdi pointer");
    for (k, v) in [("shapes", s[9]), ("moves", s[10]), ("declined", s[11]), ("board_rev", s[12]), ("planes", s[13])] {
        o.kv(k, v);
    }
    say(&mut o);
    o.s("gdi geometry");
    o.kv("cx", cx as u32);
    o.kv("cy", cy as u32);
    o.kv("bpp", bpp as u32);
    o.kv("numeric_lanes", rows[0][6]);
    say(&mut o);
    flush(hdc, &mut o);
    ReleaseDC(null_mut(), hdc);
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
