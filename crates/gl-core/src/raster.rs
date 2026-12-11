//! The raster back end (the primitive level) and the CPU rasteriser that implements it: triangles by integer edge
//! functions on 1/16-pixel vertices (pixel centres, top-left rule), lines and points by stepping, every fragment through
//! the scissor, depth, texture and blend stages. The rasteriser owns the colour and depth buffers.
//! Every fragment uses the same single-precision operations in the same order as the plain per-pixel formulas, so a frame is
//! bit for bit what those give; work is skipped only where nothing can see it (a colour behind a failed depth test).
use alloc::vec::Vec;

use crate::consts::*;
use crate::gl::Gl;
use crate::math::{abs, fmax, floor};
use crate::tex::{Texture, NO_TEXTURE};

/// A vertex in window coordinates: z already in the depth range, `iw` the reciprocal of clip w.
#[derive(Clone, Copy, Default, Debug)]
pub struct Win {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub iw: f32,
    pub c: [f32; 4],
    pub t: [f32; 2],
}

/// The groups of [`RasterState`] a back end is told changed.
pub mod dirty {
    pub const DEPTH: u32 = 1;
    pub const BLEND: u32 = 2;
    pub const SCISSOR: u32 = 4;
    pub const TEXENV: u32 = 8;
    /// Culling, shading and point size.
    pub const PRIMITIVE: u32 = 16;
    pub const CLEAR: u32 = 32;
    pub const ALL: u32 = 63;
}

/// The per-fragment state a back end draws with, at GL's defaults until told otherwise. The bound texture is not here:
/// it comes with each primitive.
#[derive(Clone)]
pub struct RasterState {
    pub depth_test: bool,
    pub depth_func: u32,
    pub depth_mask: bool,
    pub blend: bool,
    pub blend_src: u32,
    pub blend_dst: u32,
    pub scissor_test: bool,
    /// x, y, width and height, row 0 at the bottom.
    pub scissor: [i32; 4],
    pub tex_env: u32,
    /// `GL_TEXTURE_ENV_COLOR`, which the BLEND function mixes in.
    pub tex_env_color: [f32; 4],
    pub smooth: bool,
    pub cull: bool,
    pub cull_mode: u32,
    pub front_ccw: bool,
    pub point_size: f32,
    pub clear_color: [f32; 4],
    pub clear_depth: f32,
}

impl RasterState {
    pub fn new(w: u32, h: u32) -> Self {
        RasterState {
            depth_test: false,
            depth_func: LESS,
            depth_mask: true,
            blend: false,
            blend_src: ONE,
            blend_dst: ZERO,
            scissor_test: false,
            scissor: [0, 0, w as i32, h as i32],
            tex_env: MODULATE,
            tex_env_color: [0.0; 4],
            smooth: true,
            cull: false,
            cull_mode: BACK,
            front_ccw: true,
            point_size: 1.0,
            clear_color: [0.0; 4],
            clear_depth: 1.0,
        }
    }
}

/// What a back end drew since [`Raster::take_stats`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RasterStats {
    pub triangles: u32,
    pub lines: u32,
    pub points: u32,
    pub fragments: u32,
}

/// The two buffers [`Raster::read`] can return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    Color,
    Depth,
}

/// A raster back end: what draws window-space primitives. [`Gl`] is generic over it, not a trait object, so a primitive
/// costs no indirect call and each ICD is built for one back end.
///
/// `tex` is the bound texture when texturing is on and the texture has texels, else `None`.
pub trait Raster {
    /// Whether the back end can draw with this state; false sends the frame to the fallback.
    fn can(&self, st: &RasterState) -> bool;
    /// The state groups in `dirty` changed; `st` is the whole of it. Called before the first primitive after a change.
    fn state(&mut self, dirty: u32, st: &RasterState);
    /// A triangle; `flat` is the colour of a flat-shaded one.
    fn tri(&mut self, tex: Option<&Texture>, a: &Win, b: &Win, c: &Win, flat: [f32; 4]);
    fn line(&mut self, tex: Option<&Texture>, a: &Win, b: &Win);
    fn point(&mut self, tex: Option<&Texture>, p: &Win);
    /// `glClear` on the buffers `mask` names, over `rect` (x, y, width and height, already scissored and inside the window).
    fn clear(&mut self, mask: u32, rect: [i32; 4]);
    /// `rect.w * rect.h` words of a plane, bottom row first; a pixel outside the window reads 0.
    fn read(&self, plane: Plane, rect: [i32; 4], out: &mut [u32]);
    /// Hands on what was drawn so far (`glFlush`); `finish` waits until it is done (`glFinish`).
    fn flush(&mut self);
    fn finish(&mut self);
    /// The window's size changed: both buffers start again.
    fn resize(&mut self, w: u32, h: u32);
    /// The whole colour buffer a frame transport ships, bottom row first, red in the low byte.
    fn frame(&self) -> &[u32];
    fn stats(&self) -> RasterStats;
    fn take_stats(&mut self) -> RasterStats;
}

/// A depth-tested triangle's depth state: the comparison as GL's function less `GL_NEVER` (0 to 7) and whether a passing
/// fragment writes its depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DepthTest {
    pub func: u32,
    pub write: bool,
}

