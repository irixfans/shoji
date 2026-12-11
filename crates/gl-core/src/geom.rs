//! The geometry back end (the call level): a board that transforms and lights itself gets the application's calls as they
//! arrive, and the CPU vertex pipeline and rasteriser stay idle for the frames it draws. A frame it cannot draw
//! ([`Geometry::can`]) is drawn whole by the CPU path, since a board that cannot be read back cannot be merged with CPU
//! pixels; the frame runs from one `glFlush` or `glFinish` to the next.
use alloc::boxed::Box;
use core::ffi::c_void;

use crate::gl::{Light, Material};
use crate::math::Mat;
use crate::raster::RasterState;
use crate::tex::Texture;

/// The state groups a [`Geometry`] back end is told changed: the raster groups of [`crate::raster::dirty`] (fragment state,
/// clear values, texture environment) and these.
pub mod dirty {
    pub use crate::raster::dirty::{BLEND, CLEAR, DEPTH, PRIMITIVE, SCISSOR, TEXENV};
    /// The modelview or projection matrix, or the modelview stack (the texture matrix is not kept).
    pub const TRANSFORM: u32 = 1 << 6;
    /// Viewport and depth range.
    pub const VIEWPORT: u32 = 1 << 7;
    /// The lights, the light model, `GL_LIGHTING` and `GL_NORMALIZE`.
    pub const LIGHTING: u32 = 1 << 8;
    /// The material and colour material.
    pub const MATERIAL: u32 = 1 << 9;
    /// Texture objects, their parameters and uploads, the binding and `GL_TEXTURE_2D`.
    pub const TEXTURE: u32 = 1 << 10;
    pub const ALL: u32 = crate::raster::dirty::ALL | TRANSFORM | VIEWPORT | LIGHTING | MATERIAL | TEXTURE;
}

/// A vertex as the application gave it: object space, with the current colour, normal and texture coordinates (GL's
/// defaults where the application set none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeomVertex {
    pub pos: [f32; 4],
    pub color: [f32; 4],
    pub normal: [f32; 3],
    pub tex: [f32; 2],
}

/// Read access to the front end's state, handed to [`Geometry::can`], [`Geometry::state`] and [`Geometry::make_current`].
pub struct GeomState<'a> {
    /// The colour buffer's size in pixels.
    pub size: (u32, u32),
    pub modelview: &'a Mat,
    pub projection: &'a Mat,
    /// x, y, width and height.
    pub viewport: [i32; 4],
    pub depth_range: [f32; 2],
    pub lighting: bool,
    pub normalize: bool,
    /// Whether `GL_COLOR_MATERIAL` is on, and the material property it tracks.
    pub color_material: bool,
    pub color_material_mode: u32,
    /// The lights, positions already in eye space.
    pub lights: &'a [Light],
    pub model_ambient: [f32; 4],
    pub material: &'a Material,
    /// Depth, blend, scissor, culling, shading, texture environment and the clear values.
    pub raster: &'a RasterState,
    /// `GL_TEXTURE_2D`, the bound texture's name, and every texture object (name 0 is the default one).
    pub texture_2d: bool,
    pub bound: u32,
    pub textures: &'a [Texture],
}

/// A pixel transfer. Draw, copy and bitmap are not here: the front end has no `glDrawPixels`, `glCopyPixels` or `glBitmap`.
#[non_exhaustive]
pub enum PixelOp<'a> {
    /// `glReadPixels` of the colour buffer: `out` holds `h` rows padded to the pack alignment `align`.
    Read { x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, align: u32, out: &'a mut [u8] },
}

/// A geometry back end. The front end owns it as a trait object, which keeps [`crate::Gl`]'s type the one every head
/// shares; a call per vertex is an indirect call, which only a context with a back end attached pays.
pub trait Geometry {
    /// Whether the back end can draw with this state; false sends the frame to the CPU path, or, in the middle of a board
    /// frame, drops the primitive with `GL_INVALID_OPERATION`.
    fn can(&self, st: &GeomState) -> bool;
    /// The groups in `dirty` ([`dirty`]) changed since the last call; called before the first primitive or clear after a change.
    fn state(&mut self, dirty: u32, st: &GeomState);
    /// A primitive's vertices follow, until `end`.
    fn begin(&mut self, mode: u32);
    fn vertex(&mut self, v: &GeomVertex);
    fn end(&mut self);
    /// `glClear` on the buffers `mask` names; the scissor is in the state.
    fn clear(&mut self, mask: u32);
    /// A pixel transfer; false when the back end cannot do it, which raises `GL_INVALID_OPERATION`.
    fn pixels(&mut self, op: PixelOp) -> bool;
    /// This context takes the board on window `hdc`, with no board state saved for it: `st` is the whole state.
    fn make_current(&mut self, _hdc: *mut c_void, _st: &GeomState) {}
    /// `glFlush` and `glFinish` ended a board frame; `finish` waits until the board is done.
    fn flush(&mut self);
    fn finish(&mut self);
    /// Whether the board takes the entry point `name` (`glVertex3f`): `DrvSetContext` points every other slot of the dispatch table at a stub
    /// that raises `GL_INVALID_OPERATION` while this context is current. The default takes every one.
    fn allows(&self, _name: &str) -> bool {
        true
    }
    /// The context is being deleted (`DrvDeleteContext`): give back what the board holds for it. Called once, before the back end is dropped.
    fn delete(&mut self) {}
}

