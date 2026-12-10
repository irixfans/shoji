//! glscene.exe: registers our ICD the way the display applet's INF would, makes a window with a device pixel format,
//! draws `gl_core::scene` through `opengl32`, swaps, reads the frame back and prints on the debug port (`ESC_SAY`) the
//! renderer string, the frame's hash and the counters of the ICD and the display driver. If `opengl32` did not hand the
//! calls to our ICD the renderer string says so (Microsoft's reads "GDI Generic") and the hash differs.
#![no_std]
#![no_builtins]
#![allow(dead_code)]

use core::ffi::c_void;
use core::ptr::{null, null_mut};

use gl_core::consts::*;
use gl_core::scene::{self, Api};

type Hdc = *mut c_void;
type Handle = *mut c_void;

extern "C" {
    fn CreateWindowExA(ex: u32, class: *const u8, name: *const u8, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, inst: Handle, param: *mut c_void) -> Handle;
    fn GetDC(hwnd: Handle) -> Hdc;
    fn ReleaseDC(hwnd: Handle, hdc: Hdc) -> i32;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn PatBlt(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SelectObject(hdc: Hdc, obj: Handle) -> Handle;
    fn GdiFlush() -> i32;
    fn GetDeviceCaps(hdc: Hdc, index: i32) -> i32;
    fn ExtEscape(hdc: Hdc, esc: i32, cbin: i32, pin: *const u8, cbout: i32, pout: *mut u8) -> i32;
    fn DescribePixelFormat(hdc: Hdc, i: i32, n: u32, pfd: *mut u8) -> i32;
    fn SetPixelFormat(hdc: Hdc, i: i32, pfd: *const u8) -> i32;
    fn SwapBuffers(hdc: Hdc) -> i32;
    fn RegCreateKeyExA(key: isize, sub: *const u8, res: u32, class: *const u8, opt: u32, sam: u32, sa: *const c_void, out: *mut isize, disp: *mut u32) -> i32;
    fn RegSetValueExA(key: isize, name: *const u8, res: u32, ty: u32, data: *const u8, n: u32) -> i32;
    fn RegCloseKey(key: isize) -> i32;
    fn VirtualAlloc(addr: *mut c_void, size: u32, kind: u32, protect: u32) -> *mut c_void;
    fn Sleep(ms: u32);
    fn QueryPerformanceCounter(v: *mut i64) -> i32;
    fn QueryPerformanceFrequency(v: *mut i64) -> i32;
    fn ExitProcess(code: u32) -> !;
    fn GetCommandLineA() -> *const u8;

    fn wglCreateContext(hdc: Hdc) -> Handle;
    fn wglMakeCurrent(hdc: Hdc, rc: Handle) -> i32;
    fn wglDeleteContext(rc: Handle) -> i32;
    fn wglGetProcAddress(name: *const u8) -> *const c_void;
    fn glGetString(n: u32) -> *const u8;
    fn glGetError() -> u32;
    fn glFinish();
    fn glGetFloatv(p: u32, out: *mut f32);
    fn glReadPixels(x: i32, y: i32, w: i32, h: i32, fmt: u32, ty: u32, out: *mut u8);

    fn glViewport(x: i32, y: i32, w: i32, h: i32);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: u32);
    fn glMatrixMode(m: u32);
    fn glLoadIdentity();
    fn glFrustum(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64);
    fn glOrtho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64);
    fn glTranslatef(x: f32, y: f32, z: f32);
    fn glRotatef(a: f32, x: f32, y: f32, z: f32);
    fn glEnable(c: u32);
    fn glDisable(c: u32);
    fn glDepthFunc(f: u32);
    fn glCullFace(m: u32);
    fn glShadeModel(m: u32);
    fn glLightfv(l: u32, p: u32, v: *const f32);
    fn glMaterialfv(f: u32, p: u32, v: *const f32);
    fn glMaterialf(f: u32, p: u32, v: f32);
    fn glColorMaterial(f: u32, m: u32);
    fn glBegin(m: u32);
    fn glEnd();
    fn glVertex3f(x: f32, y: f32, z: f32);
    fn glVertex2f(x: f32, y: f32);
    fn glNormal3f(x: f32, y: f32, z: f32);
    fn glTexCoord2f(s: f32, t: f32);
    fn glColor3f(r: f32, g: f32, b: f32);
    fn glGenTextures(n: i32, ids: *mut u32);
    fn glBindTexture(t: u32, id: u32);
    fn glTexImage2D(t: u32, level: i32, internal: i32, w: i32, h: i32, border: i32, fmt: u32, ty: u32, px: *const u8);
    fn glTexParameteri(t: u32, p: u32, v: i32);
    fn glTexEnvi(t: u32, p: u32, v: i32);
}

