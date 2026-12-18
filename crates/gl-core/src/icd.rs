//! The NT 4.0 user-mode half of an installable client driver, shared by every head's ICD DLL: the fourteen `Drv*` exports
//! `opengl32` calls, a [`Gl`] per context, the 336-entry dispatch table `DrvSetContext` returns (every GL 1.1 function
//! this crate implements, and a stub that raises `GL_INVALID_OPERATION` for the rest), and the escapes that carry a
//! finished frame to the display DLL, which puts it on the screen at `SwapBuffers`.
//!
//! One context is current at a time (the table points at one `Gl`); contexts are not shared between threads or processes.
//! A head whose board transforms and rasterises itself registers a [`GeometryHook`] from its `DllEntryPoint`; the hook attaches
//! a [`crate::Geometry`] back end to each new context, and frames it draws never reach the CPU path or the frame transport.
//! Frames it refuses, and every frame of a head with no hook, take the path below.
//!
//! Floating-point arguments use the o32 hard-float convention, so the DLL builds for the `mipsel-nt-user` target.
//!
//! Sources: Microsoft's *OpenGL Installable Client Driver Reference Guide* (the exports, `OPENGL_GETINFO`, the registry;
//! established), the loader probe in the graphics notebook (the call order and the table's shape; observed), and the
//! dispatch slots read from `opengl32.dll`'s stubs ([`crate::slots`]).
#![allow(non_snake_case, clippy::missing_safety_doc)]

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;

use crate::consts::*;
use crate::slots::{slot, SLOT_COUNT};
use crate::span::{visible_part, SpanRaster};
use crate::Gl;

extern "C" {
    fn GetProcessHeap() -> *mut c_void;
    fn HeapAlloc(heap: *mut c_void, flags: u32, n: usize) -> *mut c_void;
    fn HeapFree(heap: *mut c_void, flags: u32, p: *mut c_void) -> i32;
    fn WindowFromDC(hdc: *mut c_void) -> *mut c_void;
    fn GetClientRect(hwnd: *mut c_void, r: *mut [i32; 4]) -> i32;
    fn ClientToScreen(hwnd: *mut c_void, p: *mut [i32; 2]) -> i32;
    fn ExtEscape(hdc: *mut c_void, esc: i32, cbin: i32, pin: *const u8, cbout: i32, pout: *mut u8) -> i32;
}

/// The global allocator of an ICD DLL: the process heap, whose blocks are 8-byte aligned.
pub struct ProcessHeap;

unsafe impl GlobalAlloc for ProcessHeap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.align() > 8 {
            return core::ptr::null_mut();
        }
        HeapAlloc(GetProcessHeap(), 0, l.size()) as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        HeapFree(GetProcessHeap(), 0, p as *mut c_void);
    }
}

/// What a head's ICD says about itself; the DLL defines `GL_HEAD`.
pub struct HeadInfo {
    pub vendor: &'static str,
    pub renderer: &'static str,
    /// The driver version `OPENGL_GETINFO` reports and `DrvValidateVersion` checks.
    pub driver_version: u32,
    /// Whether frames the chip takes go to it as engine ops unless the application says otherwise (`glOrigamiHardware(1)`). A head
    /// sets this only where its display driver keeps the GDI mirror in step with those frames.
    pub engine_frames: bool,
}

extern "Rust" {
    static GL_HEAD: HeadInfo;
}

/// Called for each new context with its window's DC and the context; it attaches a geometry back end
/// ([`Gl::attach_geometry`]), or leaves the context to the CPU path, for instance when the board is not ready.
pub type GeometryHook = unsafe fn(hdc: *mut c_void, gl: &mut Gl<SpanRaster>);

/// The registered hook, as an address; `usize::MAX` for none, so the static is initialised data and not .bss.
static mut GEOMETRY_HOOK: usize = usize::MAX;

/// Registers the head's geometry hook; call it from `DllEntryPoint` before any context is created.
pub fn register_geometry(hook: GeometryHook) {
    // SAFETY: the DLL's entry point runs before any other thread of the process can call into the ICD
    unsafe { core::ptr::write_volatile(core::ptr::addr_of_mut!(GEOMETRY_HOOK), hook as usize) }
}

const OPENGL_CMD: i32 = 0x1100;
const SURFACE: u32 = 0x40;
const PIXELS: u32 = 0x41;
const STREAM: u32 = 0x42;
/// `SURFACE`'s fifth word: the display driver draws the frame from span-stream ops and keeps no pixels.
const SURFACE_STREAM: u32 = 1;
/// Asks whether the display DLL's chip draws triangles itself; the escape returns the screen's size, width | height << 16, if it
/// does, else 0.
const ENGINE: u32 = 0x43;
/// Asks whether that chip also holds textures for the frame; the escape returns 1 if so.
const ENGINE_TEXTURES: u32 = 0x44;
const HEADER: usize = 16;
/// Pixels travel in escapes of at most this many bytes.
const CHUNK: usize = 8192;

