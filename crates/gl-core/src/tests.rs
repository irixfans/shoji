use std::vec::Vec;

use crate::consts::*;
use crate::scene;
use crate::Gl;

#[path = "../benches/raster/scenes.rs"]
mod scenes;

fn gl(w: u32, h: u32) -> Gl {
    let mut g = Gl::new(w, h, "test", "test");
    g.matrix_mode(PROJECTION);
    g.ortho(0.0, w as f32, 0.0, h as f32, -1.0, 1.0);
    g.matrix_mode(MODELVIEW);
    g
}

fn quad(g: &mut Gl, x0: f32, y0: f32, x1: f32, y1: f32, z: f32) {
    g.begin(QUADS);
    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        g.vertex4(x, y, z, 1.0);
    }
    g.end();
}

fn lit(g: &Gl) -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    for y in 0..g.h {
        for x in 0..g.w {
            if g.raster.color[(y * g.w + x) as usize] & 0x00ff_ffff != 0 {
                v.push((x, y));
            }
        }
    }
    v
}

#[test]
fn a_window_aligned_quad_covers_exactly_its_pixels() {
    let mut g = gl(16, 16);
    g.color4(1.0, 0.0, 0.0, 1.0);
    quad(&mut g, 2.0, 3.0, 10.0, 9.0, 0.0);
    let p = lit(&g);
    assert_eq!(p.len(), 8 * 6);
    assert!(p.iter().all(|&(x, y)| (2..10).contains(&x) && (3..9).contains(&y)));
    assert_eq!(g.raster.color[(3 * 16 + 2) as usize], 0xff00_00ff);
}

#[test]
fn quads_that_share_an_edge_leave_no_gap_and_no_double_pixel() {
    let mut g = gl(16, 16);
    g.color4(1.0, 1.0, 1.0, 1.0);
    g.enable(BLEND);
    g.blend_func(ONE, ONE);
    g.color4(0.5, 0.0, 0.0, 1.0);
    quad(&mut g, 1.0, 1.0, 7.5, 9.0, 0.0);
    quad(&mut g, 7.5, 1.0, 14.0, 9.0, 0.0);
    // an edge through pixel centres is owned by one side: 6.5 + 6.5 columns of 8 rows, no pixel added twice
    let p = lit(&g);
    assert_eq!(p.len(), 13 * 8);
    assert!(p.iter().all(|&(x, y)| g.raster.color[(y * 16 + x) as usize] & 255 == 128));
}

#[test]
fn the_nearer_quad_wins_in_either_order() {
    for order in [[0.5, -0.5], [-0.5, 0.5]] {
        let mut g = gl(8, 8);
        g.enable(DEPTH_TEST);
        for z in order {
            g.color4(if z < 0.0 { 1.0 } else { 0.0 }, if z < 0.0 { 0.0 } else { 1.0 }, 0.0, 1.0);
            quad(&mut g, 0.0, 0.0, 8.0, 8.0, z);
        }
        // the eye looks down -z, so the quad at z = 0.5 is nearer than the one at -0.5 and is green
        assert!(g.raster.color.iter().all(|&p| p == 0xff00_ff00), "{order:?}");
    }
}

#[test]
fn a_back_facing_triangle_is_culled_only_when_asked() {
    let mut g = gl(8, 8);
    for cull in [false, true] {
        g.clear_color(0.0, 0.0, 0.0, 0.0);
        g.clear(COLOR_BUFFER_BIT);
        if cull {
            g.enable(CULL_FACE);
        }
        g.begin(TRIANGLES);
        for (x, y) in [(1.0, 1.0), (1.0, 7.0), (7.0, 1.0)] {
            g.vertex4(x, y, 0.0, 1.0);
        }
        g.end();
        assert_eq!(lit(&g).is_empty(), cull);
    }
}

#[test]
fn a_directional_light_down_the_normal_gives_ambient_plus_diffuse() {
    let mut g = gl(4, 4);
    g.enable(LIGHTING);
    g.enable(LIGHT0);
    g.normal3(0.0, 0.0, 1.0);
    g.begin(POINTS);
    g.vertex4(1.5, 1.5, 0.0, 1.0);
    g.end();
    // emission 0, model ambient 0.2 * material 0.2 = 0.04, light 0: diffuse 1 * 0.8 and no specular
    let want = (0.84f32 * 255.0 + 0.5) as u32;
    assert_eq!(g.raster.color[(1 * 4 + 1) as usize] & 255, want);
}