const PATCOPY: u32 = 0x00F0_0021;
const ESC_STATS: i32 = 0x1F01;
const ESC_RESET: i32 = 0x1F02;
const ESC_SAY: i32 = 0x1F03;
const HKLM: isize = 0x8000_0002u32 as i32 as isize;
const MEM_COMMIT_RESERVE: u32 = 0x3000;
const PAGE_READWRITE: u32 = 4;
const WS_POPUP_VISIBLE: u32 = 0x8000_0000 | 0x1000_0000;
const WS_EX_TOPMOST: u32 = 8;
const PFD_GENERIC_FORMAT: u32 = 0x40;
const PFD_DOUBLEBUFFER: u32 = 1;
const PFD_SUPPORT_OPENGL: u32 = 0x20;
/// Where the window is: clear of the taskbar, the done bar and the pointer's parking place.
const WIN_X: i32 = 100;
const WIN_Y: i32 = 100;
/// The triangle check's second window, to the right of the first.
const TRI_GAP: i32 = 300;
/// `tri_frame`'s mode for a window that leaves the ICD's default alone.
const DEFAULT_MODE: u32 = u32::MAX;

/// `opengl32`'s entry points as [`Api`], so the scene is the same code that the host tests render.
struct Opengl32;

impl Api for Opengl32 {
    fn viewport(&mut self, x: i32, y: i32, w: i32, h: i32) {
        unsafe { glViewport(x, y, w, h) }
    }
    fn clear_color(&mut self, r: f32, g: f32, b: f32, a: f32) {
        unsafe { glClearColor(r, g, b, a) }
    }
    fn clear(&mut self, mask: u32) {
        unsafe { glClear(mask) }
    }
    fn matrix_mode(&mut self, m: u32) {
        unsafe { glMatrixMode(m) }
    }
    fn load_identity(&mut self) {
        unsafe { glLoadIdentity() }
    }
    fn frustum(&mut self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
        unsafe { glFrustum(l, r, b, t, n, f) }
    }
    fn ortho(&mut self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
        unsafe { glOrtho(l, r, b, t, n, f) }
    }
    fn translate(&mut self, x: f32, y: f32, z: f32) {
        unsafe { glTranslatef(x, y, z) }
    }
    fn rotate(&mut self, deg: f32, x: f32, y: f32, z: f32) {
        unsafe { glRotatef(deg, x, y, z) }
    }
    fn enable(&mut self, cap: u32) {
        unsafe { glEnable(cap) }
    }
    fn disable(&mut self, cap: u32) {
        unsafe { glDisable(cap) }
    }
    fn depth_func(&mut self, f: u32) {
        unsafe { glDepthFunc(f) }
    }
    fn cull_face(&mut self, m: u32) {
        unsafe { glCullFace(m) }
    }
    fn shade_model(&mut self, m: u32) {
        unsafe { glShadeModel(m) }
    }
    fn light4(&mut self, light: u32, pname: u32, v: [f32; 4]) {
        unsafe { glLightfv(light, pname, v.as_ptr()) }
    }
    fn material4(&mut self, pname: u32, v: [f32; 4]) {
        unsafe { glMaterialfv(FRONT_AND_BACK, pname, v.as_ptr()) }
    }
    fn material1(&mut self, pname: u32, v: f32) {
        unsafe { glMaterialf(FRONT_AND_BACK, pname, v) }
    }
    fn color_material(&mut self, mode: u32) {
        unsafe { glColorMaterial(FRONT_AND_BACK, mode) }
    }
    fn begin(&mut self, mode: u32) {
        unsafe { glBegin(mode) }
    }
    fn end(&mut self) {
        unsafe { glEnd() }
    }
    fn vertex3(&mut self, x: f32, y: f32, z: f32) {
        unsafe { glVertex3f(x, y, z) }
    }
    fn vertex2(&mut self, x: f32, y: f32) {
        unsafe { glVertex2f(x, y) }
    }
    fn normal3(&mut self, x: f32, y: f32, z: f32) {
        unsafe { glNormal3f(x, y, z) }
    }
    fn tex_coord2(&mut self, s: f32, t: f32) {
        unsafe { glTexCoord2f(s, t) }
    }
    fn color3(&mut self, r: f32, g: f32, b: f32) {
        unsafe { glColor3f(r, g, b) }
    }
    fn gen_texture(&mut self) -> u32 {
        let mut id = 0;
        unsafe { glGenTextures(1, &mut id) };
        id
    }
    fn bind_texture(&mut self, id: u32) {
        unsafe { glBindTexture(TEXTURE_2D, id) }
    }
    fn tex_image_rgba(&mut self, w: i32, h: i32, px: &[u8]) {
        unsafe { glTexImage2D(TEXTURE_2D, 0, RGBA as i32, w, h, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) }
    }
    fn tex_parameter(&mut self, pname: u32, v: u32) {
        unsafe { glTexParameteri(TEXTURE_2D, pname, v as i32) }
    }
    fn tex_env_mode(&mut self, mode: u32) {
        unsafe { glTexEnvi(TEXTURE_ENV, TEXTURE_ENV_MODE, mode as i32) }
    }
}