/// The texture a triangle draws with and the environment function that applies it.
#[derive(Clone, Copy)]
pub struct TexUse<'a> {
    pub tex: &'a Texture,
    pub env: u32,
    pub env_color: [f32; 4],
}

/// Where a CPU rasteriser wrote, for a back end that turns the writes into something else.
pub trait Sink {
    /// One fragment written at window pixel (x, y), row 0 at the bottom.
    fn pixel(&mut self, _x: i32, _y: i32) {}
    /// The columns `[x0, x1)` of row `y` were written.
    fn row(&mut self, _x0: i32, _x1: i32, _y: i32) {}
    /// A colour clear painted `rect` with `rgba`.
    fn cleared(&mut self, _rect: [i32; 4], _rgba: u32) {}
    /// Close what is being collected, reading the pixels from `color`, `w` words a row; also before a colour clear
    /// overwrites them.
    fn flush(&mut self, _color: &[u32], _w: usize) {}
    /// The window is now `h` rows high.
    fn resize(&mut self, _h: u32) {}
    /// A `glClear` that cleared the colour to `color` and the depth to the 24-bit `depth`, when it did; `whole` is whether
    /// it covered the window.
    fn cleared_to(&mut self, _whole: bool, _color: Option<u32>, _depth: Option<u32>) {}
    /// A triangle that survived culling, in window coordinates (row 0 at the bottom). `engine`: an engine could draw it as it
    /// is (unblended, unscissored, inside the window); `flat` is the colour when not `smooth`; `depth` is None when the depth
    /// test is off; `tex` is the texture it is drawn with, if any.
    fn triangle(&mut self, _engine: bool, _v: [&Win; 3], _flat: [f32; 4], _smooth: bool, _depth: Option<DepthTest>, _tex: Option<TexUse>, _blend: Option<[u32; 2]>) {}
    /// A primitive only the CPU draws (a line or a point).
    fn cpu_only(&mut self) {}
}

impl Sink for () {}

/// The CPU raster back end. It owns the colour buffer (row 0 at the bottom, a pixel is red, green, blue and alpha bytes in
/// that order in memory) and a 24-bit depth buffer.
pub struct CpuRaster<S: Sink = ()> {
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) color: Vec<u32>,
    pub(crate) depth: Vec<u32>,
    pub(crate) st: RasterState,
    pub(crate) stats: RasterStats,
    pub(crate) sink: S,
    /// Tests set it to walk every triangle in 64 bits, as one too large for 32 does, and compare the frames.
    pub(crate) wide: bool,
}

impl<S: Sink> CpuRaster<S> {
    pub fn with_sink(w: u32, h: u32, sink: S) -> Self {
        let n = (w * h) as usize;
        CpuRaster { w, h, color: alloc::vec![0; n], depth: alloc::vec![0x00ff_ffff; n], st: RasterState::new(w, h), stats: RasterStats::default(), sink, wide: false }
    }
}

impl CpuRaster {
    pub fn new(w: u32, h: u32) -> Self {
        Self::with_sink(w, h, ())
    }
}

impl<S: Sink> Raster for CpuRaster<S> {
    fn can(&self, _: &RasterState) -> bool {
        true
    }

    fn state(&mut self, dirty: u32, st: &RasterState) {
        let s = &mut self.st;
        if dirty & dirty::DEPTH != 0 {
            (s.depth_test, s.depth_func, s.depth_mask) = (st.depth_test, st.depth_func, st.depth_mask);
        }
        if dirty & dirty::BLEND != 0 {
            (s.blend, s.blend_src, s.blend_dst) = (st.blend, st.blend_src, st.blend_dst);
        }
        if dirty & dirty::SCISSOR != 0 {
            (s.scissor_test, s.scissor) = (st.scissor_test, st.scissor);
        }
        if dirty & dirty::TEXENV != 0 {
            (s.tex_env, s.tex_env_color) = (st.tex_env, st.tex_env_color);
        }
        if dirty & dirty::PRIMITIVE != 0 {
            (s.smooth, s.cull, s.cull_mode, s.front_ccw, s.point_size) = (st.smooth, st.cull, st.cull_mode, st.front_ccw, st.point_size);
        }
        if dirty & dirty::CLEAR != 0 {
            (s.clear_color, s.clear_depth) = (st.clear_color, st.clear_depth);
        }
    }

    #[inline]
    fn tri(&mut self, tex: Option<&Texture>, a: &Win, b: &Win, c: &Win, flat: [f32; 4]) {
        self.draw_tri(tex, a, b, c, flat);
    }

    #[inline]
    fn line(&mut self, tex: Option<&Texture>, a: &Win, b: &Win) {
        self.sink.cpu_only();
        self.draw_line(tex, a, b);
    }

    #[inline]
    fn point(&mut self, tex: Option<&Texture>, p: &Win) {
        self.sink.cpu_only();
        self.draw_point(tex, p);
    }

