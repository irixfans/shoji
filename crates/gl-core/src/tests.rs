use std::vec::Vec;

use crate::consts::*;
use crate::scene;
use crate::Gl;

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
            if g.color[(y * g.w + x) as usize] & 0x00ff_ffff != 0 {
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
    assert_eq!(g.color[(3 * 16 + 2) as usize], 0xff00_00ff);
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
    assert!(p.iter().all(|&(x, y)| g.color[(y * 16 + x) as usize] & 255 == 128));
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
        assert!(g.color.iter().all(|&p| p == 0xff00_ff00), "{order:?}");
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
    assert_eq!(g.color[(1 * 4 + 1) as usize] & 255, want);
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
    let at = |x: u32, y: u32| g.color[(y * 8 + x) as usize];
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
    assert!(g.stats.fragments > 20);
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

fn scene_frame() -> Gl {
    let mut g = Gl::new(scene::WIDTH as u32, scene::HEIGHT as u32, "Origami", "Origami test");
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
    let at = |x: u32, y: u32| g.color[(y * g.w + x) as usize];
    // the overlay: exact quad coverage, the green quad over the red where they meet
    assert_eq!(at(10, 10), 0xff00_00ff);
    assert_eq!(at(30, 20), 0xff00_ff00);
    assert_eq!(at(220, 170), 0xffff_ffff);
    // the clear colour in a corner the cubes and the overlay miss
    assert_eq!(at(255, 191), 0xff4d_1a1a);
    // each cube put pixels on the screen: neither the clear colour nor an overlay colour
    let cleared = g.color.iter().filter(|&&p| p == 0xff4d_1a1a).count();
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
    assert_eq!((g.stats.triangles, g.stats.lines, g.stats.points, g.stats.fragments, g.stats.clears, g.stats.vertices), (16, 1, 0, 21741, 1, 62));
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
    let mut g = Gl::new(w, h, "test", "test");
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