/// One line for the serial console: nothing here may be zero-filled static data (.bss), so it lives on the stack.
struct Out {
    buf: [u8; 1280],
    n: usize,
    /// Start of the line being written.
    line: usize,
}

impl Out {
    fn s(&mut self, t: &str) {
        for b in t.bytes() {
            if self.n - self.line < 118 {
                self.buf[self.n] = b;
                self.n += 1;
            }
        }
    }
    fn cstr(&mut self, p: *const u8) {
        if p.is_null() {
            return self.s("(null)");
        }
        let mut i = 0;
        while unsafe { *p.add(i) } != 0 && i < 80 {
            if self.n - self.line < 118 {
                self.buf[self.n] = unsafe { *p.add(i) };
                self.n += 1;
            }
            i += 1;
        }
    }
    fn num(&mut self, mut v: u64, base: u64) {
        let mut d = [0u8; 20];
        let mut i = 20;
        loop {
            i -= 1;
            d[i] = b"0123456789abcdef"[(v % base) as usize];
            v /= base;
            if v == 0 {
                break;
            }
        }
        for &c in &d[i..] {
            if self.n - self.line < 118 {
                self.buf[self.n] = c;
                self.n += 1;
            }
        }
    }
    fn kv(&mut self, k: &str, v: u32) {
        self.s(" ");
        self.s(k);
        self.s("=");
        self.num(v as u64, 10);
    }
}

/// Ends the line. Nothing is printed until `flush`: the HAL takes the screen for each line, and the scene must still be on it
/// when the host saves the screen.
fn say(_screen: Hdc, o: &mut Out) {
    o.buf[o.n] = b'\n';
    o.n += 1;
    o.line = o.n;
}

/// Sends the lines one at a time, as the miniport's request takes a line.
unsafe fn flush(screen: Hdc, o: &mut Out) {
    let mut at = 0;
    while at < o.n {
        let end = at + o.buf[at..o.n].iter().position(|&b| b == b'\n').unwrap_or(o.n - at - 1) + 1;
        ExtEscape(screen, ESC_SAY, (end - at) as i32, o.buf.as_ptr().add(at), 0, null_mut());
        at = end;
    }
    o.n = 0;
    o.line = 0;
}

