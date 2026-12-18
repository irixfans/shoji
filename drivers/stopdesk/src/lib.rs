//! stopdesk.exe: draws a white bar above the taskbar and parks the pointer, waits for the host to save that screen and press
//! Ctrl, then asks the kernel for a shutdown hard error, which bug-checks. The blue STOP screen the HAL draws then replaces the
//! desktop; the host saves it. With no `ack` on the command line the program waits a fixed minute instead. With `busy` a
//! second thread pushes images and fills the whole time, so the stop lands in the middle of the display driver's drawing.
//! With `cut` the display driver is first asked to leave a command half-written on the board (a header with no operands).
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

type Hdc = *mut c_void;
type Handle = *mut c_void;

extern "C" {
    fn GetDC(hwnd: Handle) -> Hdc;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn PatBlt(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SelectObject(hdc: Hdc, obj: Handle) -> Handle;
    fn GdiFlush() -> i32;
    fn ExtEscape(hdc: Hdc, esc: i32, cbin: i32, pin: *const u8, cbout: i32, pout: *mut u8) -> i32;
    fn GetDeviceCaps(hdc: Hdc, index: i32) -> i32;
    fn Sleep(ms: u32);
    fn GetCommandLineA() -> *const u8;
    fn CreateThread(attr: *mut c_void, stack: u32, f: unsafe extern "system" fn(*mut c_void) -> u32, arg: *mut c_void, flags: u32,
        id: *mut u32) -> Handle;
    fn VirtualAlloc(addr: *mut c_void, size: u32, kind: u32, protect: u32) -> *mut c_void;
    fn SetDIBitsToDevice(hdc: Hdc, x: i32, y: i32, w: u32, h: u32, sx: i32, sy: i32, start: u32, lines: u32,
        bits: *const c_void, bmi: *const c_void, usage: u32) -> i32;
    fn ExitProcess(code: u32) -> !;
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, current_thread: u8, was_enabled: *mut u8) -> i32;
    fn NtRaiseHardError(status: i32, params: u32, mask: u32, args: *const u32, options: u32, response: *mut u32) -> i32;
}

const PATCOPY: u32 = 0x00F0_0021;
const VK_CONTROL: i32 = 0x11;
/// The display driver's test escape (`gdi-core`'s `ESC_CUT`); only `odsy-cut.dll` and `mgras-cut.dll` answer it.
const ESC_CUT: i32 = 0x1F04;
const SE_SHUTDOWN_PRIVILEGE: u32 = 19;
const OPTION_SHUTDOWN_SYSTEM: u32 = 6;
/// STATUS_SYSTEM_PROCESS_TERMINATED, the status the kernel's own csrss-death bug check carries.
const STATUS: i32 = 0xC000_021Au32 as i32;
/// Where the pointer waits: left of centre and low, over a part of the STOP screen that has no text.
const POINTER: (i32, i32) = (200, 700);

/// Whether the command line has `word` in it. Each test stops at the string's end, so nothing past it is read.
unsafe fn has(word: &[u8]) -> bool {
    let mut p = GetCommandLineA();
    while *p != 0 {
        let mut i = 0;
        while i < word.len() && *p.add(i) == word[i] {
            i += 1;
        }
        if i == word.len() {
            return true;
        }
        p = p.add(1);
    }
    false
}

/// A 40-byte header and a 256-entry grey table, as GDI takes an 8-bit DIB.
#[repr(C)]
struct Dib {
    head: [u32; 3],
    planes: u16,
    bpp: u16,
    rest: [u32; 6],
    colors: [u32; 256],
}

/// Pushes a 1280 by 64 image and fills a block, over and over, on the screen DC.
unsafe extern "system" fn repaint(hdc: *mut c_void) -> u32 {
    let bits = VirtualAlloc(null_mut(), 1280 * 64, 0x3000, 4) as *mut u8;
    let mut dib: Dib = core::mem::zeroed();
    dib.head = [40, 1280, -64i32 as u32];
    dib.planes = 1;
    dib.bpp = 8;
    dib.rest[4] = 256;
    for i in 0..256u32 {
        dib.colors[i as usize] = i | i << 8 | i << 16;
    }
    let mut n = 0u32;
    loop {
        for i in 0..1280 * 64 {
            *bits.add(i) = (i as u32 / 7 + n) as u8;
        }
        SetDIBitsToDevice(hdc, 0, (n % 12) as i32 * 64, 1280, 64, 0, 0, 0, 64, bits as *const c_void, &dib as *const _ as *const c_void, 0);
        PatBlt(hdc, 300, (n % 12) as i32 * 64, 600, 40, PATCOPY);
        n = n.wrapping_add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    let ack = has(b"ack");
    // let the logon finish and the shell's own painting settle first
    Sleep(30_000);
    GetAsyncKeyState(VK_CONTROL); // forget the Ctrl of the logon keys
    let hdc = GetDC(null_mut());
    let (cx, cy) = (GetDeviceCaps(hdc, 8), GetDeviceCaps(hdc, 10));
    SetCursorPos(POINTER.0 + 8, POINTER.1);
    Sleep(5_000);
    SetCursorPos(POINTER.0, POINTER.1);
    Sleep(8_000);
    SelectObject(hdc, CreateSolidBrush(0xFF_FF_FF));
    PatBlt(hdc, cx - 124, cy - 39, 100, 10, PATCOPY);
    GdiFlush();
    if ack {
        for _ in 0..30_000 {
            if GetAsyncKeyState(VK_CONTROL) as u16 & 0x8001 != 0 {
                break;
            }
            Sleep(20);
        }
    } else {
        Sleep(60_000);
    }
    if has(b"busy") {
        CreateThread(null_mut(), 0, repaint, hdc, 0, null_mut());
        Sleep(600);
    }
    if has(b"cut") {
        // the display driver leaves a command half-written, then the kernel stops
        ExtEscape(hdc, ESC_CUT, 0, null_mut(), 0, null_mut());
    }
    let mut was = 0u8;
    RtlAdjustPrivilege(SE_SHUTDOWN_PRIVILEGE, 1, 0, &mut was);
    let mut response = 0u32;
    NtRaiseHardError(STATUS, 0, 0, core::ptr::null(), OPTION_SHUTDOWN_SYSTEM, &mut response);
    ExitProcess(1)
}

// No C runtime is linked: the compiler's block fills call this.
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
