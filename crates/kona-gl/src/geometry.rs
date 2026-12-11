//! The pipe as a `gl-core` geometry back end: object-space vertices and changed state become token words that collect behind a
//! [`Handle`] for the head to send. A state the pages leave unknown (texturing, a blend the sender does not take) sends the frame to the
//! CPU path, which `gl-core` decides from [`Geometry::can`]; a point size other than 1 drops the points and counts them. Nothing is invented
//! to draw either.
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use gl_core::consts::*;
use gl_core::geom::dirty;
use gl_core::{GeomState, GeomVertex, Geometry, PixelOp};

use crate::table;
use crate::token::{self, Emit};

/// Why a state is not drawn, as the bits of [`refusals`].
pub mod refused {
    /// Texturing is on: no texture token's payload is read yet.
    pub const TEXTURE: u32 = 1;
    /// The blend factors are outside what the sender accepts.
    pub const BLEND: u32 = 2;
    /// The scissor box has a negative size.
    pub const SCISSOR: u32 = 4;
    /// The point size is not 1: the pipe's point-size token has a second payload word of unknown meaning. Drops points only, so
    /// [`Geometry::can`] ignores it.
    pub const POINT_SIZE: u32 = 8;
    /// The culling or winding value is one the sender answers with its error token.
    pub const FACE: u32 = 16;
    /// The depth function is one the sender answers with its error token.
    pub const DEPTH: u32 = 32;
    /// The viewport has a negative size.
    pub const VIEWPORT: u32 = 64;
}

/// The first words of a context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Buffers {
    /// Send no buffer configuration. Whether the pipe draws without it is unknown: for bring-up on a pipe or a model.
    Omitted,
    /// Send the buffer configuration token with these ten payload words (`kona::visual` builds them from a pixel format), then the pack token
    /// that follows it in IRIX's sender.
    Config([u32; 10]),
}

#[derive(Clone, Debug)]
pub struct Config {
    pub buffers: Buffers,
}

#[derive(Default)]
struct Out(Vec<u32>);

impl Emit for Out {
    fn word(&mut self, w: u32) {
        self.0.push(w);
    }
}

/// Runs an encoder for the answer it gives to the sender's checks and keeps nothing.
struct Null;

impl Emit for Null {
    fn word(&mut self, _: u32) {}
}

/// The [`refused`] bits of the state in `st`, found the way the encoders check it.
pub fn refusals(st: &GeomState) -> u32 {
    let rs = st.raster;
    let mut b = 0;
    let mut set = |bit: u32, on: bool| b |= if on { bit } else { 0 };
    set(refused::FACE, !(token::cull_face(&mut Null, rs.cull_mode) & token::front_face(&mut Null, if rs.front_ccw { CCW } else { CW })));
    set(refused::DEPTH, !token::depth_func(&mut Null, rs.depth_func));
    set(refused::BLEND, rs.blend && !token::blend_ok(rs.blend_src, rs.blend_dst));
    set(refused::SCISSOR, rs.scissor_test && !token::scissor(&mut Null, rs.scissor));
    set(refused::VIEWPORT, !token::viewport(&mut Null, st.viewport));
    set(refused::TEXTURE, st.texture_2d);
    set(refused::POINT_SIZE, rs.point_size != 1.0);
    b
}

fn bits4(v: [f32; 4]) -> [u32; 4] {
    v.map(f32::to_bits)
}

#[derive(Default)]
struct Shared {
    out: Out,
    finish: bool,
    dropped: u32,
}

/// The head's end of a context's stream. One thread uses a context at a time, so the sharing is a plain cell.
#[derive(Clone)]
pub struct Handle(Rc<RefCell<Shared>>);

impl Handle {
    /// The words stored since the last take, in order, as `kona::glwire::check` walks them.
    pub fn take_words(&self) -> Vec<u32> {
        core::mem::take(&mut self.0.borrow_mut().out.0)
    }

    pub fn pending(&self) -> usize {
        self.0.borrow().out.0.len()
    }

    /// Whether a `glFinish` was sent since the last call; the head sets the submit's finish flag on the run that carries it.
    pub fn take_finish(&self) -> bool {
        core::mem::take(&mut self.0.borrow_mut().finish)
    }

    /// Points dropped because the point size is not 1 since the context was made.
    pub fn dropped(&self) -> u32 {
        self.0.borrow().dropped
    }
}