/// What the display driver's Win32 side needs registered: `OpenGLDrivers\newport = newptgl` and `crime = crimegl`, as the display
/// applet's INF would write them; the one that names the running display driver is the one used. The hive cannot grow offline, so
/// the program does it at run time.
unsafe fn register_icd() {
    let mut key = 0isize;
    let mut disp = 0u32;
    if RegCreateKeyExA(HKLM, b"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\OpenGLDrivers\0".as_ptr(), 0, null(), 0, 0xF003F, null(), &mut key, &mut disp) == 0 {
        RegSetValueExA(key, b"newport\0".as_ptr(), 0, 1, b"newptgl\0".as_ptr(), 8);
        RegSetValueExA(key, b"crime\0".as_ptr(), 0, 1, b"crimegl\0".as_ptr(), 8);
        RegSetValueExA(key, b"mgras\0".as_ptr(), 0, 1, b"mgrasgl\0".as_ptr(), 8);
        RegCloseKey(key);
    }
}

/// A window with a device pixel format and a GL context on it: (window, device context, context), or None.
unsafe fn make_window(x: i32) -> Option<(Handle, Hdc, Handle)> {
    let hwnd = CreateWindowExA(WS_EX_TOPMOST, b"STATIC\0".as_ptr(), b"\0".as_ptr(), WS_POPUP_VISIBLE, x, WIN_Y, scene::WIDTH, scene::HEIGHT, null_mut(), null_mut(), null_mut(), null_mut());
    let hdc = GetDC(hwnd);
    Sleep(1_000);
    let mut pfd = [0u8; 40];
    let n = DescribePixelFormat(hdc, 1, 40, pfd.as_mut_ptr());
    for i in 1..=n {
        DescribePixelFormat(hdc, i, 40, pfd.as_mut_ptr());
        let flags = u32::from_le_bytes([pfd[4], pfd[5], pfd[6], pfd[7]]);
        if flags & PFD_GENERIC_FORMAT == 0 && flags & PFD_DOUBLEBUFFER != 0 && flags & PFD_SUPPORT_OPENGL != 0 {
            SetPixelFormat(hdc, i, pfd.as_ptr());
            let rc = wglCreateContext(hdc);
            return if rc.is_null() { None } else { Some((hwnd, hdc, rc)) };
        }
    }
    None
}

