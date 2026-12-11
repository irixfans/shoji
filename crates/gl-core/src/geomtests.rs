//! The geometry back end: what it hears, when, and who draws the frame. A recording back end stands in for a board.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::vec::Vec;

use crate::consts::*;
use crate::geom::dirty;
use crate::{CpuPath, GeomState, GeomVertex, Geometry, Gl, PixelOp};

#[derive(Debug, Clone, PartialEq)]
enum Ev {
    State(u32),
    Begin(u32),
    Vertex(GeomVertex),
    End,
    Clear(u32),
    Read { x: i32, y: i32, w: i32, h: i32, align: u32 },
    Current(*mut core::ffi::c_void, [i32; 4], bool),
    Flush,
    Finish,
    Delete,
}

#[derive(Default)]
struct Shared {
    log: RefCell<Vec<Ev>>,
    /// What `can` answers, and how often it was asked.
    can: Cell<bool>,
    asked: Cell<u32>,
    read_ok: Cell<bool>,
    /// The bound texture's name and width, as the last state call saw them.
    bound: Cell<(u32, u32)>,
}

struct Rec(Rc<Shared>);

impl Geometry for Rec {
    fn allows(&self, name: &str) -> bool {
        name != "glTexImage2D"
    }
    fn delete(&mut self) {
        self.0.log.borrow_mut().push(Ev::Delete);
    }
    fn can(&self, _: &GeomState) -> bool {
        self.0.asked.set(self.0.asked.get() + 1);
        self.0.can.get()
    }
    fn state(&mut self, d: u32, st: &GeomState) {
        self.0.log.borrow_mut().push(Ev::State(d));
        self.0.bound.set((st.bound, st.textures[st.bound as usize].w));
    }
    fn begin(&mut self, mode: u32) {
        self.0.log.borrow_mut().push(Ev::Begin(mode));
    }
    fn vertex(&mut self, v: &GeomVertex) {
        self.0.log.borrow_mut().push(Ev::Vertex(*v));
    }
    fn end(&mut self) {
        self.0.log.borrow_mut().push(Ev::End);
    }
    fn clear(&mut self, mask: u32) {
        self.0.log.borrow_mut().push(Ev::Clear(mask));
    }
    fn pixels(&mut self, op: PixelOp) -> bool {
        let PixelOp::Read { x, y, w, h, align, out, .. } = op;
        self.0.log.borrow_mut().push(Ev::Read { x, y, w, h, align });
        out.fill(0xab);
        self.0.read_ok.get()
    }
    fn make_current(&mut self, hdc: *mut core::ffi::c_void, st: &GeomState) {
        self.0.log.borrow_mut().push(Ev::Current(hdc, st.viewport, st.lighting));
    }
    fn flush(&mut self) {
        self.0.log.borrow_mut().push(Ev::Flush);
    }
    fn finish(&mut self) {
        self.0.log.borrow_mut().push(Ev::Finish);
    }
}

fn board(cpu: CpuPath) -> (Gl, Rc<Shared>) {
    let sh = Rc::new(Shared::default());
    sh.can.set(true);
    sh.read_ok.set(true);
    let mut g = Gl::new(16, 16, "test", "test");
    g.attach_geometry(std::boxed::Box::new(Rec(sh.clone())), cpu);
    (g, sh)
}

fn take(sh: &Shared) -> Vec<Ev> {
    core::mem::take(&mut *sh.log.borrow_mut())
}

fn tri(g: &mut Gl) {
    g.begin(TRIANGLES);
    for (x, y) in [(1.0, 1.0), (14.0, 1.0), (1.0, 14.0)] {
        g.vertex4(x, y, 0.0, 1.0);
    }
    g.end();
}

fn ortho(g: &mut Gl) {
    g.matrix_mode(PROJECTION);
    g.ortho(0.0, 16.0, 0.0, 16.0, -1.0, 1.0);
    g.matrix_mode(MODELVIEW);
}

fn drawn(g: &Gl) -> bool {
    g.raster.color.iter().any(|&p| p != 0)
}

