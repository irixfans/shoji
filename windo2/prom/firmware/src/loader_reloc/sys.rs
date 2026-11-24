//! What the loader asks of the rest of the firmware, so host tests can stand in for it.

pub use crate::config_tree_core::ext::{free_dma, malloc_aligned_dma, memset_zero, r16, r32, static_addr, strcmp, w16, w32};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

#[cfg(target_arch = "mips")]
mod target {
    /// The mirrored environment variable `VERBOSE`: print each size read.
    pub fn verbose() -> bool {
        *crate::env_core::ENV_VERBOSE.get() != 0
    }

    /// Print through the console; the arguments follow the format in o32 register order.
    pub fn printf(fmt: &'static [u8], args: &[u32]) {
        let f = fmt.as_ptr();
        unsafe {
            match *args {
                [] => crate::libc_stdio::printf_console(f),
                [a] => crate::libc_stdio::printf_console(f, a),
                _ => 0,
            };
        }
    }

    pub fn flush_all() {
        crate::cpu::flush_all();
    }

    pub fn seek(fd: u32, high: u32, low: u32) -> u32 {
        let mut position = [high, low];
        crate::arcs_io::seek(fd, position.as_mut_ptr() as usize as u32, 0)
    }

    /// `got` receives the count, which a failing read leaves alone when the descriptor is bad.
    pub fn read(fd: u32, buf: u32, count: u32, got: &mut u32) -> u32 {
        crate::arcs_io::read(fd, buf, count, got as *mut u32 as usize as u32)
    }
}
