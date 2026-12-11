//! The board back end driven through `gl-core`'s context, against the words gr4 `gl-commands.md` and `icd-sequences.md` list.
use alloc::vec::Vec;

use gl_core::consts::*;
use gl_core::{CpuPath, Gl};
use mgras::token::check;

use crate::board::*;

fn config() -> Config {
    Config { engines: 1, double_buffered: true, tables: Tables::Omitted }
}

/// A context and the head's end of its stream.
struct Rig {
    g: Gl,
    h: Handle,
}

impl Rig {
    fn new() -> Rig {
        Rig::with(config())
    }

    fn with(cfg: Config) -> Rig {
        let (be, h) = TokenGeometry::new(cfg).unwrap();
        let mut g = Gl::new(64, 48, "t", "t");
        g.attach_geometry(alloc::boxed::Box::new(be), CpuPath::Skip);
        Rig { g, h }
    }

    /// Takes the words, which every stream the back end makes must walk by its framing to exactly their end.
    fn take(&self) -> Vec<u32> {
        let w = self.h.take_words();
        assert_eq!(check(&w), Ok(()), "{w:x?}");
        w
    }

    /// Opens the context and sends its first state and a triangle, then drops them, so a test sees only its own words.
    fn opened() -> Rig {
        let mut r = Rig::new();
        r.triangle();
        r.take();
        r
    }

    fn triangle(&mut self) {
        self.g.begin(TRIANGLES);
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            self.g.vertex4(x, y, 0.0, 1.0);
        }
        self.g.end();
    }
}

fn f(v: f32) -> u32 {
    v.to_bits()
}

fn has(w: &[u32], p: &[u32]) -> bool {
    w.windows(p.len()).any(|x| x == p)
}

#[test]
fn a_context_opens_with_the_openers_the_client_sends_before_anything_else() {
    let mut r = Rig::new();
    r.triangle();
    let w = r.take();
    assert_eq!(w[..15], [0x600, 0x8c04, 0, 0x900, 0x9a08, 0x2200, 0x2200, 0x490c, 4, 1, 0, 0x440c, 2, 0, 0x405]);
}

#[test]
fn a_two_engine_board_is_told_its_engine_count_shifted_right_by_one() {
    let mut r = Rig::with(Config { engines: 2, ..config() });
    r.triangle();
    assert_eq!(r.take()[..3], [0x600, 0x8c04, 1]);
}

#[test]
fn a_single_buffered_visual_draws_and_reads_the_front() {
    let mut r = Rig::with(Config { double_buffered: false, ..config() });
    r.triangle();
    assert_eq!(r.take()[7..15], [0x490c, 1, 4, 0, 0x440c, 0, 2, 0x404]);
}

#[test]
fn only_one_and_two_raster_engines_are_accepted() {
    for n in [0, 3, 4] {
        assert!(matches!(TokenGeometry::new(Config { engines: n, ..config() }), Err(ConfigError::Engines)));
    }
}

#[test]
fn supplied_tables_follow_the_opener_in_order_each_with_its_zero_word() {
    let t = Tables::Load(alloc::vec![TableLoad { dest: 1, data: alloc::vec![0; 8] }, TableLoad { dest: 2, data: alloc::vec![9; 4] }]);
    let mut r = Rig::with(Config { tables: t, ..config() });
    r.triangle();
    let w = r.take();
    // opener, then size word 8 / 4, the inline header of 5 + 8 words, five descriptors, the data and the zero word
    assert_eq!(w[..16], [0x600, 0x8c04, 0, 0x8204, 2, 0x8000_0000 | 4 * 13, 0, 32, 1, 0, 8, 0, 0, 0, 0, 0]);
    // the second table: size 4 / 4, 5 + 4 words, data 9 and the zero word
    assert!(has(&w, &[0x8204, 1, 0x8000_0000 | 4 * 9, 0, 16, 2, 0, 4, 9, 9, 9, 9, 0]));
}

#[test]
fn state_goes_out_once_before_the_first_primitive_and_not_again_until_it_changes() {
    let mut r = Rig::new();
    r.triangle();
    let first = r.take();
    assert!(has(&first, &[0x4704, 0x1d01]), "shade model");
    assert!(first.contains(&0x3310), "viewport");
    r.triangle();
    // begin, three two-float vertices, end: the colour is the board's already and lighting is off
    let second = r.take();
    assert_eq!(second.len(), 1 + 3 * 3 + 1, "{second:x?}");
}

