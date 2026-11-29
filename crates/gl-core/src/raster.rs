//! The CPU rasteriser: triangles by integer edge functions on 1/16-pixel vertices (pixel centres, top-left rule),
//! lines and points by stepping, every fragment through the scissor, depth, texture and blend stages.
//! Every fragment uses the same single-precision operations in the same order as the plain per-pixel formulas, so a frame is
//! bit for bit what those give; work is skipped only where nothing can see it (a colour behind a failed depth test).
use crate::consts::*;
use crate::gl::Gl;
use crate::math::{abs, fmax, floor};
use crate::tex::{floor_i, BYTE_DIV};

/// A vertex in window coordinates: z already in the depth range, `iw` the reciprocal of clip w.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Win {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub iw: f32,
    pub c: [f32; 4],
    pub t: [f32; 2],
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
fn tex_env(mode: u32, c: [f32; 4], tc: [f32; 4]) -> [f32; 4] {
    match mode {
        REPLACE => tc,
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

impl Gl {
    fn depth_passes(&self, z: u32, old: u32) -> bool {
        match self.depth_func {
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
    fn fragment(&mut self, x: i32, y: i32, z: f32, mut c: [f32; 4], st: [f32; 2], iw: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        if self.scissor_test {
            let s = self.scissor;
            if x < s[0] || y < s[1] || x >= s[0] + s[2] || y >= s[1] + s[3] {
                return;
            }
        }
        let at = (y as u32 * self.w + x as u32) as usize;
        let zi = depth_of(z);
        if self.depth_test && !self.depth_passes(zi, self.depth[at]) {
            return;
        }
        if self.tex2d {
            let t = &self.textures[self.bound as usize];
            if !t.px.is_empty() {
                c = tex_env(self.tex_env_mode, c, t.sample(st[0] / iw, st[1] / iw, false));
            }
        }
        if self.blend {
            c = blend_px(self.blend_src, self.blend_dst, c, self.color[at]);
        }
        self.color[at] = pack(c);
        if let Some(s) = &mut self.hw {
            s.pixel(x, y);
        }
        if self.depth_test && self.depth_mask {
            self.depth[at] = zi;
        }
        self.stats.fragments += 1;
    }

    pub(crate) fn draw_tri(&mut self, a: &Win, b: &Win, c: &Win, flat: [f32; 4]) {
        let (Some(ax), Some(ay), Some(mut bx), Some(mut by), Some(mut cx), Some(mut cy)) = (fix(a.x), fix(a.y), fix(b.x), fix(b.y), fix(c.x), fix(c.y)) else { return };
        let area = edge(ax, ay, bx, by, cx, cy);
        if area == 0 {
            return;
        }
        let ccw = area > 0;
        if self.cull && ((self.cull_mode == FRONT_AND_BACK) || ((ccw == self.front_ccw) == (self.cull_mode == FRONT))) {
            return;
        }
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
        if self.scissor_test {
            let s = self.scissor;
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
            return self.draw_tri_wide(a, b, c, flat, [ax, ay, bx, by, cx, cy], [x0, y0, x1, y1], inv, bias);
        }

        let tex = self.tex2d && !self.textures[self.bound as usize].px.is_empty();
        // a colour that every vertex shares needs no interpolating when nothing but `pack` looks at it
        let (mut col, mut cp, mut vary) = (flat, 0, self.smooth);
        if !self.smooth {
            if !tex && !self.blend {
                cp = pack(flat);
            }
        } else if !tex && !self.blend {
            if let Some(p) = constant_colour(a, b, c) {
                (vary, col, cp) = (false, a.c, p);
            }
        } else if tex && self.tex_env_mode == REPLACE {
            vary = false;
        }
        let t = Tri { a, b, c, col, cp, inv, x0, x1, y0, y1, v, bias, dx, dy };
        match (self.depth_test, tex, vary) {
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
        let Gl { color, depth, textures, hw, stats, w, depth_func, depth_mask: dwrite, blend, blend_src, blend_dst, tex_env_mode, bound, .. } = self;
        let (w, blend, dwrite, env) = (*w as usize, *blend, *dwrite, *tex_env_mode);
        let (bs, bd, dmask) = (*blend_src, *blend_dst, depth_mask(*depth_func));
        let tex = &textures[*bound as usize];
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
                            c = tex_env(env, c, tex.sample(s / iw, tt / iw, false));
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
                if let Some(s) = hw {
                    s.row(first, last + 1, py);
                }
            }
            r = [r[0] + t.dy[0], r[1] + t.dy[1], r[2] + t.dy[2]];
        }
        stats.fragments += frags;
    }

    /// The pixel-by-pixel walk in 64 bits, for triangles whose edge values do not fit 32 (a window larger than any screen).
    #[allow(clippy::too_many_arguments)]
    fn draw_tri_wide(&mut self, a: &Win, b: &Win, c: &Win, flat: [f32; 4], p: [i32; 6], bb: [i32; 4], inv: f32, bias: [i32; 3]) {
        let [ax, ay, bx, by, cx, cy] = p.map(|v| v as i64);
        let edge = |ax: i64, ay: i64, bx: i64, by: i64, px: i64, py: i64| (bx - ax) * (py - ay) - (by - ay) * (px - ax);
        let textured = self.tex2d;
        let smooth = self.smooth;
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
                self.fragment(px, py, z, col, st, iw);
            }
        }
    }

    pub(crate) fn draw_line(&mut self, a: &Win, b: &Win) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let n = floor(fmax(abs(dx), abs(dy)) + 0.5) as i32;
        self.stats.lines += 1;
        let flat = b.c;
        for i in 0..=n {
            let t = if n == 0 { 0.0 } else { i as f32 / n as f32 };
            let (x, y) = (a.x + dx * t, a.y + dy * t);
            let iw = a.iw + (b.iw - a.iw) * t;
            let mut c = flat;
            if self.smooth {
                for k in 0..4 {
                    c[k] = a.c[k] + (b.c[k] - a.c[k]) * t;
                }
            }
            let st = [(a.t[0] * a.iw) + (b.t[0] * b.iw - a.t[0] * a.iw) * t, (a.t[1] * a.iw) + (b.t[1] * b.iw - a.t[1] * a.iw) * t];
            self.fragment(floor(x) as i32, floor(y) as i32, a.z + (b.z - a.z) * t, c, st, iw);
        }
    }

    pub(crate) fn draw_point(&mut self, p: &Win) {
        self.stats.points += 1;
        let half = self.point_size * 0.5;
        let (x0, y0) = (floor(p.x - half + 0.5) as i32, floor(p.y - half + 0.5) as i32);
        let n = fmax(floor(self.point_size + 0.5), 1.0) as i32;
        for j in 0..n {
            for i in 0..n {
                self.fragment(x0 + i, y0 + j, p.z, p.c, [p.t[0] * p.iw, p.t[1] * p.iw], p.iw);
            }
        }
    }
}
