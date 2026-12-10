//! The fixed scene `glscene.exe` draws and the host tests render: written once against [`Api`], the handful of OpenGL
//! calls it uses, so the same code runs on a [`Gl`] here and through `opengl32` in a guest, and a frame hash taken in
//! either place means the same thing.
use crate::consts::*;
use crate::Gl;

pub const WIDTH: i32 = 256;
pub const HEIGHT: i32 = 192;

pub trait Api {
    fn viewport(&mut self, x: i32, y: i32, w: i32, h: i32);
    fn clear_color(&mut self, r: f32, g: f32, b: f32, a: f32);
    fn clear(&mut self, mask: u32);
    fn matrix_mode(&mut self, m: u32);
    fn load_identity(&mut self);
    fn frustum(&mut self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64);
    fn ortho(&mut self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64);
    fn translate(&mut self, x: f32, y: f32, z: f32);
    fn rotate(&mut self, deg: f32, x: f32, y: f32, z: f32);
    fn enable(&mut self, cap: u32);
    fn disable(&mut self, cap: u32);
    fn depth_func(&mut self, f: u32);
    fn cull_face(&mut self, m: u32);
    fn shade_model(&mut self, m: u32);
    fn light4(&mut self, light: u32, pname: u32, v: [f32; 4]);
    fn material4(&mut self, pname: u32, v: [f32; 4]);
    fn material1(&mut self, pname: u32, v: f32);
    fn color_material(&mut self, mode: u32);
    fn begin(&mut self, mode: u32);
    fn end(&mut self);
    fn vertex3(&mut self, x: f32, y: f32, z: f32);
    fn vertex2(&mut self, x: f32, y: f32);
    fn normal3(&mut self, x: f32, y: f32, z: f32);
    fn tex_coord2(&mut self, s: f32, t: f32);
    fn color3(&mut self, r: f32, g: f32, b: f32);
    fn gen_texture(&mut self) -> u32;
    fn bind_texture(&mut self, id: u32);
    fn tex_image_rgba(&mut self, w: i32, h: i32, px: &[u8]);
    fn tex_parameter(&mut self, pname: u32, v: u32);
    fn tex_env_mode(&mut self, mode: u32);
}

impl<R: crate::raster::Raster> Api for Gl<R> {
    fn viewport(&mut self, x: i32, y: i32, w: i32, h: i32) {
        Gl::viewport(self, x, y, w, h)
    }
    fn clear_color(&mut self, r: f32, g: f32, b: f32, a: f32) {
        Gl::clear_color(self, r, g, b, a)
    }
    fn clear(&mut self, mask: u32) {
        Gl::clear(self, mask)
    }
    fn matrix_mode(&mut self, m: u32) {
        Gl::matrix_mode(self, m)
    }
    fn load_identity(&mut self) {
        Gl::load_identity(self)
    }
    fn frustum(&mut self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
        Gl::frustum(self, l as f32, r as f32, b as f32, t as f32, n as f32, f as f32)
    }
    fn ortho(&mut self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
        Gl::ortho(self, l as f32, r as f32, b as f32, t as f32, n as f32, f as f32)
    }
    fn translate(&mut self, x: f32, y: f32, z: f32) {
        Gl::translate(self, x, y, z)
    }
    fn rotate(&mut self, deg: f32, x: f32, y: f32, z: f32) {
        Gl::rotate(self, deg, x, y, z)
    }
    fn enable(&mut self, cap: u32) {
        Gl::enable(self, cap)
    }
    fn disable(&mut self, cap: u32) {
        Gl::disable(self, cap)
    }
    fn depth_func(&mut self, f: u32) {
        Gl::depth_func(self, f)
    }
    fn cull_face(&mut self, m: u32) {
        Gl::cull_face(self, m)
    }
    fn shade_model(&mut self, m: u32) {
        Gl::shade_model(self, m)
    }
    fn light4(&mut self, light: u32, pname: u32, v: [f32; 4]) {
        Gl::light(self, light, pname, &v)
    }
    fn material4(&mut self, pname: u32, v: [f32; 4]) {
        Gl::material(self, FRONT_AND_BACK, pname, &v)
    }
    fn material1(&mut self, pname: u32, v: f32) {
        Gl::material(self, FRONT_AND_BACK, pname, &[v])
    }
    fn color_material(&mut self, mode: u32) {
        Gl::color_material(self, FRONT_AND_BACK, mode)
    }
    fn begin(&mut self, mode: u32) {
        Gl::begin(self, mode)
    }
    fn end(&mut self) {
        Gl::end(self)
    }
    fn vertex3(&mut self, x: f32, y: f32, z: f32) {
        Gl::vertex4(self, x, y, z, 1.0)
    }
    fn vertex2(&mut self, x: f32, y: f32) {
        Gl::vertex4(self, x, y, 0.0, 1.0)
    }
    fn normal3(&mut self, x: f32, y: f32, z: f32) {
        Gl::normal3(self, x, y, z)
    }
    fn tex_coord2(&mut self, s: f32, t: f32) {
        Gl::tex_coord2(self, s, t)
    }
    fn color3(&mut self, r: f32, g: f32, b: f32) {
        Gl::color4(self, r, g, b, 1.0)
    }
    fn gen_texture(&mut self) -> u32 {
        Gl::gen_textures(self, 1)[0]
    }
    fn bind_texture(&mut self, id: u32) {
        Gl::bind_texture(self, TEXTURE_2D, id)
    }
    fn tex_image_rgba(&mut self, w: i32, h: i32, px: &[u8]) {
        // SAFETY: `px` holds w * h RGBA pixels, which the callers guarantee
        unsafe { Gl::tex_image_2d(self, TEXTURE_2D, 0, w, h, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) }
    }
    fn tex_parameter(&mut self, pname: u32, v: u32) {
        Gl::tex_parameter(self, TEXTURE_2D, pname, v)
    }
    fn tex_env_mode(&mut self, mode: u32) {
        Gl::tex_env(self, TEXTURE_ENV, TEXTURE_ENV_MODE, mode)
    }
}

