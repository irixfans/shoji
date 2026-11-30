//! xtalk subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unsafe_op_in_unsafe_fn, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// The flash pointer the PROM keeps in its gp table: one gp-relative `ld`, as SGI's code does it.
macro_rules! got {
    (text) => {{
        let v: u64;
        asm!("ld {0}, -32512($gp)", out(reg) v, options(nostack, readonly, pure));
        v
    }};
    (dump_titles) => {{
        let v: u64;
        asm!("ld {0}, -32552($gp)", out(reg) v, options(nostack, readonly, pure));
        v
    }};
}

macro_rules! S_BAD_ID_LSB { () => { pool_a(0x71e80) }; }

macro_rules! S_BAD_ID { () => { pool_a(0x71eb0) }; }

macro_rules! S_EXC_PROBING { () => { pool_a(0x72c18) }; }

macro_rules! S_NO_CONSOLE { () => { pool_a(0x72c58) }; }

macro_rules! S_BRIDGE_SANITY { () => { pool_a(0x72c88) }; }

macro_rules! S_LASER { () => { pool_a(0x72cc0) }; }

macro_rules! S_IO6_SANITY { () => { pool_a(0x72cc8) }; }

/// Reserve `$n` doublewords of frame so a callee's stack slots land where they do under SGI's code.
macro_rules! pad_frame {
    ($n:expr) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        unsafe { asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack)) };
    };
}

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// The 64-bit entry at `$off` in SGI's gp-relative flash table (no side effect). SGI loads every
/// register address and string base this way; so do we, to stay near its sizes.
macro_rules! slot {
    ($off:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack)) };
        v
    }};
}

/// Uncached window onto a node's I/O space, and the widget ID register's offset in a widget.
const IO_UNCACHED: u64 = 0x9200_0000_0000_0000;

const WIDGET_ID_REG: u64 = 4;

const FMT_READING_LINK_FAILED: u64 = 0xc000_0000_1fc6_fed8;

/// Sign-extend the low 32 bits, as MIPS 64-bit word operations do.
#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

const T_BRIDGE_FAULT: u64 = 12040;

// Bridge: the low word of the interrupt reset register, and its clear-everything value.
const BRIDGE_INT_RST_STAT_LO: u64 = 0x114;

const INT_RST_ALL_CLEAR: u32 = 1;

/// fn_27b80's frame: SGI keeps the Bridge address in the slot after the fault state.
#[repr(C)]
struct Frame27b80 {
    nf: Nofault,
    bridge: u64,
}

#[inline(always)]
unsafe fn arm(nf: *mut Nofault) -> u64 {
    names::set_handler(addr_of_mut!((*nf).jmp) as u64, addr_of_mut!((*nf).saved) as u64)
}

#[inline(always)]
unsafe fn disarm(nf: *mut Nofault) {
    names::set_handler_plain(rd64(addr_of_mut!((*nf).saved) as u64))
}

/// Jump buffer of fn_5aee4_g (which returns a second time on a fault) and the slot it saves the old
/// fault handler in.
#[repr(C)]
struct Nofault {
    jmp: [u64; 13],
    saved: u64,
}

// Widget and bridge registers, relative to a widget window.
const WIDGET_ID: u64 = 0x04;

const BRIDGE_INT_ENABLE_LO: u64 = 0x10c;

const BRIDGE_INT_RST_STAT_LO_h: u64 = 0x114;

const BRIDGE_INT_HOST_ERR_LO: u64 = 0x12c;

const PIC_INT_ENABLE: u64 = 0x108;

const PIC_INT_RESET: u64 = 0x110;

const GP_HUB_IIO_WCR: i64 = -30208; // 0x9200000001c00020: IIO_WCR through the node alias

const GP_WIDGET_8: i64 = -30200; // 0x9200000008000000: widget 8's window

const XKPHYS_UNCACHED: u64 = 0x9200_0000_0000_0000;

// Part numbers in the widget id word, bits 27:12; manufacturer is bits 11:1.
const PART_BRIDGE: u64 = 0xc002;

const PART_XBRIDGE: u64 = 0xd002;

const PART_PIC0: u64 = 0xd102;

const PART_PIC1: u64 = 0xd112;

const PART_NODE0: u64 = 0xd000;

const PART_NODE1: u64 = 0xd100;

const MFG_SGI: u32 = 36;

// SGI's own strings, read in place from the flash image through the pools above.
/// The doubleword at `gp + OFF`, the way SGI's code loads its pointer-table entries.
#[inline(always)]
unsafe fn gp_ptr<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nomem, nostack, preserves_flags, pure)) };
    v
}

#[inline(always)]
unsafe fn pool_a(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_A>() + (flash - 0x6dfe8) }
}

// SGI's code finds its constants through a pointer table addressed from gp (flash 0xe5028).
const GP_STRINGS_A: i64 = -31184; // string pool at flash 0x6dfe8

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

const STR_PCIBUS_SANITY: u64 = 0x70f18;

const STR_SERIAL_PIO: u64 = 0x70f50;

const STR_BRIDGE_TIMEOUT: u64 = 0x70fb8;

// Bridge-family widget registers, low halves of 64-bit registers: widget ID word, device register
// of device 0 (the others follow 8 bytes apart), interrupt status (Bridge) and interrupt view
// (XBridge); bit 0x800 of the last two flags a bus timeout.
const BRIDGE_WIDGET_ID: u64 = 0x4;

const BRIDGE_DEVICE: u64 = 0x204;

const BRIDGE_INT_STATUS: u64 = 0x104;

const BRIDGE_INT_VIEW: u64 = 0x174;

/// Widget part numbers (bits 27:12 of the widget ID word).
const PART_XBRIDGE_i: u64 = 0xd002;

const PART_PIC_A: u64 = 0xd102;

const PART_PIC_B: u64 = 0xd112;

/// Manufacturer field (bits 11:1) of the widget ID word of an XBridge or PIC (a Bridge has 54).
const MFG_XBRIDGE_PIC: u64 = 36;

/// PCI configuration space of device `n` is at `0x20000 + n * 0x1000`.
const CFG_BASE: u64 = 0x20000;

const CFG_COMMAND: u64 = 0x4;

const CFG_BAR0: u64 = 0x10;

const CFG_BAR1: u64 = 0x14;

const CFG_ROM: u64 = 0x30;

/// PCI ID words (device in the high half, vendor in the low): the IOC3, a QLogic 1020 SCSI chip and
/// a 3Dlabs device.
const PCI_ID_IOC3: u64 = 0x0003_10a9;

const PCI_ID_QLOGIC_1020: u64 = 0x1020_1077;

const PCI_ID_3DLABS_0009: u64 = 0x0009_3d3d;

/// Hub register at `0x9200_0000_01c0_0160 + nasid << 32`: the PROM writes the widget number and a
/// mode bit there when it finds the 3Dlabs device (`pi_rt_local_ctrl` in the chips tables).
const HUB_LOCAL_BASE: u64 = 0x9200_0000_01c0_0000;

