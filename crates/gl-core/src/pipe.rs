//! Vertices to primitives: transform, light, assemble, clip against the view volume, map to the window.
use crate::consts::*;
use crate::gl::{Gl, Vtx, MAX_LIGHTS_N};
use crate::math::{self, clamp01, dot3, normalize3, xform};
use crate::raster::{Raster, Win};

fn lerp(a: &Vtx, b: &Vtx, t: f32) -> Vtx {
    let mut r = Vtx::default();
    for i in 0..4 {
        r.p[i] = a.p[i] + (b.p[i] - a.p[i]) * t;
        r.c[i] = a.c[i] + (b.c[i] - a.c[i]) * t;
    }
    for i in 0..2 {
        r.t[i] = a.t[i] + (b.t[i] - a.t[i]) * t;
    }
    r
}

/// Signed distance of a clip-space point inside plane `i`: x, y, z each against -w and +w.
fn dist(p: &[f32; 4], i: usize) -> f32 {
    let c = p[i / 2];
    if i % 2 == 0 {
        p[3] + c
    } else {
        p[3] - c
    }
}

/// The polygon `src[..n]` cut to one plane of the view volume, into `dst`.
fn cut(src: &[Vtx; 12], n: usize, dst: &mut [Vtx; 12], plane: usize) -> usize {
    let mut m = 0;
    for i in 0..n {
        let (p, q) = (&src[i], &src[(i + 1) % n]);
        let (dp, dq) = (dist(&p.p, plane), dist(&q.p, plane));
        if dp >= 0.0 {
            dst[m] = *p;
            m += 1;
        }
        if (dp >= 0.0) != (dq >= 0.0) {
            dst[m] = lerp(p, q, dp / (dp - dq));
            m += 1;
        }
    }
    m
}

/// A polygon cut to the view volume, at most 3 + 6 vertices.
fn clip_poly(poly: &[Vtx], out: &mut [Vtx; 12]) -> usize {
    let mut other = [Vtx::default(); 12];
    let mut n = poly.len();
    out[..n].copy_from_slice(poly);
    for plane in 0..6 {
        // the result of the planes so far is in `out` after an even number of them and in `other` after an odd one
        n = if plane % 2 == 0 { cut(out, n, &mut other, plane) } else { cut(&other, n, out, plane) };
        if n == 0 {
            return 0;
        }
    }
    n
}

impl<R: Raster> Gl<R> {
    pub fn begin(&mut self, mode: u32) {
        if self.begin_mode.is_some() {
            return self.err(INVALID_OPERATION);
        }
        if mode > POLYGON {
            return self.err(INVALID_ENUM);
        }
        self.begin_mode = Some(mode);
        self.verts.clear();
        self.geom.route = self.route_next();
        if self.geom.route.board() {
            self.geom_begin(mode);
        }
    }

    pub fn end(&mut self) {
        let Some(mode) = self.begin_mode.take() else { return self.err(INVALID_OPERATION) };
        if self.geom.route.board() {
            self.geom_end();
        }
        let v = core::mem::take(&mut self.verts);
        if self.geom.route.cpu() {
            self.assemble(mode, &v);
        }
        self.verts = v;
        self.verts.clear();
    }

    pub fn vertex4(&mut self, x: f32, y: f32, z: f32, w: f32) {
        if self.begin_mode.is_none() {
            return self.err(INVALID_OPERATION);
        }
        if self.geom.route.board() {
            self.geom_vertex([x, y, z, w]);
        }
        if self.geom.route.cpu() {
            let v = self.transform([x, y, z, w]);
            self.verts.push(v);
        }
        self.stats.vertices += 1;
    }

    fn transform(&mut self, obj: [f32; 4]) -> Vtx {
        let eye = xform(&self.mv, obj);
        if self.lighting && !self.nm_ok {
            self.nm = math::normal_matrix(&self.mv);
            self.nm_ok = true;
        }
        let c = if self.lighting { self.light_vertex([eye[0], eye[1], eye[2]]) } else { self.cur_color };
        Vtx { p: xform(&self.proj, eye), c, t: self.cur_tc }
    }

