//! SGI's console stdio: the printf family and its formatter, character output and line input.

pub mod format;
pub use format::*;

#[cfg(target_arch = "mips")]
mod console;
#[cfg(target_arch = "mips")]
pub use console::*;
