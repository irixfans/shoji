//! Work package i: flash 0x3e7cc to 0x41efc. Bridge slot probing and IOC3 set-up for the base I/O
//! board, the console-device test, the NIC part-number checks and the option-string parser.

#![allow(dead_code)]

use core::mem::MaybeUninit;

use crate::hw::{rd32, wr32, wr64};

/// SGI's string references are one small offset from this address; keeping the base in a register
/// does the same.
const STR_BASE: u64 = 0x6dfe8;
const PATH_BASE: u64 = 0x65fe8;

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

// Messages in flash, by flash offset.
const STR_FAILED: u64 = 0x71ee8;
const STR_NOT_IOC3: u64 = 0x71f00;
const STR_NOT_IOC3_TAG: u64 = 0x71f40;
const STR_FORCING_INIT: u64 = 0x71f58;
const STR_NO_IOC3_BASE_TAG: u64 = 0x71ef0;
const STR_NO_IOC3_BASE: u64 = 0x702a8;
const STR_PCIBUS_SANITY: u64 = 0x70f18;
const STR_SERIAL_PIO: u64 = 0x70f50;
const STR_BRIDGE_TIMEOUT: u64 = 0x70fb8;
const STR_PART_1657: u64 = 0x70ed0;
const STR_PART_1664: u64 = 0x70ee0;
const STR_CONSOLE_MODULE: u64 = 0x72dd0;
const STR_CONSOLE_SLOT: u64 = 0x72e08;
const STR_CONSOLE_MOTHERBOARD: u64 = 0x72e38;
const STR_NOT_CONSOLE: u64 = 0x72e68;
const STR_NVRAM_INVALID: u64 = 0x72e90;
/// Flash offset of SGI's table the NIC reader walks.
const NIC_TABLE: u64 = 0x5bc8;
// The option-string parser's keys and its table of part-number prefixes (16 bytes apart).
const OPT_NAME: u64 = 0x70fd8;
const OPT_PART: u64 = 0x70fe0;
const OPT_WORDS: u64 = 0x70fe8;
const OPT_FMT_NO_NIC_PART: u64 = 0x71118;
const OPT_FMT_FOUND_NIC: u64 = 0x71148;
const OPT_NONIC_BASEIO: u64 = 0x71170;
const OPT_FMT_NO_NICS: u64 = 0x71180;
// Path names the console test looks up.
const PATH_BASEIO_A: u64 = 0x672f0;
const PATH_BASEIO_B: u64 = 0x66160;
const PATH_BASEIO_C: u64 = 0x66170;
const PATH_BASEIO_OUT: u64 = 0x66510;

// Bridge-family widget registers, low halves of 64-bit registers: widget ID word, device register
// of device 0 (the others follow 8 bytes apart), interrupt status (Bridge) and interrupt view
// (XBridge); bit 0x800 of the last two flags a bus timeout.
const BRIDGE_WIDGET_ID: u64 = 0x4;
const BRIDGE_DEVICE: u64 = 0x204;
const BRIDGE_INT_STATUS: u64 = 0x104;
const BRIDGE_INT_VIEW: u64 = 0x174;
/// Widget part numbers (bits 27:12 of the widget ID word).
const PART_XBRIDGE: u64 = 0xd002;
const PART_PIC_A: u64 = 0xd102;
const PART_PIC_B: u64 = 0xd112;
/// Manufacturer field (bits 11:1) of the widget ID word of an XBridge or PIC (a Bridge has 54).
const MFG_XBRIDGE_PIC: u64 = 36;
/// PCI configuration space of device `n` is at `0x20000 + n * 0x1000`.
const CFG_BASE: u64 = 0x20000;
const CFG_COMMAND: u64 = 0x4;
const CFG_REG_0C: u64 = 0xc;
const CFG_BAR0: u64 = 0x10;
const CFG_BAR1: u64 = 0x14;
const CFG_ROM: u64 = 0x30;
/// PCI ID words (device in the high half, vendor in the low): the IOC3, a QLogic 1020 SCSI chip and
/// a 3Dlabs device.
const PCI_ID_IOC3: u64 = 0x0003_10a9;
const PCI_ID_QLOGIC_1020: u64 = 0x1020_1077;
const PCI_ID_3DLABS_0009: u64 = 0x0009_3d3d;

// IOC3 registers, in its bridge device window.
const IOC3_INT_OUT: u32 = 0x2c;
const IOC3_ONE_WIRE: u32 = 0x30;
const IOC3_GPCR_S: u32 = 0x34;
const IOC3_GPCR_C: u32 = 0x38;