    /// The lit colour of a vertex at eye position `pe` with the current normal (OpenGL 1.1 section 2.13.1).
    fn light_vertex(&self, pe: [f32; 3]) -> [f32; 4] {
        let nm = self.nm;
        let n = self.cur_normal;
        let mut ne = [
            nm[0] * n[0] + nm[3] * n[1] + nm[6] * n[2],
            nm[1] * n[0] + nm[4] * n[1] + nm[7] * n[2],
            nm[2] * n[0] + nm[5] * n[1] + nm[8] * n[2],
        ];
        if self.normalize {
            ne = normalize3(ne);
        }
        // color material: the current colour stands in for the chosen material property
        let mut m = self.mat;
        if self.color_material {
            let c = self.cur_color;
            match self.cm_face_mode {
                EMISSION => m.emission = c,
                AMBIENT => m.ambient = c,
                DIFFUSE => m.diffuse = c,
                SPECULAR => m.specular = c,
                _ => {
                    m.ambient = c;
                    m.diffuse = c;
                }
            }
        }
        let mut rgb = [0.0f32; 3];
        for (i, o) in rgb.iter_mut().enumerate() {
            *o = m.emission[i] + self.model_ambient[i] * m.ambient[i];
        }
        let shin = (m.shininess + 0.5) as u32;
        for l in self.lights.iter().take(MAX_LIGHTS_N).filter(|l| l.on) {
            let (dir, att, half) = if l.pos[3] == 0.0 {
                (l.dir, 1.0, Some(l.half))
            } else {
                let d = [l.pos[0] / l.pos[3] - pe[0], l.pos[1] / l.pos[3] - pe[1], l.pos[2] / l.pos[3] - pe[2]];
                let dd = dot3(d, d);
                let k = l.att[0] + l.att[1] * math::sqrt(dd) + l.att[2] * dd;
                (normalize3(d), if k == 0.0 { 1.0 } else { 1.0 / k }, None)
            };
            let ndl = dot3(ne, dir);
            let mut spec = 0.0;
            let mut diff = 0.0;
            if ndl > 0.0 {
                diff = ndl;
                let h = half.unwrap_or_else(|| normalize3([dir[0], dir[1], dir[2] + 1.0]));
                let ndh = dot3(ne, h);
                if ndh > 0.0 {
                    spec = math::powi(ndh, shin);
                }
            }
            for (i, o) in rgb.iter_mut().enumerate() {
                *o += att * (l.ambient[i] * m.ambient[i] + diff * l.diffuse[i] * m.diffuse[i] + spec * l.specular[i] * m.specular[i]);
            }
        }
        [clamp01(rgb[0]), clamp01(rgb[1]), clamp01(rgb[2]), clamp01(m.diffuse[3])]
    }

    fn assemble(&mut self, mode: u32, v: &[Vtx]) {
        let n = v.len();
        match mode {
            POINTS => v.iter().for_each(|p| self.point(p)),
            LINES => (0..n / 2).for_each(|i| self.line(&v[2 * i], &v[2 * i + 1])),
            LINE_STRIP => (1..n).for_each(|i| self.line(&v[i - 1], &v[i])),
            LINE_LOOP => {
                (1..n).for_each(|i| self.line(&v[i - 1], &v[i]));
                if n > 2 {
                    self.line(&v[n - 1], &v[0]);
                }
            }
            TRIANGLES => (0..n / 3).for_each(|i| self.tri(&v[3 * i], &v[3 * i + 1], &v[3 * i + 2], v[3 * i + 2].c)),
            TRIANGLE_STRIP => (2..n).for_each(|i| {
                // every other triangle is flipped so that all keep the strip's winding
                if i % 2 == 0 {
                    self.tri(&v[i - 2], &v[i - 1], &v[i], v[i].c)
                } else {
                    self.tri(&v[i - 1], &v[i - 2], &v[i], v[i].c)
                }
            }),
            TRIANGLE_FAN => (2..n).for_each(|i| self.tri(&v[0], &v[i - 1], &v[i], v[i].c)),
            QUADS => (0..n / 4).for_each(|i| {
                let q = &v[4 * i..4 * i + 4];
                self.tri(&q[0], &q[1], &q[2], q[3].c);
                self.tri(&q[0], &q[2], &q[3], q[3].c);
            }),
            QUAD_STRIP => (0..n.saturating_sub(2) / 2).for_each(|i| {
                let q = [&v[2 * i], &v[2 * i + 1], &v[2 * i + 3], &v[2 * i + 2]];
                self.tri(q[0], q[1], q[2], v[2 * i + 3].c);
                self.tri(q[0], q[2], q[3], v[2 * i + 3].c);
            }),
            _ => (2..n).for_each(|i| self.tri(&v[0], &v[i - 1], &v[i], v[0].c)),
        }
    }

    /// Window coordinates of a clip-space vertex (w > 0).
    fn to_window(&self, v: &Vtx) -> Win {
        let iw = 1.0 / v.p[3];
        let [vx, vy, vw, vh] = self.viewport;
        let [n, f] = self.depth_range;
        Win {
            x: vx as f32 + (v.p[0] * iw + 1.0) * 0.5 * vw as f32,
            y: vy as f32 + (v.p[1] * iw + 1.0) * 0.5 * vh as f32,
            z: n + (v.p[2] * iw + 1.0) * 0.5 * (f - n),
            iw,
            c: v.c,
            t: v.t,
        }
    }

