//! What the filesystem asks of the rest of the firmware, so host tests can stand in for it.

pub use crate::config_tree_core::ext::{
    call2, code_addr1, free, free_dma, malloc, malloc_aligned_dma, memmove, memset_zero, printf0, r32, strlen,
    strncpy, w32, w8, with_stack_words,
};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

#[cfg(target_arch = "mips")]
mod target {
    use crate::config_tree_core::ext::static_addr;

    /// Register the filesystem's entry routine under `name` for the component types in `mask`.
    pub fn register_name(routine: u32, name: &'static [u8], mask: u32) {
        crate::arcs_path_resolve::register_device_name(routine, static_addr(name), mask);
    }

    /// Whether the block is a tape directory (the network boot module's shared code).
    pub fn directory_check(block: u32) -> bool {
        crate::net_boot::net_boot_fn_02bcc0(block, 0, 0, 0) != 0
    }

    /// Look `name` up in the directory block and copy its 24 bytes of information to `info`.
    pub fn directory_find(name: u32, block: u32, info: u32) -> bool {
        crate::net_boot::net_boot_fn_02bd60(name, block, info, 0) != 0
    }
}
