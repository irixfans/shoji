//! The IMPACT board as a `gl-core` geometry back end: object-space vertices and changed state become the command words of
//! `mgras::token`, which collect behind a [`Handle`] for the head to send. Texturing, an enabled blend and an empty scissor box are refused
//! ([`Geometry::can`] is false and `gl-core` draws the frame on the CPU path), and nothing the pages do not give is sent.
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use gl_core::consts::*;
use gl_core::geom::dirty;
use gl_core::{GeomState, GeomVertex, Geometry, PixelOp};
use mgras::token::{self, Emit, LightColor};

/// Why a state is not drawn, as the bits of [`refusals`].
pub mod refused {
    /// Texturing is on: no texture word is known.
    pub const TEXTURE: u32 = 1;
    /// Blending is on: the blend function's words are not known.
    pub const BLEND: u32 = 2;
    /// The scissor test is on over an empty box.
    pub const EMPTY_SCISSOR: u32 = 4;
}

/// One geometry-engine table as the client's `InitTables` loads it (`mgras::token::table_load`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableLoad {
    /// The destination word. Where the library gets it is not known here.
    pub dest: u32,
    pub data: Vec<u32>,
}

/// The five tables the client loads first. Their destinations and some contents are not in the reverse-engineering pages, so the caller chooses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tables {
    /// Load nothing. Whether the board draws without the tables is unknown: this is for bring-up on a board or a model.
    Omitted,
    /// Load these, in order, after the context opener.
    Load(Vec<TableLoad>),
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Raster engines on the board, one or two (`mgras::read_variant`).
    pub engines: u32,
    /// The visual is double buffered: draw and read the back buffer.
    pub double_buffered: bool,
    pub tables: Tables,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// Only one and two raster engines are modelled.
    Engines,
}

/// The [`refused`] bits of the state in `st`.
pub fn refusals(st: &GeomState) -> u32 {
    let rs = st.raster;
    let mut b = 0;
    if st.texture_2d {
        b |= refused::TEXTURE;
    }
    if rs.blend {
        b |= refused::BLEND;
    }
    if rs.scissor_test && (rs.scissor[2] <= 0 || rs.scissor[3] <= 0) {
        b |= refused::EMPTY_SCISSOR;
    }
    b
}

#[derive(Default)]
struct Out(Vec<u32>);

impl Emit for Out {
    fn word(&mut self, w: u32) {
        self.0.push(w);
    }
}

const fn bits4(v: [f32; 4]) -> [u32; 4] {
    [v[0].to_bits(), v[1].to_bits(), v[2].to_bits(), v[3].to_bits()]
}

/// What the back end and the head share: the words not yet sent and what the head must act on.
#[derive(Default)]
struct Shared {
    out: Out,
    idle: bool,
}

/// The head's end of a context's stream. One thread uses a context at a time, so the sharing is a plain cell.
#[derive(Clone)]
pub struct Handle(Rc<RefCell<Shared>>);

impl Handle {
    /// The words stored since the last take, in order, framed as `mgras::token::check` walks them.
    pub fn take_words(&self) -> Vec<u32> {
        core::mem::take(&mut self.0.borrow_mut().out.0)
    }

    /// Words waiting to be sent.
    pub fn pending(&self) -> usize {
        self.0.borrow().out.0.len()
    }

    /// Whether a `glFinish` wants the host to wait for the board to go idle after sending (the status word's idle bit); read once.
    pub fn take_idle_wanted(&self) -> bool {
        core::mem::take(&mut self.0.borrow_mut().idle)
    }
}

/// The back end: the words of one context's stream and what is known of the board's current attributes.
pub struct TokenGeometry {
    cfg: Config,
    shared: Rc<RefCell<Shared>>,
    opened: bool,
    /// The current colour and normal the board holds, as bits; None when not known.
    color: Option<[u32; 4]>,
    normal: Option<[u32; 3]>,
    lighting: bool,
    /// The primitive in hand: its begin and end words, and whether the begin has gone out (an empty primitive sends nothing).
    run: Option<(u32, u32)>,
    begun: bool,
}

