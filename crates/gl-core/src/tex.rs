//! Texture objects, uploads, sampling, and the pixel transfer that goes with them.
use alloc::vec::Vec;

use crate::consts::*;
use crate::gl::{Gl, MAX_TEX};
use crate::math::{abs, floor};

/// `i / 255` and `i * (1/255)` for every byte `i`: the same single-precision results the colour conversions give, without the
/// divide or the multiply per channel.
pub(crate) const BYTE_DIV: [f32; 256] = byte_table(false);
pub(crate) const BYTE_K: [f32; 256] = byte_table(true);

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
pub(crate) fn floor_i(x: f32) -> i32 {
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

#[derive(Clone)]
pub(crate) struct Texture {
    pub used: bool,
    pub w: u32,
    pub h: u32,
    /// `w` and `h` as floats, and the log2 of `w` (both are powers of two).
    pub fw: f32,
    pub fh: f32,
    pub wlog: u32,
    /// Level 0 only, red in the low byte. Levels above 0 are accepted and dropped: minification is nearest or linear on level 0.
    pub px: Vec<u32>,
    pub min: u32,
    pub mag: u32,
    pub wrap_s: u32,
    pub wrap_t: u32,
}

impl Default for Texture {
    fn default() -> Self {
        Texture { used: false, w: 0, h: 0, fw: 0.0, fh: 0.0, wlog: 0, px: Vec::new(), min: 0x2702, mag: LINEAR, wrap_s: REPEAT, wrap_t: REPEAT }
    }
}

fn comps(format: u32) -> Option<usize> {
    match format {
        ALPHA | LUMINANCE => Some(1),
        LUMINANCE_ALPHA => Some(2),
        RGB => Some(3),
        RGBA => Some(4),
        _ => None,
    }
}

fn texel(format: u32, p: &[u8]) -> u32 {
    let (r, g, b, a) = match format {
        ALPHA => (255, 255, 255, p[0]),
        LUMINANCE => (p[0], p[0], p[0], 255),
        LUMINANCE_ALPHA => (p[0], p[0], p[0], p[1]),
        RGB => (p[0], p[1], p[2], 255),
        _ => (p[0], p[1], p[2], p[3]),
    };
    r as u32 | (g as u32) << 8 | (b as u32) << 16 | (a as u32) << 24
}

fn row_bytes(w: u32, comps: usize, align: u32) -> usize {
    let n = w as usize * comps;
    let a = align as usize;
    n.div_ceil(a) * a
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

impl Gl {
    pub fn gen_textures(&mut self, n: i32) -> Vec<u32> {
        if n < 0 {
            self.err(INVALID_VALUE);
            return Vec::new();
        }
        let mut ids = Vec::new();
        for _ in 0..n {
            let id = match self.textures.iter().skip(1).position(|t| !t.used) {
                Some(i) => i + 1,
                None => {
                    self.textures.push(Texture::default());
                    self.textures.len() - 1
                }
            };
            // a name is reserved by generating it, though it is only a texture once bound
            self.textures[id].used = true;
            ids.push(id as u32);
        }
        ids
    }

    pub fn bind_texture(&mut self, target: u32, id: u32) {
        if target != TEXTURE_2D {
            return self.err(INVALID_ENUM);
        }
        let id = id as usize;
        if id > 100_000 {
            return self.err(OUT_OF_MEMORY);
        }
        while self.textures.len() <= id {
            self.textures.push(Texture::default());
        }
        self.textures[id].used = true;
        self.bound = id as u32;
    }

    pub fn delete_textures(&mut self, ids: &[u32]) {
        for &id in ids {
            if id == 0 || id as usize >= self.textures.len() {
                continue;
            }
            if self.bound == id {
                self.bound = 0;
            }
            self.textures[id as usize] = Texture::default();
        }
    }

    pub fn is_texture(&self, id: u32) -> bool {
        id != 0 && (id as usize) < self.textures.len() && self.textures[id as usize].used && !self.textures[id as usize].px.is_empty()
    }

    /// # Safety
    /// `data` must hold `height` rows of `width` pixels, each row padded to the unpack alignment.
    pub unsafe fn tex_image_2d(&mut self, target: u32, level: i32, width: i32, height: i32, border: i32, format: u32, ty: u32, data: *const u8) {
        if target != TEXTURE_2D || ty != UNSIGNED_BYTE {
            return self.err(INVALID_ENUM);
        }
        let Some(n) = comps(format) else { return self.err(INVALID_ENUM) };
        let ok = |d: i32| d >= 1 && d as u32 <= MAX_TEX && (d as u32).is_power_of_two();
        if level < 0 || border != 0 || !ok(width) || !ok(height) {
            return self.err(INVALID_VALUE);
        }
        if level > 0 {
            return;
        }
        let (w, h) = (width as u32, height as u32);
        let stride = row_bytes(w, n, self.unpack_align);
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let p = core::slice::from_raw_parts(data.add(y * stride + x * n), n);
                px.push(texel(format, p));
            }
        }
        let t = &mut self.textures[self.bound as usize];
        t.used = true;
        t.w = w;
        t.h = h;
        t.fw = w as f32;
        t.fh = h as f32;
        t.wlog = w.trailing_zeros();
        t.px = px;
    }

    /// # Safety
    /// As [`Gl::tex_image_2d`] for a `width` by `height` block.
    pub unsafe fn tex_sub_image_2d(&mut self, target: u32, level: i32, x: i32, y: i32, width: i32, height: i32, format: u32, ty: u32, data: *const u8) {
        if target != TEXTURE_2D || ty != UNSIGNED_BYTE {
            return self.err(INVALID_ENUM);
        }
        let Some(n) = comps(format) else { return self.err(INVALID_ENUM) };
        let t = &self.textures[self.bound as usize];
        if t.px.is_empty() || level < 0 || x < 0 || y < 0 || width < 0 || height < 0 || (x + width) as u32 > t.w || (y + height) as u32 > t.h {
            return self.err(INVALID_VALUE);
        }
        if level > 0 {
            return;
        }
        let stride = row_bytes(width as u32, n, self.unpack_align);
        let t = &mut self.textures[self.bound as usize];
        for j in 0..height as usize {
            for i in 0..width as usize {
                let p = core::slice::from_raw_parts(data.add(j * stride + i * n), n);
                t.px[(y as usize + j) * t.w as usize + x as usize + i] = texel(format, p);
            }
        }
    }

    pub fn tex_parameter(&mut self, target: u32, pname: u32, v: u32) {
        if target != TEXTURE_2D {
            return self.err(INVALID_ENUM);
        }
        let t = &mut self.textures[self.bound as usize];
        match (pname, v) {
            (TEXTURE_MIN_FILTER, NEAREST | LINEAR | 0x2700..=0x2703) => t.min = v,
            (TEXTURE_MAG_FILTER, NEAREST | LINEAR) => t.mag = v,
            (TEXTURE_WRAP_S, REPEAT | CLAMP) => t.wrap_s = v,
            (TEXTURE_WRAP_T, REPEAT | CLAMP) => t.wrap_t = v,
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn tex_env(&mut self, target: u32, pname: u32, v: u32) {
        match (target, pname, v) {
            (TEXTURE_ENV, TEXTURE_ENV_MODE, MODULATE | DECAL | REPLACE) => self.tex_env_mode = v,
            // blend needs the environment colour, which is not kept
            _ => self.err(INVALID_ENUM),
        }
    }

    pub fn pixel_store(&mut self, pname: u32, v: i32) {
        if !matches!(v, 1 | 2 | 4 | 8) {
            return self.err(INVALID_VALUE);
        }
        match pname {
            PACK_ALIGNMENT => self.pack_align = v as u32,
            UNPACK_ALIGNMENT => self.unpack_align = v as u32,
            _ => self.err(INVALID_ENUM),
        }
    }

    /// Reads the colour buffer, (0, 0) the bottom left, into `out` rows padded to the pack alignment.
    pub fn read_pixels(&mut self, x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, out: &mut [u8]) {
        if ty != UNSIGNED_BYTE || !matches!(format, RGB | RGBA) {
            return self.err(INVALID_ENUM);
        }
        if w < 0 || h < 0 {
            return self.err(INVALID_VALUE);
        }
        let n = comps(format).unwrap_or(4);
        let stride = row_bytes(w as u32, n, self.pack_align);
        if out.len() < stride * h as usize {
            return self.err(INVALID_VALUE);
        }
        for j in 0..h {
            for i in 0..w {
                let (sx, sy) = (x + i, y + j);
                let p = if sx >= 0 && sy >= 0 && (sx as u32) < self.w && (sy as u32) < self.h { self.color[(sy as u32 * self.w + sx as u32) as usize] } else { 0 };
                let o = j as usize * stride + i as usize * n;
                out[o] = p as u8;
                out[o + 1] = (p >> 8) as u8;
                out[o + 2] = (p >> 16) as u8;
                if n == 4 {
                    out[o + 3] = (p >> 24) as u8;
                }
            }
        }
    }

    /// `glGetIntegerv`, for the names an application asks of a driver.
    pub fn get_integers(&mut self, pname: u32, out: &mut [i32]) -> usize {
        let one = |out: &mut [i32], v: i32| {
            out[0] = v;
            1
        };
        if out.is_empty() {
            return 0;
        }
        match pname {
            VIEWPORT if out.len() >= 4 => {
                out[..4].copy_from_slice(&self.viewport);
                4
            }
            MAX_TEXTURE_SIZE => one(out, MAX_TEX as i32),
            MAX_MODELVIEW_STACK_DEPTH | MAX_PROJECTION_STACK_DEPTH => one(out, 32),
            MAX_LIGHTS => one(out, 8),
            RED_BITS | GREEN_BITS | BLUE_BITS | ALPHA_BITS => one(out, 8),
            DEPTH_BITS => one(out, 24),
            MATRIX_MODE => one(out, self.matrix_mode as i32),
            DOUBLEBUFFER => one(out, 1),
            _ => {
                self.err(INVALID_ENUM);
                0
            }
        }
    }

    pub fn get_floats(&mut self, pname: u32, out: &mut [f32]) -> usize {
        match pname {
            MODELVIEW_MATRIX | PROJECTION_MATRIX if out.len() >= 16 => {
                out[..16].copy_from_slice(if pname == MODELVIEW_MATRIX { &self.mv } else { &self.proj });
                16
            }
            _ => {
                let mut i = [0i32; 4];
                let n = self.get_integers(pname, &mut i).min(out.len());
                for k in 0..n {
                    out[k] = i[k] as f32;
                }
                n
            }
        }
    }
}