/// Draws `scene::draw_tris` in the window whose context is current and swaps. Returns the display driver's counters and the
/// ICD's, read after the frame, and the hash of the frame the ICD holds.
unsafe fn tri_frame(screen: Hdc, hdc: Hdc, mode: u32) -> ([u32; 32], [u32; 32], u64) {
    let set_hw = wglGetProcAddress(b"glOrigamiHardware\0".as_ptr());
    if !set_hw.is_null() && mode != DEFAULT_MODE {
        core::mem::transmute::<*const c_void, unsafe extern "C" fn(u32)>(set_hw)(mode);
    }
    ExtEscape(screen, ESC_RESET, 0, null(), 0, null_mut());
    scene::draw_tris(&mut Opengl32);
    glFinish();
    SwapBuffers(hdc);
    let mut d = [0u32; 32];
    ExtEscape(screen, ESC_STATS, 0, null(), 128, d.as_mut_ptr() as *mut u8);
    let mut i = [0u32; 32];
    let g = wglGetProcAddress(b"glGetOrigamiStats\0".as_ptr());
    if !g.is_null() {
        core::mem::transmute::<*const c_void, unsafe extern "C" fn(*mut u32)>(g)(i.as_mut_ptr());
    }
    let (w, h) = (scene::WIDTH as usize, scene::HEIGHT as usize);
    let px = VirtualAlloc(null_mut(), (w * h * 4) as u32, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut u8;
    glReadPixels(0, 0, w as i32, h as i32, RGBA, UNSIGNED_BYTE, px);
    (d, i, scene::hash((0..w * h * 4).map(|k| *px.add(k))))
}

/// The triangle check: the same Z-buffered, untextured scene in two windows, the first as spans (the software path: the CPU
/// rasterises) and the second as triangles for the display driver's rendering engine. The host compares the two crops.
unsafe fn tri_main(screen: Hdc, cx: i32, cy: i32) -> ! {
    let mut o = Out { buf: [0; 1280], n: 0, line: 0 };
    let (Some(a), Some(b), Some(c)) = (make_window(WIN_X), make_window(WIN_X + TRI_GAP), make_window(WIN_X + 2 * TRI_GAP)) else {
        o.s("gl tri no device pixel format");
        say(screen, &mut o);
        flush(screen, &mut o);
        ExitProcess(1)
    };
    wglMakeCurrent(a.1, a.2);
    o.s("gl tri renderer=");
    o.cstr(glGetString(RENDERER));
    say(screen, &mut o);
    let (da, ia, ha) = tri_frame(screen, a.1, 1);
    wglMakeCurrent(b.1, b.2);
    let (db, ib, hb) = tri_frame(screen, b.1, 2);
    // a third window that never calls glOrigamiHardware: its frame must go as spans
    wglMakeCurrent(c.1, c.2);
    let (dc, ic, _) = tri_frame(screen, c.1, DEFAULT_MODE);
    let err = glGetError();

    // the byte-rule probe's readings, taken by the miniport when the stats escape asks: the CRIME ID as two words, the engine status word, GBE's ID, the verdict
    o.s("gl tri rule");
    for (k, v) in ["passthrough", "id", "id_hi", "status", "gbe", "verdict"].iter().zip(&da[8..14]) {
        o.s(" ");
        o.s(k);
        o.s("=");
        o.num(*v as u64, 16);
    }
    say(screen, &mut o);
    // ICD counters: 15 frames sent as engine ops, 16 triangles in them; the display driver's: 6 bus writes, 29 triangles drawn
    for (name, d, i) in [("spans", &da, &ia), ("engine", &db, &ib), ("default", &dc, &ic)] {
        o.s("gl tri ");
        o.s(name);
        o.kv("stores", d[6]);
        o.kv("eng_frames", i[15]);
        o.kv("eng_tris", i[16]);
        o.kv("icd_tris", i[4]);
        o.kv("chip_tris", d[29]);
        say(screen, &mut o);
    }
    o.s("gl tri frame hash=");
    o.num(ha, 16);
    o.kv("equal", (ha == hb) as u32);
    o.kv("error", err);
    say(screen, &mut o);
    // a white bar above the taskbar tells the host both windows are on the screen
    let white = CreateSolidBrush(0xFF_FF_FF);
    SelectObject(screen, white);
    PatBlt(screen, cx - 124, cy - 39, 100, 10, PATCOPY);
    GdiFlush();
    Sleep(60_000);
    flush(screen, &mut o);
    wglMakeCurrent(null_mut(), null_mut());
    ExitProcess(0)
}

/// Whether the command line says `tri`.
unsafe fn wants_tri() -> bool {
    let mut p = GetCommandLineA();
    while *p != 0 {
        if *p == b't' && *p.add(1) == b'r' && *p.add(2) == b'i' {
            return true;
        }
        p = p.add(1);
    }
    false
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    // let the logon finish and the shell's own painting settle before drawing on top of it
    Sleep(30_000);
    register_icd();
    let screen = GetDC(null_mut());
    let (cx, cy) = (GetDeviceCaps(screen, 8), GetDeviceCaps(screen, 10));
    SetCursorPos(cx - 2, cy - 2);
    if wants_tri() {
        tri_main(screen, cx, cy);
    }
    let hwnd = CreateWindowExA(WS_EX_TOPMOST, b"STATIC\0".as_ptr(), b"\0".as_ptr(), WS_POPUP_VISIBLE, WIN_X, WIN_Y, scene::WIDTH, scene::HEIGHT, null_mut(), null_mut(), null_mut(), null_mut());
    let hdc = GetDC(hwnd);
    Sleep(2_000);
    let mut o = Out { buf: [0; 1280], n: 0, line: 0 };

    // the first device format (not generic, double-buffered, OpenGL): ours, if the display driver offers one
    let mut pfd = [0u8; 40];
    let n = DescribePixelFormat(hdc, 1, 40, pfd.as_mut_ptr());
    let mut chosen = 0;
    for i in 1..=n {
        DescribePixelFormat(hdc, i, 40, pfd.as_mut_ptr());
        let flags = u32::from_le_bytes([pfd[4], pfd[5], pfd[6], pfd[7]]);
        if flags & PFD_GENERIC_FORMAT == 0 && flags & PFD_DOUBLEBUFFER != 0 && flags & PFD_SUPPORT_OPENGL != 0 {
            chosen = i;
            break;
        }
    }
    o.s("gl formats");
    o.kv("count", n as u32);
    o.kv("device", chosen as u32);
    say(screen, &mut o);
    // no device format: the program has nothing to show, and the check fails on the missing lines
    if chosen == 0 {
        o.s("gl no device pixel format");
        say(screen, &mut o);
        flush(screen, &mut o);
        ExitProcess(1);
    }
    DescribePixelFormat(hdc, chosen, 40, pfd.as_mut_ptr());
    let set = SetPixelFormat(hdc, chosen, pfd.as_ptr());
    let rc = wglCreateContext(hdc);
    let made = wglMakeCurrent(hdc, rc);
    o.s("gl context");
    o.kv("set_format", set as u32);
    o.kv("created", (!rc.is_null()) as u32);
    o.kv("current", made as u32);
    say(screen, &mut o);

    o.s("gl renderer=");
    o.cstr(glGetString(RENDERER));
    say(screen, &mut o);

    // the arguments cross two Rust-to-Rust calls through opengl32's table: float and double arguments in registers, and back
    glMatrixMode(PROJECTION);
    glLoadIdentity();
    glFrustum(-1.0, 1.0, -0.75, 0.75, 2.0, 20.0);
    let mut pm = [0f32; 16];
    glGetFloatv(PROJECTION_MATRIX, pm.as_mut_ptr());
    glMatrixMode(MODELVIEW);
    glLoadIdentity();
    glTranslatef(-0.6, 0.0, -6.0);
    glRotatef(30.0, 1.0, 1.0, 0.0);
    let mut mm = [0f32; 16];
    glGetFloatv(MODELVIEW_MATRIX, mm.as_mut_ptr());
    o.s("gl abi");
    for (k, v) in [("p0", pm[0]), ("p5", pm[5]), ("p10", pm[10]), ("p14", pm[14]), ("m0", mm[0]), ("m5", mm[5]), ("m12", mm[12]), ("m14", mm[14])] {
        o.s(" ");
        o.s(k);
        o.s("=");
        o.num(v.to_bits() as u64, 16);
    }
    say(screen, &mut o);

    // gl-core's float helpers run in this process too, to tell a bad helper from a bad call
    {
        use gl_core::math;
        let (sn, cs) = math::sincos_deg(30.0);
        let n = math::normalize3([1.0, 1.0, 0.0]);
        o.s("gl math");
        for (k, v) in [("sqrt2", math::sqrt(2.0)), ("floor", math::floor(30.0 / 90.0 + 0.5)), ("sin30", sn), ("cos30", cs), ("n0", n[0]), ("pow", math::powi(1.5, 3))] {
            o.s(" ");
            o.s(k);
            o.s("=");
            o.num(v.to_bits() as u64, 16);
        }
        say(screen, &mut o);
    }

    // the same scene on one window as the CPU path (the whole frame pushed, the ICD's fallback) and as spans the display driver's
    // REX3 draws, each with its register stores since the reset counted; then once more each, for timing the pair twice
    let set_hw = wglGetProcAddress(b"glOrigamiHardware\0".as_ptr());
    let mut freq = 0i64;
    QueryPerformanceFrequency(&mut freq);
    let mut frame = [(0u32, 0u32, 0u32); 4];
    let mut counters = ([0u32; 32], [0u32; 32]);
    for (pass, f) in frame.iter_mut().enumerate() {
        if !set_hw.is_null() {
            core::mem::transmute::<*const c_void, unsafe extern "C" fn(u32)>(set_hw)((pass & 1) as u32);
        }
        ExtEscape(screen, ESC_RESET, 0, null(), 0, null_mut());
        let (mut t0, mut t1, mut t2) = (0i64, 0i64, 0i64);
        QueryPerformanceCounter(&mut t0);
        scene::draw(&mut Opengl32);
        QueryPerformanceCounter(&mut t1);
        glFinish();
        SwapBuffers(hdc);
        QueryPerformanceCounter(&mut t2);
        let mut s = [0u32; 32];
        ExtEscape(screen, ESC_STATS, 0, null(), 128, s.as_mut_ptr() as *mut u8);
        let us = |a: i64, b: i64| ((b - a) * 1_000_000 / freq.max(1)) as u32;
        *f = (s[6], us(t0, t2), us(t1, t2));
        if pass == 1 {
            // the counters of the first two passes, as the check has always bounded them
            counters.1 = s;
            let g = wglGetProcAddress(b"glGetOrigamiStats\0".as_ptr());
            if !g.is_null() {
                core::mem::transmute::<*const c_void, unsafe extern "C" fn(*mut u32)>(g)(counters.0.as_mut_ptr());
            }
        }
    }
    let err = glGetError();

    // the frame as the ICD holds it, hashed the way the host test hashes it
    let (w, h) = (scene::WIDTH as usize, scene::HEIGHT as usize);
    let px = VirtualAlloc(null_mut(), (w * h * 4) as u32, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut u8;
    glReadPixels(0, 0, w as i32, h as i32, RGBA, UNSIGNED_BYTE, px);
    let hash = scene::hash((0..w * h * 4).map(|i| *px.add(i)));
    o.s("gl frame hash=");
    o.num(hash, 16);
    o.kv("error", err);
    say(screen, &mut o);

    o.s("gl frames");
    o.kv("cpu_stores", frame[0].0);
    o.kv("hw_stores", frame[1].0);
    o.kv("fewer", (frame[1].0 < frame[0].0) as u32);
    say(screen, &mut o);
    // microseconds of the Count register: each pass whole, and its glFinish and SwapBuffers; order cpu, hw, cpu, hw
    o.s("gl time");
    for (k, f) in ["t0", "t1", "t2", "t3"].iter().zip(&frame) {
        o.kv(k, f.1);
    }
    for (k, f) in ["p0", "p1", "p2", "p3"].iter().zip(&frame) {
        o.kv(k, f.2);
    }
    // the part REX3 changes (glFinish and SwapBuffers) is shorter in both pairs; the whole pass, where the CPU rasteriser is
    // most of the time, is shorter too but by less than the host's noise, so it is printed and not required
    o.kv("present_faster", (frame[1].2 < frame[0].2 && frame[3].2 < frame[2].2) as u32);
    o.kv("total_faster", (frame[1].1 < frame[0].1 && frame[3].1 < frame[2].1) as u32);
    say(screen, &mut o);

    // a white bar above the taskbar tells the host the scene is on the screen
    let white = CreateSolidBrush(0xFF_FF_FF);
    SelectObject(screen, white);
    PatBlt(screen, cx - 124, cy - 39, 100, 10, PATCOPY);
    GdiFlush();
    // the HAL takes the screen for the counts, a minute later, after the host has saved it
    Sleep(60_000);

    let c = counters.0;
    o.s("gl icd");
    for (k, v) in ["escapes", "uploads", "rows", "flushes", "triangles", "lines", "points", "fragments", "clears", "vertices"].iter().zip(c) {
        o.kv(k, v);
    }
    say(screen, &mut o);
    o.s("gl span");
    for (k, v) in ["streams", "drawn", "fills", "runs", "run_pixels"].iter().zip(&c[10..]) {
        o.kv(k, *v);
    }
    say(screen, &mut o);
    let s = counters.1;
    o.s("gl display");
    for (k, v) in [("bus_writes", s[6]), ("commands", s[24]), ("rows", s[25]), ("presents", s[26]), ("surface", s[27]), ("ops", s[28])] {
        o.kv(k, v);
    }
    say(screen, &mut o);
    o.s("gl geometry");
    o.kv("cx", cx as u32);
    o.kv("cy", cy as u32);
    say(screen, &mut o);
    flush(screen, &mut o);
    wglMakeCurrent(null_mut(), null_mut());
    wglDeleteContext(rc);
    ReleaseDC(hwnd, hdc);
    DestroyWindow(hwnd);
    ReleaseDC(null_mut(), screen);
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