/// The back end: the words of one context's stream and what is known of the pipe's current attributes.
pub struct TokenGeometry {
    cfg: Config,
    shared: Rc<RefCell<Shared>>,
    opened: bool,
    color: Option<[u32; 4]>,
    normal: Option<[u32; 3]>,
    lighting: bool,
    /// The point size is not 1, as of the last state: points are dropped.
    no_points: bool,
    /// The scissor box is refused or empty, as of the last state: a clear does nothing.
    no_clear: bool,
    /// The primitive between `begin` and `end` sends nothing.
    skip: bool,
    /// The mode of a primitive whose first vertex has not come: an empty one sends nothing.
    pending: Option<u32>,
    /// The primitive's `begin` went out, so its `end` does.
    begun: bool,
}

impl TokenGeometry {
    pub fn new(cfg: Config) -> (Self, Handle) {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let be = TokenGeometry { cfg, shared: shared.clone(), opened: false, color: None, normal: None, lighting: false, no_points: false, no_clear: false, skip: false, pending: None, begun: false };
        (be, Handle(shared))
    }

    /// The first words of a context, sent before anything else and again when the context takes the pipe.
    fn open(&mut self) {
        if self.opened {
            return;
        }
        self.opened = true;
        if let Buffers::Config(w) = &self.cfg.buffers {
            let out = &mut self.shared.borrow_mut().out;
            token::buffer_config(out, w);
            token::pack(out);
        }
    }
}

fn material(e: &mut Out, m: &gl_core::Material) {
    token::material4(e, FRONT_AND_BACK, AMBIENT, m.ambient);
    token::material4(e, FRONT_AND_BACK, DIFFUSE, m.diffuse);
    token::material4(e, FRONT_AND_BACK, SPECULAR, m.specular);
    token::material4(e, FRONT_AND_BACK, EMISSION, m.emission);
    token::shininess(e, FRONT_AND_BACK, m.shininess);
}

fn light(e: &mut Out, i: u32, l: &gl_core::Light) {
    let n = LIGHT0 + i;
    token::enable(e, n, l.on);
    if !l.on {
        return;
    }
    token::light4(e, n, AMBIENT, l.ambient);
    token::light4(e, n, DIFFUSE, l.diffuse);
    token::light4(e, n, SPECULAR, l.specular);
    for (p, a) in [CONSTANT_ATTENUATION, LINEAR_ATTENUATION, QUADRATIC_ATTENUATION].into_iter().zip(l.att) {
        token::light1(e, n, p, a);
    }
}

impl Geometry for TokenGeometry {
    /// Drawn by the pipe unless a state in `st` is one the stream cannot say; the frame then goes to the CPU path. A point size other than 1
    /// does not refuse the frame: only its points are dropped.
    fn can(&self, st: &GeomState) -> bool {
        refusals(st) & !refused::POINT_SIZE == 0
    }