const HUB_LOCAL_REG_160: u64 = 0x160;

/// Hides `v` from the optimiser so a base plus a small offset stays one addressing mode.
#[inline(always)]
fn opaque(v: u64) -> u64 {
    let mut v = v;
    unsafe { core::arch::asm!("/* {0} */", inout(reg) v, options(nostack)) };
    v
}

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

// Bridge registers: 32-bit values in the low word of each 8-byte slot (offset + 4).
const BR_WID_ID: u64 = 0x04;

const BR_WID_CONTROL: u64 = 0x24;

const BR_WID_ERR_CMDWORD: u64 = 0x44;

const BR_WID_LLP: u64 = 0x4c;

const BR_DIR_MAP: u64 = 0x84;

const BR_ARB: u64 = 0xa4;

const BR_BUS_TIMEOUT: u64 = 0xc4;

const BR_RRB_MAP_0: u64 = 0x284;

const BR_RRB_MAP_1: u64 = 0x28c;

const PART_PIC: u64 = 0xd102;

const PART_PBRIDGE: u64 = 0xd112;

// Message text stays in SGI's image: flash addresses of its strings, read by printf.
const MSG: u64 = 0xc000_0000_1fc6_dfe8;

/// `x`, opaque_j to the optimiser, so SGI's two-short-constants way of building an address survives.
#[inline(always)]
fn opaque_j(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

const FL: u64 = 0xc000_0000_1fc0_0000;

const POOL_A: u64 = FL + 0x6dfe8;

/// The PROM's variable names (DisableA, Premium...) and one format.
const POOL_C: u64 = FL + 0x5dfe8;

const ID_SGI5: u64 = 0x5_10a9;

const ID_SGI2: u64 = 0x2_10a9;

const ID_IOC3: u64 = 0x3_10a9;

const ID_TUNDRA: u64 = 0x10e3;

const ID_QLOGIC: u64 = 0x1020_1077;

const ID_3DLABS: u64 = 0x9_3d3d;

const ID_ADAPTEC: u64 = 0x1160_9004;

const S_POOL_C: i64 = -30968; // flash 0x6dfe8, base of the strings fn_56ad0 and fn_56b9c print

const S_WIDGET8_SMALL: i64 = -30200; // 0x9200_0000_0800_0000: widget 8 window, nasid 0

const S_REMOTE_HUB: i64 = -30856; // 0x9200_0000_0180_0000: a node's Hub window, nasid 0

const IIO_ILCSR: u64 = 0x40_0128; // I/O interface link control: bit 10 link enable, bit 13 ready

const IO_SPACE: u64 = 0x9200_0000_0000_0000; // uncached I/O space, nasid in bits 39:32



/// Reads the 32-bit word at +4 of widget `widget` on node `nasid` (the widget ID register) with a
/// bus-error guard. On a bus error: optionally prints, runs two clean-up calls and returns -1.
#[unsafe(export_name = "fn_157fc")]
#[unsafe(link_section = ".text.fn_157fc")]
#[inline(never)]
pub unsafe extern "C" fn read_widget_id(nasid: u64, widget: u64, flags: u64) -> u64 {
    unsafe {
        let mut jmp = MaybeUninit::<[u64; 13]>::uninit();
        let mut prev = MaybeUninit::<u64>::uninit();
        let mut result: u64 = 0;
        let node = nasid << 32;
        if names::set_handler(jmp.as_mut_ptr() as u64, prev.as_mut_ptr() as u64) == 0 {
            let id = sext32(rd32(IO_UNCACHED + node + (widget << 24) + WIDGET_ID_REG) as u64);
            core::ptr::write_volatile(&mut result, id);
            names::set_handler_plain(rd64(prev.as_ptr() as u64));
            core::ptr::read_volatile(&result)
        } else {
            if flags & 1 != 0 {
                let addr = node.wrapping_add(widget << 24).wrapping_add(IO_UNCACHED | WIDGET_ID_REG);
                names::console_printf(FMT_READING_LINK_FAILED, widget, addr);
            }
            names::flush_slot(nasid, widget);
            names::set_node_word_ones(nasid);
            names::set_handler_plain(rd64(prev.as_ptr() as u64));
            u64::MAX
        }
    }
}

/// 0x15be8: `(node, rec, widget, info)`: copies ten registers of a widget's window on `node` into the record at `rec`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_15be8")]
#[unsafe(link_section = ".text.fn_15be8")]
pub unsafe extern "C" fn widget_regs_record() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -176",
        "sd $a2, 120($sp)",
        "sd $a3, 136($sp)",
        "sd $ra, 160($sp)",
        "dsll $t9, $a2, 0x18",
        "addiu $t8, $zero, -55",
        "sd $s1, 144($sp)",
        "dsll32 $s1, $a0, 0x0",
        "sd $a0, 112($sp)",
        "dsll32 $t8, $t8, 0x19",
        "daddu $s1, $s1, $t9",
        "sd $s2, 152($sp)",
        "daddu $s1, $s1, $t8",
        "or $s2, $a1, $zero",
        "daddiu $a1, $sp, 104",
        "lw $at, 4($s1)",
        "daddiu $a0, $sp, 0",
        "jal fn_5aee4",
        "sd $at, 128($sp)",
        "beq $v0, $zero, 1f",
        "sd $s0, 168($sp)",
        "lui $a0, 0xc000",
        "lui $a1, 0x1fc7",
        "daddiu $a0, $a0, 0",
        "daddiu $a1, $a1, -8216",
        "dsll32 $a0, $a0, 0x0",
        "ld $a2, 120($sp)",
        "dadd $a0, $a0, $a1",
        "ld $a1, 112($sp)",
        "jal fn_57844",
        "daddiu $a0, $a0, 1832",
        "lui $a0, 0xc000",
        "lui $a1, 0x1fc7",
        "daddiu $a0, $a0, 0",
        "daddiu $a1, $a1, -8216",
        "dsll32 $a0, $a0, 0x0",
        "dadd $a0, $a0, $a1",
        "jal fn_57844",
        "daddiu $a0, $a0, 1904",
        "jal fn_5af4c",
        "ld $a0, 104($sp)",
        "beq $zero, $zero, 4f",
        "nop",
        "1:",
        "ld $a1, 136($sp)",
        "lw $a1, 12($a1)",
        "andi $a1, $a1, 0x1",
        "beq $a1, $zero, 2f",
        "daddiu $s0, $s2, 8",
        "daddiu $s0, $s2, 48",
        "2:",
        "or $a0, $s0, $zero",
        "or $a1, $zero, $zero",
        "ld $s2, 128($sp)",
        "jal fn_47364",
        "addiu $a2, $zero, 40",
        "lw $11, 20($s1)",
        "sw $11, 0($s0)",
        "lw $10, 28($s1)",
        "sw $10, 4($s0)",
        "lw $9, 68($s1)",
        "sw $9, 8($s0)",
        "lw $8, 92($s1)",
        "sw $8, 12($s0)",
        "srl $a3, $s2, 0xc",
        "lw $9, 100($s1)",
        "andi $a3, $a3, 0xffff",
        "ori $8, $zero, 0xc002",
        "sw $9, 16($s0)",
        "lw $a2, 108($s1)",
        "beq $a3, $8, 5f",
        "sw $a2, 20($s0)",
        "3:",
        "lw $14, 212($s1)",
        "sw $14, 28($s0)",
        "lw $13, 220($s1)",
        "sw $13, 32($s0)",
        "lw $12, 260($s1)",
        "sw $12, 36($s0)",
        "jal fn_5af4c",
        "ld $a0, 104($sp)",
        "4:",
        "ld $ra, 160($sp)",
        "ld $s1, 144($sp)",
        "ld $s2, 152($sp)",
        "ld $s0, 168($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 176",
        "5:",
        "lw $15, 148($s1)",
        "beq $zero, $zero, 3b",
        "sw $15, 24($s0)",
        ".set pop",
    )
}