    fn clear(&mut self, mask: u32, rect: [i32; 4]) {
        let [x, y, rw, rh] = rect;
        let col = pack(self.st.clear_color);
        let (cb, db) = (mask & COLOR_BUFFER_BIT != 0, mask & DEPTH_BUFFER_BIT != 0 && self.st.depth_mask);
        if cb {
            // what was drawn so far goes out as it is now, before the clear overwrites it
            self.sink.flush(&self.color, self.w as usize);
        }
        if rw > 0 && rh > 0 {
            let (w, xa, xb, ya, yb) = (self.w as usize, x as usize, (x + rw) as usize, y as usize, (y + rh) as usize);
            // four words a step: the plain loop is a store, an add and a branch for each
            let fill = |buf: &mut [u32], v: u32| {
                let run = |s: &mut [u32]| {
                    let mut quads = s.chunks_exact_mut(4);
                    for q in &mut quads {
                        q.copy_from_slice(&[v; 4]);
                    }
                    quads.into_remainder().fill(v);
                };
                // whole rows are one fill
                if xa == 0 && xb == w {
                    run(&mut buf[ya * w..yb * w]);
                } else {
                    for r in ya..yb {
                        run(&mut buf[r * w + xa..r * w + xb]);
                    }
                }
            };
            if cb {
                fill(&mut self.color, col);
            }
            if db {
                fill(&mut self.depth, (self.st.clear_depth * 16_777_215.0 + 0.5) as u32);
            }
        }
        if cb {
            self.sink.cleared(rect, col);
        }
        let depth = (self.st.clear_depth * 16_777_215.0 + 0.5) as u32;
        self.sink.cleared_to(rect == [0, 0, self.w as i32, self.h as i32], cb.then_some(col), db.then_some(depth.min(0xff_ffff)));
    }

    fn read(&self, plane: Plane, rect: [i32; 4], out: &mut [u32]) {
        let [x, y, rw, rh] = rect;
        let buf = if plane == Plane::Color { &self.color } else { &self.depth };
        for j in 0..rh {
            for i in 0..rw {
                let (sx, sy) = (x + i, y + j);
                out[(j * rw + i) as usize] = if sx >= 0 && sy >= 0 && (sx as u32) < self.w && (sy as u32) < self.h { buf[(sy as u32 * self.w + sx as u32) as usize] } else { 0 };
            }
        }
    }

    fn flush(&mut self) {
        self.sink.flush(&self.color, self.w as usize);
    }

    fn finish(&mut self) {
        self.flush();
    }

    fn resize(&mut self, w: u32, h: u32) {
        (self.w, self.h) = (w, h);
        self.color = alloc::vec![0; (w * h) as usize];
        self.depth = alloc::vec![0x00ff_ffff; (w * h) as usize];
        self.sink.resize(h);
    }

    fn frame(&self) -> &[u32] {
        &self.color
    }

    fn stats(&self) -> RasterStats {
        self.stats
    }

    fn take_stats(&mut self) -> RasterStats {
        core::mem::take(&mut self.stats)
    }
}

/// The texture a primitive draws with: the bound one when texturing is on and it has texels.
fn bound(on: bool, textures: &[Texture], id: u32) -> Option<&Texture> {
    let t = &textures[id as usize];
    (on && !t.px.is_empty()).then_some(t)
}

impl<R: Raster> Gl<R> {
    /// Tells the back end the state groups changed since its last primitive.
    #[inline]
    pub(crate) fn sync(&mut self) {
        if self.dirty != 0 {
            self.raster.state(self.dirty, &self.rs);
            self.dirty = 0;
        }
    }

    #[inline]
    pub(crate) fn draw_tri(&mut self, a: &Win, b: &Win, c: &Win, flat: [f32; 4]) {
        self.sync();
        let tex = bound(self.tex2d, &self.textures, self.bound);
        self.raster.tri(tex, a, b, c, flat);
    }

    #[inline]
    pub(crate) fn draw_line(&mut self, a: &Win, b: &Win) {
        self.sync();
        let tex = bound(self.tex2d, &self.textures, self.bound);
        self.raster.line(tex, a, b);
    }

    #[inline]
    pub(crate) fn draw_point(&mut self, p: &Win) {
        self.sync();
        let tex = bound(self.tex2d, &self.textures, self.bound);
        self.raster.point(tex, p);
    }
}

/// Clamps to [0, 1] and sends NaN to 0, so the unchecked conversions below never see one.
#[inline(always)]
fn sat01(v: f32) -> f32 {
    if v > 0.0 {
        if v < 1.0 {
            v
        } else {
            1.0
        }
    } else {
        0.0
    }
}

/// `v` in [0, 2^24] to an integer, without the saturating checks `as` adds.
#[inline(always)]
fn to_u(v: f32) -> u32 {
    // SAFETY: callers pass a value that is at most 16,777,215.5
    unsafe { v.to_int_unchecked::<i32>() as u32 }
}

pub(crate) fn pack(c: [f32; 4]) -> u32 {
    let b = |v: f32| to_u(sat01(v) * 255.0 + 0.5);
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16 | b(c[3]) << 24
}