#[test]
fn a_texture_maps_its_texels_to_the_quad_nearest() {
    let mut g = gl(8, 8);
    g.enable(TEXTURE_2D);
    g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, REPLACE);
    g.bind_texture(TEXTURE_2D, 1);
    let px: [u8; 16] = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
    unsafe { g.tex_image_2d(TEXTURE_2D, 0, 2, 2, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
    g.tex_parameter(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    g.begin(QUADS);
    for (s, t, x, y) in [(0., 0., 0., 0.), (1., 0., 8., 0.), (1., 1., 8., 8.), (0., 1., 0., 8.)] {
        g.tex_coord2(s, t);
        g.vertex4(x, y, 0.0, 1.0);
    }
    g.end();
    assert_eq!(g.get_error(), 0);
    let at = |x: u32, y: u32| g.raster.color[(y * 8 + x) as usize];
    assert_eq!((at(1, 1), at(6, 1), at(1, 6), at(6, 6)), (0xff00_00ff, 0xff00_ff00, 0xffff_0000, 0xffff_ffff));
}

#[test]
fn a_triangle_through_the_near_plane_is_clipped_not_dropped() {
    let mut g = Gl::new(32, 32, "t", "t");
    g.matrix_mode(PROJECTION);
    g.frustum(-1.0, 1.0, -1.0, 1.0, 1.0, 10.0);
    g.matrix_mode(MODELVIEW);
    g.begin(TRIANGLES);
    for (x, y, z) in [(-1.0, -1.0, -3.0), (1.0, -1.0, -3.0), (0.0, 1.0, 1.0)] {
        g.vertex4(x, y, z, 1.0);
    }
    g.end();
    assert!(g.stats_sum().fragments > 20);
}

#[test]
fn state_errors_are_reported_once_and_cleared() {
    let mut g = Gl::new(4, 4, "t", "t");
    g.end();
    assert_eq!(g.get_error(), INVALID_OPERATION);
    g.begin(QUADS);
    g.begin(QUADS);
    assert_eq!(g.get_error(), INVALID_OPERATION);
    assert_eq!(g.get_error(), 0);
    g.enable(0x1234);
    assert_eq!(g.get_error(), INVALID_OPERATION, "enable inside begin");
    g.end();
    g.enable(0x1234);
    assert_eq!(g.get_error(), INVALID_ENUM);
    g.pop_matrix();
    assert_eq!(g.get_error(), STACK_UNDERFLOW);
}

#[test]
fn a_scissored_clear_fills_only_its_rectangle_and_keeps_a_masked_depth() {
    let mut g = gl(8, 6);
    g.clear_color(1.0, 0.0, 0.0, 1.0);
    g.clear_depth(0.25);
    g.enable(SCISSOR_TEST);
    g.scissor(2, 1, 3, 2);
    g.depth_mask(false);
    g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    let red = (0..48).filter(|&i| g.raster.color[i] == 0xff00_00ff).collect::<Vec<_>>();
    assert_eq!(red, [10, 11, 12, 18, 19, 20]);
    assert!(g.raster.depth.iter().all(|&z| z == 0x00ff_ffff));
    g.depth_mask(true);
    g.clear(DEPTH_BUFFER_BIT);
    assert_eq!(g.raster.depth.iter().filter(|&&z| z != 0x00ff_ffff).count(), 6);
}

/// The normal matrix is kept between vertices: it must follow the modelview matrix through a rotation and a pop.
#[test]
fn lighting_follows_the_modelview_matrix_through_a_push_a_rotation_and_a_pop() {
    let mut g = gl(4, 4);
    g.enable(LIGHTING);
    g.enable(LIGHT0);
    // the vertex sits on the axis, so turning the matrix turns the normal and leaves the pixel where it is
    g.translate(2.0, 2.0, 0.0);
    let lit = |g: &mut Gl| {
        g.begin(POINTS);
        g.normal3(0.0, 0.0, 1.0);
        g.vertex4(0.0, 0.0, 0.0, 1.0);
        g.end();
        let p = g.raster.color[2 * 4 + 2];
        g.clear(COLOR_BUFFER_BIT);
        p
    };
    let before = lit(&mut g);
    g.push_matrix();
    g.rotate(90.0, 0.0, 1.0, 0.0);
    let turned = lit(&mut g);
    g.pop_matrix();
    assert!(before != 0 && turned != 0 && before != turned);
    assert_eq!(lit(&mut g), before);
}

fn scene_frame() -> Gl {
    let mut g = Gl::new(scene::WIDTH as u32, scene::HEIGHT as u32, "SGI", "TEST");
    scene::draw(&mut g);
    assert_eq!(g.get_error(), 0);
    g
}

fn frame_hash(g: &Gl) -> u64 {
    scene::hash(g.pixels().iter().flat_map(|p| p.to_le_bytes()))
}

#[test]
fn the_scene_draws_both_cubes_and_the_overlay() {
    let g = scene_frame();
    let at = |x: u32, y: u32| g.raster.color[(y * g.w + x) as usize];
    // the overlay: exact quad coverage, the green quad over the red where they meet
    assert_eq!(at(10, 10), 0xff00_00ff);
    assert_eq!(at(30, 20), 0xff00_ff00);
    assert_eq!(at(220, 170), 0xffff_ffff);
    // the clear colour in a corner the cubes and the overlay miss
    assert_eq!(at(255, 191), 0xff4d_1a1a);
    // each cube put pixels on the screen: neither the clear colour nor an overlay colour
    let cleared = g.raster.color.iter().filter(|&&p| p == 0xff4d_1a1a).count();
    assert!(cleared < 256 * 192 * 7 / 10 && cleared > 256 * 192 / 3, "{cleared}");
}

#[test]
fn the_scene_is_the_same_frame_every_time() {
    assert_eq!(frame_hash(&scene_frame()), frame_hash(&scene_frame()));
}

/// The numbers `indy-gl-scene` expects from the guest: the same code on the MIPS FPU must give the same frame.
#[test]
fn the_scene_has_the_hash_and_counts_the_boot_check_names() {
    let g = scene_frame();
    assert_eq!(frame_hash(&g), 0x0c1d_1247_6166_76e7);
    let s = g.stats_sum();
    assert_eq!((s.triangles, s.lines, s.points, s.fragments, s.clears, s.vertices), (16, 1, 0, 21741, 1, 62));
}

#[test]
fn the_matrices_and_helpers_the_guest_program_probes_have_these_bits() {
    use crate::math;
    let mut g = Gl::new(4, 4, "t", "t");
    g.matrix_mode(PROJECTION);
    g.frustum(-1.0, 1.0, -0.75, 0.75, 2.0, 20.0);
    let mut p = [0f32; 16];
    g.get_floats(PROJECTION_MATRIX, &mut p);
    g.matrix_mode(MODELVIEW);
    g.translate(-0.6, 0.0, -6.0);
    g.rotate(30.0, 1.0, 1.0, 0.0);
    let mut m = [0f32; 16];
    g.get_floats(MODELVIEW_MATRIX, &mut m);
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&[p[0], p[5], p[10], p[14], m[0], m[5], m[12], m[14]]), [0x4000_0000, 0x402a_aaab, 0xbf9c_71c7, 0xc08e_38e4, 0x3f6e_d9ec, 0x3f6e_d9ec, 0xbf19_999a, 0xc0c0_0000]);
    let (sn, cs) = math::sincos_deg(30.0);
    let n = math::normalize3([1.0, 1.0, 0.0]);
    assert_eq!(bits(&[math::sqrt(2.0), math::floor(30.0 / 90.0 + 0.5), sn, cs, n[0], math::powi(1.5, 3)]), [0x3fb5_04f3, 0, 0x3f00_0000, 0x3f5d_b3d7, 0x3f35_04f3, 0x4058_0000]);
}