/// 0x26d78: turns on memory space and bus mastering and sets the latency timer of the PCI function
/// whose configuration window the device record `dev` points at; returns that window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26d78")]
#[unsafe(link_section = ".text.fn_26d78")]
pub unsafe extern "C" fn pci_enable_master(dev: u64) -> u64 {
    unsafe {
        let cfg = rd64(dev + 8);
        wr32(cfg + 4, rd32(cfg + 4) | 6);
        wr32(cfg + 12, 0xff00);
        cfg
    }
}

/// 0x27abc: offset of a PCI device's memory window in the Bridge's address space: devices 0 and 1 at 2
/// and 4 MB, device 2 at 6 MB, then 1 MB each from 7 MB; `bus` adds 16 MB steps. Larger than SGI's
/// function, so it sits in the flash tail behind a jump.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27abc")]
#[unsafe(link_section = ".text.ovf.fn_27abc")]
pub unsafe extern "C" fn pci_window_offset(dev: u64, bus: u64) -> u64 {
    let slot = if (dev as i64) < 3 { dev.wrapping_add(dev).wrapping_add(2) } else { dev.wrapping_add(4) };
    let v = slot.wrapping_add(bus << 4);
    ((v as u32) << 20) as i32 as i64 as u64
}

/// 0x27b80: clear all Bridge interrupts (write 1 to the low word of its reset register) under a fault
/// handler. Returns 1, or 0 after reporting a fault.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27b80")]
#[unsafe(link_section = ".text.ovf.fn_27b80")]
pub unsafe extern "C" fn bridge_clear_interrupts(bridge: u64) -> u64 {
    let mut fr = MaybeUninit::<Frame27b80>::uninit();
    let fr = fr.as_mut_ptr();
    wr64(addr_of_mut!((*fr).bridge) as u64, bridge);
    if arm(addr_of_mut!((*fr).nf)) != 0 {
        names::console_printf(got!(text) + T_BRIDGE_FAULT);
        disarm(addr_of_mut!((*fr).nf));
        // Keeps the two exits apart: merged, the result lives in a saved register.
        asm!("", options(nomem, nostack));
        return 0;
    }
    wr32(rd64(addr_of!((*fr).bridge) as u64) + BRIDGE_INT_RST_STAT_LO, INT_RST_ALL_CLEAR);
    disarm(addr_of_mut!((*fr).nf));
    1
}

/// Disables and clears a bridge's interrupt state: PIC parts (id word, manufacturer 36) with
/// 64-bit writes, Bridge parts with the 32-bit low halves.
#[inline(never)]
#[unsafe(export_name = "rb_fn_371ac")]
#[unsafe(link_section = ".text.ovf.fn_371ac")]
pub unsafe extern "C" fn bridge_intr_quiesce(w: u64) {
    unsafe {
        let part = |w: u64| ((rd32(w + WIDGET_ID) >> 12) & 0xffff) as u64;
        let mfg = |w: u64| (rd32(w + WIDGET_ID) >> 1) & 0x7ff;
        let mut pic = part(w) == PART_PIC0 && mfg(w) == MFG_SGI;
        if !pic {
            pic = part(w) == PART_PIC1 && mfg(w) == MFG_SGI;
        }
        if pic {
            wr64(w + PIC_INT_ENABLE, 0);
            wr64(w + PIC_INT_RESET, u64::MAX);
        } else {
            wr32(w + BRIDGE_INT_ENABLE_LO, 0);
            wr32(w + BRIDGE_INT_RST_STAT_LO_h, 0xffff);
        }
        wr32(w + BRIDGE_INT_HOST_ERR_LO, 0);
    }
}

/// 0x3722c: 1 when the widget's part number (bits 27:12 of its ID word) is 0 or 0xd000, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3722c")]
#[unsafe(link_section = ".text.fn_3722c")]
pub unsafe extern "C" fn widget_part_is_plain(widget: u64) -> u64 {
    unsafe {
        let part = ((names::read_widget_id_flag1(widget, 0) as i64 >> 12) as u64) & 0xffff;
        (part == 0 || part == 0xd000) as u64
    }
}

/// Checks a bridge's id word (low bit set, a known part number); returns the part or -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37314")]
#[unsafe(link_section = ".text.ovf.fn_37314")]
pub unsafe extern "C" fn bridge_id_check(w: u64, name: u64) -> i64 {
    unsafe {
        let mut pad = MaybeUninit::<u64>::uninit(); // keeps the frame at SGI's 48 bytes
        core::hint::black_box(&mut pad);
        let id = rd32(w + WIDGET_ID);
        let mut bad = 0u64;
        if id & 1 == 0 {
            bad = 1;
            names::console_printf(S_BAD_ID_LSB!(), name);
        }
        let part = ((id >> 12) & 0xffff) as u64;
        if part != PART_BRIDGE && part != PART_XBRIDGE && part != PART_PIC0 && part != PART_PIC1 {
            bad += 1;
            names::console_printf(S_BAD_ID!(), name, PART_BRIDGE, PART_XBRIDGE, PART_PIC0, PART_PIC1, part);
        }
        if bad != 0 { -1 } else { part as i64 }
    }
}

