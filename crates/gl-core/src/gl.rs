use alloc::vec::Vec;

use crate::consts::*;
use crate::geom::{dirty as gdirty, GeomLink, Route};
use crate::math::{self, Mat, IDENTITY};
use crate::raster::{dirty, CpuRaster, Raster, RasterState};
use crate::tex::Texture;

pub const MAX_LIGHTS_N: usize = 8;
const STACK_DEPTH: usize = 32;
pub const MAX_TEX: u32 = 256;

/// One vertex in flight: position (clip space until the viewport maps it), colour and texture coordinates.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Vtx {
    pub p: [f32; 4],
    pub c: [f32; 4],
    pub t: [f32; 2],
}

#[derive(Clone, Copy)]
pub struct Light {
    pub on: bool,
    /// For a directional light, the unit direction and the unit half vector: the same at every vertex, so made once.
    pub dir: [f32; 3],
    pub half: [f32; 3],
    pub ambient: [f32; 4],
    pub diffuse: [f32; 4],
    pub specular: [f32; 4],
    pub pos: [f32; 4],
    pub att: [f32; 3],
}

#[derive(Clone, Copy)]
pub struct Material {
    pub ambient: [f32; 4],
    pub diffuse: [f32; 4],
    pub specular: [f32; 4],
    pub emission: [f32; 4],
    pub shininess: f32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Array {
    pub on: bool,
    pub size: u32,
    pub ty: u32,
    pub stride: u32,
    pub ptr: usize,
}

/// What the pipeline did since the last [`Gl::take_stats`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub triangles: u32,
    pub lines: u32,
    pub points: u32,
    pub fragments: u32,
    pub clears: u32,
    pub vertices: u32,
}

pub struct Gl<R: Raster = CpuRaster> {
    pub(crate) w: u32,
    pub(crate) h: u32,
    /// What draws: it owns the colour and depth buffers.
    pub(crate) raster: R,
    /// The per-fragment state the back end draws with, and the groups of it changed since the back end was told.
    pub(crate) rs: RasterState,
    pub(crate) dirty: u32,
    pub(crate) error: u32,
    pub(crate) vendor: &'static str,
    pub(crate) renderer: &'static str,
    /// Vertices and clears; the back end counts what it drew.
    pub(crate) stats: Stats,

    pub(crate) matrix_mode: u32,
    pub(crate) mv: Mat,
    /// The modelview matrix's normal matrix, valid while `nm_ok`.
    pub(crate) nm: [f32; 9],
    pub(crate) nm_ok: bool,
    pub(crate) proj: Mat,
    pub(crate) mv_stack: Vec<Mat>,
    pub(crate) proj_stack: Vec<Mat>,
    pub(crate) viewport: [i32; 4],
    pub(crate) depth_range: [f32; 2],

    pub(crate) lighting: bool,
    pub(crate) normalize: bool,
    pub(crate) color_material: bool,
    pub(crate) cm_face_mode: u32,
    pub(crate) tex2d: bool,

    pub(crate) lights: [Light; MAX_LIGHTS_N],
    pub(crate) model_ambient: [f32; 4],
    pub(crate) mat: Material,

    pub(crate) cur_color: [f32; 4],
    pub(crate) cur_normal: [f32; 3],
    pub(crate) cur_tc: [f32; 2],
    pub(crate) begin_mode: Option<u32>,
    pub(crate) verts: Vec<Vtx>,

    pub(crate) textures: Vec<Texture>,
    pub(crate) bound: u32,
    /// The last [`crate::tex::Texture::uid`] given out.
    pub(crate) tex_serial: u32,
    pub(crate) unpack_align: u32,
    pub(crate) pack_align: u32,

    pub(crate) arrays: [Array; 4],

    /// The geometry back end, when one is attached, and what the front end tracks for it.
    pub(crate) geom: GeomLink,
}