#[test]
fn a_board_frame_hears_the_state_then_object_space_vertices_with_their_attributes_and_skips_the_cpu_path() {
    let (mut g, sh) = board(CpuPath::Skip);
    ortho(&mut g);
    g.color4(0.5, 0.25, 1.0, 1.0);
    g.normal3(0.0, 1.0, 0.0);
    g.tex_coord2(0.75, 0.5);
    g.begin(TRIANGLES);
    g.vertex4(3.0, 4.0, 5.0, 1.0);
    g.vertex4(6.0, 7.0, 8.0, 2.0);
    g.vertex4(1.0, 2.0, 3.0, 1.0);
    g.end();
    let v = |pos| Ev::Vertex(GeomVertex { pos, color: [0.5, 0.25, 1.0, 1.0], normal: [0.0, 1.0, 0.0], tex: [0.75, 0.5] });
    assert_eq!(
        take(&sh),
        [Ev::State(dirty::ALL), Ev::Begin(TRIANGLES), v([3.0, 4.0, 5.0, 1.0]), v([6.0, 7.0, 8.0, 2.0]), v([1.0, 2.0, 3.0, 1.0]), Ev::End]
    );
    // nothing went through the vertex pipeline or the rasteriser; the vertices were still counted
    assert!(g.on_board() && !drawn(&g));
    assert_eq!(g.stats_sum().triangles, 0);
    assert_eq!(g.stats_sum().vertices, 3);
}

/// What `tri` sends a back end, after the state.
fn tri_events() -> Vec<Ev> {
    let v = |x, y| Ev::Vertex(GeomVertex { pos: [x, y, 0.0, 1.0], color: [1.0; 4], normal: [0.0, 0.0, 1.0], tex: [0.0; 2] });
    std::vec![Ev::Begin(TRIANGLES), v(1.0, 1.0), v(14.0, 1.0), v(1.0, 14.0), Ev::End]
}

#[test]
fn the_state_arrives_once_per_change_with_only_the_groups_that_changed() {
    let (mut g, sh) = board(CpuPath::Skip);
    tri(&mut g);
    take(&sh);
    tri(&mut g);
    assert_eq!(take(&sh), tri_events());
    let changes: [(fn(&mut Gl), u32); 14] = [
        (|g| g.translate(1.0, 0.0, 0.0), dirty::TRANSFORM),
        (|g| g.viewport(0, 0, 8, 8), dirty::VIEWPORT),
        (|g| g.depth_range(0.25, 0.75), dirty::VIEWPORT),
        (|g| g.scissor(1, 1, 4, 4), dirty::SCISSOR),
        (|g| g.enable(LIGHTING), dirty::LIGHTING),
        (|g| g.light(LIGHT0, POSITION, &[0.0, 0.0, 1.0, 0.0]), dirty::LIGHTING),
        (|g| g.material(FRONT_AND_BACK, SHININESS, &[10.0]), dirty::MATERIAL),
        (|g| g.color_material(FRONT, DIFFUSE), dirty::MATERIAL),
        (|g| g.enable(DEPTH_TEST), dirty::DEPTH),
        (|g| g.blend_func(SRC_ALPHA, ONE_MINUS_SRC_ALPHA), dirty::BLEND),
        (|g| g.clear_color(1.0, 0.0, 0.0, 1.0), dirty::CLEAR),
        (|g| g.shade_model(FLAT), dirty::PRIMITIVE),
        (|g| g.tex_env(TEXTURE_ENV, TEXTURE_ENV_MODE, REPLACE), dirty::TEXENV),
        (|g| g.enable(TEXTURE_2D), dirty::TEXTURE),
    ];
    for (f, want) in changes {
        f(&mut g);
        tri(&mut g);
        let log = take(&sh);
        let mut expect = std::vec![Ev::State(want)];
        expect.extend(tri_events());
        assert_eq!(log, expect, "after a change of group {want:#x}");
    }
    // two groups in one call of state
    g.rotate(10.0, 0.0, 0.0, 1.0);
    g.disable(DEPTH_TEST);
    tri(&mut g);
    assert_eq!(take(&sh)[0], Ev::State(dirty::TRANSFORM | dirty::DEPTH));
}