/// Reads a bridge's board name, parses its kind and, for the kinds that carry an I/O console,
/// runs the config-space diagnostic and the IOC3 search; stores the cleared "Laser" field
/// buffer's address at `out + 40`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37a94")]
#[unsafe(link_section = ".text.ovf.fn_37a94")]
pub unsafe extern "C" fn probe_bridge_console(win: u64, out: u64, a2: u64, flags: u64, a4: u64, a5: u64) {
    unsafe {
        let nasid = (win >> 32) & 0xff;
        let mut pad = MaybeUninit::<[u64; 4]>::uninit(); // keeps the frame at SGI's 1184 bytes
        core::hint::black_box(&mut pad);
        let mut pair = MaybeUninit::<[u32; 2]>::uninit();
        let mut name = MaybeUninit::<[u8; 1024]>::uninit();
        let mut end = MaybeUninit::<u64>::uninit();
        let mut laser = MaybeUninit::<[u8; 32]>::uninit();
        let pair_p = pair.as_mut_ptr() as u64;
        let name_p = name.as_mut_ptr() as u64;
        let laser_p = laser.as_mut_ptr() as u64;
        let half = || (rd16(pair_p) as i16) as i64 as u64;
        let word = || rd32(pair_p + 4) as i32 as i64 as u64;
        if rd64(gp_ptr::<GP_HUB_IIO_WCR>() + (nasid << 32)) & (1 << 17) == 0 && names::bridge_sanity(flags, win) != 0 {
            names::widget_module_and_slot(win, pair_p, pair_p + 4);
            names::console_printf(S_BRIDGE_SANITY!(), half(), word());
        }
        write_volatile(name_p as *mut u8, 0);
        names::read_nic_text(win + 180, (name_p as *mut u8));
        let kind = (names::nic_part_kind(name_p, end.as_mut_ptr() as u64, 0) as i64);
        crate::libc::find_keyed_field(name_p, S_LASER!(), laser_p);
        let w24 = (win >> 24) & 0xff;
        if kind == 33 || (kind == 113 && w24 == 15) || (kind == 119 && w24 == 12) {
            if crate::diag::io_config_space_diag(flags, win) != 0 {
                names::widget_module_and_slot(win, pair_p, pair_p + 4);
                names::console_printf(S_IO6_SANITY!(), half(), word());
            }
            wr64(out + 40, names::strtoul(laser_p, 0, 16));
        }
        if a5 == 0 {
            names::bridge_reset(win, flags);
        }
        if kind == 33 || kind == 113 || kind == 119 {
            crate::ioc3::find_ioc3(win, kind as u64, out, a2, flags, a4);
        }
    }
}

/// Looks for an I/O console behind a node's widget 0 and fills `out`: the Crosstalk bridges go
/// to `probe_bridge_console`, the node-controller parts to the other prober. An exception while
/// reading widget 0's id prints a warning with the port.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37c68")]
#[unsafe(link_section = ".text.ovf.fn_37c68")]
pub unsafe extern "C" fn find_io_console(win: u64, out: u64, a2: u64, a3: u64, a4: u64) {
    unsafe {
        let mut tmp = MaybeUninit::<[u8; 56]>::uninit();
        let mut jmp = MaybeUninit::<[u64; 13]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        let mut when = MaybeUninit::<[u8; 8]>::uninit();
        let mut pad = MaybeUninit::<[u64; 6]>::uninit(); // keeps the frame at SGI's 288 bytes
        core::hint::black_box(&mut pad);
        let tmp_p = tmp.as_mut_ptr() as u64;
        names::bzero(tmp_p, 56);
        if names::set_handler(jmp.as_mut_ptr() as u64, old.as_mut_ptr() as u64) != 0 {
            names::format_board_label(names::local_slot_id(), when.as_mut_ptr() as u64);
            names::console_printf(S_EXC_PROBING!(), when.as_mut_ptr() as u64);
            names::console_printf(S_NO_CONSOLE!());
            names::set_handler_plain(rd64(old.as_ptr() as u64));
            return;
        }
        let node = ((win >> 32) & 0xff) << 32;
        let widget0 = XKPHYS_UNCACHED + node;
        let part = ((rd32(widget0 + WIDGET_ID) >> 12) & 0xffff) as u64;
        names::set_handler_plain(rd64(old.as_ptr() as u64));
        if part == PART_BRIDGE || part == PART_XBRIDGE {
            probe_bridge_console(gp_ptr::<GP_WIDGET_8>() + node, out, tmp_p, a2, u64::MAX, a4);
        } else if part == 0 || part == PART_NODE0 || part == PART_NODE1 {
            names::probe_node_ports_for_console(widget0, out, tmp_p, a2, a4);
        }
        if rd64(out) == 0 && a3 != 0 {
            names::move_bytes(out, tmp_p, 56);
        }
    }
}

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
        let v0 = names::pci_window_offset(dev_slot, widget);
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
                let nasid = names::node_number_5ac1c();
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
            if names::pci_bus_walk_diag(sub, bridge, slot) != 0 {
                names::widget_module_and_slot(bridge as u64, module as u64, slot_no as u64);
                names::console_printf(FLASH + STR_PCIBUS_SANITY, *module as i64 as u64, *slot_no as i64 as u64);
            }
            if names::console_serial_loopback_diag(sub, bridge, slot) != 0 {
                names::widget_module_and_slot(bridge as u64, module as u64, slot_no as u64);
                names::console_printf(FLASH + STR_SERIAL_PIO, *module as i64 as u64, *slot_no as i64 as u64);
            }
        }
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
        if lw(cfg) == PCI_ID_IOC3 && crate::ioc3::ioc3_nic_is_serial_card(window) == 0 {
            names::ioc3_enable(window, cfg);
        }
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
        if names::bridge_clear_interrupts(bridge) == 0 {
            return 0;
        }
        let mut buf = MaybeUninit::<[u64; 15]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        if names::set_handler(buf.as_mut_ptr() as u64, old.as_mut_ptr() as u64) != 0 {
            names::set_handler_plain(rd64(old.as_mut_ptr() as u64));
            names::spin_delay(0x2000);
            names::bridge_clear_interrupts(bridge);
            return 0;
        }
        // A bus error here raises an exception whose EPC the handler stores in a Hub register, so
        // this load sits at SGI's address for it: function offset 0xf4 (0x4045c).
        let id: u32;
        core::arch::asm!(
            "# leasm: swap",
            ".set noat",
            ".org 0xf4",
            "lw {id}, 0({a})",
            ".set at",
            a = in(reg) addr,
            id = out(reg) id,
            options(nostack)
        );
        *out = id;
        names::set_handler_plain(rd64(old.as_mut_ptr() as u64));
        names::spin_delay(0x2000);
        let mut status = BRIDGE_INT_STATUS;
        if ((rd32(bridge + BRIDGE_WIDGET_ID) >> 12) as u16) == PART_XBRIDGE_i as u16
            && ((rd32(bridge + BRIDGE_WIDGET_ID) >> 1) as u16 & 0x7ff) == MFG_XBRIDGE_PIC as u16
        {
            status = BRIDGE_INT_VIEW;
        }
        let timed_out = rd32(bridge + status) & 0x800 != 0;
        if !timed_out {
            return 1;
        }
        if report != 0 {
            names::bridge_clear_interrupts(bridge);
        }
        names::console_printf(FLASH + STR_BRIDGE_TIMEOUT, *out as u64);
        0
    }
}