#[test]
fn the_scene_as_a_span_stream_paints_the_same_window_from_far_fewer_words_than_pixels() {
    use crate::span::{op_len, FILL, RUN};
    let (w, h) = (scene::WIDTH as u32, scene::HEIGHT as u32);
    let mut g = Gl::new_spans(w, h, "test", "test");
    g.hw_enable(true);
    scene::draw(&mut g);
    g.hw_flush();
    let words = g.hw_take(usize::MAX);
    // replay the ops in order on a top-left-origin window and compare with the colour buffer, bottom row first
    let mut win = alloc_window(w, h);
    let (mut i, mut fills, mut run_px) = (0, 0, 0);
    while i < words.len() {
        let (n, xy) = (op_len(words[i]), words[i + 1]);
        let (x, y) = ((xy & 0xffff) as usize, (xy >> 16) as usize);
        match words[i] & 0xff {
            FILL => {
                let (fw, fh) = ((words[i + 2] & 0xffff) as usize, (words[i + 2] >> 16) as usize);
                for r in y..y + fh {
                    win[r * w as usize + x..][..fw].fill(words[i + 3]);
                }
                fills += 1;
            }
            RUN => {
                let k = (words[i] >> 8) as usize;
                win[y * w as usize + x..][..k].copy_from_slice(&words[i + 2..i + 2 + k]);
                run_px += k;
            }
            op => panic!("op {op}"),
        }
        i += n;
    }
    let want: Vec<u32> = (0..h as usize).rev().flat_map(|r| g.pixels()[r * w as usize..][..w as usize].to_vec()).collect();
    assert_eq!(win, want);
    // no more than a quarter of the window's pixels travel as words: the rest are fills
    assert!(words.len() < (w * h) as usize / 4, "{} words for {} pixels ({fills} fills, {run_px} pixels in runs)", words.len(), w * h);
}

fn alloc_window(w: u32, h: u32) -> Vec<u32> {
    std::vec![0; (w * h) as usize]
}

/// Colour, depth and counters of a finished frame: what an optimised rasteriser must leave exactly as it was.
fn state_hash(g: &Gl) -> u64 {
    let s = g.stats_sum();
    let counts = [s.triangles, s.lines, s.points, s.fragments, s.clears, s.vertices];
    scene::hash(g.raster.color.iter().chain(&g.raster.depth).chain(&counts).flat_map(|p| p.to_le_bytes()))
}

/// Pinned from the rasteriser before it was optimised: every depth function, blend factor, filter, wrap, environment,
/// cull mode, scissor and shade model, with clipped and off-screen primitives.
#[test]
fn random_primitives_under_every_state_draw_the_pixels_depths_and_counts_they_always_did() {
    let got: Vec<u64> = (0..scenes::FUZZ_VARIANTS).map(|v| state_hash(&scenes::fuzz(v))).collect();
    assert_eq!(got, FUZZ_PINS);
}

/// A triangle too big for 32-bit edge values is walked in 64 bits: that walk must give the same frames.
#[test]
fn the_64_bit_walk_draws_what_the_32_bit_walk_does() {
    let got: Vec<u64> = (0..scenes::FUZZ_VARIANTS)
        .map(|v| {
            let mut g = Gl::new(scenes::FUZZ_SIZE.0, scenes::FUZZ_SIZE.1, "fuzz", "fuzz");
            g.raster.wide = true;
            state_hash(&scenes::fuzz_on(g, v))
        })
        .collect();
    assert_eq!(got, FUZZ_PINS);
}

#[test]
fn the_benchmark_scenes_draw_the_frames_they_always_did() {
    let got: Vec<u64> = scenes::SCENES
        .iter()
        .map(|s| {
            let mut g = Gl::new(s.w, s.h, "t", "t");
            (s.draw)(&mut g);
            state_hash(&g)
        })
        .collect();
    assert_eq!(got, SCENE_PINS);
}

const FUZZ_PINS: [u64; 40] = [
    0xd50943dc63eaa245, 0xe7ae1b8c263bf23e, 0x7afe74c3da78912e, 0x441f9af837ac6f22,
    0xff543a23bdf21915, 0xb2c3aec5f64bb40f, 0x5d5edfa3de66195f, 0x6fa23c6e9a281274,
    0x6ef2148c607205c5, 0x1c44a7841a4a5de3, 0xeb1320e34826893b, 0xb2a13698f9c6c686,
    0x1ecbb70e3323acbd, 0x3c9ed772033c6b84, 0x4865c454b9865ee8, 0x4b881ba0a31961f5,
    0xa7b9570322cc62a9, 0x49121bd408af002d, 0xfc0a0531d3da998d, 0x2a9385a2dad08f08,
    0x7d31cb94bc1b9e16, 0xc3cbd0e896433a6b, 0x0ebc207d7d95262a, 0xd7b028723c0ff056,
    0xe0f0a5af8560f3b4, 0x6ff0c5118cf95877, 0xa6b194474273833b, 0x826a2403b54bf695,
    0x06e890c66606b083, 0x3c7e633f511eceda, 0xa8320655e826e360, 0x9d65b44391c378be,
    0x6e10c7122ff4cc6b, 0xf99488ea4557e312, 0xbdf97445279b67ba, 0x86fa1d49a2c4439c,
    0x9c54c474b990d87c, 0x620b45bcf84210bb, 0x57d95463991c7d51, 0x7a87b94d3cb5674b,
];
const SCENE_PINS: [u64; 6] = [
    0x806403cd98e2de66, 0x0337f7a6481672ca, 0x4f6f6d1cf8ac3ec0,
    0x3425d426160a960f, 0x8cc95d7500d971ac,
    0x3a119ea40044326d,
];

/// What a 32-bit screen shows of the window (`o2-gl-scene`'s crop): RGB, top row first, alpha dropped, the frame's colours unchanged.
#[test]
fn the_scene_window_on_a_true_colour_screen_is_the_frame_as_rgb_top_row_first() {
    let g = scene_frame();
    let (w, h) = (g.w as usize, g.h as usize);
    let rgb = (0..h).rev().flat_map(|r| g.pixels()[r * w..][..w].iter().flat_map(|p| [*p as u8, (*p >> 8) as u8, (*p >> 16) as u8]));
    assert_eq!(scene::hash(rgb), 0x2f11_81e7_75dd_6791);
}