fn unpack(p: u32) -> [f32; 4] {
    [BYTE_DIV[(p & 255) as usize], BYTE_DIV[(p >> 8 & 255) as usize], BYTE_DIV[(p >> 16 & 255) as usize], BYTE_DIV[(p >> 24) as usize]]
}

/// The 24-bit depth value of a window z.
#[inline(always)]
fn depth_of(z: f32) -> u32 {
    to_u(sat01(z) * 16_777_215.0 + 0.5)
}

/// A window coordinate in 1/16 pixel, or `None` beyond 2^28 of them (8 million pixels), where the edge arithmetic
/// would overflow. NaN is 0.
fn fix(v: f32) -> Option<i32> {
    let t = v * 16.0 + 0.5;
    if abs(t) < 8_388_608.0 {
        Some(floor_i(t))
    } else if abs(t) < 268_435_456.0 {
        // at this size a float has no fraction
        Some(t as i32)
    } else if t != t {
        Some(0)
    } else {
        None
    }
}

/// A 32 by 32 bit product in 64: one multiply.
#[inline(always)]
fn mul(a: i32, b: i32) -> i64 {
    a as i64 * b as i64
}

/// Twice the signed area of (a, b, p): positive when p is left of a to b.
fn edge(ax: i32, ay: i32, bx: i32, by: i32, px: i32, py: i32) -> i64 {
    mul(bx - ax, py - ay) - mul(by - ay, px - ax)
}

/// Left edges (heading down) and top edges (level, heading left) own the pixel centres that fall exactly on them.
fn owns(ax: i32, ay: i32, bx: i32, by: i32) -> bool {
    by < ay || (by == ay && bx < ax)
}

fn factor(f: u32, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
    match f {
        ZERO => [0.0; 4],
        ONE => [1.0; 4],
        SRC_COLOR => src,
        ONE_MINUS_SRC_COLOR => [1.0 - src[0], 1.0 - src[1], 1.0 - src[2], 1.0 - src[3]],
        SRC_ALPHA => [src[3]; 4],
        ONE_MINUS_SRC_ALPHA => [1.0 - src[3]; 4],
        DST_ALPHA => [dst[3]; 4],
        ONE_MINUS_DST_ALPHA => [1.0 - dst[3]; 4],
        DST_COLOR => dst,
        ONE_MINUS_DST_COLOR => [1.0 - dst[0], 1.0 - dst[1], 1.0 - dst[2], 1.0 - dst[3]],
        _ => [1.0; 4],
    }
}

/// What a texel does to the fragment colour `c`.
#[inline(always)]
fn tex_env(mode: u32, c: [f32; 4], tc: [f32; 4], ec: [f32; 4]) -> [f32; 4] {
    match mode {
        REPLACE => tc,
        // Cf * (1 - Ct) + Cc * Ct, alpha Af * At (OpenGL's equation; the engine's rounding is unknown)
        BLEND => [c[0] + (ec[0] - c[0]) * tc[0], c[1] + (ec[1] - c[1]) * tc[1], c[2] + (ec[2] - c[2]) * tc[2], c[3] * tc[3]],
        DECAL => [c[0] + (tc[0] - c[0]) * tc[3], c[1] + (tc[1] - c[1]) * tc[3], c[2] + (tc[2] - c[2]) * tc[3], c[3]],
        _ => [c[0] * tc[0], c[1] * tc[1], c[2] * tc[2], c[3] * tc[3]],
    }
}

#[inline(always)]
fn blend_px(src: u32, dst: u32, c: [f32; 4], old: u32) -> [f32; 4] {
    let d = unpack(old);
    let (fs, fd) = (factor(src, c, d), factor(dst, c, d));
    [c[0] * fs[0] + d[0] * fd[0], c[1] * fs[1] + d[1] * fd[1], c[2] * fs[2] + d[2] * fd[2], c[3] * fs[3] + d[3] * fd[3]]
}

/// The depth functions as the orderings they pass: 1 less, 2 equal, 4 greater.
fn depth_mask(f: u32) -> u32 {
    match f {
        NEVER => 0,
        LESS => 1,
        EQUAL => 2,
        LEQUAL => 3,
        GREATER => 4,
        NOTEQUAL => 5,
        GEQUAL => 6,
        _ => 7,
    }
}

/// A colour that is the same at all three vertices and so comes out the same at every pixel: its packed value, if the
/// interpolation's rounding (a few parts in ten million of the colour) cannot push any channel across a rounding step.
fn constant_colour(a: &Win, b: &Win, c: &Win) -> Option<u32> {
    for k in 0..4 {
        let v = a.c[k];
        if v != b.c[k] || v != c.c[k] || !(0.0..=1.0).contains(&v) {
            return None;
        }
        let x = v * 255.0 + 0.5;
        let frac = x - (x as i32 as f32);
        if !(0.01..=0.99).contains(&frac) {
            return None;
        }
    }
    Some(pack(a.c))
}