/// Word 0x90 of the boot flash window; its value picks which of two console-test styles runs.
const FLASH_CONFIG_WORD: u64 = 0x9000_0000_1000_0090;
/// Hub register at `0x9200_0000_01c0_0160 + nasid << 32`: the PROM writes the widget number and a
/// mode bit there when it finds the 3Dlabs device (`pi_rt_local_ctrl` in the chips tables).
const HUB_LOCAL_BASE: u64 = 0x9200_0000_01c0_0000;
const HUB_LOCAL_REG_160: u64 = 0x160;

unsafe extern "C" {
    #[link_name = "fn_57844"]
    fn printf(fmt: u64, ...) -> u64;
    #[link_name = "fn_58a40"]
    fn report_error(arg: u64, code: u64, text: u64) -> u64;
    #[link_name = "fn_27abc"]
    fn bridge_slot_flags(slot: u64, widget: u64) -> u64;
    #[link_name = "fn_27ae0"]
    fn ioc3_post_probe(window: u64, cfg: u64);
    #[link_name = "fn_276c4"]
    fn pcibus_sanity_failed(ctx: u64, bridge: u64, slot: u64) -> u64;
    #[link_name = "fn_2716c"]
    fn serial_pio_failed(ctx: u64, bridge: u64, slot: u64) -> u64;
    #[link_name = "fn_443d0"]
    fn get_module_slot(bridge: u64, module: *mut i16, slot: *mut i32);
    #[link_name = "fn_5ac1c"]
    fn local_nasid() -> u64;
    #[link_name = "fn_4667c"]
    fn clear_buffer(buf: *mut u8, len: u64);
    #[link_name = "fn_41990"]
    fn nic_read_via_table(reg: u64, buf: *mut u8) -> u64;
    #[link_name = "fn_54e20"]
    fn str_len(s: u64) -> u64;
    #[link_name = "fn_41e5c"]
    fn str_find(hay: u64, needle: u64) -> u64;
    #[link_name = "fn_3726c"]
    fn str_ncmp(a: u64, b: u64, n: u64) -> u64;
    #[link_name = "fn_27b80"]
    fn bridge_quiesce(bridge: u64) -> u64;
    #[link_name = "fn_5aee4"]
    fn fault_catch_set(buf: *mut u64, old: *mut u64) -> u64;
    #[link_name = "fn_5af4c"]
    fn fault_catch_restore(old: u64);
    #[link_name = "fn_045bc"]
    fn delay(n: u64);
    #[link_name = "fn_4cf50"]
    fn str_copy(dst: *mut u8, src: u64);
    #[link_name = "fn_3da74"]
    fn next_token(s: u64, key: *mut u8, out: *mut u8) -> u64;
    #[link_name = "fn_50fc0"]
    fn nic_baseio_lookup(nasid: u64) -> u64;
    #[link_name = "fn_58b60"]
    fn hwgraph_lookup(nasid: u64, path: u64, out: u64, arg: u64, flag: u64) -> i64;
    #[link_name = "fn_27024"]
    fn nvram_valid(base: u64, ctx: u64) -> u64;
    #[link_name = "fn_3c674"]
    fn nvram_read(base: u64, key: u64, len: u64, out: *mut u8) -> u64;
    #[link_name = "fn_26e34"]
    fn console_setting_parse(s: *const u8) -> u64;
    #[link_name = "fn_04010"]
    fn flash_config_nasid() -> u64;
    #[link_name = "fn_46dc0"]
    fn nasid_from_config(a: u64) -> i64;
    #[link_name = "fn_55590"]
    fn component_nasid(path: *const u8) -> u64;
    #[link_name = "fn_549b8"]
    fn current_console() -> u64;
    #[link_name = "fn_2702c"]
    fn console_widget(c: u64) -> u64;
    #[link_name = "fn_419cc"]
    fn console_slot_for(c: u64, widget: u64) -> u64;
}