#[test]
fn a_vertex_run_is_begin_attributes_vertices_end_with_colour_sent_only_when_it_changes() {
    let mut r = Rig::opened();
    r.g.color4(0.5, 0.25, 0.125, 1.0);
    r.g.begin(TRIANGLES);
    r.g.vertex4(1.0, 2.0, 3.0, 1.0);
    r.g.vertex4(4.0, 5.0, 6.0, 1.0);
    r.g.color4(1.0, 0.0, 0.0, 0.5);
    r.g.vertex4(7.0, 8.0, 9.0, 2.0);
    r.g.end();
    let w = r.take();
    let at = w.iter().position(|&x| x == 0x1a00).unwrap();
    assert_eq!(
        w[at..],
        [
            0x1a00, //
            0x2000_020c, f(0.5), f(0.25), f(0.125), //
            0x2000_000c, f(1.0), f(2.0), f(3.0), //
            0x2000_000c, f(4.0), f(5.0), f(6.0), //
            0x0000_0210, f(1.0), f(0.0), f(0.0), f(0.5), //
            0x0000_0010, f(7.0), f(8.0), f(9.0), f(2.0), //
            0x2400,
        ]
    );
}

#[test]
fn every_primitive_mode_brackets_its_vertices_with_its_own_begin_and_end() {
    for mode in POINTS..=POLYGON {
        let mut r = Rig::new();
        r.g.begin(mode);
        r.g.vertex4(1.0, 2.0, 0.0, 1.0);
        r.g.end();
        let w = r.take();
        // the begin token's value also shows as an enumerant in the state words before it, so the last one is the begin
        let at = w.iter().rposition(|&x| x == 0x1600 + 0x100 * mode).unwrap_or_else(|| panic!("mode {mode}: {w:x?}"));
        assert_eq!(w[w.len() - 1], 0x2000 + 0x100 * mode);
        assert_eq!(w[at + 1], 0x2000_020c, "the colour is unknown to the board, so the first vertex sends it");
        assert_eq!(w[w.len() - 4..w.len() - 1], [0x4000_0008, f(1.0), f(2.0)]);
    }
}

#[test]
fn an_empty_run_sends_nothing() {
    let mut r = Rig::opened();
    r.g.begin(TRIANGLES);
    r.g.end();
    assert!(r.take().is_empty());
}

#[test]
fn the_normal_goes_out_with_lighting_and_only_when_it_changes() {
    let mut r = Rig::new();
    r.g.enable(LIGHTING);
    r.g.normal3(0.0, 0.0, 1.0);
    r.triangle();
    assert_eq!(r.take().iter().filter(|&&x| x == 0x0000_070c).count(), 1, "one vertex run, one normal");
    r.g.normal3(0.0, 1.0, 0.0);
    r.triangle();
    assert_eq!(r.take().iter().filter(|&&x| x == 0x0000_070c).count(), 1);
    r.g.disable(LIGHTING);
    r.g.normal3(1.0, 0.0, 0.0);
    r.triangle();
    assert!(!r.take().contains(&0x0000_070c), "unlit, no normal");
}

#[test]
fn matrices_are_loaded_in_both_modes_when_the_transform_changes() {
    let mut r = Rig::opened();
    r.g.translate(1.0, 2.0, 3.0);
    r.g.matrix_mode(PROJECTION);
    r.g.ortho(0.0, 8.0, 0.0, 8.0, -1.0, 1.0);
    r.triangle();
    let w = r.take();
    let mv = w.iter().position(|&x| x == 0x2b40).unwrap();
    assert_eq!(w[mv - 2..mv], [0x2a04, 0x1700]);
    assert_eq!(w[mv + 13..mv + 16], [f(1.0), f(2.0), f(3.0)], "column-major, as the client passes them");
    assert_eq!(w[mv + 17..mv + 20], [0x2a04, 0x1701, 0x2b40]);
    assert_eq!(w[mv + 20], f(2.0 / 8.0));
}