/// One triangle ready to walk: its vertices, the colour rule, the pixel box and the edge values at its first pixel.
struct Tri<'a> {
    tex: Option<&'a Texture>,
    a: &'a Win,
    b: &'a Win,
    c: &'a Win,
    /// The colour of a fragment that is not interpolated, and its packed form.
    col: [f32; 4],
    cp: u32,
    inv: f32,
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    /// The three edge values at pixel (x0, y0), less the tie bias so that a pixel is inside when none is negative.
    v: [i32; 3],
    bias: [i32; 3],
    dx: [i32; 3],
    dy: [i32; 3],
}

impl<S: Sink> CpuRaster<S> {
    fn depth_passes(&self, z: u32, old: u32) -> bool {
        match self.st.depth_func {
            NEVER => false,
            LESS => z < old,
            EQUAL => z == old,
            LEQUAL => z <= old,
            GREATER => z > old,
            NOTEQUAL => z != old,
            GEQUAL => z >= old,
            _ => true,
        }
    }

    /// One fragment at window pixel (x, y). `st` and `iw` are the perspective-correct texture inputs: s/w, t/w and 1/w.
    fn fragment(&mut self, tex: Option<&Texture>, x: i32, y: i32, z: f32, mut c: [f32; 4], st: [f32; 2], iw: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        if self.st.scissor_test {
            let s = self.st.scissor;
            if x < s[0] || y < s[1] || x >= s[0] + s[2] || y >= s[1] + s[3] {
                return;
            }
        }
        let at = (y as u32 * self.w + x as u32) as usize;
        let zi = depth_of(z);
        if self.st.depth_test && !self.depth_passes(zi, self.depth[at]) {
            return;
        }
        if let Some(t) = tex {
            c = tex_env(self.st.tex_env, c, t.sample(st[0] / iw, st[1] / iw, false), self.st.tex_env_color);
        }
        if self.st.blend {
            c = blend_px(self.st.blend_src, self.st.blend_dst, c, self.color[at]);
        }
        self.color[at] = pack(c);
        self.sink.pixel(x, y);
        if self.st.depth_test && self.st.depth_mask {
            self.depth[at] = zi;
        }
        self.stats.fragments += 1;
    }