    /// `flat_c` is the colour a flat-shaded triangle takes: its provoking vertex's.
    fn tri(&mut self, a: &Vtx, b: &Vtx, c: &Vtx, flat_c: [f32; 4]) {
        if [a, b, c].iter().all(|v| (0..6).all(|i| dist(&v.p, i) >= 0.0)) {
            let (wa, wb, wc) = (self.to_window(a), self.to_window(b), self.to_window(c));
            return self.draw_tri(&wa, &wb, &wc, flat_c);
        }
        let mut out = [Vtx::default(); 12];
        let n = clip_poly(&[*a, *b, *c], &mut out);
        if n < 3 {
            return;
        }
        // a fan from the first vertex
        let w0 = self.to_window(&out[0]);
        let mut prev = self.to_window(&out[1]);
        for v in &out[2..n] {
            let cur = self.to_window(v);
            self.draw_tri(&w0, &prev, &cur, flat_c);
            prev = cur;
        }
    }

    fn line(&mut self, a: &Vtx, b: &Vtx) {
        let (mut a, mut b) = (*a, *b);
        for plane in 0..6 {
            let (da, db) = (dist(&a.p, plane), dist(&b.p, plane));
            if da < 0.0 && db < 0.0 {
                return;
            }
            if da < 0.0 {
                a = lerp(&a, &b, da / (da - db));
            } else if db < 0.0 {
                b = lerp(&a, &b, da / (da - db));
            }
        }
        let (wa, wb) = (self.to_window(&a), self.to_window(&b));
        self.draw_line(&wa, &wb);
    }

    fn point(&mut self, p: &Vtx) {
        if (0..6).all(|i| dist(&p.p, i) >= 0.0) {
            let w = self.to_window(p);
            self.draw_point(&w);
        }
    }

    // ---- vertex arrays

    unsafe fn fetch(&self, slot: usize, i: usize) -> [f32; 4] {
        let a = &self.arrays[slot];
        let sz = match a.ty {
            BYTE | UNSIGNED_BYTE => 1,
            SHORT | UNSIGNED_SHORT => 2,
            DOUBLE => 8,
            _ => 4,
        };
        let stride = if a.stride == 0 { a.size as usize * sz } else { a.stride as usize };
        let base = a.ptr + i * stride;
        let mut r = [0.0, 0.0, 0.0, 1.0];
        for (k, o) in r.iter_mut().enumerate().take(a.size as usize) {
            let p = base + k * sz;
            *o = match a.ty {
                FLOAT => (p as *const f32).read_unaligned(),
                DOUBLE => (p as *const f64).read_unaligned() as f32,
                INT => (p as *const i32).read_unaligned() as f32,
                SHORT => (p as *const i16).read_unaligned() as f32,
                // colours as unsigned bytes or shorts are fractions of full scale
                UNSIGNED_BYTE if slot == 2 => (p as *const u8).read() as f32 / 255.0,
                UNSIGNED_BYTE => (p as *const u8).read() as f32,
                UNSIGNED_SHORT if slot == 2 => (p as *const u16).read_unaligned() as f32 / 65535.0,
                UNSIGNED_SHORT => (p as *const u16).read_unaligned() as f32,
                BYTE => (p as *const i8).read() as f32,
                _ => 0.0,
            };
        }
        r
    }

    /// One vertex of the enabled arrays, as `glArrayElement`.
    ///
    /// # Safety
    /// The arrays set by [`Gl::set_array`] must be readable at element `i`.
    pub unsafe fn array_element(&mut self, i: usize) {
        if self.arrays[3].on {
            let t = self.fetch(3, i);
            self.cur_tc = [t[0], t[1]];
        }
        if self.arrays[2].on {
            let c = self.fetch(2, i);
            self.cur_color = [c[0], c[1], c[2], if self.arrays[2].size == 4 { c[3] } else { 1.0 }];
        }
        if self.arrays[1].on {
            let n = self.fetch(1, i);
            self.cur_normal = [n[0], n[1], n[2]];
        }
        if self.arrays[0].on {
            let p = self.fetch(0, i);
            self.vertex4(p[0], p[1], p[2], p[3]);
        }
    }

    /// # Safety
    /// As [`Gl::array_element`] for every index in `first..first + count`.
    pub unsafe fn draw_arrays(&mut self, mode: u32, first: i32, count: i32) {
        if count < 0 || first < 0 {
            return self.err(INVALID_VALUE);
        }
        self.begin(mode);
        for i in first..first + count {
            self.array_element(i as usize);
        }
        self.end();
    }

    /// # Safety
    /// `idx` must be readable for `count` indices of type `ty`, each naming a readable array element.
    pub unsafe fn draw_elements(&mut self, mode: u32, count: i32, ty: u32, idx: usize) {
        if count < 0 || !matches!(ty, UNSIGNED_BYTE | UNSIGNED_SHORT | UNSIGNED_INT) {
            return self.err(if count < 0 { INVALID_VALUE } else { INVALID_ENUM });
        }
        self.begin(mode);
        for k in 0..count as usize {
            let i = match ty {
                UNSIGNED_BYTE => (idx as *const u8).add(k).read() as usize,
                UNSIGNED_SHORT => (idx as *const u16).add(k).read_unaligned() as usize,
                _ => (idx as *const u32).add(k).read_unaligned() as usize,
            };
            self.array_element(i);
        }
        self.end();
    }
}