/// Hides `v` from the optimiser so a base plus a small offset stays one addressing mode.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let mut v = v;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(nostack)) };
    v
}
/// GPIO pin the NIC's one-wire line is on: bit 21 of the GPIO control set/clear registers.
const NIC_BIT: u64 = 0x20_0000;
/// What `get_module_slot` fills in; `pad` brings the frame to the size SGI's has, so SGI's callees
/// run at the same stack addresses.
#[repr(C)]
struct ModuleSlot {
    module: i16,
    slot: i32,
    pad: [u8; 32],
}
/// 32-bit `sll`: the result is sign-extended to 64 bits, as the register holds it.
#[inline(always)]
fn sll(v: u64, n: u32) -> u64 {
    ((v as u32) << n) as i32 as i64 as u64
}
/// 32-bit `addu`.
#[inline(always)]
fn addu(a: u64, b: u64) -> u64 {
    (a as u32).wrapping_add(b as u32) as i32 as i64 as u64
}
/// 32-bit `subu`.
#[inline(always)]
fn subu(a: u64, b: u64) -> u64 {
    (a as u32).wrapping_sub(b as u32) as i32 as i64 as u64
}
/// The low 16 bits of `v`, sign-extended.
#[inline(always)]
fn sext16(v: u64) -> u64 {
    v as u16 as i16 as i64 as u64
}
/// A 32-bit device word as a sign-extended register value (`lw`).
#[inline(always)]
fn lw(addr: u64) -> u64 {
    unsafe { rd32(addr) as i32 as i64 as u64 }
}

// 0x3e7cc and 0x3e824 are straight-line stores with the last read in the return's delay slot;
// the compiler cannot fill that slot, and SGI's function is exactly this size, so they are assembly.
// Port A (UART at IOC3 +0x20178): zero 6, divisor-latch on, zero 1, divisor 0x5f, 6 to 7, line control 3,
// zero 1, modem control 3, FIFO control 7 then 1; then status, data, status reads. Returns the data byte.
core::arch::global_asm!(
    ".section .text.fn_3e7cc,\"ax\"",
    ".set noreorder",
    ".set noat",
    ".global fn_3e7cc",
    "fn_3e7cc:",
    "lui $1, 2",
    "daddu $1, $4, $1",
    "sb $0, 0x17e($1)",
    "li $9, 0x80",
    "sb $9, 0x17b($1)",
    "sb $0, 0x179($1)",
    "li $8, 0x5f",
    "sb $8, 0x178($1)",
    "li $7, 6",
    "sb $7, 0x17f($1)",
    "li $6, 3",
    "sb $6, 0x17b($1)",
    "sb $0, 0x179($1)",
    "sb $6, 0x17c($1)",
    "li $5, 7",
    "sb $5, 0x17a($1)",
    "li $4, 1",
    "sb $4, 0x17a($1)",
    "lbu $3, 0x17d($1)",
    "lbu $2, 0x178($1)",
    "jr $31",
    "lbu $1, 0x17d($1)",
);

// Port B (UART at +0x20170): the same sequence; its closing reads go to port A's status and data
// registers (+0x17d, +0x178), as SGI's do (observed in the stock trace).
core::arch::global_asm!(
    ".section .text.fn_3e824,\"ax\"",
    ".set noreorder",
    ".set noat",
    ".global fn_3e824",
    "fn_3e824:",
    "lui $1, 2",
    "daddu $1, $4, $1",
    "sb $0, 0x176($1)",
    "li $9, 0x80",
    "sb $9, 0x173($1)",
    "sb $0, 0x171($1)",
    "li $8, 0x5f",
    "sb $8, 0x170($1)",
    "li $7, 6",
    "sb $7, 0x177($1)",
    "li $6, 3",
    "sb $6, 0x173($1)",
    "sb $0, 0x171($1)",
    "sb $6, 0x174($1)",
    "li $5, 7",
    "sb $5, 0x172($1)",
    "li $4, 1",
    "sb $4, 0x172($1)",
    "lbu $3, 0x17d($1)",
    "lbu $2, 0x178($1)",
    "jr $31",
    "lbu $1, 0x17d($1)",
);

/// 0x3e918: the address of the window through which bridge `bridge` (nasid in bits 39:32, widget
/// in bits 31:24 of its address) shows device `slot`.
#[unsafe(export_name = "rb_fn_3e918")]
#[unsafe(link_section = ".text.fn_3e918")]
#[inline(never)]
pub unsafe extern "C" fn bridge_device_window(bridge: u64, slot: u64) -> u64 {
    let packed = (slot << 32) | (((bridge >> 32) & 0xff) << 48) | (((bridge >> 24) & 0xff) << 40);
    let dev = (packed >> 32) & 0xff;
    let base = if (dev as i64) < 2 { sll(dev, 21) + 0x20_0000 } else { sll(dev, 20) + 0x40_0000 };
    let hi = sext16(packed >> 48) << 32;
    let mid = ((packed >> 40) & 0xff) << 24;
    let bit19 = ((packed >> 39) & 1) << 19;
    bit19 | (base | hi.wrapping_add(mid).wrapping_add(0x9200_0000_0000_0000))
}