    fn state(&mut self, d: u32, st: &GeomState) {
        self.open();
        let shared = Rc::clone(&self.shared);
        let mut sh = shared.borrow_mut();
        let rs = st.raster;
        if d & dirty::PRIMITIVE != 0 {
            token::shade_model(&mut sh.out, if rs.smooth { SMOOTH } else { FLAT });
            token::enable(&mut sh.out, CULL_FACE, rs.cull);
            token::cull_face(&mut sh.out, rs.cull_mode);
            token::front_face(&mut sh.out, if rs.front_ccw { CCW } else { CW });
        }
        if d & dirty::DEPTH != 0 {
            token::enable(&mut sh.out, DEPTH_TEST, rs.depth_test);
            token::depth_func(&mut sh.out, rs.depth_func);
            token::depth_mask(&mut sh.out, rs.depth_mask);
        }
        if d & dirty::BLEND != 0 {
            token::enable(&mut sh.out, BLEND, rs.blend);
            if rs.blend {
                token::blend_func(&mut sh.out, rs.blend_src, rs.blend_dst);
            }
        }
        if d & dirty::SCISSOR != 0 {
            token::scissor(&mut sh.out, rs.scissor);
            token::enable(&mut sh.out, SCISSOR_TEST, rs.scissor_test);
        }
        if d & dirty::CLEAR != 0 {
            token::clear_color(&mut sh.out, rs.clear_color);
            token::clear_depth(&mut sh.out, rs.clear_depth as f64);
        }
        if d & dirty::VIEWPORT != 0 {
            token::viewport(&mut sh.out, st.viewport);
            token::depth_range(&mut sh.out, st.depth_range[0] as f64, st.depth_range[1] as f64);
        }
        if d & (dirty::MATERIAL | dirty::LIGHTING) != 0 {
            material(&mut sh.out, st.material);
        }
        // the light positions go out under the identity so the pipe's transform leaves the eye-space position `Light::pos` already is
        let mut reload = false;
        if d & dirty::LIGHTING != 0 {
            let e = &mut sh.out;
            token::enable(e, LIGHTING, st.lighting);
            token::enable(e, NORMALIZE, st.normalize);
            token::light_model_ambient(e, st.model_ambient);
            token::enable(e, COLOR_MATERIAL, st.color_material);
            if st.color_material {
                token::color_material(e, FRONT_AND_BACK, st.color_material_mode);
            }
            for (i, l) in st.lights.iter().enumerate() {
                light(e, i as u32, l);
            }
            if st.lights.iter().any(|l| l.on) {
                token::matrix_mode(e, MODELVIEW);
                token::load_identity(e);
                for (i, l) in st.lights.iter().enumerate().filter(|(_, l)| l.on) {
                    token::light4(e, LIGHT0 + i as u32, POSITION, l.pos);
                }
                reload = true;
            }
        }
        if d & dirty::TRANSFORM != 0 || reload {
            token::matrix_mode(&mut sh.out, MODELVIEW);
            token::load_matrix(&mut sh.out, st.modelview);
        }
        if d & dirty::TRANSFORM != 0 {
            token::matrix_mode(&mut sh.out, PROJECTION);
            token::load_matrix(&mut sh.out, st.projection);
        }
        let b = refusals(st);
        self.lighting = st.lighting;
        self.no_points = b & refused::POINT_SIZE != 0;
        self.no_clear = b & refused::SCISSOR != 0 || rs.scissor_test && (rs.scissor[2] <= 0 || rs.scissor[3] <= 0);
    }

    fn begin(&mut self, mode: u32) {
        self.open();
        self.skip = mode == POINTS && self.no_points || !token::begin(&mut Null, mode);
        self.pending = Some(mode);
    }

    fn vertex(&mut self, v: &GeomVertex) {
        let mut sh = self.shared.borrow_mut();
        if let Some(mode) = self.pending.take() {
            if self.skip {
                if mode == POINTS && self.no_points {
                    sh.dropped += 1;
                }
            } else {
                token::begin(&mut sh.out, mode);
                self.begun = true;
            }
        }
        if self.skip {
            return;
        }
        let e = &mut sh.out;
        let c = bits4(v.color);
        if self.color != Some(c) {
            token::color4f(e, v.color);
            self.color = Some(c);
        }
        // the normal matters only when lighting is on; the pipe keeps the last one it was sent
        let n = v.normal.map(f32::to_bits);
        if self.lighting && self.normal != Some(n) {
            token::normal3f(e, v.normal);
            self.normal = Some(n);
        }
        token::vertex4f(e, v.pos);
    }

    fn end(&mut self) {
        self.pending = None;
        if core::mem::take(&mut self.begun) {
            token::end(&mut self.shared.borrow_mut().out);
        }
    }

    fn clear(&mut self, mask: u32) {
        self.open();
        // the pipe clears inside its own scissor, which `state` set; an empty box clears nothing
        if self.no_clear {
            return;
        }
        let mask = mask & (COLOR_BUFFER_BIT | DEPTH_BUFFER_BIT);
        if mask != 0 {
            token::clear(&mut self.shared.borrow_mut().out, mask);
        }
    }

    fn allows(&self, name: &str) -> bool {
        table::taken(name)
    }

    /// The pipe cannot be read back through this stream.
    fn pixels(&mut self, _: PixelOp) -> bool {
        false
    }

    fn flush(&mut self) {
        self.open();
        token::flush(&mut self.shared.borrow_mut().out);
    }

    fn finish(&mut self) {
        self.open();
        let mut sh = self.shared.borrow_mut();
        token::finish(&mut sh.out);
        sh.finish = true;
    }

    /// The context takes the pipe: `gl-core` does not resend the state, so the whole of it is replayed here.
    fn make_current(&mut self, _: *mut core::ffi::c_void, st: &GeomState) {
        self.opened = false;
        self.color = None;
        self.normal = None;
        self.state(dirty::ALL, st);
    }
}
