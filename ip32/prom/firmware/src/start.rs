//! The segment header, the entry point and the main sequence.

use core::arch::global_asm;

use crate::hw::*;
use crate::regs::*;
use crate::rt::Global;
use crate::{arcs_io, arcs_loader, arcs_path_resolve, arcs_restart_block, autoboot_check, boot_env_defaults, config_tree_core, date_time,
    console_input_ring, console_open, cpu, dma_tile_pool, env_core, gbe_display, halt_restart, libc_stdio,
    libc_strtol, malloc_heap, mem_clear_mte, memory_descriptors, memory_sizing, menu_loop, net_stack,
    power_on_message, print_lock, rtc_init_poll, signals, spb_vectors, timeout_timer, trap_vectors, traps,
    video_i2c_config};

/// Why the first stage started the firmware: 0 is a cold start.
const REASON_COLD: u32 = 0;
const REASON_RESTART: u32 = 1;

/// Non-zero from the entry code on (SGI's entry sets it before anything else runs).
pub static RUNNING: Global<u32> = Global::new(1);
/// 1 at the first entry; the descriptor and device set-up read it.
pub static FIRST_START: Global<u32> = Global::new(0);
/// Set once the ISA chips are set up.
pub static ISA_READY: Global<u32> = Global::new(0);
/// The top of the memory the firmware's pools may use.
pub static HEAP_TOP: Global<u32> = Global::new(0);

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3

    # The segment header: a branch over it, then the first load-map record.
    .section .text.header, "ax"
    .globl fw_start
    fw_start:
        b       fw_entry
        nop
    .org 0x08
        .ascii  "SHDR"
        .byte   ({length} >> 24) & 0xff, ({length} >> 16) & 0xff, ({length} >> 8) & 0xff, {length} & 0xff
        .byte   8, 4, 3, 0
        .ascii  "firmware"
    .org 0x34
        .ascii  "4.18"
    .org 0x3c
        .word   0
        .byte   0x81, 0x00, 0x00, 0x00
        .byte   ({text_len} >> 24) & 0xff, ({text_len} >> 16) & 0xff, ({text_len} >> 8) & 0xff, {text_len} & 0xff

    # Zero the RAM the firmware owns through its uncached alias, set the
    # stack and run the main sequence for ever. Nothing here may use the
    # stack: the range it zeroes includes it.
    .section .text.entry, "ax"
    .globl fw_entry
    fw_entry:
        move    $16, $4
        move    $17, $5
        lui     $8, %hi({zero_start})
        addiu   $8, $8, %lo({zero_start})
        lui     $9, %hi({zero_end})
        addiu   $9, $9, %lo({zero_end})
    1:  sw      $0, 0($8)
        sw      $0, 4($8)
        sw      $0, 8($8)
        sw      $0, 12($8)
        sw      $0, 16($8)
        sw      $0, 20($8)
        sw      $0, 24($8)
        sw      $0, 28($8)
        addiu   $8, $8, 32
        bne     $8, $9, 1b
        nop
        lui     $29, %hi({stack_top})
        addiu   $29, $29, %lo({stack_top})
        jal     fw_prepare
        nop
    2:  move    $4, $16
        jal     fw_main
        move    $5, $17
        b       2b
        nop
    "#,
    length = const 0x5fffc,
    text_len = const 0x48e70,
    zero_start = const ZERO_START,
    zero_end = const ZERO_END,
    stack_top = const STACK_TOP,
);

#[unsafe(no_mangle)]
extern "C" fn fw_prepare() {
    *FIRST_START.get() = 1;
    *HEAP_TOP.get() = HEAP_END;
    *ISA_READY.get() = 0;
}

/// Read CRIME's control and bank registers and the ISA ring's miscellaneous
/// register, so earlier writes have reached the chips.
pub fn sync_bus() {
    r64(CRIME_CONTROL);
    r64(CRIME_MC_CONTROL);
    r64(MACE_ISA_MISC);
}

/// Set the lamps, then clear those named in `clear`: the lamps in `mask` go on.
pub fn lamps(clear: u32) {
    let v = r64(MACE_ISA_MISC);
    w64(MACE_ISA_MISC, (v | u64::from(ISA_MISC_LAMPS)) & !u64::from(clear & ISA_MISC_LAMPS));
}

fn isa_reg(n: u32) -> u32 {
    ISA_WINDOW + n * ISA_REG_STRIDE
}

/// Take the ISA chips out of reset the way SGI's start-up does: three
/// read-modify-writes of two bytes, then a bus sync between.
fn isa_setup() {
    let a = isa_reg(ISA_REG_A);
    w8(a, (r8(a) & 0xbf | 0x20) | 0x10);
    sync_bus();
    w8(isa_reg(ISA_REG_C), r8(isa_reg(ISA_REG_C)) & 0xfd);
    w8(isa_reg(ISA_REG_C), r8(isa_reg(ISA_REG_C)) | 0x81);
    w8(isa_reg(ISA_REG_B), r8(isa_reg(ISA_REG_B)) & 0xfc);
    w8(a, r8(a) & 0xef);
    sync_bus();
    *ISA_READY.get() = 1;
}

