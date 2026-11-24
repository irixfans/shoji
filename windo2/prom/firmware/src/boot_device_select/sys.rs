//! What the install device search asks of the rest of the firmware, so host tests can stand in for it.

pub use crate::config_tree_core::ext::{printf0, printf1, printf4, r32, r8, static_addr, strcat, with_stack_words};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

/// A console line with three arguments; the fourth is unused by every format here.
pub fn printf3(fmt: &'static [u8], a: u32, b: u32, c: u32) {
    printf4(fmt, a, b, c, 0);
}

#[cfg(target_arch = "mips")]
mod target {
    /// The hardware inventory's path builder: the path of a node in its buffer, 0 when empty.
    pub fn hinv_path(node: u32) -> u32 {
        crate::hinv::hinv_fn_0456e4(node) as usize as u32
    }

    pub fn getenv(name: &'static [u8]) -> u32 {
        crate::config_tree_core::ext::getenv(name)
    }

    /// Read one console line into the 128-byte buffer.
    pub fn read_line(buffer: u32) {
        crate::text_prompts_target::read_line_console(buffer as usize as *mut u8);
    }

    /// Copy the first blank-separated word of `line` to `word`; returns how many words the line has.
    pub fn split_words(line: u32, word: u32) -> u32 {
        crate::text_prompts::count_words(line as usize as *const u8, word as usize as *mut u8)
    }
}