impl TokenGeometry {
    pub fn new(cfg: Config) -> Result<(Self, Handle), ConfigError> {
        if !(1..=2).contains(&cfg.engines) {
            return Err(ConfigError::Engines);
        }
        let shared = Rc::new(RefCell::new(Shared::default()));
        let be = TokenGeometry { cfg, shared: shared.clone(), opened: false, color: None, normal: None, lighting: false, run: None, begun: false };
        Ok((be, Handle(shared)))
    }

    /// The first words of a context: opener and configuration, the tables, the RGBA set-up, the format and buffer words. Sent once, before
    /// anything else, and again when the context takes the board.
    fn open(&mut self) {
        if self.opened {
            return;
        }
        self.opened = true;
        let mut sh = self.shared.borrow_mut();
        let e = &mut sh.out;
        token::context_open(e, self.cfg.engines);
        if let Tables::Load(t) = &self.cfg.tables {
            for l in t {
                token::table_load(e, l.dest, &l.data);
            }
        }
        token::rgba_setup(e);
        token::format_values(e, token::FORMAT_RGBA8, token::FORMAT_RGBA8);
        token::buffers(e, self.cfg.double_buffered);
    }
}

fn light(e: &mut Out, i: u32, l: &gl_core::Light) {
    token::light_enable(e, i, l.on);
    if !l.on {
        return;
    }
    token::light_color(e, i, LightColor::Ambient, l.ambient);
    token::light_color(e, i, LightColor::Diffuse, l.diffuse);
    token::light_color(e, i, LightColor::Specular, l.specular);
    token::light_attenuation(e, i, l.att);
}

/// The five material properties, both faces. A one-value property sends the value then three zeros.
fn material(e: &mut Out, m: &gl_core::Material) {
    token::material(e, token::FACE_BOTH, token::MATERIAL_AMBIENT, m.ambient);
    token::material(e, token::FACE_BOTH, token::MATERIAL_DIFFUSE, m.diffuse);
    token::material(e, token::FACE_BOTH, token::MATERIAL_SPECULAR, m.specular);
    token::material(e, token::FACE_BOTH, token::MATERIAL_EMISSION, m.emission);
    token::material(e, token::FACE_BOTH, token::MATERIAL_SHININESS, [m.shininess, 0.0, 0.0, 0.0]);
}

impl Geometry for TokenGeometry {
    /// Whether the state in `st` is one the stream can say; a state it cannot is refused here and `gl-core` draws the frame on the CPU path.
    fn can(&self, st: &GeomState) -> bool {
        refusals(st) == 0
    }

