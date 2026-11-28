//! What the filesystem asks of the rest of the firmware, so host tests can stand in for it.

pub use crate::config_tree_core::ext::{
    call2, code_addr1, free, malloc, memmove, memset_zero, printf0, printf1, printf4, r32, r8, static_addr, strcmp,
    strcpy, strlen, strncmp, strncpy, w32, w8, with_stack_words,
};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

#[cfg(target_arch = "mips")]
mod target {
    use crate::config_tree_core::ext::addr_of_static;

    /// Where the console prints debugging lines: the DEBUG variable.
    pub fn debug_level() -> u32 {
        *crate::env_core::ENV_DEBUG.get()
    }

    pub fn probe_header() -> u32 {
        addr_of_static(&super::super::PROBE_HEADER)
    }

    pub fn open_header() -> u32 {
        addr_of_static(&super::super::OPEN_HEADER)
    }

    /// Swap `n` 32-bit words at `at` in place.
    pub fn swap_words(at: u32, n: u32) {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040f94(at as *mut u32, n);
    }

    /// Swap `n` 16-bit halfwords at `at` in place.
    pub fn swap_halfwords(at: u32, n: u32) {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040fdc(at as *mut u16, n);
    }
}
