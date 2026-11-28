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
pub mod be;
#[cfg(target_arch = "mips")]
pub mod hw;
#[cfg(target_arch = "mips")]
pub mod cpu;
#[cfg(target_arch = "mips")]
pub mod start;
#[cfg(target_arch = "mips")]
pub mod traps;
#[cfg(target_arch = "mips")]
pub mod exception_vectors;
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
pub mod fw_version_segment;
#[cfg(any(target_arch = "mips", test))]
pub mod ds2502_onewire;
#[cfg(any(target_arch = "mips", test))]
pub mod cpu_clock;
#[cfg(any(target_arch = "mips", test))]
pub mod rtc_init_poll;
#[cfg(any(target_arch = "mips", test))]
pub mod env_core;
#[cfg(any(target_arch = "mips", test))]
pub mod env_commands;

// The C library.
pub mod print_lock;
pub mod libc_stdio;
pub mod libc_string_mem;
pub mod libc_strtol;
pub mod libc_endian_cksum;
pub mod libc_errno_strings;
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
pub mod ip32_alt_copy_regs;
#[cfg(target_arch = "mips")]
pub mod ip32_alt_copy;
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

// The boot-art badge, behind a build option (its drawing is also host-tested).
#[cfg(any(feature = "boot-art", test))]
pub mod boot_art_data;
#[cfg(any(feature = "boot-art", test))]
pub mod boot_art;

// The NT ARC layer's hand-over, behind a build option.
#[cfg(all(feature = "nt-arc", target_arch = "mips"))]
pub mod nt_arc;

// Modules of later stages that rebuilt code calls by name. Each is replaced by its own file as it is rebuilt.
#[cfg(target_arch = "mips")]
pub mod later;
pub mod monitor_commands_regs;
pub mod monitor_commands;

pub mod password_scramble;
pub mod password_regs;
#[cfg(target_arch = "mips")]
pub mod password;

pub mod power_off_reset_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod power_off_reset;
#[cfg(all(test, not(target_arch = "mips")))]
mod power_off_reset_tests;

pub mod audio_chime_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod audio_chime;

pub mod mace_ec_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod mace_ec;

pub mod pci_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod pci;
#[cfg(all(test, not(target_arch = "mips")))]
mod pci_world_tests;

// The Adaptec AIC-7880 SCSI driver.
pub mod scsi_adaptec_regs;
pub mod scsi_adaptec_text;
#[cfg(target_arch = "mips")]
pub mod scsi_adaptec_ext;
#[cfg(target_arch = "mips")]
pub mod scsi_adaptec;
#[cfg(target_arch = "mips")]
pub mod scsi_adaptec_phases;
#[cfg(target_arch = "mips")]
pub mod scsi_adaptec_negotiate;

pub mod scsi_tape_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod scsi_tape;

// Rebuilt modules, one section per group so that groups merge without conflicts.

// -- group: cpu-families --
#[cfg(any(target_arch = "mips", test))]
pub mod cache_select;
#[cfg(any(target_arch = "mips", test))]
pub mod cache_config_decode;
#[cfg(any(target_arch = "mips", test))]
pub mod cache_r5000;
#[cfg(any(target_arch = "mips", test))]
pub mod cache_r46xx;
#[cfg(any(target_arch = "mips", test))]
pub mod cache_r4x00;
#[cfg(any(target_arch = "mips", test))]
pub mod cache_rm7000;
#[cfg(target_arch = "mips")]
pub mod cache_op_stubs;

// -- group: monitor-core --

// -- group: monitor-memory-env --
pub mod date_time_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod date_time;
#[cfg(test)]
pub mod date_time_tests;

// -- group: hinv --
pub mod hinv;

pub mod memory_commands_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod memory_commands;

// -- group: monitor-security --
#[cfg(any(target_arch = "mips", test))]
pub mod flash_write;

// -- group: boot-menu --
pub mod menu_actions_regs;
pub mod menu_actions_choices;
#[cfg(target_arch = "mips")]
pub mod menu_actions;
pub mod boot_device_select_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod boot_device_select;
pub mod boot_env_defaults_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod boot_env_defaults;
pub mod text_prompts_regs;
pub mod text_prompts;
pub mod text_prompts_panes;
#[cfg(test)]
mod text_prompts_calls_tests;
#[cfg(target_arch = "mips")]
pub mod text_prompts_target;
pub mod boot_start_system_regs;
pub mod boot_start_system_parse;
#[cfg(test)]
pub mod boot_start_system_tests;
#[cfg(target_arch = "mips")]
pub mod boot_start_system;

// -- group: boot-loaders --
pub mod arcs_loader_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod loader_ext;
#[cfg(any(target_arch = "mips", test))]
pub mod arcs_loader;
#[cfg(all(test, not(target_arch = "mips")))]
mod arcs_loader_tests;
pub mod loader_reloc_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod loader_reloc;
pub mod fs_dvh_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod fs_dvh;
pub mod fs_tpd_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod fs_tpd;

// -- group: elf-loaders --
#[cfg(any(target_arch = "mips", test))]
pub mod exception_report;
pub mod loader_elf32_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod loader_elf32;
// -- group: net-stack --
pub mod net_stack_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod net_sys;
#[cfg(any(target_arch = "mips", test))]
pub mod net_stack;
#[cfg(test)]
mod net_model_tests;
#[cfg(test)]
mod net_stack_tests;
pub mod net_boot_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod net_boot;
#[cfg(test)]
mod net_boot_tests;


pub mod loader_elf64_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod loader_elf64;


// -- group: halt-restart --
pub mod halt_restart_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod halt_restart;

// -- group: scsi --
pub mod scsi_command_layer_regs;
#[cfg(any(target_arch = "mips", test))]
pub mod scsi_ext;
#[cfg(any(target_arch = "mips", test))]
pub mod scsi_glue;
#[cfg(any(target_arch = "mips", test))]
pub mod disk_dksc;
#[cfg(any(target_arch = "mips", test))]
pub mod scsi_command_layer;
#[cfg(test)]
mod scsi_stock_tests;

// -- group: later-devices --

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