#[test]
fn a_light_position_goes_out_under_the_identity_and_the_modelview_matrix_is_loaded_again() {
    let mut r = Rig::opened();
    r.g.translate(0.0, 0.0, -5.0);
    r.g.light(LIGHT0, POSITION, &[1.0, 2.0, 3.0, 1.0]);
    r.g.enable(LIGHT0);
    r.g.enable(LIGHTING);
    r.triangle();
    let w = r.take();
    let id = w.iter().position(|&x| x == 0x2c00).expect("identity");
    assert_eq!(w[id - 2..id], [0x2a04, 0x1700], "{w:x?}");
    // the position is what gl-core keeps: eye space, through the modelview matrix of the call
    let pos = w.iter().position(|&x| x == 0x4f14).unwrap();
    assert!(pos > id);
    assert_eq!(w[pos + 1..pos + 6], [0, f(1.0), f(2.0), f(-2.0), f(1.0)]);
    let reload = pos + w[pos..].iter().position(|&x| x == 0x2b40).unwrap();
    assert!(reload > pos, "the matrix comes back after the position");
    assert_eq!(w[reload - 2..reload], [0x2a04, 0x1700]);
    assert_eq!(w[reload + 15], f(-5.0), "the modelview's translation");
}

#[test]
fn only_lights_that_are_on_send_their_parameters_but_every_light_sends_its_enable() {
    let mut r = Rig::new();
    r.g.enable(LIGHT0 + 2);
    r.triangle();
    let w = r.take();
    let enables: Vec<_> = w.windows(2).filter(|p| p[0] == 0x7104 || p[0] == 0xa004).map(|p| (p[0], p[1])).collect();
    assert_eq!(enables.len(), 8);
    assert_eq!(enables[2], (0x7104, 2));
    assert!(enables.iter().enumerate().all(|(i, e)| i == 2 || e.0 == 0xa004));
    assert_eq!(w.iter().filter(|&&x| x == 0x1214).count(), 1, "ambient of the one light that is on");
    assert_eq!(w.iter().filter(|&&x| x == 0x4f14).count(), 1);
}

#[test]
fn material_colour_material_and_the_light_model_follow_the_context() {
    let mut r = Rig::new();
    r.g.material(FRONT_AND_BACK, SHININESS, &[16.0]);
    r.g.enable(COLOR_MATERIAL);
    r.triangle();
    let w = r.take();
    let at = w.windows(3).position(|p| p == [0x1118, 0x408, 0x1601]).expect("shininess");
    assert_eq!(w[at + 3..at + 7], [f(16.0), 0, 0, 0], "a one-value property sends the value and three zeros");
    assert!(has(&w, &[0xc104, 0x1602, 0xc200]), "colour material follows ambient and diffuse by default");
    assert!(has(&w, &[0x570c, f(0.2)]), "light model ambient");
}

#[test]
fn depth_cull_and_scissor_state_are_words_the_page_lists() {
    let mut r = Rig::new();
    r.g.enable(DEPTH_TEST);
    r.g.depth_func(LEQUAL);
    r.g.depth_mask(false);
    r.g.enable(CULL_FACE);
    r.g.cull_face(FRONT);
    r.g.front_face(CW);
    r.g.shade_model(FLAT);
    r.g.point_size(3.0);
    r.g.enable(SCISSOR_TEST);
    r.g.scissor(4, 5, 10, 20);
    r.triangle();
    let w = r.take();
    assert!(has(&w, &[0x6604, 1]) && has(&w, &[0x4304, 3]) && has(&w, &[0x3c04, 0]));
    assert!(has(&w, &[0x7200]) && has(&w, &[0x7404, 0x404]) && has(&w, &[0x5604, 0x900]) && has(&w, &[0x4704, 0x1d00]));
    assert!(has(&w, &[0x4d04, f(3.0)]));
    assert!(has(&w, &[0x3910, 4, 9, 5, 19]) && has(&w, &[0x6e04, 1]));
    assert!(has(&w, &[0x3310, 0, 0, 64, 48]) && has(&w, &[0x4808, f(0.0), f(1.0)]));
}

#[test]
fn a_clear_sends_its_values_then_its_tokens_and_a_depth_value_of_one_is_all_ones() {
    let mut r = Rig::new();
    r.g.clear_color(0.0, 0.0, 0.0, 1.0);
    r.g.clear_depth(1.0);
    r.g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    let w = r.take();
    let at = |p: &[u32]| w.windows(p.len()).position(|x| x == p).unwrap();
    let (cv, dv) = (at(&[0xba10, 0, 0, 0, f(1.0)]), at(&[0xbc04, 0xff_ffff]));
    let (c, d) = (w.iter().rposition(|&x| x == 0x1500).unwrap(), w.iter().rposition(|&x| x == 0x4a00).unwrap());
    assert!(cv < c && dv < c && c < d, "values, colour clear, depth clear");
    r.g.clear(COLOR_BUFFER_BIT);
    assert_eq!(r.take(), [0x1500]);
}

