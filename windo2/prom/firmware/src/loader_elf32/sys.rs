//! What the loader asks of the rest of the firmware, so host tests can stand in for it.

pub use crate::config_tree_core::ext::{
    free_dma, malloc_aligned_dma, memmove, memset_zero, r16, r32, r8, static_addr, strcmp, w32, w8,
};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

#[cfg(target_arch = "mips")]
mod target {
    use crate::arcs_io::E_FS_DRIVER;
    use crate::config_tree_core::ext::{r32, static_addr};

    /// Print through the console; the arguments follow the format in o32 register order.
    pub fn printf(fmt: &'static [u8], args: &[u32]) {
        let f = fmt.as_ptr();
        unsafe {
            match *args {
                [] => crate::libc_stdio::printf_console(f),
                [a] => crate::libc_stdio::printf_console(f, a),
                [a, b] => crate::libc_stdio::printf_console(f, a, b),
                [a, b, c] => crate::libc_stdio::printf_console(f, a, b, c),
                [a, b, c, d] => crate::libc_stdio::printf_console(f, a, b, c, d),
                [a, b, c, d, e] => crate::libc_stdio::printf_console(f, a, b, c, d, e),
                [a, b, c, d, e, g] => crate::libc_stdio::printf_console(f, a, b, c, d, e, g),
                [a, b, c, d, e, g, h] => crate::libc_stdio::printf_console(f, a, b, c, d, e, g, h),
                [a, b, c, d, e, g, h, i] => crate::libc_stdio::printf_console(f, a, b, c, d, e, g, h, i),
                _ => 0,
            };
        }
    }

    pub fn putchar(c: u32) {
        crate::libc_stdio::putchar_console(c);
    }

    /// The loader's error line: the file name, then the message with its two arguments.
    pub fn report(path: u32, fmt: &'static [u8], a: u32, b: u32) {
        crate::arcs_loader::arcs_loader_fn_015e2c(path, static_addr(fmt), a, b);
    }

    /// Tell the boot loader which range of memory now holds a program: 0 or an error code.
    pub fn list_init(low: u32, high: u32) -> u32 {
        crate::arcs_loader::arcs_loader_fn_014de0(low, high, 0, 0)
    }

    pub fn flush_all() {
        crate::cpu::flush_all();
    }

    /// Set `kernname` to the name of the file being loaded.
    pub fn set_kernname(path: u32) {
        crate::env_core::setenv_normal(super::super::NAME_KERNNAME.as_ptr(), path as *const u8);
    }

    /// The filesystem driver of an open file, or none when the number is not open.
    pub fn fs_driver(fd: u32) -> Option<u32> {
        match crate::arcs_io::get_file_entry(fd) {
            0 => None,
            entry => Some(r32(entry + E_FS_DRIVER)),
        }
    }

    /// The driver a file read over the network has: it cannot seek backwards.
    pub fn tftp_driver() -> u32 {
        crate::net_boot::net_boot_fn_029cd8 as *const () as usize as u32
    }

    pub fn open(path: u32, mode: u32) -> (u32, u32) {
        let mut fd = 0;
        let rc = crate::arcs_io::open(path, mode, &mut fd as *mut u32 as usize as u32);
        (rc, fd)
    }

    pub fn close(fd: u32) {
        crate::arcs_io::Close(fd);
    }

    pub fn seek(fd: u32, high: u32, low: u32) -> u32 {
        let mut position = [high, low];
        crate::arcs_io::seek(fd, position.as_mut_ptr() as usize as u32, 0)
    }

    /// `got` receives the count, which a failing read leaves alone when the descriptor is bad.
    pub fn read(fd: u32, buf: u32, count: u32, got: &mut u32) -> u32 {
        crate::arcs_io::read(fd, buf, count, got as *mut u32 as usize as u32)
    }

    /// The memory descriptor of the largest free area, or 0.
    pub fn top_free_descriptor() -> u32 {
        crate::hinv::hinv_fn_03f830(0, 0, 0, 0)
    }

    /// Whether a free memory area starts at or below `addr` and is at least `len` long.
    pub fn fits_free(addr: u32, len: u32) -> bool {
        crate::hinv::hinv_fn_03f8b4(addr, len, 0, 0) != 0
    }

    /// Nonzero when no memory descriptor holds the range or the one that does is not free.
    pub fn overlaps_loaded(addr: u32, len: u32) -> u32 {
        crate::monitor_commands::monitor_command_helper_39980(addr, len, 0, 0)
    }
}