/// A 16 by 16 checkerboard of 2 by 2 squares, two colours.
pub fn checker() -> [u8; 16 * 16 * 4] {
    let mut t = [255u8; 16 * 16 * 4];
    for y in 0..16 {
        for x in 0..16 {
            let on = (x / 4 + y / 4) % 2 == 0;
            let c: [u8; 4] = if on { [240, 200, 60, 255] } else { [40, 70, 200, 255] };
            t[(y * 16 + x) * 4..][..4].copy_from_slice(&c);
        }
    }
    t
}

/// Six faces of the unit cube centred on the origin, with normals and, when `uv`, texture coordinates.
fn cube<A: Api>(a: &mut A, uv: bool) {
    const FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0., 0., 1.], [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]]),
        ([0., 0., -1.], [[1., -1., -1.], [-1., -1., -1.], [-1., 1., -1.], [1., 1., -1.]]),
        ([1., 0., 0.], [[1., -1., 1.], [1., -1., -1.], [1., 1., -1.], [1., 1., 1.]]),
        ([-1., 0., 0.], [[-1., -1., -1.], [-1., -1., 1.], [-1., 1., 1.], [-1., 1., -1.]]),
        ([0., 1., 0.], [[-1., 1., 1.], [1., 1., 1.], [1., 1., -1.], [-1., 1., -1.]]),
        ([0., -1., 0.], [[-1., -1., -1.], [1., -1., -1.], [1., -1., 1.], [-1., -1., 1.]]),
    ];
    const UV: [[f32; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    a.begin(QUADS);
    for (n, v) in FACES {
        a.normal3(n[0], n[1], n[2]);
        for (i, p) in v.iter().enumerate() {
            if uv {
                a.tex_coord2(UV[i][0], UV[i][1]);
            }
            a.vertex3(p[0], p[1], p[2]);
        }
    }
    a.end();
}

/// The scene: two lit, depth-tested cubes (one textured and modulated, one coloured through colour material) that
/// intersect, then a window-space overlay of flat quads and lines whose coverage OpenGL fixes exactly.
pub fn draw<A: Api>(a: &mut A) {
    a.viewport(0, 0, WIDTH, HEIGHT);
    a.clear_color(0.1, 0.1, 0.3, 1.0);
    a.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    a.matrix_mode(PROJECTION);
    a.load_identity();
    a.frustum(-1.0, 1.0, -0.75, 0.75, 2.0, 20.0);
    a.matrix_mode(MODELVIEW);
    a.load_identity();
    a.enable(DEPTH_TEST);
    a.depth_func(LESS);
    a.enable(CULL_FACE);
    a.cull_face(BACK);
    a.enable(NORMALIZE);
    a.enable(LIGHTING);
    a.enable(LIGHT0);
    a.light4(LIGHT0, POSITION, [2.0, 3.0, 4.0, 0.0]);
    a.light4(LIGHT0, AMBIENT, [0.15, 0.15, 0.15, 1.0]);
    a.light4(LIGHT0, DIFFUSE, [1.0, 1.0, 1.0, 1.0]);
    a.light4(LIGHT0, SPECULAR, [1.0, 1.0, 1.0, 1.0]);
    a.material4(SPECULAR, [0.5, 0.5, 0.5, 1.0]);
    a.material1(SHININESS, 20.0);

    let tex = a.gen_texture();
    a.bind_texture(tex);
    a.tex_image_rgba(16, 16, &checker());
    a.tex_parameter(TEXTURE_MIN_FILTER, NEAREST);
    a.tex_parameter(TEXTURE_MAG_FILTER, NEAREST);
    a.tex_env_mode(MODULATE);

    // the textured cube
    a.enable(TEXTURE_2D);
    a.translate(-0.6, 0.0, -6.0);
    a.rotate(30.0, 1.0, 1.0, 0.0);
    cube(a, true);
    a.disable(TEXTURE_2D);

    // a coloured cube through the first one, with a different pose
    a.load_identity();
    a.translate(0.7, 0.2, -6.0);
    a.rotate(-20.0, 0.0, 1.0, 0.3);
    a.enable(COLOR_MATERIAL);
    a.color_material(AMBIENT_AND_DIFFUSE);
    a.color3(0.9, 0.2, 0.2);
    cube(a, false);
    a.disable(COLOR_MATERIAL);

    // the overlay: window coordinates, no lighting, no depth test, no culling
    a.disable(LIGHTING);
    a.disable(DEPTH_TEST);
    a.disable(CULL_FACE);
    a.matrix_mode(PROJECTION);
    a.load_identity();
    a.ortho(0.0, WIDTH as f64, 0.0, HEIGHT as f64, -1.0, 1.0);
    a.matrix_mode(MODELVIEW);
    a.load_identity();
    a.begin(QUADS);
    a.color3(1.0, 0.0, 0.0);
    for (x, y) in [(8., 8.), (40., 8.), (40., 24.), (8., 24.)] {
        a.vertex2(x, y);
    }
    a.color3(0.0, 1.0, 0.0);
    for (x, y) in [(24., 16.), (56., 16.), (56., 32.), (24., 32.)] {
        a.vertex2(x, y);
    }
    a.color3(1.0, 1.0, 1.0);
    for (x, y) in [(200., 160.), (248., 160.), (248., 184.), (200., 184.)] {
        a.vertex2(x, y);
    }
    a.end();
    a.shade_model(SMOOTH);
    a.begin(LINES);
    a.color3(1.0, 1.0, 0.0);
    a.vertex2(4.0, 4.0);
    a.color3(0.0, 1.0, 1.0);
    a.vertex2(100.0, 60.0);
    a.end();
}

/// Triangles only, for a board whose rendering engine draws them: untextured, unlit, Z-buffered, no culling, no lines. Two
/// Gouraud triangles that pass through each other, a flat one in front of both and a small one behind them.
pub fn draw_tris<A: Api>(a: &mut A) {
    a.viewport(0, 0, WIDTH, HEIGHT);
    a.clear_color(0.1, 0.1, 0.3, 1.0);
    a.clear(DEPTH_BUFFER_BIT | COLOR_BUFFER_BIT);
    a.matrix_mode(PROJECTION);
    a.load_identity();
    a.frustum(-1.0, 1.0, -0.75, 0.75, 2.0, 20.0);
    a.matrix_mode(MODELVIEW);
    a.load_identity();
    a.enable(DEPTH_TEST);
    a.depth_func(LESS);
    a.shade_model(SMOOTH);
    a.begin(TRIANGLES);
    // the first leans away to the right, the second to the left, so they cross in the middle
    a.color3(1.0, 0.1, 0.1);
    a.vertex3(-1.8, -1.2, -4.0);
    a.color3(0.1, 1.0, 0.1);
    a.vertex3(1.6, -1.0, -7.0);
    a.color3(0.1, 0.1, 1.0);
    a.vertex3(0.2, 1.4, -5.5);
    a.color3(1.0, 1.0, 0.1);
    a.vertex3(1.8, -1.1, -4.0);
    a.color3(0.1, 1.0, 1.0);
    a.vertex3(-1.5, -0.9, -7.0);
    a.color3(1.0, 0.1, 1.0);
    a.vertex3(-0.2, 1.3, -5.5);
    a.end();
    a.shade_model(FLAT);
    a.begin(TRIANGLES);
    a.color3(0.9, 0.5, 0.1);
    a.vertex3(-0.9, -0.2, -3.0);
    a.vertex3(0.5, -0.5, -3.0);
    a.vertex3(0.0, 0.5, -3.0);
    // far behind everything
    a.color3(1.0, 1.0, 1.0);
    a.vertex3(-0.2, -1.3, -12.0);
    a.vertex3(0.9, -1.3, -12.0);
    a.vertex3(0.3, 0.4, -12.0);
    a.end();
}

/// FNV-1a over the bytes, 64 bits.
pub fn hash(bytes: impl Iterator<Item = u8>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