/// 0x3e9ac: checks that device `slot` of `bridge` is an IOC3 and, unless `quiet`, programs its
/// BAR0 and the bridge's device register when they are not already set up. Returns 0, or 52.
#[unsafe(export_name = "rb_fn_3e9ac")]
#[unsafe(link_section = ".text.fn_3e9ac")]
#[inline(never)]
pub unsafe extern "C" fn ioc3_check_and_enable(
    flags: u64,
    bridge: u64,
    slot: u64,
    name: u64,
    quiet: u64,
) -> u64 {
    unsafe {
        let win = bridge_device_window(bridge, slot);
        let verbose = (flags & 0x10) != 0 || (flags & 0xf) == 3;
        if win == 0 {
            if quiet != 0 {
                return 52;
            }
            if verbose {
                printf(FLASH + STR_FAILED);
            }
            printf(FLASH + STR_NO_IOC3_BASE, name);
            report_error(name, 52, FLASH + STR_NO_IOC3_BASE_TAG);
            return 52;
        }
        let cfg = bridge + sll(slot, 12) + CFG_BASE;
        if lw(cfg) != PCI_ID_IOC3 {
            if quiet != 0 {
                return 52;
            }
            if verbose {
                printf(FLASH + STR_FAILED);
            }
            printf(FLASH + STR_NOT_IOC3, name, lw(cfg));
            report_error(name, 52, FLASH + STR_NOT_IOC3_TAG);
            return 52;
        }
        if quiet != 0 {
            return 0;
        }
        let dev = bridge + (slot << 3);
        let bar = lw(cfg + CFG_BAR0);
        let want = sll(lw(dev + BRIDGE_DEVICE), 20);
        if bar != want || (lw(cfg + CFG_COMMAND) & 6) != 6 {
            printf(FLASH + STR_FORCING_INIT, name);
            let widget = sll((bridge >> 24) & 0xff, 4);
            wr32(dev + BRIDGE_DEVICE, (lw(dev + BRIDGE_DEVICE) & 0xffff_f000) as u32);
            let off = if (slot as i64) < 2 { sll(slot, 21) + 0x20_0000 } else { sll(slot, 20) + 0x40_0000 };
            let v = lw(dev + BRIDGE_DEVICE) | (((off as i32) >> 20) as i64 as u64 | widget);
            wr32(dev + BRIDGE_DEVICE, v as u32);
            wr32(cfg + CFG_COMMAND, 0xffff_0006);
            wr32(cfg + CFG_REG_0C, 0xff00);
            wr32(cfg + CFG_BAR0, sll(lw(dev + BRIDGE_DEVICE), 20) as u32);
        }
        let t = lw(win + IOC3_INT_OUT as u64);
        wr32(win + IOC3_INT_OUT as u64, (t & 0xffff_ffff_bfff_ffff) as u32);
        wr32(win + IOC3_GPCR_S as u64, 0x0030_00e0);
        0
    }
}