#[test]
fn a_clear_under_an_empty_scissor_sends_nothing_and_the_frame_is_refused() {
    let mut r = Rig::opened();
    r.g.enable(SCISSOR_TEST);
    r.g.scissor(0, 0, 0, 10);
    r.g.clear(COLOR_BUFFER_BIT);
    let w = r.take();
    assert!(!w.contains(&0x1500) && !w.contains(&0x6e04));
    assert_eq!(r.g.geometry_refused(), 1);
}

#[test]
fn texturing_sends_the_frame_to_the_cpu_path_until_it_is_off() {
    let mut r = Rig::new();
    r.g.enable(TEXTURE_2D);
    r.triangle();
    assert!(!r.g.on_board());
    let w = r.take();
    assert!(!w.contains(&0x1a00), "no begin");
    assert!(!w.contains(&0x0b00) && !w.contains(&0x5f04), "no texture word is known, so none is sent");
    r.g.flush();
    r.g.disable(TEXTURE_2D);
    r.triangle();
    assert!(r.g.on_board());
    assert!(r.take().contains(&0x1a00));
}

#[test]
fn an_enabled_blend_is_sent_with_its_factors_and_off_is_said_when_it_goes_off() {
    let mut r = Rig::new();
    r.g.enable(BLEND);
    r.g.blend_func(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
    r.triangle();
    assert!(r.g.on_board());
    let w = r.take();
    assert!(has(&w, &[0x6504, 1]) && has(&w, &[0x3f08, SRC_ALPHA, ONE_MINUS_SRC_ALPHA]), "enable, then the two factors as GL enumerants");
    r.g.flush();
    r.g.disable(BLEND);
    r.triangle();
    let w = r.take();
    assert!(has(&w, &[0x6504, 0]) && !w.contains(&0x3f08), "off sends no factors");
}

#[test]
fn taking_the_board_replays_the_context_from_its_opener() {
    let mut r = Rig::new();
    r.triangle();
    r.take();
    r.g.make_current(core::ptr::null_mut());
    r.triangle();
    let w = r.take();
    assert_eq!(w[..2], [0x600, 0x8c04]);
    assert!(w.contains(&0x3310), "the viewport again");
    assert_eq!(w.iter().filter(|&&x| x == 0x2000_020c).count(), 1, "the board's colour is unknown again");
}

#[test]
fn flush_is_one_word_and_finish_asks_the_host_to_wait_for_idle() {
    let mut r = Rig::opened();
    r.g.flush();
    assert_eq!(r.take(), [0x3600]);
    assert!(!r.h.take_idle_wanted());
    r.triangle();
    r.take();
    r.g.finish();
    assert_eq!(r.take(), [0x3600]);
    assert!(r.h.take_idle_wanted());
    assert!(!r.h.take_idle_wanted());
}

#[test]
fn a_read_after_a_board_frame_is_refused() {
    let mut r = Rig::opened();
    r.triangle();
    let mut px = [7u8; 16];
    r.g.read_pixels(0, 0, 2, 2, RGBA, UNSIGNED_BYTE, &mut px);
    assert_eq!(r.g.get_error(), INVALID_OPERATION);
    assert_eq!(px, [7; 16], "no zeros made up for pixels the stream cannot read");
}

#[test]
fn a_whole_scene_walks_by_its_framing_to_exactly_its_end() {
    let mut r = Rig::new();
    r.g.ortho(-1.0, 1.0, -1.0, 1.0, -1.0, 1.0);
    r.g.enable(DEPTH_TEST);
    r.g.enable(LIGHTING);
    r.g.enable(LIGHT0);
    r.g.light(LIGHT0, POSITION, &[0.0, 0.0, 1.0, 0.0]);
    r.g.normal3(0.0, 0.0, 1.0);
    r.g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    for i in 0..5 {
        r.g.color4(i as f32 / 5.0, 0.5, 0.5, 1.0);
        r.g.begin(TRIANGLE_STRIP);
        for k in 0..6 {
            r.g.vertex4(k as f32 * 0.1, (k & 1) as f32 * 0.1, 0.0, 1.0);
        }
        r.g.end();
    }
    r.g.finish();
    let w = r.take();
    assert_eq!(w.iter().filter(|&&x| x == 0x1b00).count(), 5);
    assert_eq!(w.iter().filter(|&&x| x == 0x2500).count(), 5);
}