    fn draw_tri(&mut self, tex: Option<&Texture>, a: &Win, b: &Win, c: &Win, flat: [f32; 4]) {
        let (Some(ax), Some(ay), Some(mut bx), Some(mut by), Some(mut cx), Some(mut cy)) = (fix(a.x), fix(a.y), fix(b.x), fix(b.y), fix(c.x), fix(c.y)) else { return };
        let area = edge(ax, ay, bx, by, cx, cy);
        if area == 0 {
            return;
        }
        let ccw = area > 0;
        if self.st.cull && ((self.st.cull_mode == FRONT_AND_BACK) || ((ccw == self.st.front_ccw) == (self.st.cull_mode == FRONT))) {
            return;
        }
        let engine = {
            let (w, h) = (self.w as f32, self.h as f32);
            let inside = |v: &Win| v.x >= 0.0 && v.x <= w && v.y >= 0.0 && v.y <= h && v.z >= 0.0 && v.z <= 1.0;
            let st = &self.st;
            !st.scissor_test && inside(a) && inside(b) && inside(c)
        };
        let depth = self.st.depth_test.then_some(DepthTest { func: self.st.depth_func - NEVER, write: self.st.depth_mask });
        self.sink.triangle(engine, [a, b, c], flat, self.st.smooth, depth, tex.map(|tex| TexUse { tex, env: self.st.tex_env, env_color: self.st.tex_env_color }), self.st.blend.then_some([self.st.blend_src, self.st.blend_dst]));
        let (mut b, mut c) = (b, c);
        if !ccw {
            core::mem::swap(&mut b, &mut c);
            core::mem::swap(&mut bx, &mut cx);
            core::mem::swap(&mut by, &mut cy);
        }
        // the area of the triangle as wound counter-clockwise
        let area = area.abs();
        let (mut x0, mut y0, mut x1, mut y1) = (ax.min(bx).min(cx) >> 4, ay.min(by).min(cy) >> 4, (ax.max(bx).max(cx) + 15) >> 4, (ay.max(by).max(cy) + 15) >> 4);
        let (mut sx0, mut sy0, mut sx1, mut sy1) = (0i32, 0i32, self.w as i32, self.h as i32);
        if self.st.scissor_test {
            let s = self.st.scissor;
            sx0 = sx0.max(s[0]);
            sy0 = sy0.max(s[1]);
            sx1 = sx1.min(s[0].saturating_add(s[2]));
            sy1 = sy1.min(s[1].saturating_add(s[3]));
        }
        x0 = x0.max(sx0);
        y0 = y0.max(sy0);
        x1 = x1.min(sx1);
        y1 = y1.min(sy1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.stats.triangles += 1;
        // an area that fits 31 bits converts with one instruction
        let inv = 1.0 / if area < 1 << 31 { area as i32 as f32 } else { area as f32 };
        // a pixel centre exactly on an edge is inside only for the edges that own it
        let bias = [!owns(bx, by, cx, cy) as i32, !owns(cx, cy, ax, ay) as i32, !owns(ax, ay, bx, by) as i32];

        // Edge values at the first pixel and their steps, walked in 32 bits only if no value in the box can leave them
        // (vertices within +-2^15, 2048 pixels, keep the steps in range); else the 64-bit walk.
        let mut narrow = !self.wide && ((ax + 32768) | (ay + 32768) | (bx + 32768) | (by + 32768) | (cx + 32768) | (cy + 32768)) >> 16 == 0;
        let (mut v, mut dx, mut dy) = ([0i32; 3], [0i32; 3], [0i32; 3]);
        if narrow {
            let ends = [(bx, by, cx, cy), (cx, cy, ax, ay), (ax, ay, bx, by)];
            let (fx, fy) = (x0 * 16 + 8, y0 * 16 + 8);
            for (i, &(px, py, qx, qy)) in ends.iter().enumerate() {
                let w = edge(px, py, qx, qy, fx, fy);
                let (sx, sy) = (-(qy - py) * 16, (qx - px) * 16);
                // |w| + |sx| * width + |sy| * height bounds every value in the box
                let reach = w.unsigned_abs() + mul(sx.abs(), x1 - x0) as u64 + mul(sy.abs(), y1 - y0) as u64;
                narrow &= reach < (1 << 31) - 2;
                (v[i], dx[i], dy[i]) = (w as i32 - bias[i], sx, sy);
            }
        }
        if !narrow {
            return self.draw_tri_wide(tex, a, b, c, flat, [ax, ay, bx, by, cx, cy], [x0, y0, x1, y1], inv, bias);
        }

        let textured = tex.is_some();
        // a colour that every vertex shares needs no interpolating when nothing but `pack` looks at it
        let (mut col, mut cp, mut vary) = (flat, 0, self.st.smooth);
        if !self.st.smooth {
            if !textured && !self.st.blend {
                cp = pack(flat);
            }
        } else if !textured && !self.st.blend {
            if let Some(p) = constant_colour(a, b, c) {
                (vary, col, cp) = (false, a.c, p);
            }
        } else if textured && self.st.tex_env == REPLACE {
            vary = false;
        }
        let t = Tri { tex, a, b, c, col, cp, inv, x0, x1, y0, y1, v, bias, dx, dy };
        match (self.st.depth_test, textured, vary) {
            (false, false, false) => self.rows::<false, false, false>(&t),
            (false, false, true) => self.rows::<false, false, true>(&t),
            (false, true, false) => self.rows::<false, true, false>(&t),
            (false, true, true) => self.rows::<false, true, true>(&t),
            (true, false, false) => self.rows::<true, false, false>(&t),
            (true, false, true) => self.rows::<true, false, true>(&t),
            (true, true, false) => self.rows::<true, true, false>(&t),
            (true, true, true) => self.rows::<true, true, true>(&t),
        }
    }

    #[inline(never)]
    /// The triangle's rows. `DEPTH` is the depth test, `TEX` a texture to apply and `VARY` a colour interpolated per pixel.
    fn rows<const DEPTH: bool, const TEX: bool, const VARY: bool>(&mut self, t: &Tri<'_>) {
        let CpuRaster { color, depth, st, sink, stats, w, .. } = self;
        let (w, blend, dwrite, env, ec) = (*w as usize, st.blend, st.depth_mask, st.tex_env, st.tex_env_color);
        let (bs, bd, dmask) = (st.blend_src, st.blend_dst, depth_mask(st.depth_func));
        let tex = t.tex.unwrap_or(&NO_TEXTURE);
        // copies: the pixel loop reads them from the stack
        let (va, vb, vc, inv) = (*t.a, *t.b, *t.c, t.inv);
        let mut frags = 0u32;
        let mut r = t.v;
        for py in t.y0..t.y1 {
            let base = py as usize * w;
            let mut v = r;
            let mut px = t.x0;
            while px < t.x1 && (v[0] | v[1] | v[2]) < 0 {
                v = [v[0] + t.dx[0], v[1] + t.dx[1], v[2] + t.dx[2]];
                px += 1;
            }
            let (mut first, mut last) = (i32::MAX, 0);
            while px < t.x1 && (v[0] | v[1] | v[2]) >= 0 {
                'frag: {
                    let at = base + px as usize;
                    let (l0, l1, l2) = if DEPTH || TEX || VARY { ((v[0] + t.bias[0]) as f32 * inv, (v[1] + t.bias[1]) as f32 * inv, (v[2] + t.bias[2]) as f32 * inv) } else { (0.0, 0.0, 0.0) };
                    let mut zi = 0;
                    if DEPTH {
                        zi = depth_of(l0 * va.z + l1 * vb.z + l2 * vc.z);
                        // SAFETY: `at` is a pixel of the window: the box is clipped to it
                        let old = unsafe { *depth.get_unchecked(at) };
                        let ord = if zi < old {
                            1
                        } else if zi == old {
                            2
                        } else {
                            4
                        };
                        if dmask & ord == 0 {
                            break 'frag;
                        }
                    }
                    let p = if !TEX && !VARY && !blend {
                        t.cp
                    } else {
                        let mut c = if VARY {
                            [
                                l0 * va.c[0] + l1 * vb.c[0] + l2 * vc.c[0],
                                l0 * va.c[1] + l1 * vb.c[1] + l2 * vc.c[1],
                                l0 * va.c[2] + l1 * vb.c[2] + l2 * vc.c[2],
                                l0 * va.c[3] + l1 * vb.c[3] + l2 * vc.c[3],
                            ]
                        } else {
                            t.col
                        };
                        if TEX {
                            let iw = l0 * va.iw + l1 * vb.iw + l2 * vc.iw;
                            let s = l0 * va.t[0] * va.iw + l1 * vb.t[0] * vb.iw + l2 * vc.t[0] * vc.iw;
                            let tt = l0 * va.t[1] * va.iw + l1 * vb.t[1] * vb.iw + l2 * vc.t[1] * vc.iw;
                            c = tex_env(env, c, tex.sample(s / iw, tt / iw, false), ec);
                        }
                        if blend {
                            // SAFETY: as above
                            c = blend_px(bs, bd, c, unsafe { *color.get_unchecked(at) });
                        }
                        pack(c)
                    };
                    // SAFETY: as above
                    unsafe { *color.get_unchecked_mut(at) = p };
                    if DEPTH && dwrite {
                        // SAFETY: as above
                        unsafe { *depth.get_unchecked_mut(at) = zi };
                    }
                    frags += 1;
                    first = first.min(px);
                    last = px;
                }
                v = [v[0] + t.dx[0], v[1] + t.dx[1], v[2] + t.dx[2]];
                px += 1;
            }
            if first <= last {
                sink.row(first, last + 1, py);
            }
            r = [r[0] + t.dy[0], r[1] + t.dy[1], r[2] + t.dy[2]];
        }
        stats.fragments += frags;
    }

