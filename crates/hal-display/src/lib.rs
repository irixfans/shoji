//! The blue NT text screen: a console over a `Head` backend per display board. The chip crates
//! implement `Head` for hardware that draws through commands; `linear::Linear` serves every
//! board whose pixels the CPU can store.
#![no_std]

#[cfg(any(test, feature = "fixture"))]
extern crate std;

pub mod console;
pub mod font;
pub mod head;
pub mod linear;
pub mod lock;
pub mod loader;
pub mod node;
pub mod takeback;

pub use console::Console;
pub use head::{Fault, Head, Rgb, BLUE, WHITE};
