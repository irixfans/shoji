//! Texture objects, uploads and the pixel transfer that goes with them; sampling is the CPU rasteriser's (`raster`).
use alloc::vec::Vec;

use crate::consts::*;
use crate::geom::{dirty as gdirty, PixelOp};
use crate::gl::{Gl, MAX_TEX};
use crate::raster::{dirty, Plane, Raster};

#[derive(Clone)]
pub struct Texture {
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
    /// Names these texels: a new number each time they are stored, so a head that holds a copy knows when it is stale. 0 for none.
    pub uid: u32,
}

/// What a primitive that is not textured is handed in place of a texture.
pub(crate) static NO_TEXTURE: Texture = Texture { used: false, w: 0, h: 0, fw: 0.0, fh: 0.0, wlog: 0, px: Vec::new(), min: 0x2702, mag: LINEAR, wrap_s: REPEAT, wrap_t: REPEAT, uid: 0 };

impl Default for Texture {
    fn default() -> Self {
        NO_TEXTURE.clone()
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

impl<R: Raster> Gl<R> {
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

    fn next_tex_uid(&mut self) -> u32 {
        self.tex_serial = self.tex_serial.checked_add(1).unwrap_or(1);
        self.tex_serial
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
        self.gmark(gdirty::TEXTURE);
    }

    pub fn delete_textures(&mut self, ids: &[u32]) {
        self.gmark(gdirty::TEXTURE);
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
        self.gmark(gdirty::TEXTURE);
        let uid = self.next_tex_uid();
        let t = &mut self.textures[self.bound as usize];
        t.uid = uid;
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
        self.gmark(gdirty::TEXTURE);
        let uid = self.next_tex_uid();
        let t = &mut self.textures[self.bound as usize];
        t.uid = uid;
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
        self.gmark(gdirty::TEXTURE);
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
            (TEXTURE_ENV, TEXTURE_ENV_MODE, MODULATE | DECAL | BLEND | REPLACE) => {
                self.rs.tex_env = v;
                self.mark(dirty::TEXENV);
            }
            _ => self.err(INVALID_ENUM),
        }
    }

    /// `glTexEnvfv(GL_TEXTURE_ENV, GL_TEXTURE_ENV_COLOR, c)`, clamped to 0 to 1 as GL stores it.
    pub fn tex_env_color(&mut self, target: u32, c: [f32; 4]) {
        if target != TEXTURE_ENV {
            return self.err(INVALID_ENUM);
        }
        self.rs.tex_env_color = c.map(crate::math::clamp01);
        self.mark(dirty::TEXENV);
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
        if self.reads_from_board() {
            let op = PixelOp::Read { x, y, w, h, format, ty, align: self.pack_align, out };
            if !self.geom_pixels(op) {
                self.err(INVALID_OPERATION);
            }
            return;
        }
        let mut row = alloc::vec![0u32; w as usize];
        for j in 0..h {
            self.raster.read(Plane::Color, [x, y + j, w, 1], &mut row);
            for (i, &p) in row.iter().enumerate() {
                let o = j as usize * stride + i * n;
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