/// 0x3eebc: gives device `slot`/`func` of `bridge` its memory window and turns on its memory and
/// bus-master bits, with the per-device set-up the PCI ID `id` needs. `kind` and `sub` select the
/// sanity checks run afterwards for an IOC3.
#[unsafe(export_name = "rb_fn_3eebc")]
#[unsafe(link_section = ".text.fn_3eebc")]
#[inline(never)]
pub unsafe extern "C" fn pci_assign_device(
    bridge: u64,
    kind: u64,
    slot: u64,
    func: u64,
    id: u64,
    sub: u64,
) {
    unsafe {
        let part = || (rd32(bridge + BRIDGE_WIDGET_ID) >> 12) & 0xffff;
        let mfg = || (rd32(bridge + BRIDGE_WIDGET_ID) >> 1) & 0x7ff;
        let mut flag = 0;
        if part() == PART_PIC_A as u32 && mfg() == MFG_XBRIDGE_PIC as u32 {
            flag = 1;
        } else if part() == PART_PIC_B as u32 {
            flag = (mfg() == MFG_XBRIDGE_PIC as u32) as u64;
        }
        let dev_slot = slot.wrapping_sub(flag);
        let widget = (bridge >> 24) & 0xff;
        let v0 = bridge_slot_flags(dev_slot, widget);
        let window = ((func << 19) as u32) | (v0 as u32) | (bridge as u32 & 0x80_0000);
        let cfg = opaque(bridge + (slot << 12) + (func << 8) + CFG_BASE);
        let dev = bridge + (dev_slot << 3);
        wr32(cfg + CFG_COMMAND, rd32(cfg + CFG_COMMAND) | 6);
        let reg = (rd32(dev + BRIDGE_DEVICE) & 0xffff_e000) | (((window >> 20) | 0x1000) & 0x1fff);
        wr32(dev + BRIDGE_DEVICE, reg);
        if id == PCI_ID_QLOGIC_1020 {
            wr32(cfg + CFG_BAR0, window);
            wr32(cfg + CFG_BAR1, window);
            return;
        }
        if id != PCI_ID_IOC3 {
            if id == PCI_ID_3DLABS_0009 {
                let nasid = local_nasid();
                let r160 = (sext16(nasid) << 32).wrapping_add(HUB_LOCAL_BASE) + HUB_LOCAL_REG_160;
                wr64(r160, ((opaque(bridge) >> 24) & 0xf) << 8 | 2);
                let rom = (window.wrapping_add(0x2_ffff) & 0xffff_0000) | 1;
                wr32(cfg + CFG_ROM, rom);
                wr32(cfg + CFG_BAR0, window);
            } else {
                wr32(cfg + CFG_BAR0, window);
                if rd32(cfg + CFG_BAR0) & 4 != 0 {
                    wr32(cfg + CFG_BAR1, 0);
                }
            }
            return;
        }
        wr32(cfg + CFG_BAR0, window);
        if (kind == 33 && (slot as i64) < 4) || (kind & 0xf0) == 0x70 {
            let mut loc = MaybeUninit::<ModuleSlot>::uninit();
            let (module, slot_no) = (&raw mut (*loc.as_mut_ptr()).module, &raw mut (*loc.as_mut_ptr()).slot);
            if pcibus_sanity_failed(sub, bridge, slot) != 0 {
                get_module_slot(bridge, module, slot_no);
                printf(FLASH + STR_PCIBUS_SANITY, *module as i64 as u64, *slot_no as i64 as u64);
            }
            if serial_pio_failed(sub, bridge, slot) != 0 {
                get_module_slot(bridge, module, slot_no);
                printf(FLASH + STR_SERIAL_PIO, *module as i64 as u64, *slot_no as i64 as u64);
            }
        }
    }
}

/// 0x3f410: whether the NIC behind IOC3 window `win` names the dual-serial PCI card (part prefix
/// 030-1657- or 030-1664-). Writes IOC3 +0x34, reads +0x30 and clears the same bit in +0x38 when
/// it was set. Returns 1 for the card, 0 otherwise or when the NIC read fails.
#[unsafe(export_name = "rb_fn_3f410")]
#[unsafe(link_section = ".text.fn_3f410")]
#[inline(never)]
pub unsafe extern "C" fn ioc3_nic_is_serial_card(win: u64) -> u64 {
    unsafe {
        let mut part = MaybeUninit::<[u8; 128]>::uninit();
        let mut buf = || opaque(part.as_mut_ptr() as u64);
        wr32(win + IOC3_GPCR_S as u64, NIC_BIT as u32);
        let was_set = opaque(lw(win + IOC3_ONE_WIRE as u64) & NIC_BIT);
        clear_buffer(buf() as *mut u8, 128);
        let st = nic_read_via_table(win + IOC3_ONE_WIRE as u64, buf() as *mut u8);
        if was_set != 0 {
            wr32(win + IOC3_GPCR_C as u64, was_set as u32);
        }
        if st != 1 && st != 0 {
            return 0;
        }
        if str_find(buf(), FLASH + STR_PART_1657) != 0 {
            return 1;
        }
        (str_find(buf(), FLASH + STR_PART_1664) != 0) as u64
    }
}