#[test]
fn a_texture_upload_and_binding_tell_the_back_end_the_bound_object() {
    let (mut g, sh) = board(CpuPath::Skip);
    tri(&mut g);
    take(&sh);
    let id = g.gen_textures(1)[0];
    g.bind_texture(TEXTURE_2D, id);
    let px = [0u8; 4 * 4 * 4];
    // SAFETY: a 4 by 4 RGBA image
    unsafe { g.tex_image_2d(TEXTURE_2D, 0, 4, 4, 0, RGBA, UNSIGNED_BYTE, px.as_ptr()) };
    tri(&mut g);
    assert_eq!(take(&sh)[0], Ev::State(dirty::TEXTURE));
    assert_eq!(sh.bound.get(), (id, 4));
    g.tex_parameter(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
    tri(&mut g);
    assert_eq!(take(&sh)[0], Ev::State(dirty::TEXTURE));
}

#[test]
fn array_draws_arrive_as_vertices_with_the_array_attributes() {
    let (mut g, sh) = board(CpuPath::Skip);
    let pos: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let col: [u8; 6] = [255, 0, 0, 0, 255, 0];
    // SAFETY: the arrays outlive the draw and hold 2 vertices
    unsafe {
        g.set_array(VERTEX_ARRAY, 3, FLOAT, 0, pos.as_ptr() as usize);
        g.set_array(COLOR_ARRAY, 3, UNSIGNED_BYTE, 0, col.as_ptr() as usize);
        g.client_state(VERTEX_ARRAY, true);
        g.client_state(COLOR_ARRAY, true);
        g.draw_arrays(LINES, 0, 2);
    }
    let log = take(&sh);
    let want = |pos, color| Ev::Vertex(GeomVertex { pos, color, normal: [0.0, 0.0, 1.0], tex: [0.0; 2] });
    assert_eq!(log[1..], [Ev::Begin(LINES), want([1.0, 2.0, 3.0, 1.0], [1.0, 0.0, 0.0, 1.0]), want([4.0, 5.0, 6.0, 1.0], [0.0, 1.0, 0.0, 1.0]), Ev::End]);
}

#[test]
fn a_clear_goes_to_the_back_end_and_not_to_the_cpu_buffers() {
    let (mut g, sh) = board(CpuPath::Skip);
    g.clear_color(1.0, 1.0, 1.0, 1.0);
    g.clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
    assert_eq!(take(&sh), [Ev::State(dirty::ALL), Ev::Clear(COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT)]);
    assert!(!drawn(&g));
    assert_eq!(g.stats_sum().clears, 1);
    // a bad mask is the front end's error and never reaches the board
    g.clear(0x8000_0000);
    assert_eq!((g.get_error(), take(&sh)), (INVALID_VALUE, std::vec![]));
}

#[test]
fn a_frame_the_back_end_cannot_draw_is_drawn_whole_by_the_cpu_and_the_next_is_decided_again() {
    let (mut g, sh) = board(CpuPath::Skip);
    ortho(&mut g);
    sh.can.set(false);
    tri(&mut g);
    assert!(!g.on_board() && drawn(&g));
    assert_eq!(take(&sh), std::vec![]);
    // the back end could draw now, but this frame stays on the CPU until it ends
    sh.can.set(true);
    g.enable(DEPTH_TEST);
    tri(&mut g);
    assert!(!g.on_board());
    assert_eq!(take(&sh), std::vec![]);
    assert!(!g.end_frame(false));
    // the next frame is the back end's, and hears everything it missed
    tri(&mut g);
    assert!(g.on_board());
    assert_eq!(take(&sh)[0], Ev::State(dirty::ALL));
    assert_eq!(g.geometry_refused(), 0);
}

#[test]
fn a_primitive_refused_in_the_middle_of_a_board_frame_is_dropped_with_an_error() {
    let (mut g, sh) = board(CpuPath::Skip);
    tri(&mut g);
    take(&sh);
    sh.can.set(false);
    g.enable(BLEND);
    tri(&mut g);
    assert_eq!((g.get_error(), g.geometry_refused()), (INVALID_OPERATION, 1));
    // not drawn by either path, and the back end heard nothing of the primitive
    assert!(g.on_board() && !drawn(&g));
    assert_eq!(take(&sh), std::vec![]);
    sh.can.set(true);
    g.disable(BLEND);
    tri(&mut g);
    assert_eq!((g.get_error(), take(&sh)[0].clone()), (0, Ev::State(dirty::BLEND)));
}

#[test]
fn a_tap_hears_every_call_while_the_cpu_draws_the_same_frame_as_without_it() {
    let (mut tapped, sh) = board(CpuPath::Also);
    sh.can.set(false);
    let mut plain = Gl::new(16, 16, "test", "test");
    for g in [&mut tapped, &mut plain] {
        ortho(g);
        g.clear(COLOR_BUFFER_BIT);
        tri(g);
    }
    assert_eq!(tapped.raster.color, plain.raster.color);
    assert!(drawn(&tapped) && !tapped.on_board());
    let log = take(&sh);
    assert_eq!(log[..2], [Ev::State(dirty::ALL), Ev::Clear(COLOR_BUFFER_BIT)]);
    assert_eq!(log[2..], tri_events());
    // a flush is heard, and the CPU frame is still the one to send
    assert!(!tapped.end_frame(false));
    assert_eq!(take(&sh), [Ev::Flush]);
    // a tap is never asked whether it can
    assert_eq!(sh.asked.get(), 0);
}

#[test]
fn a_flush_or_finish_ends_a_board_frame_once() {
    let (mut g, sh) = board(CpuPath::Skip);
    tri(&mut g);
    take(&sh);
    assert!(g.end_frame(false));
    assert!(!g.end_frame(false));
    tri(&mut g);
    take(&sh);
    g.finish();
    g.flush();
    assert_eq!(take(&sh), [Ev::Finish]);
    // the same through the front end's own flush
    tri(&mut g);
    take(&sh);
    g.flush();
    assert_eq!(take(&sh), [Ev::Flush]);
    // a frame the CPU drew is not the back end's to flush
    sh.can.set(false);
    tri(&mut g);
    assert!(!g.end_frame(true));
    assert_eq!(take(&sh), std::vec![]);
}

#[test]
fn a_read_after_a_board_frame_is_the_back_ends_and_after_a_cpu_frame_the_cpus() {
    let (mut g, sh) = board(CpuPath::Skip);
    ortho(&mut g);
    tri(&mut g);
    take(&sh);
    let mut out = [0u8; 8 * 2];
    g.read_pixels(1, 2, 2, 2, RGBA, UNSIGNED_BYTE, &mut out);
    assert_eq!((g.get_error(), out), (0, [0xab; 16]));
    assert_eq!(take(&sh), [Ev::Read { x: 1, y: 2, w: 2, h: 2, align: 4 }]);
    // a back end that cannot read back says so
    sh.read_ok.set(false);
    g.read_pixels(0, 0, 1, 1, RGBA, UNSIGNED_BYTE, &mut out);
    assert_eq!(g.get_error(), INVALID_OPERATION);
    // bad arguments are the front end's error and never reach the board
    take(&sh);
    g.read_pixels(0, 0, -1, 1, RGBA, UNSIGNED_BYTE, &mut out);
    assert_eq!((g.get_error(), take(&sh)), (INVALID_VALUE, std::vec![]));
    // after a frame the CPU drew, the CPU's buffers answer
    sh.can.set(false);
    assert!(g.end_frame(false));
    take(&sh);
    tri(&mut g);
    let mut px = [0u8; 4];
    g.read_pixels(2, 2, 1, 1, RGBA, UNSIGNED_BYTE, &mut px);
    assert_eq!((g.get_error(), take(&sh)), (0, std::vec![]));
    assert_ne!(px, [0xab; 4]);
    assert_ne!(px[3], 0);
}

#[test]
fn make_current_gives_the_back_end_the_whole_state_once() {
    let (mut g, sh) = board(CpuPath::Skip);
    g.enable(LIGHTING);
    let hdc = 0x1234 as *mut core::ffi::c_void;
    g.make_current(hdc);
    assert_eq!(take(&sh), [Ev::Current(hdc, [0, 0, 16, 16], true)]);
    // what it was given is not sent again
    tri(&mut g);
    assert_eq!(take(&sh), tri_events());
}

#[test]
fn without_a_back_end_nothing_changes_and_a_detached_one_stops_hearing() {
    let mut g = Gl::new(16, 16, "test", "test");
    ortho(&mut g);
    tri(&mut g);
    assert!(drawn(&g) && !g.on_board() && !g.end_frame(false));
    let (mut b, sh) = board(CpuPath::Skip);
    tri(&mut b);
    assert!(b.detach_geometry().is_some());
    take(&sh);
    ortho(&mut b);
    tri(&mut b);
    assert_eq!((drawn(&b), take(&sh)), (true, std::vec![]));
}

#[test]
fn the_back_end_names_the_entry_points_it_takes_and_hears_of_the_context_going_once() {
    let (mut g, sh) = board(CpuPath::Skip);
    assert!(g.has_geometry() && g.allows("glVertex3f") && !g.allows("glTexImage2D"));
    let plain = Gl::new(16, 16, "test", "test");
    assert!(!plain.has_geometry() && plain.allows("glTexImage2D"), "no back end takes everything");
    assert!(g.detach_geometry().is_some());
    assert!(g.allows("glTexImage2D"), "a detached back end no longer masks");
    assert_eq!(take(&sh), std::vec![], "detaching is not deleting");
    let (g, sh) = board(CpuPath::Skip);
    drop(g);
    assert_eq!(take(&sh), [Ev::Delete]);
}
