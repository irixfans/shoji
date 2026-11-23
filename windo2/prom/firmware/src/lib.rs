//! The segment SGI calls `firmware`: the system firmware that post1 copies to
//! RAM at 0x81000000. It sets up the machine, builds the ARCS tables and runs
//! the System Maintenance Menu.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

pub mod assets;
pub mod regs;
pub mod rt;
#[cfg(test)]
pub mod vendor;

// Hardware access, start-up and the CPU.
#[cfg(target_arch = "mips")]
pub mod hw;
#[cfg(target_arch = "mips")]
pub mod cpu;
#[cfg(target_arch = "mips")]
pub mod start;
#[cfg(target_arch = "mips")]
pub mod traps;
#[cfg(target_arch = "mips")]
pub mod cpu_regs_access;
#[cfg(target_arch = "mips")]
pub mod trap_vectors;

// Memory, the parameter block, panics.
pub mod hw_primitives_regs;
pub mod hw_primitives;
pub mod memory_sizing_regs;
pub mod memory_sizing;
pub mod memory_descriptors;
pub mod mem_clear_mte_regs;
pub mod mem_clear_mte;
pub mod spb_vectors_regs;
pub mod spb_vectors;
pub mod assert_panic;
pub mod panic_libsc_misc;
pub mod crash_hooks;

// Environment, flash and the one-wire chip.
#[cfg(any(target_arch = "mips", test))]
pub mod flash_segment_find;
#[cfg(any(target_arch = "mips", test))]
pub mod ds2502_onewire;
#[cfg(any(target_arch = "mips", test))]
pub mod cpu_clock;
#[cfg(any(target_arch = "mips", test))]
pub mod rtc_init_poll;
#[cfg(any(target_arch = "mips", test))]
pub mod env_core;

// The C library.
pub mod print_lock;
pub mod libc_stdio;
pub mod libc_string_mem;
pub mod libc_strtol;
pub mod libc_setjmp;
pub mod libgcc_helpers;
pub mod string_table;
pub mod malloc_heap_regs;
pub mod malloc_heap;

// ARCS: the configuration tree, I/O and path names.
pub mod config_tree_core_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod config_tree_core;
#[cfg(any(target_arch = "mips", test))]
pub mod config_ip32;
#[cfg(any(target_arch = "mips", test))]
pub mod arcs_restart_block;
#[cfg(any(target_arch = "mips", test))]
pub mod arcs_entry_stubs;
#[cfg(any(target_arch = "mips", test))]
pub mod arcs_path_resolve;
#[cfg(any(target_arch = "mips", test))]
pub mod arcs_io;

// The console, the power-on message and the menu.
pub mod console_input_ring_regs;
pub mod console_input_ring;
pub mod console_serial_regs;
pub mod console_serial;
pub mod console_open;
pub mod console_raw_output;
pub mod power_on_message;
pub mod signals;
pub mod timeout_timer;
pub mod autoboot_check;
pub mod menu_loop;
pub mod gui_toolkit;

// The graphical console: the CRM display driver, the terminal on the framebuffer and the glue.
pub mod gfx_crm_driver_regs;
pub mod gfx_terminal_regs;
pub mod gfx_terminal;
pub mod gfx_crm_driver;
pub mod gfx_console_glue;

// The display: controller bring-up, drawing operations and the tile pool.
pub mod dma_tile_pool_regs;
pub mod dma_tile_pool;
pub mod gbe_display_regs;
pub mod gbe_display;

// The monitor and flat-panel i2c bus, and the video chips' set-up.
pub mod crime_i2c_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod crime_i2c;
pub mod video_i2c_config_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod video_i2c_config;

// The PS/2 keyboard and mouse.
pub mod keyboard_ps2_regs;
pub mod keyboard_ps2_layouts;
pub mod keyboard_ps2_decode;
#[cfg(target_arch = "mips")]
pub mod keyboard_ps2;

// Modules of later stages that the first slice calls by name.
#[cfg(target_arch = "mips")]
pub mod later;
#[cfg(target_arch = "mips")]
pub use later::{
    boot_start_system, date_time, flash_write, menu_actions, monitor_commands, password,
    power_off_reset,
};

/// Stop with the CPU spinning: for a path the firmware does not do yet.
#[cfg(target_arch = "mips")]
pub fn halt() -> ! {
    loop {}
}

/// Stop at a path the firmware has not rebuilt yet, naming it for a debugger.
#[cfg(target_arch = "mips")]
#[inline(never)]
pub fn unreached(what: &'static str) -> ! {
    // Left in memory so a debugger can read which path stopped.
    unsafe { core::ptr::write_volatile(&raw mut UNREACHED_NAME, what.as_ptr() as usize as u32) };
    halt()
}

/// The name of the path `unreached` stopped at, as the address of its text.
#[cfg(target_arch = "mips")]
#[unsafe(no_mangle)]
pub static mut UNREACHED_NAME: u32 = 0;