/// A back end that only counts what it is handed.
#[derive(Default)]
struct Counting {
    tris: u32,
    states: std::vec::Vec<u32>,
    frame: std::vec::Vec<u32>,
}

impl crate::Raster for Counting {
    fn can(&self, _: &crate::RasterState) -> bool {
        true
    }
    fn state(&mut self, dirty: u32, _: &crate::RasterState) {
        self.states.push(dirty);
    }
    fn tri(&mut self, _: Option<&crate::Texture>, _: &crate::Win, _: &crate::Win, _: &crate::Win, _: [f32; 4]) {
        self.tris += 1;
    }
    fn line(&mut self, _: Option<&crate::Texture>, _: &crate::Win, _: &crate::Win) {}
    fn point(&mut self, _: Option<&crate::Texture>, _: &crate::Win) {}
    fn clear(&mut self, _: u32, _: [i32; 4]) {}
    fn read(&self, _: crate::raster::Plane, _: [i32; 4], _: &mut [u32]) {}
    fn flush(&mut self) {}
    fn finish(&mut self) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn frame(&self) -> &[u32] {
        &self.frame
    }
    fn stats(&self) -> crate::raster::RasterStats {
        Default::default()
    }
    fn take_stats(&mut self) -> crate::raster::RasterStats {
        Default::default()
    }
}

#[test]
fn a_back_end_hears_of_state_once_per_change_and_gets_window_space_triangles() {
    use crate::raster::dirty;
    let mut g = Gl::with_raster(8, 8, "t", "t", Counting::default());
    g.ortho(0.0, 8.0, 0.0, 8.0, -1.0, 1.0);
    let tri = |g: &mut Gl<Counting>| {
        g.begin(TRIANGLES);
        for (x, y) in [(1.0, 1.0), (6.0, 1.0), (1.0, 6.0)] {
            g.vertex4(x, y, 0.0, 1.0);
        }
        g.end();
    };
    tri(&mut g);
    tri(&mut g);
    g.enable(DEPTH_TEST);
    g.depth_func(LEQUAL);
    tri(&mut g);
    assert_eq!((g.raster.tris, g.raster.states), (3, std::vec![dirty::ALL, dirty::DEPTH]));
}

/// The whole scene window, on the screen.
const WHOLE: [i32; 4] = [0, 0, scene::WIDTH, scene::HEIGHT];

#[test]
fn an_untextured_depth_tested_frame_is_offered_to_the_engine_as_a_clear_and_its_triangles() {
    use crate::span::{op_len, ENG_CLEAR, ENG_TRI, NO_DEPTH};
    let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
    g.hw_enable(true);
    g.hw_engine(true);
    scene::draw_tris(&mut g);
    g.hw_flush();
    let tris = g.stats_sum().triangles;
    assert_eq!(g.hw_engine_triangles(), 4);
    let ops = g.hw_take_engine(WHOLE).expect("every primitive is one the engine draws");
    assert!(tris >= 4);
    // the clear first (the clear colour, depth 1.0 as 24 bits), then the triangles in the order drawn
    assert_eq!(ops[..3], [ENG_CLEAR, crate::raster::pack([0.1, 0.1, 0.3, 1.0]), 0xff_ffff]);
    let (mut i, mut n) = (0, 0);
    while i < ops.len() {
        n += (ops[i] == ENG_TRI) as u32;
        i += op_len(ops[i]);
    }
    assert_eq!((i, n), (ops.len(), 4));
    assert_ne!(ops[2], NO_DEPTH);
    // the frame is taken: the span ops went with it, and the next frame starts clean
    assert_eq!(g.hw_pending(), 0);
    assert!(g.hw_take_engine(WHOLE).is_none());
}

#[test]
fn a_frame_with_any_primitive_the_engine_cannot_draw_goes_entirely_by_spans() {
    // a line, a blended triangle and the textured scene each spoil the frame
    use crate::scene::Api;
    let tris = |g: &mut Gl<crate::span::SpanRaster>| scene::draw_tris(g);
    let frame = |extra: fn(&mut Gl<crate::span::SpanRaster>)| {
        let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
        g.hw_enable(true);
        g.hw_engine(true);
        tris(&mut g);
        extra(&mut g);
        g.hw_flush();
        let spans = g.hw_pending();
        (g.hw_take_engine(WHOLE), spans)
    };
    let (ok, _) = frame(|_| {});
    assert!(ok.is_some());
    let (none, spans) = frame(|g| {
        Api::begin(g, LINES);
        g.vertex3(-0.5, -0.5, -3.0);
        g.vertex3(0.5, 0.5, -3.0);
        Api::end(g);
    });
    assert!(none.is_none() && spans > 0, "a line is the CPU's");
    let (none, _) = frame(|g| {
        g.enable(BLEND);
        // the screen has no destination alpha, so a factor that reads it is left to the CPU's buffer
        g.blend_func(DST_ALPHA, ZERO);
        g.begin(TRIANGLES);
        g.vertex3(-0.5, -0.5, -3.0);
        g.vertex3(0.5, -0.5, -3.0);
        g.vertex3(0.0, 0.5, -3.0);
        g.end();
    });
    assert!(none.is_none(), "a blend that reads destination alpha is the CPU's");
    let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
    g.hw_enable(true);
    g.hw_engine(true);
    scene::draw(&mut g);
    g.hw_flush();
    assert!(g.hw_take_engine(WHOLE).is_none(), "the lit, textured scene is the CPU's");
    // with the engine off nothing is collected, and the spans are all there is
    let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
    g.hw_enable(true);
    scene::draw_tris(&mut g);
    g.hw_flush();
    assert!(g.hw_take_engine(WHOLE).is_none() && g.hw_pending() > 0);
}

