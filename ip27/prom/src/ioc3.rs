//! ioc3 subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unsafe_op_in_unsafe_fn, unused_unsafe)]

use core::arch::asm;
use core::mem::MaybeUninit;
use core::ptr::read_volatile;
use crate::hw::{*, rd32, rd64, wr32, wr64};

/// Reserves `$n` doublewords of frame so the callees' frames sit where they do under SGI's code.
macro_rules! frame_pad {
    ($n:literal) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
    };
}

macro_rules! S_GLC_PCIID { () => { pool_a(0x72d08) }; }

macro_rules! S_NO_IOC3_WARN { () => { pool_a(0x72d28) }; }

// IOC3: PCI identity (vendor 0x10a9, device 3), the serial window and the registers used.
const IOC3_ID: u32 = 0x0003_10a9;

const IOC3_SERIAL_WINDOW: u64 = 0x20000;

const IOC3_UARTA_REGS: u64 = 0x178;

const IOC3_SIO_CR: u64 = 0x28;

const IOC3_GPCR_S: u64 = 0x34;

const IOC3_REG_3C: u64 = 0x3c;

const IOC3_SIO_CR_VALUE: u32 = 0x7ae5e;

const IOC3_GPCR_S_VALUE: u32 = 0x30_00c0;

const PCI_COMMAND: u64 = 4;

const PCI_LATENCY: u64 = 12;

const PCI_COMMAND_MEM_MASTER: u32 = 6;

const PCI_LATENCY_MAX: u32 = 0xff00;

const DEFAULT_BAUD: u16 = 9600;

/// Sign-extended 32-bit load, as `lw` leaves it in a register.
#[inline(always)]
unsafe fn lw(addr: u64) -> u64 {
    rd32(addr) as i32 as i64 as u64
}

const XKPHYS_UNCACHED: u64 = 0x9200_0000_0000_0000;

// PCI ids (device << 16 | vendor).
const PCI_ID_IOC3: u32 = 0x0003_10a9;

#[inline(always)]
unsafe fn pool_a(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_A>() + (flash - 0x6dfe8) }
}

// SGI's code finds its constants through a pointer table addressed from gp (flash 0xe5028).
const GP_STRINGS_A: i64 = -31184; // string pool at flash 0x6dfe8

// SGI's own strings, read in place from the flash image through the pools above.
/// The doubleword at `gp + OFF`, the way SGI's code loads its pointer-table entries.
#[inline(always)]
unsafe fn gp_ptr<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nomem, nostack, preserves_flags, pure)) };
    v
}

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

const STR_PART_1657: u64 = 0x70ed0;

const STR_PART_1664: u64 = 0x70ee0;

const STR_CONSOLE_MODULE: u64 = 0x72dd0;

const STR_CONSOLE_SLOT: u64 = 0x72e08;

const STR_CONSOLE_MOTHERBOARD: u64 = 0x72e38;

const STR_NOT_CONSOLE: u64 = 0x72e68;

const STR_NVRAM_INVALID: u64 = 0x72e90;

// Path names the console test looks up.
const PATH_BASEIO_A: u64 = 0x672f0;

const PATH_BASEIO_B: u64 = 0x66160;

const PATH_BASEIO_C: u64 = 0x66170;

const PATH_BASEIO_OUT: u64 = 0x66510;

const BRIDGE_DEVICE: u64 = 0x204;

/// PCI configuration space of device `n` is at `0x20000 + n * 0x1000`.
const CFG_BASE: u64 = 0x20000;

const CFG_COMMAND: u64 = 0x4;

const CFG_REG_0C: u64 = 0xc;

const CFG_BAR0: u64 = 0x10;

/// PCI ID words (device in the high half, vendor in the low): the IOC3, a QLogic 1020 SCSI chip and
/// a 3Dlabs device.
const PCI_ID_IOC3_i: u64 = 0x0003_10a9;

// IOC3 registers, in its bridge device window.
const IOC3_INT_OUT: u32 = 0x2c;

const IOC3_ONE_WIRE: u32 = 0x30;

const IOC3_GPCR_S_i: u32 = 0x34;

