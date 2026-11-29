//! The scenes the rasteriser is measured and pinned on, and a fuzz of random primitives under every state combination.
//! The bench, the host tests and the MIPS counter in `tools/glbench` include this file, so a frame hash means the same in each.
#![allow(dead_code)]
extern crate alloc;
use alloc::vec::Vec;
use gl_core::consts::*;
use gl_core::{math, scene, Gl};

pub struct Scene {
    pub name: &'static str,
    pub w: u32,
    pub h: u32,
    pub draw: fn(&mut Gl),
}

pub const SCENES: &[Scene] = &[
    Scene { name: "fixed", w: scene::WIDTH as u32, h: scene::HEIGHT as u32, draw: scene::draw },
    Scene { name: "spheres", w: 640, h: 480, draw: spheres },
    Scene { name: "ground", w: 640, h: 480, draw: ground },
    Scene { name: "blend", w: 640, h: 480, draw: blend },
    Scene { name: "tiny", w: 640, h: 480, draw: tiny },
    Scene { name: "fill", w: 1280, h: 1024, draw: fill },
];

pub fn frame_hash(g: &Gl) -> u64 {
    scene::hash(g.pixels().iter().flat_map(|p| p.to_le_bytes()))
}

/// Deterministic numbers: a 64-bit LCG, the high bits as a fraction.
pub struct Rng(u64);

impl Rng {
    /// The seed goes through a splitmix64 step so that neighbouring seeds give unrelated streams.
    pub fn new(seed: u64) -> Self {
        let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Rng(z ^ (z >> 31))
    }
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }
    /// In [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }
}

fn perspective(g: &mut Gl, w: u32, h: u32) {
    g.viewport(0, 0, w as i32, h as i32);
    g.matrix_mode(PROJECTION);
    g.load_identity();
    let a = h as f32 / w as f32;
    g.frustum(-1.0, 1.0, -a, a, 2.0, 40.0);
    g.matrix_mode(MODELVIEW);
    g.load_identity();
}

fn lights(g: &mut Gl) {
    g.enable(LIGHTING);
    g.enable(LIGHT0);
    g.enable(LIGHT0 + 1);
    g.light(LIGHT0, POSITION, &[3.0, 4.0, 2.0, 1.0]);
    g.light(LIGHT0, DIFFUSE, &[1.0, 0.9, 0.8, 1.0]);
    g.light(LIGHT0, SPECULAR, &[1.0, 1.0, 1.0, 1.0]);
    g.light(LIGHT0 + 1, POSITION, &[-2.0, -1.0, 1.0, 0.0]);
    g.light(LIGHT0 + 1, DIFFUSE, &[0.2, 0.3, 0.6, 1.0]);
    g.material(FRONT_AND_BACK, SPECULAR, &[0.6, 0.6, 0.6, 1.0]);
    g.material(FRONT_AND_BACK, SHININESS, &[30.0]);
}

/// A unit sphere of `lat` by `lon` quad-strip bands with normals and texture coordinates.
fn sphere(g: &mut Gl, lat: u32, lon: u32) {
    for i in 0..lat {
        g.begin(QUAD_STRIP);
        for j in 0..=lon {
            for k in [i + 1, i] {
                let (sp, cp) = math::sincos_deg(180.0 * k as f32 / lat as f32 - 90.0);
                let (st, ct) = math::sincos_deg(360.0 * j as f32 / lon as f32);
                g.normal3(cp * ct, sp, cp * st);
                g.tex_coord2(j as f32 / lon as f32, k as f32 / lat as f32);
                g.vertex4(cp * ct, sp, cp * st, 1.0);
            }
        }
        g.end();
    }
}

