//! The DLL's own glue: the head, the allocator, the exports and the C library functions the compiler calls.
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;

use gl_core::icd::{register_geometry, HeadInfo, ProcessHeap};
use gl_core::span::SpanRaster;
use gl_core::{CpuPath, GeomState, GeomVertex, Geometry, Gl, PixelOp};
use kona::glsub::{window_body, CREATE, DELETE, DONE, SUBMIT, WINDOW, WINDOW_DOUBLE};
use kona::window::Rect;
use kona_gl::{Buffers, Config, Handle, TokenGeometry};

use crate::submit::bodies;

extern "C" {
    fn ExtEscape(hdc: *mut c_void, esc: i32, cbin: i32, pin: *const u8, cbout: i32, pout: *mut u8) -> i32;
    fn GetPixelFormat(hdc: *mut c_void) -> i32;
    fn WindowFromDC(hdc: *mut c_void) -> *mut c_void;
    fn GetClientRect(hwnd: *mut c_void, r: *mut [i32; 4]) -> i32;
    fn ClientToScreen(hwnd: *mut c_void, p: *mut [i32; 2]) -> i32;
}

#[global_allocator]
static HEAP: ProcessHeap = ProcessHeap;

#[no_mangle]
pub static GL_HEAD: HeadInfo = HeadInfo { vendor: "Origami", renderer: "Origami InfiniteReality tokens (konagl)", driver_version: 1, engine_frames: false };

const OPENGL_CMD: i32 = 0x1100;
const HEADER: usize = 16;

/// A context's end of the pipe: the back end that makes the words, the stream they collect in, and the id the display driver gave the
/// context. A flush or finish cuts what collected into `SUBMIT` escapes.
struct Board {
    be: TokenGeometry,
    handle: Handle,
    hdc: *mut c_void,
    ctx: u32,
    /// Whether the window's pixel format is double-buffered, and the window as the display driver was last told.
    double: bool,
    told: Option<Rect>,
}

impl Board {
    /// One `OPENGL_CMD`: the sub-escape in the header's first word (win32k fills in the rest), then the payload. Returns the display driver's answer.
    unsafe fn escape(&self, sub: u32, body: &[u8]) -> i32 {
        let mut b: Vec<u8> = Vec::with_capacity(HEADER + body.len());
        b.extend_from_slice(&sub.to_le_bytes());
        b.resize(HEADER, 0);
        b.extend_from_slice(body);
        ExtEscape(self.hdc, OPENGL_CMD, b.len() as i32, b.as_ptr(), 0, core::ptr::null_mut())
    }

    /// Tells the display driver where the window is, when it moved or changed size since the last time: it paints the window's display ID
    /// and the next switch-in sends the pipe the clip.
    unsafe fn place(&mut self) {
        let hwnd = WindowFromDC(self.hdc);
        let (mut r, mut o) = ([0i32; 4], [0i32; 2]);
        if hwnd.is_null() || GetClientRect(hwnd, &mut r) == 0 || ClientToScreen(hwnd, &mut o) == 0 {
            return;
        }
        let at = Rect { x: o[0], y: o[1], w: (r[2] - r[0]).max(1) as u32, h: (r[3] - r[1]).max(1) as u32 };
        if self.told == Some(at) {
            return;
        }
        let body = window_body(self.ctx, at, if self.double { WINDOW_DOUBLE } else { 0 });
        if self.escape(WINDOW, &body) == DONE {
            self.told = Some(at);
        }
    }

    fn submit(&mut self) {
        unsafe { self.place() };
        let words: Vec<u32> = self.handle.take_words();
        let wants_finish = self.handle.take_finish();
        // a run the check refuses is dropped whole, and so is what follows a run the display driver refuses
        let Ok(bodies) = bodies(self.ctx, &words, wants_finish) else { return };
        for b in bodies {
            if unsafe { self.escape(SUBMIT, &b) } != DONE {
                return;
            }
        }
    }
}

impl Geometry for Board {
    fn can(&self, st: &GeomState) -> bool {
        self.be.can(st)
    }

    fn state(&mut self, dirty: u32, st: &GeomState) {
        self.be.state(dirty, st);
    }

    fn begin(&mut self, mode: u32) {
        self.be.begin(mode);
    }

    fn vertex(&mut self, v: &GeomVertex) {
        self.be.vertex(v);
    }

    fn end(&mut self) {
        self.be.end();
    }

    fn clear(&mut self, mask: u32) {
        self.be.clear(mask);
    }

    fn pixels(&mut self, op: PixelOp) -> bool {
        self.be.pixels(op)
    }

    fn allows(&self, name: &str) -> bool {
        self.be.allows(name)
    }

    fn make_current(&mut self, hdc: *mut c_void, st: &GeomState) {
        self.hdc = hdc;
        self.told = None;
        self.be.make_current(hdc, st);
        unsafe { self.place() };
    }

    fn flush(&mut self) {
        self.be.flush();
        self.submit();
    }

    fn finish(&mut self) {
        self.be.finish();
        self.submit();
    }

    /// The display driver keeps 16 contexts; one that is not freed is lost to the process that made it.
    fn delete(&mut self) {
        if self.ctx != 0 {
            unsafe { self.escape(DELETE, &self.ctx.to_le_bytes()) };
        }
    }
}

/// A new context takes the pipe if the display driver gives it an id, and otherwise draws on the CPU path.
unsafe fn attach(hdc: *mut c_void, gl: &mut Gl<SpanRaster>) {
    // the pixel format the window was set to says which buffers the pipe is told to configure; a format we do not list sends none
    let format = GetPixelFormat(hdc);
    let buffers = kona::visual::words(format).map_or(Buffers::Omitted, Buffers::Config);
    let double = kona::visual::words(format).is_some_and(|w| w[3] == 1);
    let (be, handle) = TokenGeometry::new(Config { buffers });
    let mut board = Board { be, handle, hdc, ctx: 0, double, told: None };
    let id = board.escape(CREATE, &[]);
    if id <= 0 {
        return;
    }
    board.ctx = id as u32;
    gl.attach_geometry(Box::new(board), CpuPath::Skip);
}

// What rustc's final link would add for `alloc`: the build stops at objects, so the two symbols are defined here under
// the names the pinned nightly mangles them to (a toolchain bump shows as two undefined externals at link time).
#[export_name = "_RNvCsSpIW33BCx0_7___rustc35___rust_no_alloc_shim_is_unstable_v2"]
pub extern "C" fn no_alloc_shim_is_unstable() {}

#[export_name = "_RNvCsSpIW33BCx0_7___rustc26___rust_alloc_error_handler"]
pub extern "C" fn alloc_error_handler(_size: usize, _align: usize) -> ! {
    loop {}
}

#[no_mangle]
pub unsafe extern "system" fn DllEntryPoint(_h: *mut c_void, reason: u32, _r: *mut c_void) -> i32 {
    // DLL_PROCESS_ATTACH
    if reason == 1 {
        register_geometry(attach);
    }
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
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let (d, s) = (dst as *mut u8, src as *const u8);
    if (d as usize) < (s as usize) {
        for i in 0..n {
            *d.add(i) = *s.add(i);
        }
    } else {
        for i in (0..n).rev() {
            *d.add(i) = *s.add(i);
        }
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

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    for i in 0..n {
        let d = *(a as *const u8).add(i) as i32 - *(b as *const u8).add(i) as i32;
        if d != 0 {
            return d;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    memcmp(a, b, n)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
