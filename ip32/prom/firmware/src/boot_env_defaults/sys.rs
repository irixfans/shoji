//! What the boot-variable check asks of the rest of the firmware, so host tests can stand in for it.

pub use crate::config_tree_core::ext::{printf0, r16, r32, sprintf3, static_addr, strcpy, with_stack_words};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

#[cfg(target_arch = "mips")]
mod target {
    /// The value of an environment variable, 0 when it is unset.
    pub fn getenv(name: &'static [u8]) -> u32 {
        crate::config_tree_core::ext::getenv(name)
    }

    /// The hardware inventory's path builder: the path of a node, in the buffer it returns.
    pub fn hinv_path(node: u32) -> u32 {
        crate::hinv::hinv_fn_0456e4(node) as usize as u32
    }

    /// Set the variable to a copy of the string at `value`.
    pub fn set_env(name: &'static [u8], value: u32) {
        let table = crate::env_core::ENV_TABLE.as_ptr().cast();
        crate::string_table::strtab_set(name.as_ptr(), value as usize as *const u8, table);
    }

    pub fn open(path: u32, mode: u32, out: u32) -> u32 {
        crate::arcs_io::open(path, mode, out)
    }

    pub fn ioctl(fd: u32, request: u32, arg: u32) -> u32 {
        crate::arcs_io::device_ioctl(fd, request, arg)
    }

    pub fn close(fd: u32) -> u32 {
        crate::arcs_io::Close(fd)
    }
}