fn light0(n: usize) -> Light {
    let one = if n == 0 { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] };
    let mut l = Light { on: false, dir: [0.0; 3], half: [0.0; 3], ambient: [0.0, 0.0, 0.0, 1.0], diffuse: one, specular: one, pos: [0.0, 0.0, 1.0, 0.0], att: [1.0, 0.0, 0.0] };
    l.refresh();
    l
}

impl Light {
    /// Sets the directional light's cached direction and half vector from its position.
    pub(crate) fn refresh(&mut self) {
        self.dir = math::normalize3([self.pos[0], self.pos[1], self.pos[2]]);
        self.half = math::normalize3([self.dir[0], self.dir[1], self.dir[2] + 1.0]);
    }
}

impl Gl {
    pub fn new(w: u32, h: u32, vendor: &'static str, renderer: &'static str) -> Gl {
        Gl::with_raster(w, h, vendor, renderer, CpuRaster::new(w, h))
    }
}

impl<R: Raster> Gl<R> {
    /// A context drawing with `raster`, which must be `w` by `h`.
    pub fn with_raster(w: u32, h: u32, vendor: &'static str, renderer: &'static str, raster: R) -> Gl<R> {
        let mut gl = Gl {
            w,
            h,
            raster,
            rs: RasterState::new(w, h),
            // the back end hears of the whole state before its first primitive
            dirty: dirty::ALL,
            error: 0,
            vendor,
            renderer,
            stats: Stats::default(),
            matrix_mode: MODELVIEW,
            mv: IDENTITY,
            nm: [0.0; 9],
            nm_ok: false,
            proj: IDENTITY,
            mv_stack: Vec::new(),
            proj_stack: Vec::new(),
            viewport: [0, 0, w as i32, h as i32],
            depth_range: [0.0, 1.0],
            lighting: false,
            normalize: false,
            color_material: false,
            cm_face_mode: AMBIENT_AND_DIFFUSE,
            tex2d: false,
            lights: [light0(0), light0(1), light0(2), light0(3), light0(4), light0(5), light0(6), light0(7)],
            model_ambient: [0.2, 0.2, 0.2, 1.0],
            mat: Material { ambient: [0.2, 0.2, 0.2, 1.0], diffuse: [0.8, 0.8, 0.8, 1.0], specular: [0.0, 0.0, 0.0, 1.0], emission: [0.0, 0.0, 0.0, 1.0], shininess: 0.0 },
            cur_color: [1.0; 4],
            cur_normal: [0.0, 0.0, 1.0],
            cur_tc: [0.0; 2],
            begin_mode: None,
            verts: Vec::new(),
            textures: alloc::vec![Texture::default()],
            bound: 0,
            tex_serial: 0,
            unpack_align: 4,
            pack_align: 4,
            arrays: [Array::default(); 4],
            geom: GeomLink::new(),
        };
        gl.textures[0].used = true;
        gl
    }

    /// New buffer size: both buffers are cleared to the clear values and the viewport and scissor follow the window, as
    /// they do for a context's first use.
    pub fn resize(&mut self, w: u32, h: u32) {
        self.w = w;
        self.h = h;
        self.raster.resize(w, h);
        self.viewport = [0, 0, w as i32, h as i32];
        self.rs.scissor = self.viewport;
        self.mark(dirty::SCISSOR);
        self.gmark(gdirty::VIEWPORT);
    }

    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    /// The colour buffer, bottom row first.
    pub fn pixels(&self) -> &[u32] {
        self.raster.frame()
    }

    /// Hands what was drawn to the back end (`glFlush`); `finish` waits for it (`glFinish`).
    pub fn flush(&mut self) {
        if !self.end_frame(false) {
            self.raster.flush();
        }
    }

    pub fn finish(&mut self) {
        if !self.end_frame(true) {
            self.raster.finish();
        }
    }

    /// Triangles, lines, points, fragments and clears since the context was made.
    pub fn stats_sum(&self) -> Stats {
        self.merged(self.raster.stats())
    }

    fn merged(&self, r: crate::raster::RasterStats) -> Stats {
        Stats { triangles: r.triangles, lines: r.lines, points: r.points, fragments: r.fragments, ..self.stats }
    }