/// Whether the CPU vertex pipeline and rasteriser keep running beside an attached back end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CpuPath {
    /// Frames the back end can draw skip the CPU path; the CPU draws the ones it cannot.
    Skip,
    /// The back end only listens: the CPU path draws every frame, and the back end hears the same calls.
    Also,
}

/// Who drew the latest frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Frame {
    Idle,
    Board,
    Cpu,
}

/// Where the primitive or clear in hand goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Route {
    Cpu,
    Board,
    /// Both: the back end is a tap.
    Both,
    /// Refused by the back end in the middle of a board frame.
    Drop,
}

impl Route {
    pub(crate) fn board(self) -> bool {
        matches!(self, Route::Board | Route::Both)
    }

    pub(crate) fn cpu(self) -> bool {
        matches!(self, Route::Cpu | Route::Both)
    }
}

/// What a context keeps for its back end.
pub(crate) struct GeomLink {
    pub be: Option<Box<dyn Geometry>>,
    pub cpu: CpuPath,
    pub frame: Frame,
    /// A flush ended the frame: the next primitive or clear decides who draws the next.
    pub fresh: bool,
    /// Where the primitive between `begin` and `end` goes.
    pub route: Route,
    /// The state groups changed since the back end last heard of them.
    pub dirty: u32,
    /// The back end's last answer to `can`, valid while `dirty` is 0.
    pub can: bool,
    /// Primitives and clears refused in the middle of a board frame.
    pub refused: u32,
}

impl Drop for GeomLink {
    fn drop(&mut self) {
        if let Some(b) = self.be.as_mut() {
            b.delete();
        }
    }
}

impl GeomLink {
    pub(crate) fn new() -> Self {
        GeomLink { be: None, cpu: CpuPath::Skip, frame: Frame::Idle, fresh: true, route: Route::Cpu, dirty: dirty::ALL, can: false, refused: 0 }
    }
}

impl<R: crate::raster::Raster> crate::gl::Gl<R> {
    /// Hands the application's calls to `be` from now on; with [`CpuPath::Skip`] the CPU vertex pipeline and rasteriser
    /// stay idle for the frames it draws. It hears of the whole state before its first primitive.
    pub fn attach_geometry(&mut self, be: Box<dyn Geometry>, cpu: CpuPath) {
        self.geom.be = Some(be);
        self.geom.cpu = cpu;
        self.geom.fresh = true;
        self.geom.dirty = dirty::ALL;
    }

    /// Takes the back end away, returning it; drawing goes back to the CPU path.
    pub fn detach_geometry(&mut self) -> Option<Box<dyn Geometry>> {
        self.geom.frame = Frame::Idle;
        self.geom.fresh = true;
        self.geom.be.take()
    }

    /// Whether a back end is attached.
    pub fn has_geometry(&self) -> bool {
        self.geom.be.is_some()
    }

    /// Whether the attached back end takes the entry point `name`; true with none attached.
    pub fn allows(&self, name: &str) -> bool {
        self.geom.be.as_ref().is_none_or(|b| b.allows(name))
    }

    /// Whether the latest frame was drawn by the back end.
    pub fn on_board(&self) -> bool {
        self.geom.frame == Frame::Board
    }

    /// Primitives and clears the back end refused in the middle of a board frame.
    pub fn geometry_refused(&self) -> u32 {
        self.geom.refused
    }

    /// A state change only the back end cares about.
    pub(crate) fn gmark(&mut self, groups: u32) {
        self.geom.dirty |= groups;
    }

    /// A change to a group of [`crate::raster::dirty`]: the CPU back end and the geometry back end both hear of it.
    pub(crate) fn mark(&mut self, groups: u32) {
        self.dirty |= groups;
        self.geom.dirty |= groups;
    }