/// 0x3f6b8: for device `slot` of `bridge` whose BAR0 is still zero, builds its window address,
/// assigns it (`pci_assign_device`) and, for an IOC3 that is not the serial card, runs the post-probe.
#[unsafe(export_name = "rb_fn_3f6b8")]
#[unsafe(link_section = ".text.fn_3f6b8")]
#[inline(never)]
pub unsafe extern "C" fn pci_probe_slot(bridge: u64, kind: u64, slot: u64, sub: u64) {
    unsafe {
        let packed = (slot << 32) | (((bridge >> 32) & 0xff) << 48) | (((bridge >> 24) & 0xff) << 40);
        let dev = (packed >> 32) & 0xff;
        let hi = sext16(packed >> 48) << 32;
        let mid = ((packed >> 40) & 0xff) << 24;
        let bit8 = ((packed >> 39) & 1) << 8;
        let top = hi.wrapping_add(mid).wrapping_add(0x9200_0000_0000_0000);
        let cfg = opaque((sll(dev, 12) + bit8 + CFG_BASE) | top);
        if lw(cfg + CFG_BAR0) != 0 {
            return;
        }
        let off = if (dev as i64) < 2 { sll(dev, 21) + 0x20_0000 } else { sll(dev, 20) + 0x40_0000 };
        let id = lw(cfg);
        let window = opaque((((packed >> 39) & 1) << 19) | (off | top));
        pci_assign_device(bridge, kind, slot, 0, id, sub);
        if lw(cfg) == PCI_ID_IOC3 && ioc3_nic_is_serial_card(window) == 0 {
            ioc3_post_probe(window, cfg);
        }
    }
}

/// 0x3ff10: whether the IOC3 at `cfg` (widget `handle`) is the console device. Prints which board
/// is (or is not) the console when `verbose`/`report` ask. Returns 1 when it may be used, 0 when not.
#[unsafe(export_name = "rb_fn_3ff10")]
#[unsafe(link_section = ".text.fn_3ff10")]
#[inline(never)]
pub unsafe extern "C" fn is_console_device(
    handle: u64,
    cfg: u64,
    ctx: u64,
    verbose: u64,
    report: u64,
) -> u64 {
    unsafe {
        let paths = opaque(FLASH + PATH_BASE);
        let nasid = sext16((handle >> 32) & 0xff);
        if hwgraph_lookup(nasid, paths + (PATH_BASEIO_A - PATH_BASE), 0, 0, 0) >= 0 {
            return 1;
        }
        if lw(cfg) != PCI_ID_IOC3 {
            return 0;
        }
        let nv = handle + 0x8_0000;
        if nvram_valid(nv, ctx) == 0 {
            printf(FLASH + STR_NVRAM_INVALID);
            return 1;
        }
        let mut setting = MaybeUninit::<[u8; 176]>::uninit();
        nvram_read(nv, 17, 128, setting.as_mut_ptr() as *mut u8);
        let v = console_setting_parse(setting.as_ptr() as *const u8) as i64;
        let (module, slot);
        if v == 0 {
            return 1;
        }
        let strs = opaque(FLASH + STR_BASE);
        let cw = opaque(FLASH_CONFIG_WORD);
        if v == -1 {
            module = -1i64 as u64;
            slot = -1i64 as u64;
        } else {
            module = ((v as i32) >> 16) as i64 as u64;
            slot = sext16(v as u64);
        }
        let s1: i64;
        let mut path = paths + (PATH_BASEIO_B - PATH_BASE);
        let mut skip_lookup = false;
        if lw(cw) == 0 {
            let n = flash_config_nasid();
            let r = nasid_from_config(n);
            if r >= 0 {
                s1 = r;
                skip_lookup = true;
            } else {
                s1 = 0;
                if lw(cw) == 0 {
                    path = paths + (PATH_BASEIO_C - PATH_BASE);
                }
            }
        } else {
            s1 = 0;
        }
        let mut s1 = s1 as u64;
        if !skip_lookup {
            let mut found = MaybeUninit::<u64>::uninit();
            hwgraph_lookup(nasid, path, found.as_mut_ptr() as u64, paths + (PATH_BASEIO_OUT - PATH_BASE), 0);
            s1 = component_nasid(found.as_ptr() as *const u8);
        }
        if s1 == 0 {
            printf(strs + (STR_CONSOLE_MODULE - STR_BASE), nasid);
            return 1;
        }
        let c = current_console();
        let w = console_widget(c);
        let slot_for = console_slot_for(w, (handle >> 24) & 0xff);
        let diff = subu(sext16(s1), sext16(module));
        if diff == 0 {
            if sext16(slot_for & 0xf) == slot {
                if verbose != 0 {
                    printf(strs + (STR_CONSOLE_SLOT - STR_BASE), s1);
                }
                return 1;
            }
            if lw(cw) != 0 && slot == 25 {
                if verbose != 0 {
                    printf(strs + (STR_CONSOLE_MOTHERBOARD - STR_BASE), s1);
                }
                return 1;
            }
            if report & 1 != 0 {
                printf(strs + (STR_NOT_CONSOLE - STR_BASE), s1);
            }
            return 0;
        }
        if report & 1 != 0 {
            printf(strs + (STR_NOT_CONSOLE - STR_BASE), s1, sext16(slot_for & 0xf));
        }
        0
    }
}