    /// A number that changes whenever something was drawn: a frame needs sending when it differs from the last one's.
    pub fn stats_total(&self) -> u32 {
        let s = self.stats_sum();
        s.fragments.wrapping_add(s.clears).wrapping_add(s.triangles)
    }

    pub fn err_enum(&mut self) {
        self.err(INVALID_ENUM);
    }

    pub fn take_stats(&mut self) -> Stats {
        let r = self.raster.take_stats();
        let s = self.merged(r);
        self.stats = Stats::default();
        s
    }

    pub(crate) fn err(&mut self, e: u32) {
        if self.error == 0 {
            self.error = e;
        }
    }

    /// An entry point the implementation does not have.
    pub fn unsupported(&mut self) {
        self.err(INVALID_OPERATION);
    }

    pub fn get_error(&mut self) -> u32 {
        core::mem::take(&mut self.error)
    }

    pub fn get_string(&self, name: u32) -> Option<&'static str> {
        match name {
            VENDOR => Some(self.vendor),
            RENDERER => Some(self.renderer),
            VERSION => Some("1.1.0 shoji"),
            EXTENSIONS => Some(""),
            _ => None,
        }
    }

    fn in_begin(&mut self) -> bool {
        if self.begin_mode.is_some() {
            self.err(INVALID_OPERATION);
            true
        } else {
            false
        }
    }

    // ---- matrices

    fn cur(&mut self) -> Option<&mut Mat> {
        match self.matrix_mode {
            MODELVIEW => {
                self.nm_ok = false;
                self.geom.dirty |= gdirty::TRANSFORM;
                Some(&mut self.mv)
            }
            PROJECTION => {
                self.geom.dirty |= gdirty::TRANSFORM;
                Some(&mut self.proj)
            }
            // the texture matrix is not kept: texture coordinates go through unchanged
            _ => None,
        }
    }

    pub fn matrix_mode(&mut self, m: u32) {
        if self.in_begin() {
            return;
        }
        if matches!(m, MODELVIEW | PROJECTION | TEXTURE) {
            self.matrix_mode = m;
        } else {
            self.err(INVALID_ENUM);
        }
    }

    pub fn load_matrix(&mut self, m: &Mat) {
        if self.in_begin() {
            return;
        }
        if let Some(c) = self.cur() {
            *c = *m;
        }
    }

    pub fn load_identity(&mut self) {
        self.load_matrix(&IDENTITY);
    }

    pub fn mult_matrix(&mut self, m: &Mat) {
        if self.in_begin() {
            return;
        }
        if let Some(c) = self.cur() {
            *c = math::mul(c, m);
        }
    }

    pub fn push_matrix(&mut self) {
        if self.in_begin() {
            return;
        }
        let (stack, m) = match self.matrix_mode {
            MODELVIEW => (&mut self.mv_stack, self.mv),
            PROJECTION => (&mut self.proj_stack, self.proj),
            _ => return,
        };
        if stack.len() >= STACK_DEPTH {
            self.err(STACK_OVERFLOW);
        } else {
            stack.push(m);
        }
    }

    pub fn pop_matrix(&mut self) {
        if self.in_begin() {
            return;
        }
        let popped = match self.matrix_mode {
            MODELVIEW => self.mv_stack.pop().map(|m| {
                self.mv = m;
                self.nm_ok = false;
                self.geom.dirty |= gdirty::TRANSFORM;
            }),
            PROJECTION => self.proj_stack.pop().map(|m| {
                self.proj = m;
                self.geom.dirty |= gdirty::TRANSFORM;
            }),
            _ => Some(()),
        };
        if popped.is_none() {
            self.err(STACK_UNDERFLOW);
        }
    }

    pub fn translate(&mut self, x: f32, y: f32, z: f32) {
        let mut m = IDENTITY;
        m[12] = x;
        m[13] = y;
        m[14] = z;
        self.mult_matrix(&m);
    }

    pub fn scale(&mut self, x: f32, y: f32, z: f32) {
        let mut m = IDENTITY;
        m[0] = x;
        m[5] = y;
        m[10] = z;
        self.mult_matrix(&m);
    }

    pub fn rotate(&mut self, deg: f32, x: f32, y: f32, z: f32) {
        let [x, y, z] = math::normalize3([x, y, z]);
        let (s, c) = math::sincos_deg(deg);
        let t = 1.0 - c;
        let m: Mat = [
            t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0.0,
            t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0.0,
            t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        self.mult_matrix(&m);
    }

    pub fn ortho(&mut self, l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) {
        if l == r || b == t || n == f {
            return self.err(INVALID_VALUE);
        }
        let mut m = IDENTITY;
        m[0] = 2.0 / (r - l);
        m[5] = 2.0 / (t - b);
        m[10] = -2.0 / (f - n);
        m[12] = -(r + l) / (r - l);
        m[13] = -(t + b) / (t - b);
        m[14] = -(f + n) / (f - n);
        self.mult_matrix(&m);
    }

    pub fn frustum(&mut self, l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) {
        if l == r || b == t || n <= 0.0 || f <= 0.0 || n == f {
            return self.err(INVALID_VALUE);
        }
        let mut m = [0.0; 16];
        m[0] = 2.0 * n / (r - l);
        m[5] = 2.0 * n / (t - b);
        m[8] = (r + l) / (r - l);
        m[9] = (t + b) / (t - b);
        m[10] = -(f + n) / (f - n);
        m[11] = -1.0;
        m[14] = -2.0 * f * n / (f - n);
        self.mult_matrix(&m);
    }

    // ---- state

    pub fn viewport(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if self.in_begin() {
            return;
        }
        if w < 0 || h < 0 {
            return self.err(INVALID_VALUE);
        }
        self.viewport = [x, y, w, h];
        self.gmark(gdirty::VIEWPORT);
    }

    pub fn depth_range(&mut self, n: f32, f: f32) {
        self.depth_range = [math::clamp01(n), math::clamp01(f)];
        self.gmark(gdirty::VIEWPORT);
    }

    pub fn scissor(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if w < 0 || h < 0 {
            return self.err(INVALID_VALUE);
        }
        self.rs.scissor = [x, y, w, h];
        self.mark(dirty::SCISSOR);
    }

    fn set_cap(&mut self, cap: u32, on: bool) {
        if self.in_begin() {
            return;
        }
        match cap {
            DEPTH_TEST => {
                self.rs.depth_test = on;
                self.mark(dirty::DEPTH);
            }
            LIGHTING => {
                self.lighting = on;
                self.gmark(gdirty::LIGHTING);
            }
            NORMALIZE => {
                self.normalize = on;
                self.gmark(gdirty::LIGHTING);
            }
            COLOR_MATERIAL => {
                self.color_material = on;
                self.gmark(gdirty::MATERIAL);
            }
            CULL_FACE => {
                self.rs.cull = on;
                self.mark(dirty::PRIMITIVE);
            }
            BLEND => {
                self.rs.blend = on;
                self.mark(dirty::BLEND);
            }
            SCISSOR_TEST => {
                self.rs.scissor_test = on;
                self.mark(dirty::SCISSOR);
            }
            TEXTURE_2D => {
                self.tex2d = on;
                self.gmark(gdirty::TEXTURE);
            }
            c if (LIGHT0..LIGHT0 + MAX_LIGHTS_N as u32).contains(&c) => {
                self.lights[(c - LIGHT0) as usize].on = on;
                self.gmark(gdirty::LIGHTING);
            }
            // dithering is not done
            0x0BD0 => {}
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn enable(&mut self, cap: u32) {
        self.set_cap(cap, true);
    }

    pub fn disable(&mut self, cap: u32) {
        self.set_cap(cap, false);
    }

    pub fn is_enabled(&mut self, cap: u32) -> bool {
        match cap {
            DEPTH_TEST => self.rs.depth_test,
            LIGHTING => self.lighting,
            NORMALIZE => self.normalize,
            COLOR_MATERIAL => self.color_material,
            CULL_FACE => self.rs.cull,
            BLEND => self.rs.blend,
            SCISSOR_TEST => self.rs.scissor_test,
            TEXTURE_2D => self.tex2d,
            c if (LIGHT0..LIGHT0 + MAX_LIGHTS_N as u32).contains(&c) => self.lights[(c - LIGHT0) as usize].on,
            _ => {
                self.err(INVALID_ENUM);
                false
            }
        }
    }

    pub fn depth_func(&mut self, f: u32) {
        if (NEVER..=ALWAYS).contains(&f) {
            self.rs.depth_func = f;
            self.mark(dirty::DEPTH);
        } else {
            self.err(INVALID_ENUM);
        }
    }

    pub fn depth_mask(&mut self, on: bool) {
        self.rs.depth_mask = on;
        self.mark(dirty::DEPTH);
    }

    pub fn clear_color(&mut self, r: f32, g: f32, b: f32, a: f32) {
        self.rs.clear_color = [math::clamp01(r), math::clamp01(g), math::clamp01(b), math::clamp01(a)];
        self.mark(dirty::CLEAR);
    }

    pub fn clear_depth(&mut self, d: f32) {
        self.rs.clear_depth = math::clamp01(d);
        self.mark(dirty::CLEAR);
    }

    pub fn shade_model(&mut self, m: u32) {
        match m {
            FLAT | SMOOTH => {
                self.rs.smooth = m == SMOOTH;
                self.mark(dirty::PRIMITIVE);
            }
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn cull_face(&mut self, m: u32) {
        if matches!(m, FRONT | BACK | FRONT_AND_BACK) {
            self.rs.cull_mode = m;
            self.mark(dirty::PRIMITIVE);
        } else {
            self.err(INVALID_ENUM);
        }
    }

    pub fn front_face(&mut self, m: u32) {
        match m {
            CCW | CW => {
                self.rs.front_ccw = m == CCW;
                self.mark(dirty::PRIMITIVE);
            }
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn blend_func(&mut self, s: u32, d: u32) {
        self.rs.blend_src = s;
        self.rs.blend_dst = d;
        self.mark(dirty::BLEND);
    }

    pub fn point_size(&mut self, s: f32) {
        if s <= 0.0 {
            self.err(INVALID_VALUE);
        } else {
            self.rs.point_size = s;
            self.mark(dirty::PRIMITIVE);
        }
    }

    pub fn clear(&mut self, mask: u32) {
        if self.in_begin() {
            return;
        }
        if mask & !(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT) != 0 {
            return self.err(INVALID_VALUE);
        }
        let (x0, y0, x1, y1) = if self.rs.scissor_test {
            let s = self.rs.scissor;
            (s[0].max(0), s[1].max(0), (s[0] + s[2]).min(self.w as i32), (s[1] + s[3]).min(self.h as i32))
        } else {
            (0, 0, self.w as i32, self.h as i32)
        };
        let route = self.route_next();
        if route.board() {
            self.geom_clear(mask);
        }
        if route.cpu() {
            self.sync();
            self.raster.clear(mask, [x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)]);
        }
        if route != Route::Drop {
            self.stats.clears += 1;
        }
    }

    // ---- current vertex attributes

    pub fn color4(&mut self, r: f32, g: f32, b: f32, a: f32) {
        self.cur_color = [r, g, b, a];
    }

    pub fn normal3(&mut self, x: f32, y: f32, z: f32) {
        self.cur_normal = [x, y, z];
    }

    pub fn tex_coord2(&mut self, s: f32, t: f32) {
        self.cur_tc = [s, t];
    }

    // ---- lighting

    pub fn light(&mut self, light: u32, pname: u32, v: &[f32]) {
        if !(LIGHT0..LIGHT0 + MAX_LIGHTS_N as u32).contains(&light) {
            return self.err(INVALID_ENUM);
        }
        let mv = self.mv;
        self.geom.dirty |= gdirty::LIGHTING;
        let l = &mut self.lights[(light - LIGHT0) as usize];
        let four = |v: &[f32]| [v[0], v[1], v[2], v[3]];
        match pname {
            AMBIENT if v.len() >= 4 => l.ambient = four(v),
            DIFFUSE if v.len() >= 4 => l.diffuse = four(v),
            SPECULAR if v.len() >= 4 => l.specular = four(v),
            // the position is kept in eye space: it goes through the modelview matrix of the call
            POSITION if v.len() >= 4 => {
                l.pos = math::xform(&mv, four(v));
                l.refresh();
            }
            CONSTANT_ATTENUATION if !v.is_empty() => l.att[0] = v[0],
            LINEAR_ATTENUATION if !v.is_empty() => l.att[1] = v[0],
            QUADRATIC_ATTENUATION if !v.is_empty() => l.att[2] = v[0],
            // spot lights are not implemented; setting their parameters is accepted and ignored
            0x1204..=0x1206 => {}
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn light_model(&mut self, pname: u32, v: &[f32]) {
        self.gmark(gdirty::LIGHTING);
        match pname {
            LIGHT_MODEL_AMBIENT if v.len() >= 4 => self.model_ambient = [v[0], v[1], v[2], v[3]],
            // local viewer and two-sided lighting stay off
            0x0B51 | 0x0B52 => {}
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn material(&mut self, face: u32, pname: u32, v: &[f32]) {
        if !matches!(face, FRONT | BACK | FRONT_AND_BACK) {
            return self.err(INVALID_ENUM);
        }
        self.geom.dirty |= gdirty::MATERIAL;
        let m = &mut self.mat;
        let four = |v: &[f32]| [v[0], v[1], v[2], v[3]];
        match pname {
            AMBIENT if v.len() >= 4 => m.ambient = four(v),
            DIFFUSE if v.len() >= 4 => m.diffuse = four(v),
            AMBIENT_AND_DIFFUSE if v.len() >= 4 => {
                m.ambient = four(v);
                m.diffuse = four(v);
            }
            SPECULAR if v.len() >= 4 => m.specular = four(v),
            EMISSION if v.len() >= 4 => m.emission = four(v),
            SHININESS if !v.is_empty() => {
                if (0.0..=128.0).contains(&v[0]) {
                    m.shininess = v[0];
                } else {
                    self.err(INVALID_VALUE);
                }
            }
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn color_material(&mut self, face: u32, mode: u32) {
        if !matches!(face, FRONT | BACK | FRONT_AND_BACK) || !matches!(mode, EMISSION | AMBIENT | DIFFUSE | SPECULAR | AMBIENT_AND_DIFFUSE) {
            return self.err(INVALID_ENUM);
        }
        self.cm_face_mode = mode;
        self.gmark(gdirty::MATERIAL);
    }

    // ---- client arrays

    fn array_slot(kind: u32) -> Option<usize> {
        match kind {
            VERTEX_ARRAY => Some(0),
            NORMAL_ARRAY => Some(1),
            COLOR_ARRAY => Some(2),
            TEXTURE_COORD_ARRAY => Some(3),
            _ => None,
        }
    }

    pub fn client_state(&mut self, kind: u32, on: bool) {
        match Self::array_slot(kind) {
            Some(i) => self.arrays[i].on = on,
            None => self.err(INVALID_ENUM),
        }
    }

    /// # Safety
    /// `ptr` must stay readable for every element a later draw call names (the client's memory, as in OpenGL).
    pub unsafe fn set_array(&mut self, kind: u32, size: u32, ty: u32, stride: u32, ptr: usize) {
        match Self::array_slot(kind) {
            Some(i) if (2..=4).contains(&size) || (i == 1 && size == 3) || (i == 2 && size == 3) => self.arrays[i] = Array { on: self.arrays[i].on, size, ty, stride, ptr },
            Some(_) => self.err(INVALID_VALUE),
            None => self.err(INVALID_ENUM),
        }
    }
}