/// 0x406bc: probes the eight PCI slots under a Bridge, files each device's ID and resource word in `table` and makes its
/// component record by device ID; an IOC3 also gets the serial DMA diagnostic.
#[inline(never)]
#[unsafe(export_name = "rb_fn_406bc")]
#[unsafe(link_section = ".text.ovf.fn_406bc")]
pub unsafe extern "C" fn probe_bridge_devices(bridge: u64, rec: u64, flags: u64, table: u64) {
    unsafe {
        let mut f = MaybeUninit::<[u64; 4]>::uninit();
        let idp = f.as_mut_ptr() as u64;
        let verbose = flags & 1 != 0;
        let name = rec + 153;
        let wid = ((bridge >> 24) & 0xff) as i32 as i64 as u64;
        let mut flag128 = false;
        let mut tbl = table;
        let mut slot = 0u64;
        while slot != 8 {
            if (names::probe_device_id(bridge, slot, 0, wid, idp, 1) as u64) != 0 {
                let r17 = names::read_block_word(bridge, slot, 0, wid);
                let two = names::read_block_flag(bridge, slot, wid);
                let nfun = if two != 0 { 2 } else { 1 };
                wr32(tbl + 4, r17 as u32);
                wr32(tbl, rd32(idp));
                let mut func = 0u64;
                while func != nfun {
                    'next: {
                        if two != 0 {
                            if (names::probe_device_id(bridge, slot, func, wid, idp, 1) as u64) == 0 {
                                break 'next;
                            }
                            names::read_block_word(bridge, slot, func, wid);
                        }
                        if verbose {
                            names::console_printf(POOL_C + 1020);
                            names::console_printf(POOL_A + 19248, name, wid);
                        }
                        probe_function(bridge, rec, flags, slot, func, two, idp, &mut flag128);
                    }
                    func += 1;
                }
            }
            slot += 1;
            tbl += 8;
        }
    }
}

/// The second half of 0x406bc, for one function of one slot: dispatch on the device's ID word and make its component record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_406bc_dev")]
#[unsafe(link_section = ".text.ovf.fn_406bc.dev")]
unsafe extern "C" fn probe_function(bridge: u64, rec: u64, flags: u64, slot: u64, func: u64, two: u64, idp: u64, flag128: &mut bool) {
    unsafe {
        let verbose = flags & 1 != 0;
        let wid = ((bridge >> 24) & 0xff) as i32 as i64 as u64;
        let nasid = (bridge >> 32) & 0xff;
        let seen = FL + 0xd4cc8 + 19096;
        let mut out_buf = MaybeUninit::<[u64; 2]>::uninit();
        let out = out_buf.as_mut_ptr() as u64;
        let id = rd32(idp) as i32 as i64 as u64;
        let say = |s: u64| {
            if verbose {
                names::console_printf(POOL_A + 19328, slot, id, s);
            }
        };
        let made;
        if id < ID_SGI5 {
            if id < ID_SGI2 {
                if id == ID_TUNDRA {
                    say(POOL_A + 19432);
                } else {
                    say(POOL_A + 19464);
                }
                made = names::make_board_entry(bridge, rec, slot, 0, 0);
            } else if id > ID_SGI2 {
                if id != ID_IOC3 {
                    say(POOL_A + 19464);
                    made = names::make_board_entry(bridge, rec, slot, 0, 0);
                } else {
                    say(POOL_C + 16);
                    let w14 = (wid << 40) | (nasid << 48) | (slot << 32) | (func << 39);
                    let r12 = (w14 >> 32) & 0xff;
                    let window = if r12 < 2 { 0x20_0000 + 0x20_0000 * r12 } else { 0x40_0000 + (r12 << 20) };
                    let cfgbase = 0x9200_0000_0000_0000u64
                        .wrapping_add((((w14 >> 48) as u16) as i16 as i64 as u64) << 32)
                        .wrapping_add(((w14 >> 40) & 0xff) << 24);
                    let kind = rd8(rec + 5) as u64;
                    let dev_addr = (((w14 >> 39) & 1) << 19) | window | cfgbase;
                    let mut old = 0u64;
                    let to_ce4 = if kind == 0x21 { rd8(rec + 9) & 0x80 == 0 || slot < 3 } else { kind & 0xf0 == 0x70 };
                    let mut cfg = 0u64;
                    if to_ce4 && slot < 5 {
                        cfg = cfgbase | (0x2_0000 + (r12 << 12) + (((w14 >> 39) & 1) << 8));
                        let bar = rd32(cfg + 16);
                        if bar != 0 {
                            if names::is_console_device(dev_addr, cfg, rd64(rec + 24), 0, flags) != 0 {
                                old = names::serial_dma_diag(flags, bridge, slot);
                                names::drain_hub_requests(((nasid as u16) as i16) as i64 as u64);
                            }
                        }
                        if rd32(0x9000_0000_1000_0090) != 0 && !*flag128 {
                            if rd32(cfg + 16) == 0 {
                                names::pci_probe_slot(bridge, kind, slot, flags);
                            }
                            names::file_identity(bridge, slot);
                            *flag128 = true;
                        }
                    }
                    names::pci_probe_slot(bridge, kind, slot, flags);
                    if names::ioc3_nic_is_serial_card(dev_addr) != 0 {
                        return;
                    }
                    made = names::new_board_entry_pair(bridge, rec, slot);
                    if made != 0 {
                        wr16(made + 4, old as u16);
                    }
                    if old != 0 {
                        names::widget_module_and_slot(bridge, out, out + 4);
                        names::console_printf(POOL_A + 19368, rd16(out) as i16 as i64 as u64, rd32(out + 4) as i32 as i64 as u64);
                    }
                }
            } else {
                say(POOL_A + 19440);
                made = names::make_board_entry(bridge, rec, slot, 0, 1);
                wr8(made + 3, rd8(made + 3).wrapping_add(1));
            }
        } else if id > ID_SGI5 {
            if id < ID_QLOGIC {
                if id == ID_3DLABS {
                    if rd32(seen) != 0 {
                        say(POOL_A + 19464);
                        made = names::make_board_entry(bridge, rec, slot, 0, 0);
                    } else {
                        wr32(seen, 1);
                        say(POOL_A + 19456);
                        names::pci_assign_device(bridge, rd8(rec + 5) as u64, slot, func, id, flags);
                        made = names::make_board_entry(bridge, rec, slot, 7, 0);
                    }
                } else {
                    say(POOL_A + 19464);
                    made = names::make_board_entry(bridge, rec, slot, 0, 0);
                }
            } else if id > ID_QLOGIC {
                if id == ID_ADAPTEC {
                    if verbose {
                        names::console_printf(POOL_A + 19264, slot, id, POOL_A + 19304);
                    }
                    made = names::make_board_entry(bridge, rec, slot, 25, 0);
                } else {
                    say(POOL_A + 19464);
                    made = names::make_board_entry(bridge, rec, slot, 0, 0);
                }
            } else {
                say(POOL_A + 19424);
                names::pci_assign_device(bridge, rd8(rec + 5) as u64, slot, func, id, flags);
                made = names::new_board_entry(bridge, rec, slot, 11, 0);
            }
        } else {
            say(POOL_A + 19360);
            made = names::make_board_entry(bridge, rec, slot, 22, 0);
        }
        if made != 0 {
            let a = rd16(made + 36) as u64;
            wr16(made + 36, (((two & 1) << 11) | (a & 0xf7ff)) as u16);
            let b = rd16(made + 36) as u64;
            wr16(made + 36, ((b & 0xf8ff) | ((func & 7) << 8)) as u16);
        }
    }
}