/// The scene's viewport and projection, an identity model-view.
fn view(g: &mut Gl<crate::span::SpanRaster>) {
    g.viewport(0, 0, scene::WIDTH, scene::HEIGHT);
    g.matrix_mode(PROJECTION);
    g.load_identity();
    g.frustum(-1.0, 1.0, -0.75, 0.75, 2.0, 20.0);
    g.matrix_mode(MODELVIEW);
    g.load_identity();
}

/// The flags word of each engine triangle in `ops`, in order.
fn eng_tri_flags(ops: &[u32]) -> std::vec::Vec<u32> {
    let (mut i, mut out) = (0, std::vec::Vec::new());
    while i < ops.len() {
        if ops[i] == crate::span::ENG_TRI {
            out.push(ops[i + 1]);
        }
        i += crate::span::op_len(ops[i]);
    }
    out
}

#[test]
fn each_depth_function_and_a_masked_depth_write_reach_the_engine_in_the_triangle_flags() {
    use crate::scene::Api;
    use crate::span::{ENG_DEPTH, ENG_DEPTH_FUNC_SHIFT, ENG_DEPTH_READ_ONLY, ENG_SMOOTH};
    let tri = |g: &mut Gl<crate::span::SpanRaster>| {
        g.begin(TRIANGLES);
        g.vertex3(-0.5, -0.5, -3.0);
        g.vertex3(0.5, -0.5, -3.0);
        g.vertex3(0.0, 0.5, -3.0);
        g.end();
    };
    let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
    g.hw_enable(true);
    g.hw_engine(true);
    g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    g.enable(DEPTH_TEST);
    view(&mut g);
    // NEVER (0x200) to ALWAYS (0x207), then LESS with the depth write off, then the test off
    for f in NEVER..=ALWAYS {
        g.depth_func(f);
        tri(&mut g);
    }
    g.depth_func(LESS);
    g.depth_mask(false);
    tri(&mut g);
    g.disable(DEPTH_TEST);
    tri(&mut g);
    g.hw_flush();
    let ops = g.hw_take_engine(WHOLE).expect("every one of them is an engine triangle");
    // smooth shading is GL's default
    let mut want: std::vec::Vec<u32> = (0..8).map(|f| ENG_SMOOTH | ENG_DEPTH | f << ENG_DEPTH_FUNC_SHIFT).collect();
    want.push(ENG_SMOOTH | ENG_DEPTH | 1 << ENG_DEPTH_FUNC_SHIFT | ENG_DEPTH_READ_ONLY);
    want.push(ENG_SMOOTH);
    assert_eq!(eng_tri_flags(&ops), want);
}

#[test]
fn a_depth_clear_alone_over_the_window_is_an_op_that_lets_depth_tested_triangles_follow() {
    use crate::scene::Api;
    use crate::span::{ENG_CLEAR_DEPTH, ENG_TRI};
    let frame = |mask: u32, rect_clear: bool| {
        let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
        g.hw_enable(true);
        g.hw_engine(true);
        g.enable(DEPTH_TEST);
        view(&mut g);
        g.clear_depth(0.5);
        if rect_clear {
            g.enable(SCISSOR_TEST);
            g.scissor(0, 0, 8, 8);
        }
        g.clear(mask);
        g.disable(SCISSOR_TEST);
        g.begin(TRIANGLES);
        g.vertex3(-0.5, -0.5, -3.0);
        g.vertex3(0.5, -0.5, -3.0);
        g.vertex3(0.0, 0.5, -3.0);
        g.end();
        g.hw_flush();
        g.hw_take_engine(WHOLE)
    };
    let ops = frame(DEPTH_BUFFER_BIT, false).expect("a whole-window depth clear is an op");
    // 0.5 as 24 bits
    assert_eq!(ops[..2], [ENG_CLEAR_DEPTH, 0x80_0000]);
    assert_eq!(ops[2], ENG_TRI);
    assert!(frame(DEPTH_BUFFER_BIT, true).is_none(), "a scissored clear is a partial one, which is the CPU's");
    // depth-tested triangles without any clear of the depth stay the CPU's
    assert!(frame(COLOR_BUFFER_BIT, false).is_none());
}

#[test]
fn a_frame_with_a_triangle_off_the_screen_goes_by_spans() {
    let frame = |visible: [i32; 4]| {
        let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
        g.hw_enable(true);
        g.hw_engine(true);
        scene::draw_tris(&mut g);
        g.hw_flush();
        (g.hw_take_engine(visible), g.hw_pending())
    };
    assert!(frame(WHOLE).0.is_some());
    // the window's left half is off the screen, or all of it
    let (ops, spans) = frame([scene::WIDTH / 2, 0, scene::WIDTH, scene::HEIGHT]);
    assert!(ops.is_none() && spans > 0);
    assert!(frame([0, 0, -1, -1]).0.is_none());
}

#[test]
fn the_part_of_a_window_on_the_screen_is_in_window_coordinates_with_row_0_at_the_bottom() {
    use crate::span::visible_part;
    assert_eq!(visible_part([100, 100, 256, 192], (1280, 1024)), [0, 0, 256, 192]);
    // 20 columns off the left and 10 rows off the top: GL rows 182 and up are the missing screen rows
    assert_eq!(visible_part([-20, -10, 256, 192], (1280, 1024)), [20, 0, 256, 182]);
    // 80 columns and 24 rows on the screen: the bottom 24 screen rows are GL rows 168 to 192
    assert_eq!(visible_part([1200, 1000, 256, 192], (1280, 1024)), [0, 168, 80, 192]);
    // none of it on the screen
    let [l, b, r, t] = visible_part([1300, 0, 256, 192], (1280, 1024));
    assert!(r < l || t < b);
}

