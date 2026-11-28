//! The CPU rasteriser: triangles by integer edge functions on 1/16-pixel vertices (pixel centres, top-left rule),
//! lines and points by stepping, every fragment through the scissor, depth, texture and blend stages.
use crate::consts::*;
use crate::gl::Gl;
use crate::math::{abs, clamp01, floor, fmax};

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

pub(crate) fn pack(c: [f32; 4]) -> u32 {
    let b = |v: f32| (clamp01(v) * 255.0 + 0.5) as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16 | b(c[3]) << 24
}

fn unpack(p: u32) -> [f32; 4] {
    [(p & 255) as f32 / 255.0, (p >> 8 & 255) as f32 / 255.0, (p >> 16 & 255) as f32 / 255.0, (p >> 24) as f32 / 255.0]
}

fn fix(v: f32) -> i64 {
    floor(v * 16.0 + 0.5) as i64
}

/// Twice the signed area of (a, b, p): positive when p is left of a to b.
fn edge(ax: i64, ay: i64, bx: i64, by: i64, px: i64, py: i64) -> i64 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

/// Left edges (heading down) and top edges (level, heading left) own the pixel centres that fall exactly on them.
fn owns(ax: i64, ay: i64, bx: i64, by: i64) -> bool {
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
        let zi = (clamp01(z) * 16_777_215.0 + 0.5) as u32;
        if self.depth_test && !self.depth_passes(zi, self.depth[at]) {
            return;
        }
        if self.tex2d {
            let t = &self.textures[self.bound as usize];
            if !t.px.is_empty() {
                let tc = t.sample(st[0] / iw, st[1] / iw, false);
                c = match self.tex_env_mode {
                    REPLACE => tc,
                    DECAL => [c[0] + (tc[0] - c[0]) * tc[3], c[1] + (tc[1] - c[1]) * tc[3], c[2] + (tc[2] - c[2]) * tc[3], c[3]],
                    _ => [c[0] * tc[0], c[1] * tc[1], c[2] * tc[2], c[3] * tc[3]],
                };
            }
        }
        if self.blend {
            let d = unpack(self.color[at]);
            let (fs, fd) = (factor(self.blend_src, c, d), factor(self.blend_dst, c, d));
            for i in 0..4 {
                c[i] = c[i] * fs[i] + d[i] * fd[i];
            }
        }
        let p = pack(c);
        self.color[at] = p;
        if let Some(s) = &mut self.hw {
            s.pixel(x, y);
        }
        if self.depth_test && self.depth_mask {
            self.depth[at] = zi;
        }
        self.stats.fragments += 1;
    }

    pub(crate) fn draw_tri(&mut self, a: &Win, b: &Win, c: &Win, flat: [f32; 4]) {
        let (a, mut b, mut c) = (*a, *b, *c);
        let area = edge(fix(a.x), fix(a.y), fix(b.x), fix(b.y), fix(c.x), fix(c.y));
        if area == 0 {
            return;
        }
        let ccw = area > 0;
        if self.cull && ((self.cull_mode == FRONT_AND_BACK) || ((ccw == self.front_ccw) == (self.cull_mode == FRONT))) {
            return;
        }
        if !ccw {
            core::mem::swap(&mut b, &mut c);
        }
        let (ax, ay, bx, by, cx, cy) = (fix(a.x), fix(a.y), fix(b.x), fix(b.y), fix(c.x), fix(c.y));
        let area = edge(ax, ay, bx, by, cx, cy);
        let (mut x0, mut y0, mut x1, mut y1) = (ax.min(bx).min(cx) >> 4, ay.min(by).min(cy) >> 4, (ax.max(bx).max(cx) + 15) >> 4, (ay.max(by).max(cy) + 15) >> 4);
        let (mut sx0, mut sy0, mut sx1, mut sy1) = (0i64, 0i64, self.w as i64, self.h as i64);
        if self.scissor_test {
            let s = self.scissor;
            sx0 = sx0.max(s[0] as i64);
            sy0 = sy0.max(s[1] as i64);
            sx1 = sx1.min((s[0] + s[2]) as i64);
            sy1 = sy1.min((s[1] + s[3]) as i64);
        }
        x0 = x0.max(sx0);
        y0 = y0.max(sy0);
        x1 = x1.min(sx1);
        y1 = y1.min(sy1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.stats.triangles += 1;
        let inv = 1.0 / area as f32;
        // a pixel centre exactly on an edge is inside only for the edges that own it
        let bias = [!owns(bx, by, cx, cy) as i64, !owns(cx, cy, ax, ay) as i64, !owns(ax, ay, bx, by) as i64];
        let textured = self.tex2d;
        let smooth = self.smooth;
        for py in y0..y1 {
            let cy16 = py * 16 + 8;
            for px in x0..x1 {
                let cx16 = px * 16 + 8;
                let w0 = edge(bx, by, cx, cy, cx16, cy16);
                let w1 = edge(cx, cy, ax, ay, cx16, cy16);
                let w2 = edge(ax, ay, bx, by, cx16, cy16);
                if w0 < bias[0] || w1 < bias[1] || w2 < bias[2] {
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
                self.fragment(px as i32, py as i32, z, col, st, iw);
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