    /// The pixel-by-pixel walk in 64 bits, for triangles whose edge values do not fit 32 (a window larger than any screen).
    #[allow(clippy::too_many_arguments)]
    fn draw_tri_wide(&mut self, tex: Option<&Texture>, a: &Win, b: &Win, c: &Win, flat: [f32; 4], p: [i32; 6], bb: [i32; 4], inv: f32, bias: [i32; 3]) {
        let [ax, ay, bx, by, cx, cy] = p.map(|v| v as i64);
        let edge = |ax: i64, ay: i64, bx: i64, by: i64, px: i64, py: i64| (bx - ax) * (py - ay) - (by - ay) * (px - ax);
        let textured = tex.is_some();
        let smooth = self.st.smooth;
        for py in bb[1]..bb[3] {
            let cy16 = py as i64 * 16 + 8;
            for px in bb[0]..bb[2] {
                let cx16 = px as i64 * 16 + 8;
                let (w0, w1, w2) = (edge(bx, by, cx, cy, cx16, cy16), edge(cx, cy, ax, ay, cx16, cy16), edge(ax, ay, bx, by, cx16, cy16));
                if w0 < bias[0] as i64 || w1 < bias[1] as i64 || w2 < bias[2] as i64 {
                    continue;
                }
                let (l0, l1, l2) = (w0 as f32 * inv, w1 as f32 * inv, w2 as f32 * inv);
                let z = l0 * a.z + l1 * b.z + l2 * c.z;
                let iw = l0 * a.iw + l1 * b.iw + l2 * c.iw;
                let col = if smooth {
                    [
                        l0 * a.c[0] + l1 * b.c[0] + l2 * c.c[0],
                        l0 * a.c[1] + l1 * b.c[1] + l2 * c.c[1],
                        l0 * a.c[2] + l1 * b.c[2] + l2 * c.c[2],
                        l0 * a.c[3] + l1 * b.c[3] + l2 * c.c[3],
                    ]
                } else {
                    flat
                };
                let st = if textured {
                    [
                        l0 * a.t[0] * a.iw + l1 * b.t[0] * b.iw + l2 * c.t[0] * c.iw,
                        l0 * a.t[1] * a.iw + l1 * b.t[1] * b.iw + l2 * c.t[1] * c.iw,
                    ]
                } else {
                    [0.0; 2]
                };
                self.fragment(tex, px, py, z, col, st, iw);
            }
        }
    }

    fn draw_line(&mut self, tex: Option<&Texture>, a: &Win, b: &Win) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let n = floor(fmax(abs(dx), abs(dy)) + 0.5) as i32;
        self.stats.lines += 1;
        let flat = b.c;
        for i in 0..=n {
            let t = if n == 0 { 0.0 } else { i as f32 / n as f32 };
            let (x, y) = (a.x + dx * t, a.y + dy * t);
            let iw = a.iw + (b.iw - a.iw) * t;
            let mut c = flat;
            if self.st.smooth {
                for k in 0..4 {
                    c[k] = a.c[k] + (b.c[k] - a.c[k]) * t;
                }
            }
            let st = [(a.t[0] * a.iw) + (b.t[0] * b.iw - a.t[0] * a.iw) * t, (a.t[1] * a.iw) + (b.t[1] * b.iw - a.t[1] * a.iw) * t];
            self.fragment(tex, floor(x) as i32, floor(y) as i32, a.z + (b.z - a.z) * t, c, st, iw);
        }
    }

    fn draw_point(&mut self, tex: Option<&Texture>, p: &Win) {
        self.stats.points += 1;
        let half = self.st.point_size * 0.5;
        let (x0, y0) = (floor(p.x - half + 0.5) as i32, floor(p.y - half + 0.5) as i32);
        let n = fmax(floor(self.st.point_size + 0.5), 1.0) as i32;
        for j in 0..n {
            for i in 0..n {
                self.fragment(tex, x0 + i, y0 + j, p.z, p.c, [p.t[0] * p.iw, p.t[1] * p.iw], p.iw);
            }
        }
    }
}