struct Ctx {
    gl: Gl<SpanRaster>,
    hdc: *mut c_void,
    seen: u32,
    escapes: u32,
    uploads: u32,
    rows: u32,
    flushes: u32,
    /// Span-stream escapes sent, and frames the stream drew.
    streams: u32,
    drawn: u32,
    /// Whether the display DLL's chip draws triangles (asked once at creation), whether the application allows it
    /// (`GL_HEAD.engine_frames` until `glOrigamiHardware` sets it), and the frames and triangles that went to it.
    engine: bool,
    engine_allowed: bool,
    /// Whether the chip holds textures (asked once at creation).
    engine_tex: bool,
    eng_frames: u32,
    eng_tris: u32,
}

/// Non-zero, so the statics are initialised data and not .bss, which the image check refuses.
static mut CUR: *mut Ctx = usize::MAX as *mut Ctx;
static mut TABLE_PENDING: u32 = 1;
/// 1 while the table holds every entry, 0 once a context's mask stubbed some. Non-zero to start, so it is initialised data and not .bss.
static mut TABLE_PLAIN: u32 = 1;
static mut TABLE: Table = Table { size: SLOT_COUNT as u32, procs: [Some(nop); SLOT_COUNT] };

type Proc = Option<unsafe extern "C" fn()>;

/// What `DrvSetContext` returns: the number of entries, then the entries.
#[repr(C)]
struct Table {
    size: u32,
    procs: [Proc; SLOT_COUNT],
}

fn cur() -> Option<&'static mut Ctx> {
    // SAFETY: one context is current at a time and the ICD is called from one thread at a time (see the module notes)
    unsafe {
        let p = CUR;
        if p as usize == usize::MAX {
            None
        } else {
            Some(&mut *p)
        }
    }
}

unsafe extern "C" fn nop() {
    if let Some(c) = cur() {
        c.gl.unsupported();
    }
}

/// The client area of the window a DC draws to: screen position and size.
unsafe fn geometry(hdc: *mut c_void) -> Option<(i32, i32, i32, i32)> {
    let hwnd = WindowFromDC(hdc);
    if hwnd.is_null() {
        return None;
    }
    let mut r = [0i32; 4];
    let mut o = [0i32; 2];
    if GetClientRect(hwnd, &mut r) == 0 || ClientToScreen(hwnd, &mut o) == 0 {
        return None;
    }
    Some((o[0], o[1], (r[2] - r[0]).max(1), (r[3] - r[1]).max(1)))
}

/// One `OPENGL_CMD`: the sub-escape in the header's first word (win32k fills in the rest), then the payload.
unsafe fn escape(c: &mut Ctx, sub: u32, body: &[u8]) -> bool {
    escape_ret(c, sub, body) > 0
}

/// [`escape`], returning the display DLL's answer.
unsafe fn escape_ret(c: &mut Ctx, sub: u32, body: &[u8]) -> i32 {
    let mut b: Vec<u8> = Vec::with_capacity(HEADER + body.len());
    b.extend_from_slice(&sub.to_le_bytes());
    b.resize(HEADER, 0);
    b.extend_from_slice(body);
    c.escapes += 1;
    ExtEscape(c.hdc, OPENGL_CMD, b.len() as i32, b.as_ptr(), 0, core::ptr::null_mut())
}

/// Sends what was drawn since the last time to the display DLL: the span stream when the DLL draws spans, else the whole
/// colour buffer, top row first. A DLL that does not take the stream gets the buffer, which the CPU rasteriser keeps whole.
unsafe fn present(c: &mut Ctx, wait: bool) {
    c.flushes += 1;
    // a frame the geometry back end drew is on the board already: there is no CPU frame to send
    if c.gl.end_frame(wait) {
        c.seen = c.gl.stats_total();
        return;
    }
    let s = c.gl.stats_total();
    if s == c.seen {
        return;
    }
    let Some((x, y, w, h)) = geometry(c.hdc) else { return };
    if (w as u32, h as u32) != c.gl.size() {
        c.gl.resize(w as u32, h as u32);
        return;
    }
    let mut head = Vec::new();
    for v in [x as u32, y as u32, w as u32, h as u32] {
        head.extend_from_slice(&v.to_le_bytes());
    }
    if c.gl.hw_enabled() {
        let mut stream_head = head.clone();
        stream_head.extend_from_slice(&SURFACE_STREAM.to_le_bytes());
        if send_stream(c, &stream_head, [x, y, w, h]) {
            c.drawn += 1;
            c.seen = s;
            return;
        }
        // the display DLL cannot draw spans: the stream is gone, so the whole frame goes as pixels, and stays that way
        c.gl.hw_enable(false);
    }
    upload(c, &head, w, h, s);
}