const IOC3_GPCR_C: u32 = 0x38;

/// Word 0x90 of the boot flash window; its value picks which of two console-test styles runs.
const FLASH_CONFIG_WORD: u64 = 0x9000_0000_1000_0090;

/// Hides `v` from the optimiser so a base plus a small offset stays one addressing mode.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let mut v = v;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(nostack)) };
    v
}

/// GPIO pin the NIC's one-wire line is on: bit 21 of the GPIO control set/clear registers.
const NIC_BIT: u64 = 0x20_0000;

/// 32-bit `sll`: the result is sign-extended to 64 bits, as the register holds it.
#[inline(always)]
fn sll(v: u64, n: u32) -> u64 {
    ((v as u32) << n) as i32 as i64 as u64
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

/// A 32-bit device word as a sign-extended register value (`lw_i`).
#[inline(always)]
fn lw_i(addr: u64) -> u64 {
    unsafe { rd32(addr) as i32 as i64 as u64 }
}

const MSG_LETTERS_HEAD: u64 = POOL_C + 9144;

const MSG_LETTERS_BAD: u64 = POOL_C + 9192;

const MSG_LETTERS_TAIL: u64 = POOL_C + 9248;

/// String base in flash (the gp table's second entry) and the lines these routines print.
const POOL_C: u64 = 0xc000_0000_1fc6_dfe8;

unsafe extern "C" {
    fn fn_3f6b8(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    fn fn_3ff10(win: u64, cfg: u64, a2: u64, one: u64, a4: u64) -> u64;
    fn fn_27b28(win: u64, cfg: u64) -> u64;
    fn fn_3c674(win: u64, a1: u64, a2: u64, out: *mut u64) -> u64;
    fn fn_55590(buf: *mut u64) -> u64;
    fn fn_57844(fmt: u64, ...) -> i64;
    fn fn_40368(win: u64, slot: u64, off: u64, widget: u64, out: u64, one: u64) -> i64;
    #[link_name = "fn_3f6b8"]
    fn fn_3f6b8_h(win: u64, a1: u64, slot: u64, a3: u64) -> u64;
    fn fn_3f410(addr: u64) -> i64;
    fn fn_27bdc(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64;
    #[link_name = "fn_57844"]
    fn printf(fmt: u64, ...) -> u64;
    #[link_name = "fn_58a40"]
    fn report_error(arg: u64, code: u64, text: u64) -> u64;
    #[link_name = "fn_4667c"]
    fn clear_buffer(buf: *mut u8, len: u64);
    #[link_name = "fn_41990"]
    fn nic_read_via_table(reg: u64, buf: *mut u8) -> u64;
    #[link_name = "fn_41e5c"]
    fn str_find(hay: u64, needle: u64) -> u64;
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
    fn fn_5ad88(us: u64);
    #[link_name = "fn_57844"]
    fn fn_57844_t(fmt: u64, ...) -> u64;
}

/// 0x2712c: resets the IOC3 at `base` and sets its serial control and general-purpose registers.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2712c")]
#[unsafe(link_section = ".text.fn_2712c")]
pub unsafe extern "C" fn ioc3_reset(base: u64) {
    unsafe {
        wr32(base + 0x28, 1);
        wr32(base + 0x28, 0);
        wr32(base + 0x2c, rd32(base + 0x2c) & 0xbfff_ffff);
        wr32(base + 0x28, 0x7_ae5e);
        wr32(base + 0x3c, 0);
        wr32(base + 0x34, 0x30_00c0);
    }
}

/// 0x27ae0: enable an IOC3 (memory space, bus master, maximum latency timer) and, when its identity
/// word matches, set its control, GPIO set and 0x3c registers. `regs` is its register window, `cfg` its
/// PCI configuration space.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27ae0")]
#[unsafe(link_section = ".text.fn_27ae0")]
pub unsafe extern "C" fn ioc3_enable(regs: u64, cfg: u64) {
    let id = rd32(cfg);
    let cmd = rd32(cfg + PCI_COMMAND);
    // Keeps the identity constant above the stores so the last store fills the branch's delay slot.
    let mut want = IOC3_ID;
    asm!("/* {0} */", inout(reg) want, options(nostack));
    wr32(cfg + PCI_COMMAND, cmd | PCI_COMMAND_MEM_MASTER);
    wr32(cfg + PCI_LATENCY, PCI_LATENCY_MAX);
    if id == want {
        wr32(regs + IOC3_SIO_CR, IOC3_SIO_CR_VALUE);
        wr32(regs + IOC3_REG_3C, 0);
        wr32(regs + IOC3_GPCR_S, IOC3_GPCR_S_VALUE);
    }
}

/// 0x27b28: a 16-bit value (sign-extended) that fn_3c674 and fn_55590 produce from an IOC3 window.
/// `win` is the window, `cfg` its PCI configuration space; when the identity word at `cfg` is not the
/// IOC3's, SGI's code passes an uninitialised stack word as the window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27b28")]
#[unsafe(link_section = ".text.ovf.fn_27b28")]
pub unsafe extern "C" fn ioc3_window_value(win: u64, cfg: u64) -> u64 {
    let mut buf = MaybeUninit::<[u64; 2]>::uninit();
    let stale = MaybeUninit::<u64>::uninit();
    let mut a0 = read_volatile(stale.as_ptr());
    if rd32(cfg) == IOC3_ID {
        a0 = win + 0x80000;
    }
    fn_3c674(a0, 663, 5, buf.as_mut_ptr() as *mut u64);
    let v = fn_55590(buf.as_mut_ptr() as *mut u64);
    ((v << 48) as i64 >> 48) as u64
}

/// 0x27bdc: find the IOC3 on a Bridge slot and fill console records. `a0` is the widget's address
/// word (nasid in bits 39:32, widget in 31:24), `a2` the PCI device number. A record is filled only
/// while its first word is zero: `second` (optional, baud 9600) at once, `rec` once fn_3ff10 accepts the
/// device. Returns nothing (SGI's callers ignore v0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_27bdc")]
#[unsafe(link_section = ".text.fn_27bdc")]
pub unsafe extern "C" fn ioc3_console_probe(a0: u64, a1: u64, a2: u64, rec: u64, second: u64, a5: u64, a6: u64) {
    frame_pad!(6);
    let widget = (a0 >> 24) & 0xff;
    fn_3f6b8(a0, a1, a2, a5);
    let word = (widget << 40) | (((a0 >> 32) & 0xff) << 48) | (a2 << 32);
    let dev = (word >> 32) & 0xff;
    let func = (word >> 39) & 1;
    let widget_field = (word >> 40) & 0xff;
    let high = ((word >> 48) as u16 as i16 as i64 as u64) << 32;
    let slot_win = if dev < 2 { ((dev as u32) << 21) + 0x20_0000 } else { ((dev as u32) << 20) + 0x40_0000 };
    let region = high + (widget_field << 24) + ((-55i64 as u64) << 57);
    let cfg_off = (((dev as u32) << 12) + ((func as u32) << 8) + 0x20000) as i32 as i64 as u64;
    let cfg = region | cfg_off;
    let id = lw(cfg);
    let win = ((func as u32) << 19) as i32 as i64 as u64 | (slot_win as i32 as i64 as u64 | region);
    let mut uart = MaybeUninit::<u64>::uninit();
    if id == IOC3_ID as u64 {
        uart.write(win + (IOC3_SERIAL_WINDOW | IOC3_UARTA_REGS));
    }
    if second != 0 && rd64(second) == 0 {
        wr16(second + 26, 1);
        wr16(second + 24, DEFAULT_BAUD);
        wr64(second, read_volatile(uart.as_ptr()));
        let w = lw(cfg);
        wr64(second + 48, a0);
        wr8(second + 34, widget as u8);
        wr8(second + 35, a2 as u8);
        wr64(second + 8, cfg);
        wr64(second + 16, win);
        wr32(second + 28, w as u32);
    }
    if rd64(rec) == 0 {
        if fn_3ff10(win, cfg, a6, 1, a5) == 0 {
            return;
        }
        wr64(rec, read_volatile(uart.as_ptr()));
        let v = fn_27b28(win, cfg);
        wr16(rec + 26, 1);
        wr16(rec + 24, v as u16);
        let w = lw(cfg);
        wr8(rec + 34, widget as u8);
        wr8(rec + 35, a2 as u8);
        wr64(rec + 8, cfg);
        wr64(rec + 48, a0);
        wr64(rec + 16, win);
        wr32(rec + 28, w as u32);
    }
}

/// Walks the eight PCI slots behind a bridge for an IOC3; on a hit hands the slot to the console
/// setup, otherwise warns that no IOC3 was found.
#[inline(never)]
#[unsafe(export_name = "rb_fn_373cc")]
#[unsafe(link_section = ".text.fn_373cc")]
pub unsafe extern "C" fn find_ioc3(win: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64) -> i64 {
    unsafe {
        let verbose = a4 & 1;
        let widget = (win >> 24) & 0xff;
        let nasid = (win >> 32) & 0xff;
        let mut pad = MaybeUninit::<[u64; 2]>::uninit(); // keeps the frame at SGI's 160 bytes
        core::hint::black_box(&mut pad);
        let mut slot = 0u64;
        while slot != 8 {
            let mut id: u32 = 0;
            if fn_40368(win, slot, 0, widget, &mut id as *mut u32 as u64, 1) != 0 {
                if verbose != 0 {
                    fn_57844(S_GLC_PCIID!(), read_volatile(&id) as i32 as i64 as u64, slot);
                }
                if read_volatile(&id) == PCI_ID_IOC3 {
                    fn_3f6b8_h(win, a1, slot, a4);
                    let off = if slot < 2 { 0x20_0000 * (1 + slot) } else { 0x40_0000 + (slot << 20) };
                    let addr = XKPHYS_UNCACHED + (nasid << 32) + (widget << 24) + off;
                    if fn_3f410(addr) == 0 {
                        return fn_27bdc(win, a1, slot, a2, a3, a4, a5);
                    }
                }
            }
            slot += 1;
        }
        fn_57844(S_NO_IOC3_WARN!())
    }
}

/// 0x3e4d8: checks the 126 doublewords 0x3e87c wrote at `base + index * 2048 + 1024` (four consecutive letters, low half 0xc0c0c0c0
/// under that mask); stops after four bad ones or, without `go_on`, the first. Gives the count; `verbose` prints.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e4d8")]
#[unsafe(link_section = ".text.ovf.fn_3e4d8")]
pub unsafe extern "C" fn check_letters(verbose: u64, go_on: u64, base: u64, index: u64, id: u64) -> u64 {
    unsafe {
        let mut s0 = base.wrapping_add((((index as u32) << 8) as i32 as i64 as u64) << 3);
        let letter0 = (index as u32).wrapping_add(65) as i32 as i64 as u64;
        if verbose != 0 {
            fn_57844_t(MSG_LETTERS_HEAD, id, letter0, s0.wrapping_add(1024));
        }
        let end = s0.wrapping_add(1008);
        let mut j: u32 = 0;
        let mut errs: u32 = 0;
        let mut k: u64 = 0;
        loop {
            let x = if k == 12 { 0 } else { k };
            let expected = 0xc0c0_c0c0u64
                | (x + 65) << 32
                | (x + 66) << 40
                | (x + 67) << 48
                | (x + 68) << 56;
            let observed = 0xffff_ffff_c0c0_c0c0u64 & rd64(s0.wrapping_add(1024));
            if observed == expected {
                s0 = s0.wrapping_add(8);
                j = j.wrapping_add(1);
                k = x + 4;
                if !(s0 < end) || !(errs < 4) {
                    break;
                }
                continue;
            }
            errs += 1;
            if verbose == 0 {
                if go_on == 0 {
                    break;
                }
                s0 = s0.wrapping_add(8);
                j = j.wrapping_add(1);
                k = x + 4;
                if !(s0 < end) || !(errs < 4) {
                    break;
                }
                continue;
            }
            fn_57844_t(MSG_LETTERS_BAD, id, letter0, expected, observed, j as u64);
            if go_on == 0 {
                break;
            }
            k = x + 4;
            j = j.wrapping_add(1);
            if !((j as i32) < 126) {
                break;
            }
            s0 = s0.wrapping_add(8);
            if !(errs < 4) {
                break;
            }
        }
        if errs == 0 {
            return 0;
        }
        if verbose != 0 {
            fn_57844_t(MSG_LETTERS_TAIL, id, errs as u64, j as u64);
        }
        errs as u64
    }
}

/// 0x3e758: clears seven words of a controller's register block and sets the command words at +184 and
/// +212 to the same start value, in SGI's order.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e758")]
#[unsafe(link_section = ".text.ovf.fn_3e758")]
pub unsafe extern "C" fn reset_command_words(base: u64) {
    unsafe {
        for off in [188, 200, 196, 192, 216, 220, 224, 228] {
            wr32(base + off, 0);
        }
        wr32(base + 184, 0x1201ff);
        wr32(base + 212, 0x1201ff);
    }
}

/// 0x3e78c: writes 0x80000000 to both command words, waits 2 microseconds and writes 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e78c")]
#[unsafe(link_section = ".text.fn_3e78c")]
pub unsafe extern "C" fn pulse_command_words(base: u64) {
    unsafe {
        wr32(base + 184, 0x8000_0000);
        wr32(base + 212, 0x8000_0000);
        fn_5ad88(2);
        wr32(base + 184, 1);
        wr32(base + 212, 1);
    }
}

/// 0x3e87c: fills 126 doublewords at `base + (index << 11)` with four consecutive letters in the
/// high half and 0x40404040 in the low, the first letter stepping 0, 4, 8, 0, ... from 'A'.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e87c")]
#[unsafe(link_section = ".text.ovf.fn_3e87c")]
pub unsafe extern "C" fn fill_letters(base: u64, index: u64) {
    unsafe {
        let mut p = base.wrapping_add((((index as u32) << 8) as i32 as i64 as u64) << 3);
        let mut b: u64 = 0;
        for _ in 0..126 {
            if b == 12 {
                b = 0;
            }
            let v = 0x4040_4040u64
                | ((b + 65) << 32)
                | ((b + 66) << 40)
                | ((b + 67) << 48)
                | ((b + 68) << 56);
            b += 4;
            wr64(p, v);
            p += 8;
        }
    }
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
        let win = crate::xtalk::bridge_device_window(bridge, slot);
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
        if lw_i(cfg) != PCI_ID_IOC3_i {
            if quiet != 0 {
                return 52;
            }
            if verbose {
                printf(FLASH + STR_FAILED);
            }
            printf(FLASH + STR_NOT_IOC3, name, lw_i(cfg));
            report_error(name, 52, FLASH + STR_NOT_IOC3_TAG);
            return 52;
        }
        if quiet != 0 {
            return 0;
        }
        let dev = bridge + (slot << 3);
        let bar = lw_i(cfg + CFG_BAR0);
        let want = sll(lw_i(dev + BRIDGE_DEVICE), 20);
        if bar != want || (lw_i(cfg + CFG_COMMAND) & 6) != 6 {
            printf(FLASH + STR_FORCING_INIT, name);
            let widget = sll((bridge >> 24) & 0xff, 4);
            wr32(dev + BRIDGE_DEVICE, (lw_i(dev + BRIDGE_DEVICE) & 0xffff_f000) as u32);
            let off = if (slot as i64) < 2 { sll(slot, 21) + 0x20_0000 } else { sll(slot, 20) + 0x40_0000 };
            let v = lw_i(dev + BRIDGE_DEVICE) | (((off as i32) >> 20) as i64 as u64 | widget);
            wr32(dev + BRIDGE_DEVICE, v as u32);
            wr32(cfg + CFG_COMMAND, 0xffff_0006);
            wr32(cfg + CFG_REG_0C, 0xff00);
            wr32(cfg + CFG_BAR0, sll(lw_i(dev + BRIDGE_DEVICE), 20) as u32);
        }
        let t = lw_i(win + IOC3_INT_OUT as u64);
        wr32(win + IOC3_INT_OUT as u64, (t & 0xffff_ffff_bfff_ffff) as u32);
        wr32(win + IOC3_GPCR_S_i as u64, 0x0030_00e0);
        0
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
        wr32(win + IOC3_GPCR_S_i as u64, NIC_BIT as u32);
        let was_set = opaque(lw_i(win + IOC3_ONE_WIRE as u64) & NIC_BIT);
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
        if lw_i(cfg) != PCI_ID_IOC3_i {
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
        if lw_i(cw) == 0 {
            let n = flash_config_nasid();
            let r = nasid_from_config(n);
            if r >= 0 {
                s1 = r;
                skip_lookup = true;
            } else {
                s1 = 0;
                if lw_i(cw) == 0 {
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
            if lw_i(cw) != 0 && slot == 25 {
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

/// 0x27f88: switches the console to the IOC3 UART of the running node's base I/O board: finds its widget (0x27ddc),
/// probes the IOC3 behind it, copies the probe record to the node's board data and sets the UART up, or reports why not.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27f88")]
#[unsafe(link_section = ".text.ovf.fn_27f88")]
pub unsafe extern "C" fn switch_console_to_ioc3() {
    unsafe extern "C" {
        #[link_name = "fn_5ac1c"]
        fn fn_5ac1c_sc() -> u64;
        #[link_name = "fn_27ddc"]
        fn fn_27ddc_sc(node: u64) -> u64;
        #[link_name = "fn_4667c"]
        fn fn_4667c_sc(p: u64, n: u64);
        #[link_name = "fn_373cc"]
        fn fn_373cc_sc(widget: u64, class: u64, out: u64, a: u64, b: u64, c: u64);
        #[link_name = "fn_549dc"]
        fn fn_549dc_sc(dst: u64, src: u64, n: u64);
        #[link_name = "fn_57844"]
        fn fn_57844_sc(fmt: u64);
        #[link_name = "fn_56a24"]
        fn fn_56a24_sc(p: u64);
        #[link_name = "fn_58b30"]
        fn fn_58b30_sc(p: u64);
        #[link_name = "fn_32740"]
        fn fn_32740_sc(c: u64);
    }
    const MASK: u64 = 0xff_ffff_ffff;
    const KERNEL_SPACE: u64 = 0x9600_0000_0000_0000;
    macro_rules! gp {
        ($off:literal) => {{
            let v: u64;
            asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(readonly, nostack, preserves_flags));
            v
        }};
    }
    let mut probe = MaybeUninit::<[u64; 7]>::uninit();
    let sp0 = || {
        let r: u64;
        asm!("daddiu {r}, $sp, 0", r = out(reg) r, options(nomem, nostack, preserves_flags));
        r
    };
    let n1 = fn_5ac1c_sc();
    let n2 = fn_5ac1c_sc();
    let n3 = fn_5ac1c_sc();
    let n4 = fn_5ac1c_sc();
    let hub = |n: u64| KERNEL_SPACE.wrapping_add(n << 32);
    let mem1 = rd32((rd64((hub(n1) | 0x2000) + 0x48) & MASK | hub(n2)) + 0x10) as i32 as i64 as u64;
    let mem2 = rd64((hub(n3) | 0x2000) + 0x48) & MASK | hub(n4);
    let dest = mem1.wrapping_add(mem2);
    let widget = fn_27ddc_sc(fn_5ac1c_sc());
    if widget == 0 {
        fn_57844_sc(gp!("-32552") + 12080);
        return;
    }
    core::hint::black_box(probe.as_mut_ptr());
    fn_4667c_sc(sp0(), 56);
    fn_373cc_sc(widget, 0x21, sp0(), 0, 2, 1);
    if rd64(sp0()) == 0 {
        fn_57844_sc(gp!("-32552") + 12096);
        return;
    }
    fn_549dc_sc(dest, sp0(), 56);
    fn_57844_sc(gp!("-32552") + 12136);
    fn_56a24_sc(dest);
    fn_58b30_sc(gp!("-32536") + 168);
    fn_32740_sc(10);
}