/// Three overlapping smooth-shaded spheres under a positional and a directional light: lighting and Gouraud shading.
fn spheres(g: &mut Gl) {
    perspective(g, 640, 480);
    g.clear_color(0.1, 0.1, 0.2, 1.0);
    g.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    g.enable(DEPTH_TEST);
    g.enable(CULL_FACE);
    g.enable(NORMALIZE);
    lights(g);
    for (x, z, r) in [(-1.6, -7.0, 1.4), (1.2, -6.0, 1.6), (0.0, -9.0, 2.2)] {
        g.load_identity();
        g.translate(x, 0.0, z);
        g.scale(r, r, r);
        g.rotate(25.0, 1.0, 0.5, 0.0);
        sphere(g, 24, 32);
    }
}

fn gradient_texture(g: &mut Gl) {
    let mut px = [0u8; 64 * 64 * 4];
    for y in 0..64 {
        for x in 0..64 {
            let on = (x / 8 + y / 8) % 2 == 0;
            px[(y * 64 + x) * 4..][..4].copy_from_slice(&[(x * 4) as u8, (y * 4) as u8, if on { 220 } else { 60 }, 255]);
        }
    }
    let id = g.gen_textures(1)[0];
    g.bind_texture(TEXTURE_2D, id);
    // SAFETY: `px` holds 64 by 64 RGBA bytes
    unsafe { g.tex_image_2d(TEXTURE_2D, 0, 64, 64, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
}

/// A textured ground plane in perspective, bilinear, then a nearest-filtered textured sphere: perspective-correct texturing.
fn ground(g: &mut Gl) {
    perspective(g, 640, 480);
    g.clear_color(0.3, 0.4, 0.6, 1.0);
    g.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    g.enable(DEPTH_TEST);
    g.enable(TEXTURE_2D);
    gradient_texture(g);
    g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, MODULATE);
    g.tex_parameter(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
    g.tex_parameter(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
    g.translate(0.0, -1.5, -4.0);
    g.rotate(10.0, 1.0, 0.0, 0.0);
    g.color4(1.0, 0.9, 0.8, 1.0);
    for i in 0..12 {
        g.begin(QUAD_STRIP);
        for j in 0..=12 {
            for k in [i + 1, i] {
                g.tex_coord2(j as f32 * 0.7, k as f32 * 0.7);
                g.vertex4(-8.0 + j as f32 * 1.33, 0.0, -(k as f32) * 2.5, 1.0);
            }
        }
        g.end();
    }
    g.tex_parameter(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    g.load_identity();
    g.translate(0.0, 0.3, -5.0);
    g.scale(1.1, 1.1, 1.1);
    g.color4(0.9, 1.0, 1.0, 1.0);
    sphere(g, 16, 24);
}

/// Forty large translucent quads over each other with the depth test off: fill rate and blending, no occlusion.
fn blend(g: &mut Gl) {
    g.viewport(0, 0, 640, 480);
    g.matrix_mode(PROJECTION);
    g.load_identity();
    g.ortho(0.0, 640.0, 0.0, 480.0, -1.0, 1.0);
    g.matrix_mode(MODELVIEW);
    g.load_identity();
    g.clear_color(0.0, 0.0, 0.0, 1.0);
    g.clear(COLOR_BUFFER_BIT);
    g.enable(BLEND);
    g.blend_func(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
    let mut r = Rng::new(7);
    for _ in 0..40 {
        let (x, y) = (r.range(0.0, 400.0), r.range(0.0, 280.0));
        let (w, h) = (r.range(100.0, 240.0), r.range(100.0, 200.0));
        g.begin(QUADS);
        for (cx, cy) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            g.color4(r.f(), r.f(), r.f(), 0.5);
            g.vertex4(x + cx * w, y + cy * h, 0.0, 1.0);
        }
        g.end();
    }
}

/// Four thousand triangles of a few pixels each, flat and smooth, depth tested: set-up cost rather than fill.
fn tiny(g: &mut Gl) {
    g.viewport(0, 0, 640, 480);
    g.matrix_mode(PROJECTION);
    g.load_identity();
    g.ortho(0.0, 640.0, 0.0, 480.0, -1.0, 1.0);
    g.matrix_mode(MODELVIEW);
    g.load_identity();
    g.clear_color(0.0, 0.0, 0.0, 1.0);
    g.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    g.enable(DEPTH_TEST);
    let mut r = Rng::new(11);
    g.begin(TRIANGLES);
    for _ in 0..4000 {
        let (x, y, z) = (r.range(0.0, 630.0), r.range(0.0, 470.0), r.range(-0.9, 0.9));
        g.color4(r.f(), r.f(), r.f(), 1.0);
        for _ in 0..3 {
            g.vertex4(x + r.range(0.0, 8.0), y + r.range(0.0, 8.0), z, 1.0);
        }
    }
    g.end();
}

/// The Indy's screen: a smooth-shaded quad over the whole 1280 by 1024 window, then a textured triangle over a corner of
/// it. Triangles this big are the ones whose edge values come closest to leaving 32 bits.
fn fill(g: &mut Gl) {
    g.viewport(0, 0, 1280, 1024);
    g.matrix_mode(PROJECTION);
    g.load_identity();
    g.ortho(0.0, 1280.0, 0.0, 1024.0, -1.0, 1.0);
    g.matrix_mode(MODELVIEW);
    g.load_identity();
    g.clear_color(0.0, 0.0, 0.0, 1.0);
    g.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    g.enable(DEPTH_TEST);
    g.begin(QUADS);
    for (x, y, r, gr, b) in [(0.0, 0.0, 1.0, 0.0, 0.0), (1280.0, 0.0, 0.0, 1.0, 0.0), (1280.0, 1024.0, 0.0, 0.0, 1.0), (0.0, 1024.0, 1.0, 1.0, 0.0)] {
        g.color4(r, gr, b, 1.0);
        g.vertex4(x, y, 0.5, 1.0);
    }
    g.end();
    g.enable(TEXTURE_2D);
    gradient_texture(g);
    g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, MODULATE);
    g.color4(1.0, 1.0, 1.0, 1.0);
    g.begin(TRIANGLES);
    for (x, y, s, t) in [(100.0, 100.0, 0.0, 0.0), (700.0, 100.0, 4.0, 0.0), (100.0, 600.0, 0.0, 4.0)] {
        g.tex_coord2(s, t);
        g.vertex4(x, y, 0.9, 1.0);
    }
    g.end();
}

/// Random primitives on a small odd-sized window under the state combination `variant` picks, perspective on odd variants:
/// every depth function, blend factor, filter, wrap, environment, culling mode, scissor and shade model comes up.
pub fn fuzz(variant: u32) -> Gl {
    fuzz_on(Gl::new(FUZZ_SIZE.0, FUZZ_SIZE.1, "fuzz", "fuzz"), variant)
}

pub const FUZZ_SIZE: (u32, u32) = (97, 61);

/// `fuzz` on a context of `FUZZ_SIZE` the caller made.
pub fn fuzz_on(mut g: Gl, variant: u32) -> Gl {
    let (w, h) = FUZZ_SIZE;
    let mut r = Rng::new(0x5eed_0000 + variant as u64);
    if variant & 1 == 0 {
        g.matrix_mode(PROJECTION);
        g.ortho(0.0, w as f32, 0.0, h as f32, -1.0, 1.0);
        g.matrix_mode(MODELVIEW);
    } else {
        perspective(&mut g, w, h);
    }
    g.clear_color(0.2, 0.1, 0.3, 0.5);
    // mid-range, so that GREATER and EQUAL have something to pass against
    g.clear_depth(0.5);
    g.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    let pick = |r: &mut Rng, n: u32| r.next() % n;
    g.shade_model(if pick(&mut r, 3) == 0 { FLAT } else { SMOOTH });
    if pick(&mut r, 4) != 0 {
        g.enable(DEPTH_TEST);
        g.depth_func(NEVER + pick(&mut r, 8));
        g.depth_mask(pick(&mut r, 5) != 0);
    }
    if pick(&mut r, 3) == 0 {
        g.enable(BLEND);
        const F: [u32; 8] = [ZERO, ONE, SRC_COLOR, ONE_MINUS_SRC_COLOR, SRC_ALPHA, ONE_MINUS_SRC_ALPHA, DST_ALPHA, DST_COLOR];
        g.blend_func(F[pick(&mut r, 8) as usize], F[pick(&mut r, 8) as usize]);
    }
    if pick(&mut r, 3) == 0 {
        g.enable(CULL_FACE);
        g.cull_face([FRONT, BACK, FRONT_AND_BACK][pick(&mut r, 3) as usize]);
        g.front_face([CCW, CW][pick(&mut r, 2) as usize]);
    }
    if pick(&mut r, 3) == 0 {
        g.enable(SCISSOR_TEST);
        g.scissor(pick(&mut r, 30) as i32 - 5, pick(&mut r, 20) as i32 - 5, 20 + pick(&mut r, 90) as i32, 10 + pick(&mut r, 60) as i32);
    }
    if pick(&mut r, 2) == 0 {
        g.enable(TEXTURE_2D);
        let id = g.gen_textures(1)[0];
        g.bind_texture(TEXTURE_2D, id);
        let (tw, th) = (1 << pick(&mut r, 4), 1 << pick(&mut r, 4));
        let px: Vec<u8> = (0..tw * th * 4).map(|_| r.next() as u8).collect();
        // SAFETY: `px` holds tw by th RGBA bytes
        unsafe { g.tex_image_2d(TEXTURE_2D, 0, tw as i32, th as i32, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
        g.tex_parameter(TEXTURE_2D, TEXTURE_MAG_FILTER, [NEAREST, LINEAR][pick(&mut r, 2) as usize]);
        g.tex_parameter(TEXTURE_2D, TEXTURE_MIN_FILTER, [NEAREST, LINEAR][pick(&mut r, 2) as usize]);
        g.tex_parameter(TEXTURE_2D, TEXTURE_WRAP_S, [REPEAT, CLAMP][pick(&mut r, 2) as usize]);
        g.tex_parameter(TEXTURE_2D, TEXTURE_WRAP_T, [REPEAT, CLAMP][pick(&mut r, 2) as usize]);
        g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, [MODULATE, DECAL, REPLACE][pick(&mut r, 3) as usize]);
    }
    let lit = pick(&mut r, 3) == 0;
    if lit {
        lights(&mut g);
        g.enable(NORMALIZE);
    }
    let persp = variant & 1 == 1;
    for k in 0..120 {
        let mode = [TRIANGLES, TRIANGLE_STRIP, TRIANGLE_FAN, QUADS, LINES, POINTS, QUAD_STRIP, POLYGON][pick(&mut r, 8) as usize];
        // every fifth primitive has one colour on all its vertices, as a flat-coloured or lit-flat face does
        let same = k % 5 == 0;
        let c = [r.f(), [0.0, 0.5, 1.0][pick(&mut r, 3) as usize], r.f(), [1.0, 0.5, r.f()][pick(&mut r, 3) as usize]];
        g.point_size(1.0 + pick(&mut r, 3) as f32);
        g.begin(mode);
        let n = 3 + pick(&mut r, 6);
        let (cx, cy) = (r.range(-10.0, 107.0), r.range(-10.0, 71.0));
        let span = [3.0, 12.0, 40.0, 300.0][pick(&mut r, 4) as usize];
        for _ in 0..n {
            if same {
                g.color4(c[0], c[1], c[2], c[3]);
            } else {
                g.color4(r.f(), r.f(), r.f(), r.f());
            }
            g.normal3(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
            g.tex_coord2(r.range(-1.5, 2.5), r.range(-1.5, 2.5));
            let (x, y, z) = (cx + r.range(-span, span), cy + r.range(-span, span), r.range(-0.95, 0.95));
            if persp {
                g.vertex4((x - 48.0) / 20.0, (y - 30.0) / 20.0, -2.0 - (z + 1.0) * 6.0 + r.range(-3.0, 1.0), 1.0);
            } else {
                g.vertex4(x, y, z, 1.0);
            }
        }
        g.end();
    }
    g
}

pub const FUZZ_VARIANTS: u32 = 40;