unsafe fn send_stream(c: &mut Ctx, head: &[u8], win: [i32; 4]) -> bool {
    if !escape(c, SURFACE, head) {
        return false;
    }
    c.gl.hw_flush();
    // a frame of nothing but triangles the chip takes goes as its ops, and its span ops are dropped; any other frame, spans
    let tris = c.gl.hw_engine_triangles();
    // the screen's size, asked each frame: triangles reach the engine only inside the window's part on the screen
    let size = if c.engine && c.engine_allowed { escape_ret(c, ENGINE, &[]) } else { 0 };
    let visible = if size > 0 { visible_part(win, (size & 0xffff, size >> 16)) } else { [0, 0, -1, -1] };
    if let Some(mut ops) = c.gl.hw_take_engine(visible) {
        while !ops.is_empty() {
            let part = Gl::<SpanRaster>::hw_split(&mut ops, CHUNK / 4);
            let mut b: Vec<u8> = Vec::with_capacity(part.len() * 4);
            for w in &part {
                b.extend_from_slice(&w.to_le_bytes());
            }
            if !escape(c, STREAM, &b) {
                return false;
            }
            c.streams += 1;
        }
        c.eng_frames += 1;
        c.eng_tris += tris;
        return true;
    }
    while c.gl.hw_pending() > 0 {
        let ops = c.gl.hw_take(CHUNK / 4);
        let mut b: Vec<u8> = Vec::with_capacity(ops.len() * 4);
        for w in &ops {
            b.extend_from_slice(&w.to_le_bytes());
        }
        if !escape(c, STREAM, &b) {
            return false;
        }
        c.streams += 1;
    }
    true
}

unsafe fn upload(c: &mut Ctx, head: &[u8], w: i32, h: i32, seen: u32) {
    if !escape(c, SURFACE, head) {
        return;
    }
    let per = (CHUNK / (w as usize * 4)).max(1);
    let mut row = 0usize;
    while row < h as usize {
        let n = per.min(h as usize - row);
        let mut b: Vec<u8> = Vec::with_capacity(8 + n * w as usize * 4);
        for v in [row as u32, n as u32] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for t in row..row + n {
            // GL row 0 is the bottom; the screen's is the top
            let r = (h as usize - 1 - t) * w as usize;
            for p in &c.gl.pixels()[r..r + w as usize] {
                b.extend_from_slice(&p.to_le_bytes());
            }
        }
        if !escape(c, PIXELS, &b) {
            return;
        }
        c.rows += n as u32;
        row += n;
    }
    c.uploads += 1;
    c.seen = seen;
}

// ---- the Drv entry points

#[no_mangle]
pub unsafe extern "C" fn DrvValidateVersion(v: u32) -> i32 {
    (v == GL_HEAD.driver_version) as i32
}

#[no_mangle]
pub unsafe extern "C" fn DrvSetCallbackProcs(_n: i32, _procs: *const c_void) {}