/// One texture of `w` by `h` texels bound and enabled, texel i = `i + seed` in all four channels.
fn texture(g: &mut Gl<crate::span::SpanRaster>, w: i32, h: i32, seed: u8) -> u32 {
    let id = g.gen_textures(1)[0];
    g.bind_texture(TEXTURE_2D, id);
    let px: Vec<u8> = (0..(w * h) as usize * 4).map(|i| ((i / 4) as u8).wrapping_add(seed)).collect();
    // SAFETY: `px` holds w * h RGBA pixels
    unsafe { g.tex_image_2d(TEXTURE_2D, 0, w, h, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
    g.enable(TEXTURE_2D);
    id
}

/// A depth-tested triangle with texture coordinates, drawn with whatever texture is bound.
fn tex_tri(g: &mut Gl<crate::span::SpanRaster>, z: f32) {
    g.begin(TRIANGLES);
    for (s, t, x, y) in [(0.0, 0.0, -0.5, -0.5), (1.0, 0.0, 0.5, -0.5), (0.5, 1.0, 0.0, 0.5)] {
        g.tex_coord2(s, t);
        g.vertex4(x, y, z, 1.0);
    }
    g.end();
}

/// A frame whose engine takes textures and has depth, with `draw` between the clear and the flush.
fn tex_frame(on: bool, draw: impl FnOnce(&mut Gl<crate::span::SpanRaster>)) -> Option<Vec<u32>> {
    let mut g = Gl::new_spans(scene::WIDTH as u32, scene::HEIGHT as u32, "test", "test");
    g.hw_enable(true);
    g.hw_engine(true);
    g.hw_engine_textures(on);
    g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    g.enable(DEPTH_TEST);
    view(&mut g);
    draw(&mut g);
    g.hw_flush();
    g.hw_take_engine(WHOLE)
}

/// The head word and length of each op in `ops`.
fn op_heads(ops: &[u32]) -> Vec<(u32, usize)> {
    let (mut i, mut out) = (0, Vec::new());
    while i < ops.len() {
        out.push((ops[i] & 0xff, i));
        i += crate::span::op_len(ops[i]);
    }
    assert_eq!(i, ops.len());
    out
}

#[test]
fn a_textured_frame_is_offered_to_the_engine_with_the_texture_its_rows_a_bind_and_s_t_and_1_over_w_per_vertex() {
    use crate::span::*;
    let ops = tex_frame(true, |g| {
        texture(g, 16, 8, 0);
        tex_tri(g, -3.0);
    })
    .expect("a texture the engine holds is no reason for the CPU");
    let heads: Vec<u32> = op_heads(&ops).iter().map(|h| h.0).collect();
    // the clear, the reset, the define, 8 rows, the bind, the triangle
    let mut want = std::vec![ENG_CLEAR, ENG_TEX_RESET, ENG_TEX_DEFINE];
    want.extend([ENG_TEX_ROW; 8]);
    want.extend([ENG_TEX_BIND, ENG_TRI_TEX]);
    assert_eq!(heads, want);
    let at = |op: u32| op_heads(&ops).iter().find(|h| h.0 == op).unwrap().1;
    let d = at(ENG_TEX_DEFINE);
    assert_eq!(ops[d + 2], 16 | 8 << 16);
    // row 3: its head carries the width, then the texture, the row and its 16 texels
    let r = op_heads(&ops).iter().filter(|h| h.0 == ENG_TEX_ROW).nth(3).unwrap().1;
    assert_eq!(ops[r], ENG_TEX_ROW | 16 << 8);
    assert_eq!((ops[r + 1], ops[r + 2]), (ops[d + 1], 3));
    assert_eq!(ops[r + 3], u32::from_ne_bytes([48, 48, 48, 48]));
    // modulate, GL's defaults: nearest in a level to minify (NEAREST_MIPMAP_LINEAR), linear to magnify, repeat both ways
    let b = at(ENG_TEX_BIND);
    assert_eq!(ops[b + 1], ops[d + 1]);
    assert_eq!(ops[b + 2], TEX_MAG_LINEAR | TEX_REPEAT_S | TEX_REPEAT_T);
    // 3 vertices of x, y, z, r, g, b, a, s, t, 1/w: the first one's s and t are 0 and 1/w is 1 / 3 (eye distance)
    let t = at(ENG_TRI_TEX);
    let v0 = &ops[t + 2..t + 12];
    assert_eq!((f32::from_bits(v0[7]), f32::from_bits(v0[8])), (0.0, 0.0));
    assert!((f32::from_bits(v0[9]) - 1.0 / 3.0).abs() < 1e-4);
    let v1 = &ops[t + 12..t + 22];
    assert_eq!(f32::from_bits(v1[7]), 1.0);
}

#[test]
fn a_texture_goes_up_once_a_frame_and_is_bound_again_only_when_it_or_its_params_change() {
    use crate::span::*;
    let ops = tex_frame(true, |g| {
        let a = texture(g, 8, 8, 0);
        tex_tri(g, -3.0);
        tex_tri(g, -4.0);
        let b = texture(g, 16, 16, 7);
        tex_tri(g, -5.0);
        g.bind_texture(TEXTURE_2D, a);
        tex_tri(g, -6.0);
        // the same texture with another filter is a new bind and no new rows
        g.tex_parameter(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
        tex_tri(g, -7.0);
        let _ = b;
    })
    .expect("two small textures");
    let count = |op: u32| op_heads(&ops).iter().filter(|h| h.0 == op).count();
    assert_eq!(count(ENG_TEX_RESET), 1);
    assert_eq!(count(ENG_TEX_DEFINE), 2);
    assert_eq!(count(ENG_TEX_ROW), 8 + 16);
    assert_eq!(count(ENG_TRI_TEX), 5);
    // a, (a again: none), b, a, a with another filter
    assert_eq!(count(ENG_TEX_BIND), 4);
}

#[test]
fn each_upload_of_a_texture_makes_it_a_new_one_to_the_engine() {
    use crate::span::*;
    let mut g = Gl::new_spans(8, 8, "test", "test");
    let id = texture(&mut g, 8, 8, 0);
    let uid = |g: &Gl<crate::span::SpanRaster>| g.textures[id as usize].uid;
    let first = uid(&g);
    assert_ne!(first, 0);
    let px = [9u8; 4];
    // SAFETY: one RGBA pixel
    unsafe { g.tex_sub_image_2d(TEXTURE_2D, 0, 1, 1, 1, 1, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
    let second = uid(&g);
    assert_ne!(second, first);
    let other = texture(&mut g, 8, 8, 1);
    assert!(g.textures[other as usize].uid > second);
    let _ = ENG_TEX_BIND;
}

#[test]
fn a_textured_frame_the_head_cannot_draw_goes_entirely_by_spans() {
    // no textures on the head, a larger side under 8, and 33 textures
    let tri = |g: &mut Gl<crate::span::SpanRaster>| tex_tri(g, -3.0);
    assert!(tex_frame(false, |g| { texture(g, 16, 16, 0); tri(g) }).is_none(), "the head takes no textures");
    assert!(tex_frame(true, |g| { texture(g, 4, 2, 0); tri(g) }).is_none(), "smaller than the 8 texels a tile is placed for");
    assert!(tex_frame(true, |g| { texture(g, 8, 8, 0); tri(g) }).is_some());
    // 32 distinct textures fill the pool and the 33rd does not fit
    assert!(tex_frame(true, |g| { for i in 0..32 { texture(g, 8, 8, i); tri(g); } }).is_some());
    assert!(tex_frame(true, |g| { for i in 0..33 { texture(g, 8, 8, i); tri(g); } }).is_none());
}

#[test]
fn a_256_texel_square_takes_four_tiles_of_the_pool_and_eight_of_them_fill_it() {
    let tri = |g: &mut Gl<crate::span::SpanRaster>| tex_tri(g, -3.0);
    assert!(tex_frame(true, |g| { for i in 0..8 { texture(g, 256, 256, i); tri(g); } }).is_some());
    assert!(tex_frame(true, |g| { for i in 0..9 { texture(g, 256, 256, i); tri(g); } }).is_none());
}

#[test]
fn the_texture_functions_and_filters_map_to_the_engines_bind_params() {
    use crate::span::*;
    let params = |setup: &dyn Fn(&mut Gl<crate::span::SpanRaster>)| {
        let ops = tex_frame(true, |g| {
            texture(g, 8, 8, 0);
            setup(g);
            tex_tri(g, -3.0);
        })
        .unwrap();
        let b = op_heads(&ops).iter().find(|h| h.0 == ENG_TEX_BIND).unwrap().1;
        ops[b + 2]
    };
    let env = |m| move |g: &mut Gl<crate::span::SpanRaster>| g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, m);
    assert_eq!(params(&env(DECAL)) >> TEX_FUNC_SHIFT, 1);
    assert_eq!(params(&env(REPLACE)) >> TEX_FUNC_SHIFT, 3);
    assert_eq!(params(&env(MODULATE)) >> TEX_FUNC_SHIFT, 0);
    // the minify filters that sample the nearest texel of a level are not linear, those that blend four are
    for (min, linear) in [(NEAREST, false), (LINEAR, true), (0x2700, false), (0x2701, true), (0x2702, false), (0x2703, true)] {
        let p = tex_frame(true, |g| {
            texture(g, 8, 8, 0);
            g.tex_parameter(TEXTURE_2D, TEXTURE_MIN_FILTER, min);
            tex_tri(g, -3.0);
        })
        .map(|ops| ops[op_heads(&ops).iter().find(|h| h.0 == ENG_TEX_BIND).unwrap().1 + 2]);
        assert_eq!(p.unwrap() & TEX_MIN_LINEAR != 0, linear, "{min:#x}");
    }
    let clamp = params(&|g| {
        g.tex_parameter(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP);
        g.tex_parameter(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
    });
    assert_eq!(clamp & (TEX_REPEAT_S | TEX_REPEAT_T | TEX_MAG_LINEAR), TEX_REPEAT_T);
}

#[test]
fn the_new_texture_ops_have_the_lengths_the_stream_reader_steps_by() {
    use crate::span::*;
    assert_eq!(op_len(ENG_TEX_RESET), 1);
    assert_eq!(op_len(ENG_TEX_DEFINE), 3);
    assert_eq!(op_len(ENG_TEX_BIND), 3);
    assert_eq!(op_len(ENG_TEX_ROW | 64 << 8), 3 + 64);
    assert_eq!(op_len(ENG_TRI_TEX), 32);
}

/// The ops of the first engine frame `draw` makes, after the clear and the view.
fn blend_frame(draw: impl FnOnce(&mut Gl<crate::span::SpanRaster>)) -> Option<Vec<u32>> {
    tex_frame(false, |g| {
        g.disable(DEPTH_TEST);
        draw(g);
    })
}

#[test]
fn a_blended_frame_tells_the_engine_the_factors_before_its_first_triangle_and_switches_blending_off_at_its_end() {
    use crate::span::*;
    let ops = blend_frame(|g| {
        g.enable(BLEND);
        g.blend_func(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
        tex_tri(g, -3.0);
        tex_tri(g, -4.0);
    })
    .expect("a blend of source alpha is one the engine draws");
    let heads: Vec<u32> = op_heads(&ops).iter().map(|h| h.0).collect();
    assert_eq!(heads, [ENG_CLEAR, ENG_BLEND, ENG_TRI, ENG_TRI, ENG_BLEND]);
    let b = op_heads(&ops).iter().find(|h| h.0 == ENG_BLEND).unwrap().1;
    assert_eq!(ops[b..b + 4], [ENG_BLEND, 1, SRC_ALPHA, ONE_MINUS_SRC_ALPHA]);
    assert_eq!(ops[ops.len() - 4..], [ENG_BLEND, 0, 1, 0]);
}

#[test]
fn a_change_of_blend_factors_mid_frame_and_switching_it_off_are_ops_between_the_triangles_and_an_unblended_frame_has_none() {
    use crate::span::*;
    let ops = blend_frame(|g| {
        tex_tri(g, -3.0);
        g.enable(BLEND);
        g.blend_func(ONE, ONE);
        tex_tri(g, -3.0);
        tex_tri(g, -3.0);
        g.blend_func(DST_COLOR, ZERO);
        tex_tri(g, -3.0);
        g.disable(BLEND);
        tex_tri(g, -3.0);
    })
    .unwrap();
    let heads: Vec<u32> = op_heads(&ops).iter().map(|h| h.0).collect();
    assert_eq!(heads, [ENG_CLEAR, ENG_TRI, ENG_BLEND, ENG_TRI, ENG_TRI, ENG_BLEND, ENG_TRI, ENG_BLEND, ENG_TRI]);
    let ops_of = |op| op_heads(&ops).iter().filter(|h| h.0 == op).map(|h| ops[h.1 + 1..h.1 + 4].to_vec()).collect::<Vec<_>>();
    assert_eq!(ops_of(ENG_BLEND), [[1, ONE, ONE], [1, DST_COLOR, ZERO], [0, 1, 0]]);
    let plain = blend_frame(|g| tex_tri(g, -3.0)).unwrap();
    assert!(op_heads(&plain).iter().all(|h| h.0 != ENG_BLEND));
}

#[test]
fn only_factor_pairs_that_read_neither_destination_alpha_nor_a_constant_colour_go_to_the_engine() {
    let goes = |s: u32, d: u32| {
        blend_frame(|g| {
            g.enable(BLEND);
            g.blend_func(s, d);
            tex_tri(g, -3.0);
        })
        .is_some()
    };
    for (s, d) in [(ZERO, ONE), (DST_COLOR, SRC_COLOR), (ONE_MINUS_DST_COLOR, ONE_MINUS_SRC_COLOR), (SRC_ALPHA, ONE_MINUS_SRC_ALPHA)] {
        assert!(goes(s, d), "{s:#x} {d:#x}");
    }
    for (s, d) in [(DST_ALPHA, ZERO), (ONE, ONE_MINUS_DST_ALPHA), (0x308, ONE), (0x8001, ZERO), (ONE, 0x8002), (SRC_COLOR, ZERO), (ONE, DST_COLOR)] {
        assert!(!goes(s, d), "{s:#x} {d:#x}");
    }
}

#[test]
fn a_texture_in_the_blend_function_sends_its_environment_colour_before_the_bind_and_binds_again_when_it_changes() {
    use crate::span::*;
    let ops = tex_frame(true, |g| {
        texture(g, 8, 8, 0);
        g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, BLEND);
        g.tex_env_color(TEXTURE_ENV, [1.0, 0.5, 0.0, 2.0]);
        tex_tri(g, -3.0);
        tex_tri(g, -4.0);
        g.tex_env_color(TEXTURE_ENV, [0.0, 0.0, 1.0, 0.0]);
        tex_tri(g, -5.0);
    })
    .unwrap();
    let heads: Vec<u32> = op_heads(&ops).iter().map(|h| h.0).collect();
    assert_eq!(heads.iter().filter(|&&h| h == ENG_TEX_ENV).count(), 2);
    assert_eq!(heads.iter().filter(|&&h| h == ENG_TEX_BIND).count(), 2);
    let envs: Vec<u32> = op_heads(&ops).iter().filter(|h| h.0 == ENG_TEX_ENV).map(|h| ops[h.1 + 1]).collect();
    // each component scaled to 255 and truncated; the alpha 2.0 clamps to 1
    assert_eq!(envs, [0xff7f_00ff, 0x0000_ff00]);
    let at = op_heads(&ops).iter().find(|h| h.0 == ENG_TEX_ENV).unwrap().1;
    assert_eq!(ops[at + 2] & 0xff, ENG_TEX_BIND, "the colour comes first");
    assert_eq!(ops[at + 4] >> TEX_FUNC_SHIFT & 3, 2);
    // the colour matters to blend only: another function with another colour is no new bind
    let ops = tex_frame(true, |g| {
        texture(g, 8, 8, 0);
        g.tex_env_color(TEXTURE_ENV, [1.0; 4]);
        tex_tri(g, -3.0);
        g.tex_env_color(TEXTURE_ENV, [0.0; 4]);
        tex_tri(g, -4.0);
    })
    .unwrap();
    assert!(op_heads(&ops).iter().all(|h| h.0 != ENG_TEX_ENV));
    assert_eq!(op_heads(&ops).iter().filter(|h| h.0 == ENG_TEX_BIND).count(), 1);
}

#[test]
fn the_blend_texture_function_mixes_the_environment_colour_in_by_the_texel_on_the_cpu() {
    let mut g = gl(4, 1);
    // a one texel texture of 25% grey, alpha 50%
    let id = g.gen_textures(1)[0];
    g.bind_texture(TEXTURE_2D, id);
    let px = [64u8, 64, 64, 128];
    // SAFETY: one RGBA pixel
    unsafe { g.tex_image_2d(TEXTURE_2D, 0, 1, 1, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
    g.enable(TEXTURE_2D);
    g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, BLEND);
    g.tex_env_color(TEXTURE_ENV, [1.0, 0.0, 0.0, 0.0]);
    g.color4(0.0, 1.0, 0.0, 1.0);
    g.begin(QUADS);
    for (x, y) in [(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (0.0, 1.0)] {
        g.tex_coord2(0.5, 0.5);
        g.vertex4(x, y, 0.0, 1.0);
    }
    g.end();
    let p = g.raster.color[0];
    let (r, gr, b, a) = (p & 0xff, p >> 8 & 0xff, p >> 16 & 0xff, p >> 24);
    // Cf (0, 1, 0) * (1 - Ct) + Cc (1, 0, 0) * Ct with Ct = 64/255 each, alpha 1 * 128/255
    assert!((r as i32 - 64).abs() <= 1 && (gr as i32 - 191).abs() <= 1 && b == 0 && (a as i32 - 128).abs() <= 1, "{p:#010x}");
}

#[test]
fn texture_env_colour_clamps_to_0_to_1_and_blend_is_a_valid_mode() {
    let mut g = gl(2, 2);
    g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, BLEND);
    g.tex_env_color(TEXTURE_ENV, [-1.0, 0.25, 5.0, 1.0]);
    assert_eq!((g.get_error(), g.rs.tex_env, g.rs.tex_env_color), (0, BLEND, [0.0, 0.25, 1.0, 1.0]));
    g.tex_env_color(TEXTURE_2D, [0.0; 4]);
    assert_eq!(g.get_error(), INVALID_ENUM);
}

#[test]
fn the_version_string_names_the_driver_as_shoji() {
    assert_eq!(gl(1, 1).get_string(VERSION), Some("1.1.0 shoji"));
}