/// 0x40368: reads the PCI ID of function `func` of device `slot` on `bridge` (widget `widget`)
/// into `*out`, trapping a bus error, then checks the bridge for a timeout. Returns 1 when the
/// device answered cleanly. SGI packs the address fields into one word before splitting them again;
/// the fields here are in range (slot below 128, `func` 0 or 1), where the two agree.
#[unsafe(export_name = "rb_fn_40368")]
#[unsafe(link_section = ".text.fn_40368")]
#[inline(never)]
pub unsafe extern "C" fn probe_device_id(
    bridge: u64,
    slot: u64,
    func: u64,
    widget: u64,
    out: *mut u32,
    report: u64,
) -> u64 {
    unsafe {
        let addr = opaque(
            0x9200_0000_0000_0000
            + (((bridge >> 32) & 0xff) << 32)
            + ((widget & 0xff) << 24)
            + ((slot & 0xff) << 12)
            + ((func & 1) << 8)
            + CFG_BASE,
        );
        if bridge_quiesce(bridge) == 0 {
            return 0;
        }
        let mut buf = MaybeUninit::<[u64; 15]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        if fault_catch_set(buf.as_mut_ptr() as *mut u64, old.as_mut_ptr()) != 0 {
            fault_catch_restore(old.assume_init());
            delay(0x2000);
            bridge_quiesce(bridge);
            return 0;
        }
        // A bus error here raises an exception whose EPC the handler stores in a Hub register, so
        // this load sits at SGI's address for it: function offset 0xf4 (0x4045c).
        let id: u32;
        core::arch::asm!(
            ".set noat",
            ".org 0xf4",
            "lw {id}, 0({a})",
            ".set at",
            a = in(reg) addr,
            id = out(reg) id,
            options(nostack)
        );
        *out = id;
        fault_catch_restore(old.assume_init());
        delay(0x2000);
        let mut status = BRIDGE_INT_STATUS;
        if ((rd32(bridge + BRIDGE_WIDGET_ID) >> 12) as u16) == PART_XBRIDGE as u16
            && ((rd32(bridge + BRIDGE_WIDGET_ID) >> 1) as u16 & 0x7ff) == MFG_XBRIDGE_PIC as u16
        {
            status = BRIDGE_INT_VIEW;
        }
        let timed_out = rd32(bridge + status) & 0x800 != 0;
        if !timed_out {
            return 1;
        }
        if report != 0 {
            bridge_quiesce(bridge);
        }
        printf(FLASH + STR_BRIDGE_TIMEOUT, *out as u64);
        0
    }
}