/// 0x4421c: Bridge reset: widget number into widget control, a pulse of the reset bits, the
/// per-board direct-map and arbitration set-up. `b` is the Bridge's address.
#[unsafe(export_name = "rb_fn_4421c")]
#[unsafe(link_section = ".text.fn_4421c")]
#[inline(never)]
pub unsafe extern "C" fn bridge_reset(b: u64) {
    pad_frame!(2);
    unsafe {
        let widget = (b >> 24) as u32 & 0xf;
        wr32(b + BR_WID_CONTROL, (rd32(b + BR_WID_CONTROL) & !0xf) | widget);
        let _ = rd32(b + 0x0c);
        let ctl = rd32(b + BR_WID_CONTROL);
        let id = rd32(b + BR_WID_ID);
        wr32(b + BR_WID_CONTROL, ctl & !0x0f00_0000);
        let _ = rd32(b + BR_WID_CONTROL);
        names::spin_delay(2000);
        wr32(b + BR_WID_CONTROL, ctl | 0x0f00_0000);
        let _ = rd32(b + BR_WID_CONTROL);
        wr32(b + BR_WID_ERR_CMDWORD, 0);
        names::bridge_intr_quiesce(b);
        let slot = crate::klconfig::slot_table_byte(names::local_slot_id());
        let part = (id >> 12) & 0xffff;
        wr32(b + BR_DIR_MAP, ((slot & 0xff) << 20) as u32);
        if (id >> 28 | part << 4) < 0xc0022 {
            names::console_printf(MSG + 12192);
            wr32(b + BR_ARB, 0x2ff08);
        }
        let mut wide = false;
        if (rd32(b + BR_WID_ID) >> 12) & 0xffff == PART_PIC as u32 {
            wide = (rd32(b + BR_WID_ID) >> 1) & 0x7ff == 36;
        }
        if !wide && (rd32(b + BR_WID_ID) >> 12) & 0xffff == PART_PBRIDGE as u32 {
            wide = (rd32(b + BR_WID_ID) >> 1) & 0x7ff == 36;
        }
        let rrb = if opaque_j(wide as u64) != 0 { 0x8888_9999 } else { 0xba98 };
        wr32(b + BR_RRB_MAP_0, rrb);
        wr32(b + BR_RRB_MAP_1, rrb);
        wr32(b + BR_BUS_TIMEOUT, rd32(b + BR_BUS_TIMEOUT) | 0x3ff);
        let v = rd32(b + BR_WID_LLP);
        wr32(b + BR_WID_LLP, v & 0xffff_fc00 | 0x3e0);
    }
}

/// 0x46f64: `(nasid)`: reads the part number of widget 0's identification register under the fault catcher (a fault prints a line,
/// resets the node's link state and gives 0). Part 0, 0xd000 and 0xd100 go on: 0x437e0 on the widget's base with 10, or 9 when
/// 0x44c94 gives 9, once 0x18e78 accepts it; anything else, and a refusal, give 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46f64")]
#[unsafe(link_section = ".text.fn_46f64")]
pub unsafe extern "C" fn probe_widget0(nasid: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let base = k!(0x9200_0000_0000_0000) + (nasid << 32);
        if names::set_handler(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            names::console_printf(g!(-32512) + 21320, base + 4);
            names::flush_slot(nasid, 0);
            names::set_handler_plain(rd64(&raw const saved as u64));
            return 0;
        }
        let id = rd32(base + 4);
        names::set_handler_plain(rd64(&raw const saved as u64));
        let part = (id >> 12) & 0xffff;
        if part == 0 || part == 0xd000 || part == 0xd100 {
            let n = if names::interface_nibble(nasid) == 9 { 10 } else { 9 };
            if names::port_bit5(base, n) == 0 {
                return 0;
            }
            return names::port_bit0(base, n);
        }
        0
    }
}

/// 0x50ad4: reads the local widget's ID under the fault catcher and builds its component by part number. Gives 1, or 0 for an
/// unknown part or a fault; `flags` bit 8 says the heading is printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50ad4")]
#[unsafe(link_section = ".text.ovf.fn_50ad4")]
pub unsafe extern "C" fn discover_local_widget(node: u64, flags: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let mut txt = MaybeUninit::<[u64; 1]>::uninit();
        let t = txt.as_mut_ptr() as u64;
        let (fl, quiet) = if flags & 0x100 == 0 {
            names::console_printf(POOL_A + 18664);
            if flags & 1 != 0 {
                names::console_printf(POOL_C + 1020);
            }
            (flags, false)
        } else {
            (flags & !0x100, true)
        };
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let base0 = (nasid << 32).wrapping_add(0x9200_0000_0000_0000);
        if names::set_handler(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            names::console_printf(POOL_A + 18712);
            let slot = names::local_slot_id();
            names::format_board_label(slot, t);
            names::console_printf(POOL_A + 18720, t);
            names::console_printf(POOL_A + 18792);
            names::set_handler_plain(rd64(&raw const saved as u64));
            return 0;
        }
        wr32(t + 4, rd32(base0 + 4));
        let part = (rd32(t + 4) >> 12) as u64 & 0xffff;
        names::set_handler_plain(rd64(&raw const saved as u64));
        let made = match part {
            0xc002 | 0xd002 => {
                let b = (nasid << 32).wrapping_add(0x9200_0000_0800_0000);
                wr32(t + 4, rd32(b + 4));
                Some(names::bridge_widget(b, fl))
            }
            0xc003 | 0xc013 => Some(names::build_graphics_board(base0, part, fl)),
            0xc102 => Some(names::build_gfx_widget(base0, part, fl)),
            0 | 0xd000 | 0xd100 => Some(names::build_crossbow_components(base0, fl, node, part)),
            0xc101 => None,
            _ => {
                if fl & 1 != 0 {
                    names::console_printf(POOL_A + 18840, rd32(t + 4) as i32 as i64 as u64);
                }
                return 0;
            }
        };
        if let Some(rec) = made {
            if rec != 0 {
                wr16(rec + 14, rd16(node + 14));
                let b = rd8(node + 16);
                wr64(rec + 136, node);
                wr8(rec + 16, b);
            }
        }
        if !quiet {
            names::console_printf(POOL_C + 2392);
        }
        1
    }
}

