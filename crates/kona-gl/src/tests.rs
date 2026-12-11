//! The back end driven through `gl-core`'s context, against the words the kona readings give for each sender.
use alloc::vec::Vec;

use gl_core::consts::*;
use gl_core::{CpuPath, Gl};
use kona::glwire;

use crate::table::{self, Kind};
use crate::*;

fn config() -> Config {
    Config { buffers: Buffers::Omitted }
}

struct Rig {
    g: Gl,
    h: Handle,
}

impl Rig {
    fn new() -> Rig {
        Rig::with(config())
    }

    fn with(cfg: Config) -> Rig {
        let (be, h) = TokenGeometry::new(cfg);
        let mut g = Gl::new(64, 48, "t", "t");
        g.attach_geometry(alloc::boxed::Box::new(be), CpuPath::Skip);
        Rig { g, h }
    }

    /// Takes the words, which the display driver's check must walk to exactly their end.
    fn take(&self) -> Vec<u32> {
        let w = self.h.take_words();
        assert!(glwire::check(&w).is_ok(), "{w:x?}");
        w
    }

    /// Sends the context's first state and a triangle, then drops them, so a test sees only its own words.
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
fn a_triangle_is_begin_vertices_end_and_the_colour_only_when_it_changes() {
    let mut r = Rig::opened();
    r.triangle();
    let one = f(1.0);
    assert_eq!(
        r.take(),
        [0x5b, 0, 0x94, 0, 0, 0, one, 0x94, one, 0, 0, one, 0x94, 0, one, 0, one, 0x71, 0],
        "begin and its pad word, a four-float vertex each, end and its pad word"
    );
    r.g.color4(0.5, 0.25, 0.0, 1.0);
    r.triangle();
    let w = r.take();
    assert_eq!(w[..7], [0x5b, 0, 0x6b, f(0.5), f(0.25), 0, one]);
    assert_eq!(r.h.dropped(), 0);
}

#[test]
fn a_primitive_with_no_vertices_sends_nothing() {
    let mut r = Rig::opened();
    r.g.begin(TRIANGLES);
    r.g.end();
    assert_eq!(r.take(), []);
}

#[test]
fn the_first_state_is_every_group_in_the_senders_words() {
    let mut r = Rig::new();
    r.triangle();
    let w = r.take();
    let one = f(1.0);
    assert!(has(&w, &[0xe3, 0, 0, 64, 48]), "viewport");
    assert!(has(&w, &[0xcf, 0, 0, 0x3ff0_0000, 0]), "depth range is two doubles, high word first");
    assert!(has(&w, &[0xd0, 0x1700, 0xd3, one, 0, 0, 0, 0, one, 0, 0, 0, 0, one, 0, 0, 0, 0, one]), "the modelview matrix as sixteen floats");
    assert!(has(&w, &[0xd0, 0x1701, 0xd3, one]), "projection");
    assert!(has(&w, &[0xc0, 0x1d01]), "shade model");
    assert!(has(&w, &[0x25, 0xb44]), "culling off");
    assert!(has(&w, &[0xb6, 0x405, 0xba, 0x901]), "cull face and front face");
    assert!(has(&w, &[0x25, 0xb71, 0xce, 0x201, 0x22, 1]), "depth test off, function, mask");
    assert!(has(&w, &[0x25, 0xbe2]), "blend off, with no blend function sent");
    assert!(!has(&w, &[0xcb]));
    assert!(has(&w, &[0x25, 0xc11]));
    assert!(has(&w, &[0x1d, 0, 0, 0, 0, 0x1f, 0x3ff0_0000, 0]), "clear colour four floats, clear depth one double");
    assert!(has(&w, &[0x97, 0x408, 0x1601]), "material, shininess");
}

#[test]
fn a_state_change_sends_only_its_group() {
    let mut r = Rig::opened();
    r.g.enable(DEPTH_TEST);
    r.g.depth_func(LEQUAL);
    r.triangle();
    let w = r.take();
    assert_eq!(w[..6], [0x24, 0xb71, 0xce, 0x203, 0x22, 1]);
    assert!(!has(&w, &[0xe3]) && !has(&w, &[0xd0]));
    r.g.viewport(1, 2, 30, 20);
    r.triangle();
    assert_eq!(r.take()[..5], [0xe3, 1, 2, 30, 20]);
}

#[test]
fn blend_sends_its_factors_when_on() {
    let mut r = Rig::opened();
    r.g.enable(BLEND);
    r.g.blend_func(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
    r.triangle();
    let w = r.take();
    assert!(has(&w, &[0x24, 0xbe2, 0xcb, 0x302, 0x303]), "{w:x?}");
}

#[test]
fn clear_sends_the_buffer_mask_unchanged() {
    let mut r = Rig::opened();
    r.g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    assert_eq!(r.take(), [0x1a, 0x4100]);
    r.g.clear_color(0.5, 0.0, 1.0, 0.0);
    r.g.clear_depth(0.5);
    r.g.clear(COLOR_BUFFER_BIT);
    assert_eq!(r.take(), [0x1d, f(0.5), 0, f(1.0), 0, 0x1f, 0x3fe0_0000, 0, 0x1a, 0x4000]);
}

#[test]
fn an_empty_scissor_clears_nothing() {
    let mut r = Rig::opened();
    r.g.enable(SCISSOR_TEST);
    r.g.scissor(0, 0, 0, 0);
    r.g.clear(COLOR_BUFFER_BIT);
    let w = r.take();
    assert!(has(&w, &[0xc, 0, 0, 0, 0]));
    assert!(!has(&w, &[0x1a]));
}

#[test]
fn flush_and_finish_are_the_senders_two_words() {
    let mut r = Rig::opened();
    r.triangle();
    r.g.flush();
    assert_eq!(r.take().last_chunk::<2>(), Some(&[0xc7, 0]));
    assert!(!r.h.take_finish());
    r.triangle();
    r.g.finish();
    assert_eq!(r.take().last_chunk::<2>(), Some(&[0xc6, 1]));
    assert!(r.h.take_finish());
    assert!(!r.h.take_finish(), "read once");
}

#[test]
fn a_frame_with_texturing_on_goes_to_the_cpu_path_and_sends_no_primitive() {
    let mut r = Rig::opened();
    r.g.flush();
    r.take();
    r.g.enable(TEXTURE_2D);
    r.triangle();
    assert!(!r.g.on_board());
    assert!(!has(&r.take(), &[0x5b]));
    r.g.flush();
    r.g.disable(TEXTURE_2D);
    r.triangle();
    assert!(r.g.on_board());
    assert!(has(&r.take(), &[0x5b, 0]));
}

#[test]
fn a_blend_the_sender_refuses_is_a_cpu_frame_and_a_point_size_is_not() {
    let mut r = Rig::opened();
    r.g.flush();
    r.g.enable(BLEND);
    r.g.blend_func(SRC_COLOR, ONE);
    r.triangle();
    assert!(!r.g.on_board(), "0x300 is refused as a source factor");
    r.g.flush();
    r.g.blend_func(SRC_ALPHA, ONE);
    r.triangle();
    assert!(r.g.on_board());
    r.g.flush();
    r.g.point_size(2.0);
    r.triangle();
    assert!(r.g.on_board(), "a point size drops points only");
}

#[test]
fn a_point_size_other_than_one_drops_points_only() {
    let mut r = Rig::opened();
    r.g.point_size(2.0);
    r.g.begin(POINTS);
    r.g.vertex4(0.0, 0.0, 0.0, 1.0);
    r.g.end();
    assert_eq!(r.h.dropped(), 1);
    assert!(!has(&r.take(), &[0x57]));
    r.triangle();
    assert!(has(&r.take(), &[0x5b, 0]), "a triangle is drawn");
    assert_eq!(r.h.dropped(), 1);
    r.g.point_size(1.0);
    r.g.begin(POINTS);
    r.g.vertex4(0.0, 0.0, 0.0, 1.0);
    r.g.end();
    assert!(has(&r.take(), &[0x57, 0]));
}

#[test]
fn lights_go_out_under_the_identity_and_the_modelview_matrix_is_loaded_again() {
    let mut r = Rig::opened();
    r.g.translate(1.0, 0.0, 0.0);
    r.g.enable(LIGHTING);
    r.g.enable(LIGHT0);
    r.g.light(LIGHT0, POSITION, &[0.0, 0.0, 1.0, 0.0]);
    r.triangle();
    let w = r.take();
    let on = w.windows(2).position(|x| x == [0x24, 0x4000]).expect("light 0 enabled");
    let id = w.windows(4).position(|x| x == [0xd0, 0x1700, 0xd2, 0]).expect("identity loaded");
    let pos = w.windows(4).position(|x| x == [0x7, 0x4000, 0x1203, 0]).expect("position");
    let reload = w.windows(3).rposition(|x| x == [0xd0, 0x1700, 0xd3]).expect("modelview again");
    assert!(on < id && id < pos && pos < reload, "{w:x?}");
    assert!(has(&w, &[0x24, 0xb50]), "lighting on");
    assert!(has(&w, &[0x7, 0x4000, 0x1207, f(1.0), 0, 0, 0]), "a scalar parameter is its value then three zeros");
}

#[test]
fn the_buffer_configuration_is_sent_once_and_again_after_the_context_takes_the_pipe() {
    let words = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    let mut r = Rig::with(Config { buffers: Buffers::Config(words) });
    r.triangle();
    let w = r.take();
    assert_eq!(w[..13], [0x1, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0x2, 0], "the pack token follows the ten words");
    r.triangle();
    assert!(!has(&r.take(), &[0x1, 1, 2]));
    r.g.make_current(core::ptr::null_mut());
    r.triangle();
    assert_eq!(r.take()[..2], [0x1, 1], "the whole state replays");
}

#[test]
fn nothing_is_sent_for_the_buffers_when_omitted() {
    let mut r = Rig::new();
    r.triangle();
    assert_ne!(r.take()[0], 0x1);
}

#[test]
fn the_encoders_refuse_what_the_sender_answers_with_its_error_token() {
    let mut v = Vec::new();
    assert!(!token::begin(&mut v, 10));
    assert!(!token::matrix_mode(&mut v, 0x1703));
    assert!(token::matrix_mode(&mut v, 0x1800));
    assert!(!token::viewport(&mut v, [0, 0, -1, 4]));
    assert!(!token::scissor(&mut v, [0, 0, 4, -1]));
    assert!(!token::depth_func(&mut v, 0x208));
    assert!(token::depth_func(&mut v, 0x200));
    assert!(!token::cull_face(&mut v, 0x406));
    assert!(!token::front_face(&mut v, 0x902));
    assert!(!token::blend_func(&mut v, 0x300, ONE), "0x300 is refused as a source factor");
    assert!(token::blend_func(&mut v, ONE, 0x300));
    assert!(!token::blend_func(&mut v, ONE, 0x306), "0x306 is refused as a destination factor");
    assert_eq!(v, [0xd0, 0x1800, 0xce, 0x200, 0xcb, 1, 0x300], "a refused value writes nothing");
}

#[test]
fn a_double_goes_high_word_first() {
    let mut v = Vec::new();
    token::clear_depth(&mut v, 1.0);
    token::depth_range(&mut v, 0.0, 0.5);
    assert_eq!(v, [0x1f, 0x3ff0_0000, 0, 0xcf, 0, 0, 0x3fe0_0000, 0]);
}

#[test]
fn every_stream_the_encoders_make_is_a_whole_run_of_the_display_drivers_table() {
    let mut r = Rig::new();
    r.g.enable(LIGHTING);
    r.g.enable(LIGHT0);
    r.g.enable(DEPTH_TEST);
    r.g.enable(CULL_FACE);
    r.g.enable(BLEND);
    r.g.blend_func(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
    r.g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    for mode in [POINTS, LINES, LINE_STRIP, LINE_LOOP, TRIANGLES, TRIANGLE_STRIP, TRIANGLE_FAN, QUADS, QUAD_STRIP, POLYGON] {
        r.g.begin(mode);
        for i in 0..4 {
            r.g.normal3(0.0, 0.0, 1.0);
            r.g.color4(i as f32 * 0.25, 0.0, 0.0, 1.0);
            r.g.vertex4(i as f32, 1.0, 0.0, 1.0);
        }
        r.g.end();
    }
    r.g.flush();
    r.g.finish();
    let w = r.take();
    assert!(glwire::check(&w).unwrap() > 40);
}

#[test]
fn the_table_has_the_199_established_entries_and_the_nineteen_read_ones() {
    assert_eq!(table::ESTABLISHED.len(), 199);
    assert!(table::ESTABLISHED.windows(2).all(|w| w[0].name < w[1].name));
    assert!(table::READ.windows(2).all(|w| w[0].name < w[1].name));
    for e in table::READ.iter() {
        assert!(table::ESTABLISHED.binary_search_by(|x| x.name.cmp(e.name)).is_err(), "{}", e.name);
    }
}

#[test]
fn the_tables_counts_agree_with_the_display_drivers_lengths() {
    for e in table::ESTABLISHED.iter().chain(table::READ.iter()).filter(|e| !e.packed) {
        // glBegin's token is the first of ten; every other entry's is the one the table names
        let want = glwire::payload_words(e.token);
        if e.name == "glMateriali" || e.name == "glLighti" || e.name == "glLightModeli" {
            assert!(want.is_some(), "{}", e.name);
            continue;
        }
        assert_eq!(want, Some(e.words), "{} {:#x}", e.name, e.token);
    }
}

#[test]
fn what_the_ports_do_not_encode_is_refused() {
    assert!(table::allowed("glVertex3f"));
    assert!(table::allowed("glViewport"));
    assert!(table::allowed("glBegin"));
    assert!(!table::allowed("glColor3ub"), "packed");
    assert!(!table::allowed("glVertex2s"), "packed");
    assert!(table::allowed("glTexGeni"), "the integer conversion is known");
    assert!(table::allowed("glColorTableParameteriv"));
    assert!(!table::allowed("glDrawPixels"), "not in the map");
    assert!(!table::allowed("glNewList"), "located only");
    assert_eq!(table::find("glTexGeni").map(|e| e.kind()), Some(Kind::Encoded));
    assert_eq!(table::find("glColor4b").map(|e| e.kind()), Some(Kind::Packed));
    let packed = table::ESTABLISHED.iter().filter(|e| e.kind() == Kind::Packed).count();
    assert_eq!(packed, 38);
}

#[test]
fn the_privileged_tokens_never_come_out_of_the_encoders() {
    let mut r = Rig::new();
    r.g.enable(LIGHTING);
    r.g.enable(LIGHT0);
    r.triangle();
    r.g.clear(COLOR_BUFFER_BIT);
    r.g.finish();
    let w = r.take();
    let mut at = 0;
    while at < w.len() {
        let t = w[at];
        assert!(t < 0x1d0, "{t:#x}");
        at += glwire::command_len(t).unwrap();
    }
}

fn words(f: impl FnOnce(&mut Vec<u32>) -> bool) -> (bool, Vec<u32>) {
    let mut v = Vec::new();
    let ok = f(&mut v);
    (ok, v)
}

#[test]
fn texgen_sends_the_mode_as_an_integer_and_the_plane_integers_as_exact_floats() {
    let (_, w) = words(|v| {
        token::texgen_mode(v, 0x2000, 0x2400);
        true
    });
    assert_eq!(w, [0x14, 0x2000, 0x2500, 0x2400, 0, 0, 0, 0, 0, 0]);
    let (ok, w) = words(|v| token::texgen_iv(v, 0x2001, 0x2501, &[1, -2, 3, 4]));
    assert!(ok);
    assert_eq!(w, [0x14, 0x2001, 0x2501, 1.0f32.to_bits(), (-2.0f32).to_bits(), 3.0f32.to_bits(), 4.0f32.to_bits(), 0, 0, 0]);
    let (ok, w) = words(|v| token::texgen_iv(v, 0x2000, 0x81f6, &[1, 2, 3, 4, 5, 6, 7]));
    assert!(ok);
    assert_eq!((w.len(), w[9]), (10, 7.0f32.to_bits()));
    // the mode name takes its first integer unchanged; a short vector or another name writes nothing
    let (ok, w) = words(|v| token::texgen_iv(v, 0x2000, 0x2500, &[0x2400]));
    assert!(ok && w[3] == 0x2400);
    for (name, v) in [(0x2501u32, &[1, 2, 3][..]), (0x81f6, &[1, 2, 3, 4]), (0x1234, &[1, 2, 3, 4]), (0x2500, &[])] {
        let (ok, w) = words(|e| token::texgen_iv(e, 0x2000, name, v));
        assert!(!ok && w.is_empty(), "{name:#x}");
    }
}

#[test]
fn a_colour_table_parameter_from_integers_is_the_float_form_of_the_same_numbers() {
    let (_, w) = words(|v| {
        token::color_table_parameter_iv(v, 0x8000, 0x80d6, [2, -1, 0, 100]);
        true
    });
    assert_eq!(w, [0xeb, 0x8000, 0x80d6, 2.0f32.to_bits(), (-1.0f32).to_bits(), 0, 100.0f32.to_bits()]);
    assert!(glwire::check(&w).is_ok());
    assert!(glwire::check(&words(|v| token::texgen_iv(v, 0x2000, 0x2501, &[1, 2, 3, 4])).1).is_ok());
}

#[test]
fn a_clear_colour_is_clamped_to_zero_and_one_and_a_nan_goes_through() {
    let mut w = Vec::new();
    token::clear_color(&mut w, [-0.5, 2.0, 0.25, f32::NAN]);
    assert_eq!(w[..4], [0x1d, 0, 1.0f32.to_bits(), 0.25f32.to_bits()]);
    assert!(f32::from_bits(w[4]).is_nan());
}

#[test]
fn the_mask_takes_what_is_encoded_or_served_by_the_front_end_and_nothing_else() {
    let r = Rig::new();
    for name in ["glVertex3f", "glBegin", "glViewport", "glTexGeni", "glGetError", "glGetString", "glGetIntegerv", "glColor3ub", "glColor4ubv", "glDrawArrays"] {
        assert!(r.g.allows(name), "{name}");
    }
    // the senders are not read, or the stream cannot say it: an error, not a silent no-op
    for name in ["glLineWidth", "glNewList", "glDrawPixels", "glStencilFunc", "glVertex2s", "glFogf", "glNotAFunction"] {
        assert!(!r.g.allows(name), "{name}");
    }
}

#[test]
fn the_front_end_list_is_sorted_real_slots_the_map_does_not_encode() {
    assert!(table::FRONT_END.windows(2).all(|w| w[0] < w[1]));
    for name in table::FRONT_END {
        assert!(gl_core::slots::SLOTS.contains(&name), "{name} is not a dispatch slot");
        assert!(!table::allowed(name), "{name} has a token and needs no entry here");
    }
    // every packed colour form: the front end holds the colour as floats
    for c in ["glColor3b", "glColor3s", "glColor3ub", "glColor3us", "glColor4b", "glColor4s", "glColor4ub", "glColor4us"] {
        assert!(table::taken(c) && table::taken(&alloc::format!("{c}v")), "{c}");
    }
}

#[test]
fn the_dispatch_mask_leaves_the_calls_a_scene_makes_and_masks_the_rest() {
    let r = Rig::new();
    let m = gl_core::slots::mask(|n| r.g.allows(n));
    let on = |n: &str| m[gl_core::slots::slot(n)];
    assert!(on("glVertex3f") && on("glGetError") && on("glColor3ub") && on("glTexImage2D"));
    assert!(!on("glNewList") && !on("glLineWidth") && !on("glDrawPixels") && !on("glBitmap"));
    let taken = m.iter().filter(|&&b| b).count();
    assert!(taken > 150 && taken < gl_core::slots::SLOT_COUNT, "{taken}");
}