/// 0x41538: classifies the part-number string `s`, token by token. The prefixes at flash 0x70fe8
/// (16 bytes apart) are tried in SGI's order; one sets bit 7 of `*flags` and keeps the kind. `out`,
/// when given, receives the "Name" token. Returns a kind code (33 when unknown).
#[unsafe(export_name = "rb_fn_41538")]
#[unsafe(link_section = ".text.fn_41538")]
#[inline(never)]
pub unsafe extern "C" fn nic_part_kind(s: u64, flags: *mut u8, out: *mut u8) -> u64 {
    unsafe {
        let mut key = MaybeUninit::<[u8; 32]>::uninit();
        let mut tok = MaybeUninit::<[u8; 32]>::uninit();
        let key = key.as_mut_ptr() as *mut u8;
        let tok = tok.as_mut_ptr() as *mut u8;
        if !out.is_null() {
            str_copy(key, FLASH + OPT_NAME);
            let mut name = MaybeUninit::<[u8; 32]>::uninit();
            next_token(s, key, name.as_mut_ptr() as *mut u8);
            str_copy(out, name.as_ptr() as u64);
        }
        if s == 0 || *(s as *const u8) == 0 {
            return 33;
        }
        str_copy(key, FLASH + OPT_PART);
        let mut rest = MaybeUninit::<[u8; 272]>::uninit();
        let mut p = s;
        let mut r: u64 = 0;
        let words = opaque(FLASH + OPT_WORDS);
        macro_rules! prefix {
            ($i:expr) => {
                str_ncmp(tok as u64, words + $i * 16, 9) == 0
            };
        }
        loop {
            *tok = 0;
            p = next_token(p, key, tok);
            if prefix!(0) || prefix!(1) {
                r = 38;
            } else if prefix!(2) || prefix!(3) {
                r = 33;
            } else if prefix!(4) || prefix!(5) || prefix!(6) {
                r = 34;
            } else if prefix!(7) {
                r = 35;
            } else if prefix!(8) {
                r = 41;
            } else if prefix!(9) {
                r = 38;
            } else if prefix!(10) {
                r = 42;
            } else if prefix!(11) {
                *flags |= 0x80;
            } else if prefix!(12) || prefix!(13) || prefix!(14) || prefix!(15) || prefix!(16) || prefix!(17) {
                r = 33;
            } else if prefix!(18) {
                r = 39;
            } else if r == 0 {
                r = 33;
                if lw(FLASH_CONFIG_WORD) == 0 || nic_baseio_lookup(local_nasid()) != 0 {
                    printf(FLASH + OPT_FMT_FOUND_NIC, tok as u64);
                    let n = local_nasid();
                    if hwgraph_lookup(n, FLASH + OPT_NONIC_BASEIO, rest.as_mut_ptr() as u64, 0, 0) < 0 {
                        r = 32;
                    } else {
                        printf(FLASH + OPT_FMT_NO_NICS);
                    }
                } else {
                    printf(FLASH + OPT_FMT_NO_NIC_PART, tok as u64);
                }
            }
            if p == 0 {
                return r;
            }
        }
    }
}

// 0x41990: reads the NIC whose register is at a0 into the buffer a1 by calling the NIC reader
// (0x3a980) with SGI's access table (flash 0x5bc8) in front. Assembly, so the frame keeps SGI's
// single saved-ra slot at 0(sp).
core::arch::global_asm!(
    ".section .text.fn_41990,\"ax\"",
    ".set noreorder",
    ".set noat",
    ".global fn_41990",
    "fn_41990:",
    "daddiu $29, $29, -16",
    "sd $31, 0($29)",
    "move $6, $5",
    "move $5, $4",
    "lui $4, 0xc000",
    "lui $1, 0x1fc0",
    "dsll32 $4, $4, 0",
    "daddiu $1, $1, 0x5bc8",
    "jal fn_3a980",
    "daddu $4, $4, $1",
    "ld $31, 0($29)",
    "jr $31",
    "daddiu $29, $29, 16",
);

// 0x41e5c: first position in a0 where the string a1 occurs, or 0. It is the inner loop of the part
// number search and runs for every byte of a 128-byte buffer, so it is assembly with SGI's per-byte
// instruction count and frame (the hub's timer advances with the instruction count, and the
// startup delays that follow depend on where in a tick they begin).
core::arch::global_asm!(
    ".section .text.fn_41e5c,\"ax\"",
    ".set noreorder",
    ".set noat",
    ".global fn_41e5c",
    "fn_41e5c:",
    "daddiu $29, $29, -48",
    "sd $17, 16($29)",
    "move $17, $5",
    "sd $16, 24($29)",
    "move $16, $4",
    "sd $31, 8($29)",
    "jal fn_54e20",
    "move $4, $5",
    "sd $2, 0($29)",
    "move $4, $16",
    "jal fn_54e20",
    "sd $18, 32($29)",
    "ld $18, 0($29)",
    "daddu $4, $2, $16",
    "sll $18, $18, 0",
    "dsubu $4, $4, $18",
    "sltu $1, $4, $16",
    "bnez $1, 5f",
    "sd $19, 40($29)",
    "daddiu $19, $4, 1",
    "move $4, $16",
    "2:",
    "move $5, $17",
    "jal fn_3726c",
    "move $6, $18",
    "beqz $2, 3f",
    "nop",
    "daddiu $16, $16, 1",
    "bne $16, $19, 2b",
    "move $4, $16",
    "5:",
    "move $16, $0",
    "ld $18, 32($29)",
    "4:",
    "ld $31, 8($29)",
    "ld $19, 40($29)",
    "ld $17, 16($29)",
    "move $2, $16",
    "ld $16, 24($29)",
    "jr $31",
    "daddiu $29, $29, 48",
    "3:",
    "b 4b",
    "ld $18, 32($29)",
);