/// Replace five firmware-vector entries with the first stage's flash routines.
fn patch_arcs_halt_vectors() {
    let vector = r32(SPB_FIRMWARE_VECTOR);
    w32(vector + FWV_ENTER_INTERACTIVE, FLASH_ROUTINE_2);
    w32(vector + FWV_HALT, FLASH_ROUTINE_3);
    w32(vector + FWV_POWER_DOWN, FLASH_ROUTINE_4);
    w32(vector + FWV_RESTART, FLASH_ROUTINE_5);
    w32(vector + FWV_REBOOT, FLASH_ROUTINE_6);
}

/// Everything the firmware sets up before it runs for the first time: the
/// pools and tables, the configuration tree, the memory map, the console.
fn init_firmware_services() {
    trap_vectors::init_exception_tables();
    malloc_heap::heap_init();
    console_input_ring::console_ring_global_init();
    spb_vectors::copy_arcs_vector_tables();
    rtc_init_poll::noop_init_hook();
    print_lock::scsi_layer_init_stub(0);
    config_tree_core::build_config_tree();
    libc_stdio::libsc_init_cpu_state();
    unsafe {
        libc_strtol::strtoul_base(env_core::getenv(b"DEBUG\0".as_ptr()), env_core::ENV_DEBUG.as_ptr());
        libc_strtol::strtoul_base(env_core::getenv(b"VERBOSE\0".as_ptr()), env_core::ENV_VERBOSE.as_ptr());
        *env_core::ENV_UDPCKSUM.get() = 1;
        libc_strtol::strtoul_base(env_core::getenv(b"_udpcksum\0".as_ptr()), env_core::ENV_UDPCKSUM.as_ptr());
    }
    memory_descriptors::init_memory_descriptors();
    arcs_loader::loader_list_init();
    timeout_timer::timeout_clear();
    arcs_restart_block::build_restart_block();
    arcs_io::clear_file_table();
    console_open::start_all_drivers();
    arcs_path_resolve::init_filesystem_drivers();
    net_stack::mbuf_init();
    net_stack::net_clear_state();
    boot_env_defaults::check_boot_variables();
    arcs_io::init_system_id();
    console_open::open_console();
    signals::signals_init();
    // SGI's set-up ends by reading the clock and dropping the result.
    date_time::time_to_seconds();
}

/// The init chain: the tile pool and the display, the services, then the memory map and the power-on message.
fn init_chain(reason: u32) {
    dma_tile_pool::dma_tile_pool_init();
    gbe_display::display_init(reason);
    init_firmware_services();
    video_i2c_config::apply_av_timing();
    let size = memory_sizing::memory_size_bytes();
    mem_clear_mte::clear_memory_mte(CLEAR_START, size.wrapping_sub(CLEAR_RESERVE));
    memory_sizing::create_firmware_descriptors();
    power_on_message::print_poweron_message_by_console();
}

/// Jump-table dispatch on the start reason, falling through the stages: reasons 0 and 1 run the
/// audio set-up, the autoboot check and the menu, 7 skips the audio, 2 runs the menu alone. Reasons
/// 3 to 6 run the halt and restart handlers.
fn dispatch_start_reason(reason: u32) {
    match reason {
        0 | 1 | 7 | 2 => {
            if reason <= 1 {
                crate::audio_chime::av_volume_init(0);
            }
            if reason != 2 {
                #[cfg(feature = "os-type")]
                crate::os_type::early_check();
                autoboot_check::autoboot_check();
            }
            menu_loop::maintenance_menu_loop();
        }
        3..=6 => halt_restart::dispatch_halt_reason(reason),
        _ => crate::unreached("dispatch_start_reason"),
    }
}

/// The main sequence. Entered with the start reason and the battery counter.
#[unsafe(no_mangle)]
extern "C" fn fw_main(reason: u32, flag: u32) {
    set_leds_off();
    cpu::init();
    cpu::flush_all();
    traps::install();
    set_status(status() & !STATUS_BEV);
    isa_setup();
    env_core::env_init();
    let restarting = reason == REASON_COLD || (reason == REASON_RESTART && flag != 1);
    if restarting {
        set_leds_off();
    }
    init_chain(reason);
    if restarting {
        set_leds_off();
    }
    patch_arcs_halt_vectors();
    power_on_message::redraw_poweron_window();
    dispatch_start_reason(reason);
    crate::unreached("main returned");
}

fn set_leds_off() {
    lamps(ISA_MISC_LAMPS);
}