/// 0x56b9c: probes the widget at a node's I/O space and sets it up (Bridge/XBridge or xbow-class).
/// Returns -1 on a down Hub link or a caught bus error (setjmp-style fn_5aee4_l/fn_5af4c_l), else 0.
#[unsafe(export_name = "rb_fn_56b9c")]
#[unsafe(link_section = ".text.fn_56b9c")]
#[inline(never)]
pub unsafe extern "C" fn xtalk_probe_widget(nasid: u64, con: u64, probe_only: u64) -> i32 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved: u64 = 0;
        if names::set_handler((buf.as_mut_ptr() as u64), (&raw mut saved as u64)) != 0 {
            let slot_no = names::node_slot_id(nasid);
            crate::console::console_printf((slot!(S_POOL_C) + 26424) as *const u8, nasid, slot_no & 0xf);
            names::set_handler_plain(rd64(&raw mut saved as u64));
            return -1;
        }
        let hub = (nasid << 32).wrapping_add(slot!(S_REMOTE_HUB));
        let ilcsr = rd64(hub + IIO_ILCSR);
        if (ilcsr >> 12) & 2 == 0 || ((ilcsr << 53) as i64) >= 0 {
            names::set_handler_plain(rd64(&raw mut saved as u64));
            return -1;
        }
        let io = IO_SPACE + (((hub >> 32) & 0xff) << 32);
        let part = (rd32(io + 4) >> 12) & 0xffff;
        if part == 0xc002 || part == 0xd002 {
            let w = (((hub >> 32) & 0xff) << 32).wrapping_add(slot!(S_WIDGET8_SMALL));
            if names::bridge_sanity(con, w) != 0 {
                let mut a: u16 = 0;
                let mut b: u32 = 0;
                names::widget_module_and_slot(w, (&raw mut a as u64), (&raw mut b as u64));
                crate::console::console_printf((slot!(S_POOL_C) + 19616) as *const u8, rd16(&raw mut a as u64) as i16 as i64, rd32(&raw mut b as u64) as i32 as i64);
            }
            names::bridge_reset(w, con);
            let r = rd32(w + 36) as i32 as i64 as u64;
            wr32(w + 36, ((r & !0xf000) | 0x4000) as u32);
        } else if part == 0 || part == 0xd000 || part == 0xd100 {
            names::init_xbow(io, con);
            if probe_only != 0 {
                names::reset_xbow_bridges(io, con);
            }
        }
        names::set_handler_plain(rd64(&raw mut saved as u64));
        0
    }
}

/// 0x6790: `(i)`: the widget code for port `i`. A node whose slot id is class 0x50 or whose machine-type word is zero indexes its table
/// unchecked; otherwise only `i < 8` is a valid index and anything else gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06790")]
#[unsafe(link_section = ".text.fn_06790")]
pub unsafe extern "C" fn port_widget_code(i: u64) -> i64 {
    unsafe {
        let t = 0xc000_0000_1fc7_4cc8 + i * 4;
        let off = if names::local_slot_id() & 0xf0 == 0x50 {
            0x5d2c0
        } else if rd32(0x9000_0000_1000_0090) == 0 {
            0x5d270
        } else if (i as i64) < 8 {
            0x5d2a0
        } else {
            return -1;
        };
        rd32(t + off) as i32 as i64
    }
}



/// 0x37944: probes each bridge-part port behind a node's widget 0 for an I/O console; without `a4`, only the node that is the master link.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37944")]
#[unsafe(link_section = ".text.fn_37944")]
pub unsafe extern "C" fn probe_node_ports_for_console(addr: u64, out: u64, tmp: u64, a3: u64, a4: u64) {
    unsafe {
        // In the frame, as SGI keeps them, so no callee-saved register holds them across the calls.
        let keep = [out, tmp, a3];
        let k = |i: usize| read_volatile(addr_of!(keep[i]));
        let mine = names::interface_nibble((addr >> 32) & 0xff);
        if a4 == 0 && mine != names::find_master_link(addr) {
            return;
        }
        let list = names::probe_empty_keyed_list(addr);
        let mut port = names::find_port_from(addr, 0i64);
        while port >= 0 {
            if names::port_bit0(addr, (port as u64)) == 0 {
                let nasid = opaque((opaque(addr) >> 32) & 0xff);
                let id = names::read_widget_id_flag1(nasid, (port as u64));
                let part = ((id as i32 >> 12) & 0xffff) as u64;
                if id != (k!(u64::MAX) as i64 as u64) && (part == k!(PART_BRIDGE) || part == k!(PART_XBRIDGE) || part == k!(0xd102)) {
                    let base = k!(XKPHYS_UNCACHED) + (nasid << 32) + ((port as u64) << 24);
                    names::probe_bridge_console(base, k(0), k(1), k(2), list, a4);
                }
            }
            port = names::find_port_from(addr, port + 1);
        }
    }
}



/// The part numbers of the Bridge and Xbridge chips (and their later revisions) a crossbow port can lead to.
fn is_bridge_part(part: u64) -> bool {
    part == 0xc002 || part == 0xd002 || part == 0xd102 || part == 0xd112
}

/// 0x43e80: `(xbow, con)`: with the local node on the crossbow's master link, resets every Bridge or Xbridge on its ports unless its
/// widget control word already holds its own port number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43e80")]
#[unsafe(link_section = ".text.fn_43e80")]
pub unsafe extern "C" fn reset_xbow_bridges(xbow: u64, con: u64) {
    unsafe {
        let nasid = (xbow >> 32) & 0xff;
        if names::find_master_link(xbow) != names::interface_nibble(nasid) {
            return;
        }
        let mut port = names::find_port_from(xbow, 0);
        while port >= 0 {
            if names::port_bit0(xbow, (port as u64)) == 0 {
                let id = names::read_widget_id_flag1(nasid, (port as u64));
                let win = k!(IO_UNCACHED) + ((port as u64) << 24) + (nasid << 32);
                let part = opaque((id as u64) >> 12) & 0xffff;
                if id != (k!(-1i64) as i64 as u64) && (part == k!(0xc002) || part == k!(0xd002) || part == k!(0xd102) || part == k!(0xd112)) && port as u64 != rd32(win + 36) as u64 & 0xf {
                    names::bridge_reset(win, con);
                }
            }
            port = names::find_port_from(xbow, port + 1);
        }
    }
}