    fn state(&mut self, d: u32, v: &GeomState) {
        self.open();
        let shared = Rc::clone(&self.shared);
        let mut sh = shared.borrow_mut();
        let rs = v.raster;
        if d & dirty::PRIMITIVE != 0 {
            token::shade_model(&mut sh.out, rs.smooth);
            token::cull_enable(&mut sh.out, rs.cull);
            token::cull_face(&mut sh.out, rs.cull_mode);
            token::front_face(&mut sh.out, rs.front_ccw);
            token::point_size(&mut sh.out, rs.point_size);
        }
        if d & dirty::DEPTH != 0 {
            token::depth_test(&mut sh.out, rs.depth_test);
            token::depth_func(&mut sh.out, rs.depth_func);
            token::depth_mask(&mut sh.out, rs.depth_mask);
        }
        // an enabled blend is refused below, so the board keeps it off
        if d & dirty::BLEND != 0 && !rs.blend {
            token::blend_off(&mut sh.out);
        }
        if d & dirty::SCISSOR != 0 {
            if rs.scissor_test {
                if token::scissor(&mut sh.out, rs.scissor).is_some() {
                    token::scissor_test(&mut sh.out, true);
                }
            } else {
                token::scissor_test(&mut sh.out, false);
            }
        }
        if d & dirty::CLEAR != 0 {
            token::clear_color_value(&mut sh.out, rs.clear_color);
            token::clear_depth_value(&mut sh.out, rs.clear_depth);
        }
        if d & dirty::VIEWPORT != 0 {
            token::viewport(&mut sh.out, v.viewport);
            token::depth_range(&mut sh.out, v.depth_range[0], v.depth_range[1]);
        }
        if d & (dirty::MATERIAL | dirty::LIGHTING) != 0 {
            material(&mut sh.out, v.material);
        }
        // the positions go out with the identity as the modelview matrix, so the board's transform of a position by the matrix it holds
        // leaves the eye-space position `Light::pos` already is; the modelview matrix is loaded again after them
        let mut reload = false;
        if d & dirty::LIGHTING != 0 {
            let e = &mut sh.out;
            token::lighting(e, v.lighting);
            token::normalize(e, v.normalize);
            token::light_model_ambient(e, [v.model_ambient[0], v.model_ambient[1], v.model_ambient[2]]);
            token::color_material(e, v.color_material, v.color_material_mode);
            for (i, l) in v.lights.iter().enumerate() {
                light(e, i as u32, l);
            }
            if v.lights.iter().any(|l| l.on) {
                token::matrix_mode(e, token::MODELVIEW);
                token::load_identity(e);
                for (i, l) in v.lights.iter().enumerate().filter(|(_, l)| l.on) {
                    token::light_position(e, i as u32, l.pos);
                }
                reload = true;
            }
        }
        if d & dirty::TRANSFORM != 0 || reload {
            token::matrix_mode(&mut sh.out, token::MODELVIEW);
            token::load_matrix(&mut sh.out, v.modelview);
        }
        if d & dirty::TRANSFORM != 0 {
            token::matrix_mode(&mut sh.out, token::PROJECTION);
            token::load_matrix(&mut sh.out, v.projection);
        }
        self.lighting = v.lighting;
    }

    fn begin(&mut self, mode: u32) {
        self.open();
        self.run = token::begin_end(mode);
        self.begun = false;
    }

    fn vertex(&mut self, p: &GeomVertex) {
        let Some((begin, _)) = self.run else { return };
        let mut sh = self.shared.borrow_mut();
        let e = &mut sh.out;
        if !core::mem::replace(&mut self.begun, true) {
            e.word(begin);
        }
        let c = bits4(p.color);
        if self.color != Some(c) {
            token::color(e, p.color);
            self.color = Some(c);
        }
        // the normal matters only when lighting is on; the board keeps the last one it was sent
        let n = [p.normal[0].to_bits(), p.normal[1].to_bits(), p.normal[2].to_bits()];
        if self.lighting && self.normal != Some(n) {
            token::normal(e, p.normal);
            self.normal = Some(n);
        }
        token::vertex(e, p.pos);
    }

    fn end(&mut self) {
        if let (Some((_, end)), true) = (self.run.take(), core::mem::take(&mut self.begun)) {
            self.shared.borrow_mut().out.word(end);
        }
    }

    fn clear(&mut self, mask: u32) {
        self.open();
        let mut sh = self.shared.borrow_mut();
        if mask & COLOR_BUFFER_BIT != 0 {
            token::clear_color(&mut sh.out);
        }
        if mask & DEPTH_BUFFER_BIT != 0 {
            token::clear_depth(&mut sh.out);
        }
    }

    /// The board cannot be read back through this stream.
    fn pixels(&mut self, _: PixelOp) -> bool {
        false
    }

    fn flush(&mut self) {
        self.open();
        token::flush(&mut self.shared.borrow_mut().out);
    }

    fn finish(&mut self) {
        self.flush();
        self.shared.borrow_mut().idle = true;
    }

    /// The context takes the board: `gl-core` does not resend the state, so the whole of it is replayed here, from the opener.
    fn make_current(&mut self, _: *mut core::ffi::c_void, st: &GeomState) {
        self.opened = false;
        self.color = None;
        self.normal = None;
        self.state(dirty::ALL, st);
    }
}