unsafe fn create(hdc: *mut c_void) -> *mut c_void {
    let Some((_, _, w, h)) = geometry(hdc) else { return core::ptr::null_mut() };
    let mut c = Box::new(Ctx { gl: Gl::new_spans(w as u32, h as u32, GL_HEAD.vendor, GL_HEAD.renderer), hdc, seen: 0, escapes: 0, uploads: 0, rows: 0, flushes: 0, streams: 0, drawn: 0, engine: false, engine_allowed: GL_HEAD.engine_frames, engine_tex: false, eng_frames: 0, eng_tris: 0 });
    c.gl.hw_enable(true);
    c.engine = escape(&mut c, ENGINE, &[]);
    c.engine_tex = c.engine && escape(&mut c, ENGINE_TEXTURES, &[]);
    c.gl.hw_engine(c.engine && c.engine_allowed);
    c.gl.hw_engine_textures(c.engine_tex);
    let hook = core::ptr::read_volatile(core::ptr::addr_of!(GEOMETRY_HOOK));
    if hook != usize::MAX {
        core::mem::transmute::<usize, GeometryHook>(hook)(hdc, &mut c.gl);
    }
    Box::into_raw(c) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn DrvCreateContext(hdc: *mut c_void) -> *mut c_void {
    create(hdc)
}

#[no_mangle]
pub unsafe extern "C" fn DrvCreateLayerContext(hdc: *mut c_void, layer: i32) -> *mut c_void {
    if layer == 0 {
        create(hdc)
    } else {
        core::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn DrvDeleteContext(rc: *mut c_void) -> i32 {
    if rc.is_null() {
        return 0;
    }
    if CUR as *mut c_void == rc {
        CUR = usize::MAX as *mut Ctx;
    }
    drop(Box::from_raw(rc as *mut Ctx));
    1
}

#[no_mangle]
pub unsafe extern "C" fn DrvSetContext(hdc: *mut c_void, rc: *mut c_void, _set_proc_table: *const c_void) -> *const c_void {
    if rc.is_null() {
        return core::ptr::null();
    }
    CUR = rc as *mut Ctx;
    let c = &mut *CUR;
    // volatile: LLVM would otherwise shrink a flag that only goes 1 to 0 into a zero-initialised byte, which is .bss
    let pending = core::ptr::read_volatile(core::ptr::addr_of!(TABLE_PENDING)) != 0;
    // the table is the process's: a context with a mask stubs its slots, and the next one without gets them back
    if pending || c.gl.has_geometry() || core::ptr::read_volatile(core::ptr::addr_of!(TABLE_PLAIN)) == 0 {
        fill_table();
        apply_mask(&c.gl);
        core::ptr::write_volatile(core::ptr::addr_of_mut!(TABLE_PENDING), 0);
    }
    c.hdc = hdc;
    if let Some((_, _, w, h)) = geometry(hdc) {
        if (w as u32, h as u32) != c.gl.size() {
            c.gl.resize(w as u32, h as u32);
        }
    }
    c.gl.make_current(hdc);
    core::ptr::addr_of!(TABLE) as *const c_void
}

#[no_mangle]
pub unsafe extern "C" fn DrvReleaseContext(rc: *mut c_void) -> i32 {
    if CUR as *mut c_void == rc {
        present(&mut *CUR, false);
        CUR = usize::MAX as *mut Ctx;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn DrvCopyContext(_src: *mut c_void, _dst: *mut c_void, _mask: u32) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn DrvShareLists(_a: *mut c_void, _b: *mut c_void) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn DrvDescribeLayerPlane(_hdc: *mut c_void, _fmt: i32, _plane: i32, _n: u32, _p: *mut c_void) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn DrvSetLayerPaletteEntries(_hdc: *mut c_void, _plane: i32, _start: i32, _n: i32, _c: *const u32) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn DrvGetLayerPaletteEntries(_hdc: *mut c_void, _plane: i32, _start: i32, _n: i32, _c: *mut u32) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn DrvRealizeLayerPalette(_hdc: *mut c_void, _plane: i32, _realize: i32) -> i32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn DrvSwapLayerBuffers(_hdc: *mut c_void, _planes: u32) -> i32 {
    0
}

/// Writes seventeen counters: escapes sent, frames uploaded, rows uploaded, flushes, then the pipeline's triangles, lines,
/// points, fragments, clears and vertices, then the span stream's escapes, frames drawn by it, fills, pixel runs and the
/// pixels in them, then the frames sent as engine ops and the triangles in them. A test hook (features `nt` and `test-hooks`), found by `wglGetProcAddress("glGetOrigamiStats")`.
#[cfg(any(feature = "nt", feature = "test-hooks"))]
unsafe extern "C" fn stats(out: *mut u32) {
    if let Some(c) = cur() {
        let s = c.gl.stats_sum();
        let h = c.gl.hw_stats();
        let v = [c.escapes, c.uploads, c.rows, c.flushes, s.triangles, s.lines, s.points, s.fragments, s.clears, s.vertices, c.streams, c.drawn, h.fills, h.runs, h.run_pixels, c.eng_frames, c.eng_tris];
        for (i, x) in v.iter().enumerate() {
            out.add(i).write(*x);
        }
    }
}

/// `glOrigamiHardware(mode)`, a test hook: 0 sends whole frames as pixels, 1 span streams only, 2 also engine ops where the
/// chip takes the frame (the default of a head with `engine_frames`). The next flush repaints the whole window.
#[cfg(any(feature = "nt", feature = "test-hooks"))]
unsafe extern "C" fn hardware(mode: u32) {
    if let Some(c) = cur() {
        c.engine_allowed = mode > 1;
        c.gl.hw_enable(mode != 0);
        c.gl.hw_engine(c.engine && c.engine_allowed);
        c.gl.hw_engine_textures(c.engine_tex);
        c.seen = c.seen.wrapping_sub(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn DrvGetProcAddress(name: *const u8) -> *const c_void {
    #[cfg(any(feature = "nt", feature = "test-hooks"))]
    {
        fn is(name: *const u8, want: &[u8]) -> bool {
            want.iter().enumerate().all(|(i, w)| unsafe { *name.add(i) } == *w)
        }
        if is(name, b"glGetOrigamiStats\0") {
            return stats as *const c_void;
        }
        if is(name, b"glOrigamiHardware\0") {
            return hardware as *const c_void;
        }
    }
    let _ = name;
    core::ptr::null()
}

// ---- the dispatch table

macro_rules! gl {
    ($name:ident ( $($a:ident : $t:ty),* ) |$g:ident| $body:expr) => {
        unsafe extern "C" fn $name($($a: $t),*) {
            if let Some(c) = cur() {
                let $g = &mut c.gl;
                $body;
            }
        }
    };
    ($name:ident ( $($a:ident : $t:ty),* ) -> $r:ty = $none:expr, |$g:ident| $body:expr) => {
        unsafe extern "C" fn $name($($a: $t),*) -> $r {
            match cur() {
                Some(c) => {
                    let $g = &mut c.gl;
                    $body
                }
                None => $none,
            }
        }
    };
}

/// `$name` and the `v` form taking a pointer to the same values, for floats and doubles.
macro_rules! gl_vec {
    ($name:ident, $namev:ident, $t:ty, $n:tt, |$g:ident, $v:ident| $body:expr) => {
        unsafe extern "C" fn $namev(p: *const $t) {
            if let Some(c) = cur() {
                let $g = &mut c.gl;
                let $v: [$t; $n] = core::array::from_fn(|i| p.add(i).read());
                $body;
            }
        }
    };
}

gl!(glBegin(m: u32) |g| g.begin(m));
gl!(glEnd() |g| g.end());
unsafe extern "C" fn glFlush() {
    if let Some(c) = cur() {
        present(c, false);
    }
}
unsafe extern "C" fn glFinish() {
    if let Some(c) = cur() {
        present(c, true);
    }
}
gl!(glClear(m: u32) |g| g.clear(m));
gl!(glClearColor(r: f32, g_: f32, b: f32, a: f32) |g| g.clear_color(r, g_, b, a));
gl!(glClearDepth(d: f64) |g| g.clear_depth(d as f32));
gl!(glDepthFunc(f: u32) |g| g.depth_func(f));
gl!(glDepthMask(on: u8) |g| g.depth_mask(on != 0));
gl!(glDepthRange(n: f64, f: f64) |g| g.depth_range(n as f32, f as f32));
gl!(glEnable(c: u32) |g| g.enable(c));
gl!(glDisable(c: u32) |g| g.disable(c));
gl!(glIsEnabled(c: u32) -> u8 = 0, |g| g.is_enabled(c) as u8);
gl!(glGetError() -> u32 = 0, |g| g.get_error());
unsafe extern "C" fn glGetString(n: u32) -> *const u8 {
    // NUL-terminated copies of the head's strings, made once
    static mut STRS: [*const u8; 4] = [usize::MAX as *const u8; 4];
    let Some(c) = cur() else { return core::ptr::null() };
    let Some(s) = c.gl.get_string(n) else {
        c.gl.err_enum();
        return core::ptr::null();
    };
    let i = (n - VENDOR) as usize;
    if STRS[i] as usize == usize::MAX {
        let mut v = Vec::with_capacity(s.len() + 1);
        v.extend_from_slice(s.as_bytes());
        v.push(0);
        STRS[i] = Box::leak(v.into_boxed_slice()).as_ptr();
    }
    STRS[i]
}
gl!(glViewport(x: i32, y: i32, w: i32, h: i32) |g| g.viewport(x, y, w, h));
gl!(glScissor(x: i32, y: i32, w: i32, h: i32) |g| g.scissor(x, y, w, h));
gl!(glShadeModel(m: u32) |g| g.shade_model(m));
gl!(glCullFace(m: u32) |g| g.cull_face(m));
gl!(glFrontFace(m: u32) |g| g.front_face(m));
gl!(glBlendFunc(s: u32, d: u32) |g| g.blend_func(s, d));
gl!(glPointSize(s: f32) |g| g.point_size(s));
// line width, hints and the read and draw buffers change nothing here: lines are one pixel, the colour buffer is the back buffer
gl!(glLineWidth(_w: f32) |g| { let _ = g; });
gl!(glHint(_t: u32, _m: u32) |g| { let _ = g; });
gl!(glDrawBuffer(_m: u32) |g| { let _ = g; });
gl!(glReadBuffer(_m: u32) |g| { let _ = g; });

gl!(glMatrixMode(m: u32) |g| g.matrix_mode(m));
gl!(glLoadIdentity() |g| g.load_identity());
gl!(glPushMatrix() |g| g.push_matrix());
gl!(glPopMatrix() |g| g.pop_matrix());
gl!(glLoadMatrixf(m: *const f32) |g| g.load_matrix(&core::array::from_fn(|i| m.add(i).read())));
gl!(glMultMatrixf(m: *const f32) |g| g.mult_matrix(&core::array::from_fn(|i| m.add(i).read())));
gl!(glLoadMatrixd(m: *const f64) |g| g.load_matrix(&core::array::from_fn(|i| m.add(i).read() as f32)));
gl!(glMultMatrixd(m: *const f64) |g| g.mult_matrix(&core::array::from_fn(|i| m.add(i).read() as f32)));
gl!(glTranslatef(x: f32, y: f32, z: f32) |g| g.translate(x, y, z));
gl!(glTranslated(x: f64, y: f64, z: f64) |g| g.translate(x as f32, y as f32, z as f32));
gl!(glScalef(x: f32, y: f32, z: f32) |g| g.scale(x, y, z));
gl!(glScaled(x: f64, y: f64, z: f64) |g| g.scale(x as f32, y as f32, z as f32));
gl!(glRotatef(a: f32, x: f32, y: f32, z: f32) |g| g.rotate(a, x, y, z));
gl!(glRotated(a: f64, x: f64, y: f64, z: f64) |g| g.rotate(a as f32, x as f32, y as f32, z as f32));
gl!(glOrtho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) |g| g.ortho(l as f32, r as f32, b as f32, t as f32, n as f32, f as f32));
gl!(glFrustum(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) |g| g.frustum(l as f32, r as f32, b as f32, t as f32, n as f32, f as f32));

gl!(glVertex2f(x: f32, y: f32) |g| g.vertex4(x, y, 0.0, 1.0));
gl!(glVertex3f(x: f32, y: f32, z: f32) |g| g.vertex4(x, y, z, 1.0));
gl!(glVertex4f(x: f32, y: f32, z: f32, w: f32) |g| g.vertex4(x, y, z, w));
gl!(glVertex2d(x: f64, y: f64) |g| g.vertex4(x as f32, y as f32, 0.0, 1.0));
gl!(glVertex3d(x: f64, y: f64, z: f64) |g| g.vertex4(x as f32, y as f32, z as f32, 1.0));
gl!(glVertex4d(x: f64, y: f64, z: f64, w: f64) |g| g.vertex4(x as f32, y as f32, z as f32, w as f32));
gl!(glVertex2i(x: i32, y: i32) |g| g.vertex4(x as f32, y as f32, 0.0, 1.0));
gl!(glVertex3i(x: i32, y: i32, z: i32) |g| g.vertex4(x as f32, y as f32, z as f32, 1.0));
gl_vec!(glVertex2f, glVertex2fv, f32, 2, |g, v| g.vertex4(v[0], v[1], 0.0, 1.0));
gl_vec!(glVertex3f, glVertex3fv, f32, 3, |g, v| g.vertex4(v[0], v[1], v[2], 1.0));
gl_vec!(glVertex4f, glVertex4fv, f32, 4, |g, v| g.vertex4(v[0], v[1], v[2], v[3]));
gl_vec!(glVertex2d, glVertex2dv, f64, 2, |g, v| g.vertex4(v[0] as f32, v[1] as f32, 0.0, 1.0));
gl_vec!(glVertex3d, glVertex3dv, f64, 3, |g, v| g.vertex4(v[0] as f32, v[1] as f32, v[2] as f32, 1.0));
gl_vec!(glVertex4d, glVertex4dv, f64, 4, |g, v| g.vertex4(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32));
gl_vec!(glVertex2i, glVertex2iv, i32, 2, |g, v| g.vertex4(v[0] as f32, v[1] as f32, 0.0, 1.0));
gl_vec!(glVertex3i, glVertex3iv, i32, 3, |g, v| g.vertex4(v[0] as f32, v[1] as f32, v[2] as f32, 1.0));

gl!(glColor3f(r: f32, g_: f32, b: f32) |g| g.color4(r, g_, b, 1.0));
gl!(glColor4f(r: f32, g_: f32, b: f32, a: f32) |g| g.color4(r, g_, b, a));
gl!(glColor3d(r: f64, g_: f64, b: f64) |g| g.color4(r as f32, g_ as f32, b as f32, 1.0));
gl!(glColor4d(r: f64, g_: f64, b: f64, a: f64) |g| g.color4(r as f32, g_ as f32, b as f32, a as f32));
gl!(glColor3ub(r: u8, g_: u8, b: u8) |g| g.color4(r as f32 / 255.0, g_ as f32 / 255.0, b as f32 / 255.0, 1.0));
gl!(glColor4ub(r: u8, g_: u8, b: u8, a: u8) |g| g.color4(r as f32 / 255.0, g_ as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0));
gl_vec!(glColor3f, glColor3fv, f32, 3, |g, v| g.color4(v[0], v[1], v[2], 1.0));
gl_vec!(glColor4f, glColor4fv, f32, 4, |g, v| g.color4(v[0], v[1], v[2], v[3]));
gl_vec!(glColor3d, glColor3dv, f64, 3, |g, v| g.color4(v[0] as f32, v[1] as f32, v[2] as f32, 1.0));
gl_vec!(glColor4d, glColor4dv, f64, 4, |g, v| g.color4(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32));
gl_vec!(glColor3ub, glColor3ubv, u8, 3, |g, v| g.color4(v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, 1.0));
gl_vec!(glColor4ub, glColor4ubv, u8, 4, |g, v| g.color4(v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, v[3] as f32 / 255.0));

gl!(glNormal3f(x: f32, y: f32, z: f32) |g| g.normal3(x, y, z));
gl!(glNormal3d(x: f64, y: f64, z: f64) |g| g.normal3(x as f32, y as f32, z as f32));
gl_vec!(glNormal3f, glNormal3fv, f32, 3, |g, v| g.normal3(v[0], v[1], v[2]));
gl_vec!(glNormal3d, glNormal3dv, f64, 3, |g, v| g.normal3(v[0] as f32, v[1] as f32, v[2] as f32));
gl!(glTexCoord2f(s: f32, t: f32) |g| g.tex_coord2(s, t));
gl!(glTexCoord2d(s: f64, t: f64) |g| g.tex_coord2(s as f32, t as f32));
gl_vec!(glTexCoord2f, glTexCoord2fv, f32, 2, |g, v| g.tex_coord2(v[0], v[1]));
gl_vec!(glTexCoord2d, glTexCoord2dv, f64, 2, |g, v| g.tex_coord2(v[0] as f32, v[1] as f32));

fn four(p: *const f32, n: usize) -> [f32; 4] {
    let mut v = [0.0; 4];
    for (i, o) in v.iter_mut().enumerate().take(n) {
        *o = unsafe { p.add(i).read() };
    }
    v
}

gl!(glLightf(l: u32, p: u32, v: f32) |g| g.light(l, p, &[v]));
gl!(glLighti(l: u32, p: u32, v: i32) |g| g.light(l, p, &[v as f32]));
gl!(glLightfv(l: u32, p: u32, v: *const f32) |g| g.light(l, p, &four(v, if p == POSITION || p == AMBIENT || p == DIFFUSE || p == SPECULAR { 4 } else { 1 })));
gl!(glLightModelf(p: u32, v: f32) |g| g.light_model(p, &[v]));
gl!(glLightModeli(p: u32, v: i32) |g| g.light_model(p, &[v as f32]));
gl!(glLightModelfv(p: u32, v: *const f32) |g| g.light_model(p, &four(v, if p == LIGHT_MODEL_AMBIENT { 4 } else { 1 })));
gl!(glMaterialf(f: u32, p: u32, v: f32) |g| g.material(f, p, &[v]));
gl!(glMateriali(f: u32, p: u32, v: i32) |g| g.material(f, p, &[v as f32]));
gl!(glMaterialfv(f: u32, p: u32, v: *const f32) |g| g.material(f, p, &four(v, if p == SHININESS { 1 } else { 4 })));
gl!(glColorMaterial(f: u32, m: u32) |g| g.color_material(f, m));

gl!(glGenTextures(n: i32, out: *mut u32) |g| for (i, id) in g.gen_textures(n).iter().enumerate() { out.add(i).write(*id) });
gl!(glBindTexture(t: u32, id: u32) |g| g.bind_texture(t, id));
gl!(glDeleteTextures(n: i32, ids: *const u32) |g| if n > 0 { g.delete_textures(core::slice::from_raw_parts(ids, n as usize)) });
gl!(glIsTexture(id: u32) -> u8 = 0, |g| g.is_texture(id) as u8);
gl!(glTexImage2D(t: u32, level: i32, _internal: i32, w: i32, h: i32, border: i32, fmt: u32, ty: u32, px: *const u8) |g| g.tex_image_2d(t, level, w, h, border, fmt, ty, px));
gl!(glTexSubImage2D(t: u32, level: i32, x: i32, y: i32, w: i32, h: i32, fmt: u32, ty: u32, px: *const u8) |g| g.tex_sub_image_2d(t, level, x, y, w, h, fmt, ty, px));
gl!(glTexParameteri(t: u32, p: u32, v: i32) |g| g.tex_parameter(t, p, v as u32));
gl!(glTexParameterf(t: u32, p: u32, v: f32) |g| g.tex_parameter(t, p, v as u32));
gl!(glTexParameteriv(t: u32, p: u32, v: *const i32) |g| g.tex_parameter(t, p, v.read() as u32));
gl!(glTexParameterfv(t: u32, p: u32, v: *const f32) |g| g.tex_parameter(t, p, v.read() as u32));
gl!(glTexEnvi(t: u32, p: u32, v: i32) |g| g.tex_env(t, p, v as u32));
gl!(glTexEnvf(t: u32, p: u32, v: f32) |g| g.tex_env(t, p, v as u32));
gl!(glTexEnviv(t: u32, p: u32, v: *const i32) |g| {
    if p == TEXTURE_ENV_COLOR {
        // integer colours map [-2^31, 2^31 - 1] to [-1, 1]
        let c = |k| (v.add(k).read() as f32) / 2147483648.0;
        g.tex_env_color(t, [c(0), c(1), c(2), c(3)])
    } else {
        g.tex_env(t, p, v.read() as u32)
    }
});
gl!(glTexEnvfv(t: u32, p: u32, v: *const f32) |g| {
    if p == TEXTURE_ENV_COLOR {
        g.tex_env_color(t, [v.read(), v.add(1).read(), v.add(2).read(), v.add(3).read()])
    } else {
        g.tex_env(t, p, v.read() as u32)
    }
});
gl!(glPixelStorei(p: u32, v: i32) |g| g.pixel_store(p, v));
gl!(glPixelStoref(p: u32, v: f32) |g| g.pixel_store(p, v as i32));
gl!(glReadPixels(x: i32, y: i32, w: i32, h: i32, fmt: u32, ty: u32, out: *mut u8) |g| {
    let n = if w > 0 && h > 0 { (w as usize * 4 + 8) * h as usize } else { 0 };
    g.read_pixels(x, y, w, h, fmt, ty, core::slice::from_raw_parts_mut(out, n))
});

gl!(glGetIntegerv(p: u32, out: *mut i32) |g| { let mut v = [0i32; 4]; let n = g.get_integers(p, &mut v); for i in 0..n { out.add(i).write(v[i]) } });
gl!(glGetFloatv(p: u32, out: *mut f32) |g| { let mut v = [0f32; 16]; let n = g.get_floats(p, &mut v); for i in 0..n { out.add(i).write(v[i]) } });

gl!(glVertexPointer(n: i32, ty: u32, stride: i32, p: *const u8) |g| g.set_array(VERTEX_ARRAY, n as u32, ty, stride as u32, p as usize));
gl!(glNormalPointer(ty: u32, stride: i32, p: *const u8) |g| g.set_array(NORMAL_ARRAY, 3, ty, stride as u32, p as usize));
gl!(glColorPointer(n: i32, ty: u32, stride: i32, p: *const u8) |g| g.set_array(COLOR_ARRAY, n as u32, ty, stride as u32, p as usize));
gl!(glTexCoordPointer(n: i32, ty: u32, stride: i32, p: *const u8) |g| g.set_array(TEXTURE_COORD_ARRAY, n as u32, ty, stride as u32, p as usize));
gl!(glEnableClientState(a: u32) |g| g.client_state(a, true));
gl!(glDisableClientState(a: u32) |g| g.client_state(a, false));
gl!(glDrawArrays(m: u32, first: i32, n: i32) |g| g.draw_arrays(m, first, n));
gl!(glDrawElements(m: u32, n: i32, ty: u32, idx: *const u8) |g| g.draw_elements(m, n, ty, idx as usize));
gl!(glArrayElement(i: i32) |g| g.array_element(i as usize));

macro_rules! table {
    ($t:ident: $($name:ident),* $(,)?) => {
        // a name that is not a slot of the table fails the build
        $( const _: usize = slot(stringify!($name)); )*
        $( $t[slot(stringify!($name))] = Some(core::mem::transmute::<*const (), unsafe extern "C" fn()>($name as *const ())); )*
    };
}

/// Points the slots the context's back end does not take at the stub that raises `GL_INVALID_OPERATION`.
unsafe fn apply_mask(gl: &Gl<SpanRaster>) {
    let t = &mut (*core::ptr::addr_of_mut!(TABLE)).procs;
    let mask = crate::slots::mask(|n| gl.allows(n));
    let mut plain = 1;
    for (p, ok) in t.iter_mut().zip(mask) {
        if !ok {
            *p = Some(nop);
            plain = 0;
        }
    }
    core::ptr::write_volatile(core::ptr::addr_of_mut!(TABLE_PLAIN), plain);
}

unsafe fn fill_table() {
    let t = &mut (*core::ptr::addr_of_mut!(TABLE)).procs;
    table!(t: glBegin, glEnd, glFlush, glFinish, glClear, glClearColor, glClearDepth, glDepthFunc, glDepthMask, glDepthRange, glEnable, glDisable,
        glIsEnabled, glGetError, glGetString, glViewport, glScissor, glShadeModel, glCullFace, glFrontFace, glBlendFunc, glPointSize, glLineWidth,
        glHint, glDrawBuffer, glReadBuffer, glMatrixMode, glLoadIdentity, glPushMatrix, glPopMatrix, glLoadMatrixf, glMultMatrixf, glLoadMatrixd,
        glMultMatrixd, glTranslatef, glTranslated, glScalef, glScaled, glRotatef, glRotated, glOrtho, glFrustum,
        glVertex2f, glVertex3f, glVertex4f, glVertex2d, glVertex3d, glVertex4d, glVertex2i, glVertex3i,
        glVertex2fv, glVertex3fv, glVertex4fv, glVertex2dv, glVertex3dv, glVertex4dv, glVertex2iv, glVertex3iv,
        glColor3f, glColor4f, glColor3d, glColor4d, glColor3ub, glColor4ub, glColor3fv, glColor4fv, glColor3dv, glColor4dv, glColor3ubv, glColor4ubv,
        glNormal3f, glNormal3d, glNormal3fv, glNormal3dv, glTexCoord2f, glTexCoord2d, glTexCoord2fv, glTexCoord2dv,
        glLightf, glLighti, glLightfv, glLightModelf, glLightModeli, glLightModelfv, glMaterialf, glMateriali, glMaterialfv, glColorMaterial,
        glGenTextures, glBindTexture, glDeleteTextures, glIsTexture, glTexImage2D, glTexSubImage2D, glTexParameteri, glTexParameterf,
        glTexParameteriv, glTexParameterfv, glTexEnvi, glTexEnvf, glTexEnviv, glTexEnvfv, glPixelStorei, glPixelStoref, glReadPixels,
        glGetIntegerv, glGetFloatv, glVertexPointer, glNormalPointer, glColorPointer, glTexCoordPointer, glEnableClientState,
        glDisableClientState, glDrawArrays, glDrawElements, glArrayElement);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ship build (`nt-ship`) exports no stats or hardware-mode entry; the bench build does.
    #[test]
    fn the_test_hooks_are_found_only_when_built_in() {
        let on = cfg!(any(feature = "nt", feature = "test-hooks"));
        for name in [&b"glGetOrigamiStats\0"[..], b"glOrigamiHardware\0"] {
            assert_eq!(!unsafe { DrvGetProcAddress(name.as_ptr()) }.is_null(), on);
        }
        assert!(unsafe { DrvGetProcAddress(b"glSomethingElse\0".as_ptr()) }.is_null());
    }
}