/// 0x43fbc: `(xbow, con)`: the crossbow's initial set-up, for the node that is on its master link (otherwise a debug line and nothing
/// else): reports the module and slot when 0x43878 asks, loads the crossbow's own registers, then sets up each port.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43fbc")]
#[unsafe(link_section = ".text.fn_43fbc")]
pub unsafe extern "C" fn init_xbow(xbow: u64, con: u64) {
    unsafe {
        let nasid = (xbow >> 32) & 0xff;
        let mine = names::interface_nibble(nasid);
        if mine != names::find_master_link(xbow) {
            names::debug_printf(POOL_A + 26488, names::find_master_link(xbow), mine);
            return;
        }
        if names::xbow_register_diag(con, xbow) != 0 {
            let name = if rd32(0x9000_0000_1000_0090) == 0 { POOL_C + 392 } else { POOL_C + 376 };
            let mut buf = MaybeUninit::<[u64; 4]>::uninit();
            names::env_lookup(nasid, name, (buf.as_mut_ptr() as u64), POOL_C + 1320, 0);
            let module = (names::parse_decimal((buf.as_ptr() as u64)) as i64);
            names::format_board_label(names::node_slot_id(nasid), (buf.as_mut_ptr() as u64));
            names::console_printf(POOL_A + 26552, module as i16 as i64, buf.as_ptr());
        }
        let _ = rd32(xbow + 0x54);
        wr32(xbow + 0x3c, 0);
        wr32(xbow + 0x34, 0);
        wr32(xbow + 0x2c, 0x4000);
        wr32(xbow + 0x44, 0);
        wr32(xbow + 0x24, 0x80);
        wr32(xbow + 0x4c, 0x03ff_0fe0);
        let mut port = names::find_port_from(xbow, 0);
        while port >= 0 {
            let mut part = 0xc101;
            if names::port_bit0(xbow, (port as u64)) == 0 {
                let id = names::read_widget_id_flag1(nasid, (port as u64));
                if id as i64 == -1 {
                    port = names::find_port_from(xbow, port + 1);
                    continue;
                }
                part = ((id >> 12) & 0xffff) as u64;
                if is_bridge_part(part) {
                    names::reset_port_link(xbow, port);
                }
            }
            names::set_widget_link_credits(xbow, port, part);
            port = names::find_port_from(xbow, port + 1);
        }
    }
}

/// 0x44bbc: `(base, port)`: whether port `port & 7` of crossbow `base` is usable: link up (bit 31 of its word at +276) with bit 5 of
/// its word at +316 set, or port 15 of a part 0xd100. A port with bit 5 set but the link down prints a warning with the port and is not usable.
#[inline(never)]
#[unsafe(export_name = "rb_fn_44bbc")]
#[unsafe(link_section = ".text.fn_44bbc")]
pub unsafe extern "C" fn xbow_port_usable(base: u64, port: u64) -> u64 {
    unsafe {
        let part = (rd32(base + 4) >> 12) & 0xffff;
        let rec = base + ((port & 7) << 6);
        if rd32(rec + 276) & 0x8000_0000 != 0 && rd32(rec + 316) & 0x20 != 0 {
            return 1;
        }
        if part == 0xd100 && port == 15 {
            return 1;
        }
        if rd32(rec + 316) & 0x20 != 0 && rd32(rec + 276) & 0x8000_0000 == 0 {
            names::console_printf(POOL_A + 20840, base, port);
        }
        0
    }
}

/// 0x46b04: `(nasid)`: when widget 0 of the node is a crossbow part (or reads 0), clears the word at +284 of the crossbow port the node's
/// interface register names.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46b04")]
#[unsafe(link_section = ".text.fn_46b04")]
pub unsafe extern "C" fn clear_local_port_flags(nasid: u64) {
    unsafe {
        let port = names::interface_nibble(nasid);
        let win = k!(IO_UNCACHED) + (nasid << 32);
        let part = || opaque(rd32(win + 4) as u64 >> 12) & 0xffff;
        if part() == 0 || part() == 0xd000 || part() == 0xd100 {
            names::clear_slot(win, port);
        }
    }
}

/// 0x43530: `(base, port, key)`: sets bits 21:18 of the word at +268 of port block `port & 7` to the credit count the code table
/// holds for `key`; a key the table lacks prints a warning and uses 2.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43530")]
#[unsafe(link_section = ".text.fn_43530")]
pub unsafe extern "C" fn set_port_link_credits(base: u64, port: u64, key: u64) {
    unsafe {
        let mut slot = [base, port, key];
        let slot = &mut slot as *mut [u64; 3];
        let mut credits = 2u32;
        let entry = names::lookup_code_table_entry(key);
        if entry == 0 {
            names::console_printf(POOL_A + 0x51d0, read_volatile(addr_of!((*slot)[2])));
        } else {
            credits = rd32(entry + 4);
        }
        let word = read_volatile(addr_of!((*slot)[0])) + ((read_volatile(addr_of!((*slot)[1])) & 7) << 6) + 268;
        wr32(word, (rd32(word) & !0x7c_0000) | (credits << 18));
    }
}



/// 0x435bc: `(xbow, port, kind)`: sets the link credits of crossbow port `port` (0x43530), then the credit field of the peer's control word
/// in the code table's mask and shift for `kind` (or the Hub's field for 0xc101), at one level for revision 2 or older and another after;
/// 0xd102 also sets it at +0x800000; waits 1 ms.
#[inline(never)]
#[unsafe(export_name = "rb_fn_435bc")]
#[unsafe(link_section = ".text.fn_435bc")]
pub unsafe extern "C" fn set_widget_link_credits(xbow: u64, port: u64, kind: u64) {
    unsafe {
        let id = rd32(xbow + 4);
        let part = (id >> 12) & 0xffff;
        let mut rev = id >> 28;
        if part == 0xd000 || part == 0xd100 {
            rev += 5;
        }
        set_port_link_credits(xbow, port, kind);
        let nasid = (xbow >> 32) & 0xff;
        if kind == 0xc101 {
            names::ii_wcr_set_field(nasid, if rev >= 3 { 4 } else { 3 });
            return;
        }
        let mut level = 4u32;
        if part == 0 && rev < 3 {
            level = 3;
        }
        let entry = names::lookup_code_table_entry(kind);
        let (mask, shift) = if entry == 0 {
            names::console_printf(POOL_A + 21024, kind, 0xf000u64, 12u64);
            (0xf000u32, 12u32)
        } else {
            (rd32(entry + 8), rd32(entry + 12))
        };
        let v = (level << (shift & 31)) & mask;
        let word = 0x9200_0000_0000_0000 + (port << 24) + (nasid << 32) + 36;
        wr32(word, v | (rd32(word) & !mask));
        if kind == 0xd102 {
            let word = word + 0x80_0000;
            wr32(word, v | (rd32(word) & !mask));
        }
        names::delay_unless_flagged(1000);
    }
}

/// 0x43758: `(xbow, port)`: writes the reset value to port `port & 7`'s control word (+268), clears the words at +284, +292 and +308,
/// then polls bit 31 of the word at +276 up to 100 times, 10 us apart.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43758")]
#[unsafe(link_section = ".text.fn_43758")]
pub unsafe extern "C" fn reset_port_link(xbow: u64, port: u64) {
    unsafe {
        let blk = xbow + ((port & 7) << 6);
        let _ = rd32(blk + 300);
        wr32(blk + 268, 0x8_0000);
        wr32(blk + 284, 0);
        wr32(blk + 292, 0);
        wr32(blk + 308, 0);
        let mut n = 0u32;
        while n != 100 {
            if rd32(blk + 276) & 0x8000_0000 != 0 {
                return;
            }
            names::delay_unless_flagged(10);
            n += 1;
        }
    }
}
