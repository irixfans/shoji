//! OpenGL 1.1 for our NT 4.0 installable client drivers: the state machine, the vertex pipeline (transform, lighting,
//! clipping, viewport) and a CPU rasteriser drawing into a colour and a depth buffer. It knows nothing of any board or of
//! Windows: an ICD owns a [`Gl`], calls its methods from the dispatch table `opengl32` hands the application's calls to,
//! and ships the colour buffer to the screen however its head does. A [`Gl`] is generic over its [`Raster`] back end; a
//! head with a rasteriser of its own implements the trait and keeps the rest.
//!
//! Sources: the OpenGL 1.1 specification for every rule (coverage, lighting, texture environment, state defaults); the
//! software float helpers in `math` give the same bits on every host, so a scene hashes the same in a host test and in a guest.
//! Not implemented: display lists, evaluators, feedback and selection, the accumulation and stencil buffers, fog, clip
//! planes, polygon and line stipples, texture generation, bitmaps and `glDrawPixels`, mipmapped minification, spot lights,
//! polygon modes other than fill. Calling any of them is `GL_INVALID_OPERATION`.
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;
// the benchmark scenes, which tests include, name this crate from outside
#[cfg(test)]
extern crate self as gl_core;

pub mod consts;
pub mod geom;
mod gl;
#[cfg(any(feature = "nt", feature = "nt-ship"))]
pub mod icd;
pub mod math;
mod pipe;
pub mod raster;
pub mod span;
mod tex;

pub use geom::{CpuPath, GeomState, GeomVertex, Geometry, PixelOp};
pub use gl::{Gl, Light, Material, Stats};
pub use raster::{CpuRaster, Raster, RasterState, Win};
pub use tex::Texture;
pub use math::Mat;
pub mod scene;
pub mod slots;
#[cfg(test)]
mod geomtests;
#[cfg(test)]
mod tests;