    fn view(&self) -> GeomState<'_> {
        GeomState {
            size: (self.w, self.h),
            modelview: &self.mv,
            projection: &self.proj,
            viewport: self.viewport,
            depth_range: self.depth_range,
            lighting: self.lighting,
            normalize: self.normalize,
            color_material: self.color_material,
            color_material_mode: self.cm_face_mode,
            lights: &self.lights,
            model_ambient: self.model_ambient,
            material: &self.mat,
            raster: &self.rs,
            texture_2d: self.tex2d,
            bound: self.bound,
            textures: &self.textures,
        }
    }

    /// Runs `f` on the back end with a view of the state; the back end is out of `self` meanwhile so that the view can
    /// borrow the rest.
    fn with_be<T>(&mut self, f: impl FnOnce(&mut dyn Geometry, &GeomState) -> T) -> Option<T> {
        let mut be = self.geom.be.take()?;
        let r = f(&mut *be, &self.view());
        self.geom.be = Some(be);
        Some(r)
    }

    /// Where the next primitive or clear goes. The first of a frame decides who draws the frame; later ones are refused if
    /// the state changed to something the back end cannot draw.
    pub(crate) fn route_next(&mut self) -> Route {
        if self.geom.be.is_none() {
            return Route::Cpu;
        }
        if self.geom.cpu == CpuPath::Also {
            self.geom.fresh = false;
            return Route::Both;
        }
        if self.geom.fresh || (self.geom.frame == Frame::Board && self.geom.dirty != 0) {
            self.geom.can = self.with_be(|b, st| b.can(st)).unwrap_or(false);
            if self.geom.fresh {
                self.geom.frame = if self.geom.can { Frame::Board } else { Frame::Cpu };
                self.geom.fresh = false;
            }
        }
        match (self.geom.frame, self.geom.can) {
            (Frame::Board, true) => Route::Board,
            (Frame::Board, false) => {
                self.geom.refused += 1;
                self.err(crate::consts::INVALID_OPERATION);
                Route::Drop
            }
            _ => Route::Cpu,
        }
    }

    /// Tells the back end the state groups changed since it last heard.
    pub(crate) fn geom_sync(&mut self) {
        if self.geom.dirty != 0 {
            let d = self.geom.dirty;
            self.with_be(|b, st| b.state(d, st));
            self.geom.dirty = 0;
        }
    }

    pub(crate) fn geom_vertex(&mut self, pos: [f32; 4]) {
        let v = GeomVertex { pos, color: self.cur_color, normal: self.cur_normal, tex: self.cur_tc };
        if let Some(b) = self.geom.be.as_mut() {
            b.vertex(&v);
        }
    }

    pub(crate) fn geom_begin(&mut self, mode: u32) {
        self.geom_sync();
        if let Some(b) = self.geom.be.as_mut() {
            b.begin(mode);
        }
    }

    pub(crate) fn geom_end(&mut self) {
        if let Some(b) = self.geom.be.as_mut() {
            b.end();
        }
    }

    pub(crate) fn geom_clear(&mut self, mask: u32) {
        self.geom_sync();
        if let Some(b) = self.geom.be.as_mut() {
            b.clear(mask);
        }
    }

    /// Whether a read goes to the back end: it drew the latest frame, so the CPU buffers hold nothing of it.
    pub(crate) fn reads_from_board(&self) -> bool {
        self.geom.be.is_some() && self.geom.frame == Frame::Board
    }

    pub(crate) fn geom_pixels(&mut self, op: PixelOp) -> bool {
        self.geom_sync();
        self.geom.be.as_mut().map(|b| b.pixels(op)).unwrap_or(false)
    }

    /// `glFlush` (or `glFinish` with `wait`) ends the frame. Returns whether the back end drew it, in which case it has been
    /// told and there is no CPU frame to send. A tap hears of every flush and never owns a frame.
    pub fn end_frame(&mut self, wait: bool) -> bool {
        let Some(b) = self.geom.be.as_mut() else { return false };
        let board = self.geom.frame == Frame::Board && !self.geom.fresh;
        if board || self.geom.cpu == CpuPath::Also {
            if wait {
                b.finish();
            } else {
                b.flush();
            }
        }
        self.geom.fresh = true;
        board
    }

    /// This context takes the board on window `hdc` (`DrvSetContext`): the back end gets the whole state.
    pub fn make_current(&mut self, hdc: *mut c_void) {
        if self.with_be(|b, st| b.make_current(hdc, st)).is_some() {
            self.geom.dirty = 0;
        }
    }
}