// ---- texture sampling, which goes with the CPU rasteriser

/// `i / 255` and `i * (1/255)` for every byte `i`: the same single-precision results the colour conversions give, without the
/// divide or the multiply per channel.
const BYTE_DIV: [f32; 256] = byte_table(false);
const BYTE_K: [f32; 256] = byte_table(true);

const fn byte_table(times_recip: bool) -> [f32; 256] {
    let (mut t, mut i) = ([0.0f32; 256], 0);
    while i < 256 {
        t[i] = if times_recip { i as f32 * (1.0 / 255.0) } else { i as f32 / 255.0 };
        i += 1;
    }
    t
}

/// `floor(x)` as an integer, as `floor(x) as i32` gives it for every `x`.
#[inline(always)]
fn floor_i(x: f32) -> i32 {
    if abs(x) < 8_388_608.0 {
        // SAFETY: |x| is below 2^23, so the truncation fits an i32
        let t = unsafe { x.to_int_unchecked::<i32>() };
        if (t as f32) > x {
            t - 1
        } else {
            t
        }
    } else {
        x as i32
    }
}

impl Texture {
    /// The texel at (x, y) after wrapping; the sizes are powers of two, so repeat is a mask.
    #[inline(always)]
    fn texel(&self, x: i32, y: i32) -> u32 {
        let (mx, my) = (self.w as i32 - 1, self.h as i32 - 1);
        let xi = if self.wrap_s == REPEAT { x & mx } else { x.max(0).min(mx) };
        let yi = if self.wrap_t == REPEAT { y & my } else { y.max(0).min(my) };
        // SAFETY: both indices are in range by the masks and clamps, and `px` holds `w * h` texels
        unsafe { *self.px.get_unchecked(((yi as usize) << self.wlog) | xi as usize) }
    }

    /// The texture colour at (s, t), each channel 0 to 1. Minification and magnification differ only in the filter.
    #[inline(always)]
    pub fn sample(&self, s: f32, t: f32, minify: bool) -> [f32; 4] {
        let filter = if minify { self.min } else { self.mag };
        let (u, v) = (s * self.fw, t * self.fh);
        if filter == NEAREST || filter == 0x2700 || filter == 0x2702 {
            let p = self.texel(floor_i(u), floor_i(v));
            return [BYTE_K[(p & 255) as usize], BYTE_K[(p >> 8 & 255) as usize], BYTE_K[(p >> 16 & 255) as usize], BYTE_K[(p >> 24) as usize]];
        }
        self.bilinear(u - 0.5, v - 0.5)
    }

    /// The four texels around (u, v), in texel units with the half-texel shift applied, blended by the fractions.
    #[inline(never)]
    fn bilinear(&self, u: f32, v: f32) -> [f32; 4] {
        let k = 1.0 / 255.0;
        let (x0, y0, fx, fy);
        if abs(u) < 8_388_608.0 && abs(v) < 8_388_608.0 {
            (x0, y0) = (floor_i(u), floor_i(v));
            (fx, fy) = (u - x0 as f32, v - y0 as f32);
        } else {
            let (xf, yf) = (floor(u), floor(v));
            (x0, y0, fx, fy) = (xf as i32, yf as i32, u - xf, v - yf);
        }
        // wrap each coordinate once; the four texels are the pairs of them
        let (mx, my) = (self.w as i32 - 1, self.h as i32 - 1);
        let wrap = |i: i32, m: i32, mode: u32| if mode == REPEAT { i & m } else { i.max(0).min(m) };
        let (xa, xb) = (wrap(x0, mx, self.wrap_s) as usize, wrap(x0.wrapping_add(1), mx, self.wrap_s) as usize);
        let (ya, yb) = ((wrap(y0, my, self.wrap_t) as usize) << self.wlog, (wrap(y0.wrapping_add(1), my, self.wrap_t) as usize) << self.wlog);
        // SAFETY: the wrapped indices are inside the texture, which holds `w * h` texels
        let (pa, pb, pc, pd) = unsafe { (*self.px.get_unchecked(ya | xa), *self.px.get_unchecked(ya | xb), *self.px.get_unchecked(yb | xa), *self.px.get_unchecked(yb | xb)) };
        let ch = |sh: u32| {
            let (a, b, c, d) = ((pa >> sh & 255) as f32, (pb >> sh & 255) as f32, (pc >> sh & 255) as f32, (pd >> sh & 255) as f32);
            let top = a + (b - a) * fx;
            let bot = c + (d - c) * fx;
            (top + (bot - top) * fy) * k
        };
        [ch(0), ch(8), ch(16), ch(24)]
    }
}

