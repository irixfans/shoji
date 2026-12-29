//! The segment header, the entry point, and the firmware copy loader.

use core::arch::{asm, global_asm};

use crate::hw::*;
use crate::logic::{Bus, TYPE_OFFSET, TYPE_PACKED, load_map, unpack};
use crate::regs::*;
use crate::{mem, memtest, mte};

const STUB_WORDS: u32 = 7;
const CLEAR_BYTES: u32 = 0x8000;

const CONFIG_K0_MASK: u32 = 7;
const CONFIG_K0_CACHED: u32 = 3;

unsafe extern "C" {
    fn cache_init();
    static copy_stub_start: u8;
}

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3

    # The segment header: a branch over it to the entry point.
    .section .text.header, "ax"
    .globl post1_start
    post1_start:
        b       post1_main
        nop
    .org 0x08
        .ascii  "SHDR"
        .byte   ({length} >> 24) & 0xff, ({length} >> 16) & 0xff, ({length} >> 8) & 0xff, {length} & 0xff
        .byte   5, 3, 1, 0
        .ascii  "post1"
    .org 0x34
        .ascii  "1.0"
    .org 0x3c
        .word   0

    # Copies doublewords from $a0 up to $a1 to $a2, from RAM.
    .section .text.copy_stub, "ax"
    .globl copy_stub_start
    copy_stub_start:
        ld      $7, 0($4)
        addiu   $4, $4, 8
        sd      $7, 0($6)
        bne     $4, $5, copy_stub_start
        addiu   $6, $6, 8
        jr      $31
        nop
    "#,
    length = const 0x4d44,
);

/// The bus the load-map copy runs on.
struct Mmio;

impl Bus for Mmio {
    fn r8(&mut self, a: u32) -> u8 {
        r8(a)
    }
    fn r32(&mut self, a: u32) -> u32 {
        r32(a)
    }
    fn w8(&mut self, a: u32, v: u8) {
        w8(a, v)
    }
    fn w32(&mut self, a: u32, v: u32) {
        w32(a, v)
    }
}

#[inline(always)]
fn current_sp() -> u32 {
    let sp: u32;
    unsafe { asm!(".set push", ".set noat", "move {}, $sp", ".set pop", out(reg) sp, options(nomem, nostack, preserves_flags)) }
    sp
}

/// Save the stack pointer as a doubleword at 0x1008 of the cache-resident area (in the layout a big-endian
/// CPU stores it), then move the stack to the uncached alias.
#[inline(always)]
unsafe fn save_sp_and_alias_stack() {
    if cfg!(target_endian = "little") {
        let v = i64::from(current_sp() as i32).to_be() as u64;
        unsafe {
            asm!(
                ".set push", ".set mips3", ".set noat",
                "dsll32 {t}, {h}, 0",
                "dsll32 {u}, {l}, 0",
                "dsrl32 {u}, {u}, 0",
                "or {t}, {t}, {u}",
                "sd {t}, 0x1008({base})",
                "or $sp, $sp, {base}",
                ".set pop",
                base = in(reg) KSEG1, h = in(reg) (v >> 32) as u32, l = in(reg) v as u32,
                t = out(reg) _, u = out(reg) _, options(nostack, preserves_flags)
            );
        }
    } else {
        unsafe {
            asm!(
                ".set push", ".set mips3", ".set noat",
                "sd $sp, 0x1008({base})",
                "or $sp, $sp, {base}",
                ".set pop",
                base = in(reg) KSEG1, options(nostack, preserves_flags)
            );
        }
    }
}

/// Copy the diagnostic to RAM with a stub that runs from RAM, as SGI's does.
fn copy_diag() {
    w64(CRIME_CONTROL, r64(CRIME_CONTROL) & !1);
    let stub = core::ptr::addr_of!(copy_stub_start) as u32;
    for i in 0..STUB_WORDS {
        w32(STUB_RAM + 4 * i, r32(stub + 4 * i));
    }
    let run: extern "C" fn(u32, u32, u32, u32) = unsafe { core::mem::transmute(STUB_RUN) };
    run(DIAG_FLASH, DIAG_FLASH_END, DIAG_RAM, 0);
}

/// Entered by the first-stage loader; returns 1 when it cannot start the
/// firmware, else jumps to it.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.main")]
pub extern "C" fn post1_main(reason: u32, firmware: u32, battery: i32) -> u32 {
    mem::size();
    mte::clear(CLEAR_ADDR, CLEAR_BYTES);
    memtest::test_and_save_stack();
    // Move the stack to DRAM's uncached alias before the cache init drops the cached copy.
    unsafe {
        save_sp_and_alias_stack();
        cache_init();
    }
    copy_diag();
    let run: extern "C" fn() -> u32 = unsafe { core::mem::transmute(DIAG_RAM) };
    run();
    if !saved_sp_intact() {
        return 1;
    }
    w64(MACE_ISA_MISC, r64(MACE_ISA_MISC) & !u64::from(ISA_MISC_LAMPS));
    let sp = current_sp();
    let page = sp.wrapping_add(4095) & !4095;
    let stack_lo = page.wrapping_sub(4096) & PHYS_MASK;
    let stack_hi = page & PHYS_MASK;
    let mut firmware = firmware;
    // only a little-endian image's load map comes compressed
    if cfg!(target_endian = "little") && r8(firmware + TYPE_OFFSET) == TYPE_PACKED {
        if !unpack(&mut Mmio, firmware, UNPACK_RAM) {
            return 1;
        }
        firmware = UNPACK_RAM;
    }
    let Some(entry) = load_map(&mut Mmio, firmware, stack_lo, stack_hi, || w64(CRIME_MC_CONTROL, 0)) else {
        return 1;
    };
    set_config((config() & !CONFIG_K0_MASK) | CONFIG_K0_CACHED);
    unsafe { cache_init() };
    unsafe {
        asm!(
            ".set noat",
            "jr {entry}",
            "nop",
            entry = in(reg) entry,
            in("$4") reason, in("$5") battery,
            options(noreturn)
        )
    }
}

/// The saved stack pointer must survive the diagnostic.
fn saved_sp_intact() -> bool {
    if cfg!(target_endian = "little") {
        let saved = r64(KSEG1 + 0x1008);
        let sp = i64::from(current_sp() as i32) as u64;
        return saved == sp ^ 0x2000_0000;
    }
    let bad: u32;
    unsafe {
        asm!(
            ".set push", ".set mips3", ".set noat",
            "ld {t}, 0x1008({base})",
            "lui {x}, 0x2000",
            "xor {x}, {x}, $sp",
            "xor {t}, {t}, {x}",
            "sltu {bad}, $0, {t}",
            ".set pop",
            base = in(reg) KSEG1, t = out(reg) _, x = out(reg) _, bad = lateout(reg) bad,
            options(nostack, preserves_flags)
        );
    }
    bad == 0
}

