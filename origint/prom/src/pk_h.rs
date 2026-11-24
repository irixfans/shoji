//! Work package h (flash 0x371ac-0x3e07c): Crosstalk widget and PCI probing for the I/O console,
//! the junk-bus I2C arbiter, small string helpers, L1 display digits and the 1-wire ROM read.
//! Behaviour: docs/research/specs/spec-ip27prom-h.md.

use crate::hw::{rd16, rd32, rd64, wr16, wr32, wr64, wr8};
use core::mem::MaybeUninit;
use core::ptr::{read_volatile, write_volatile};

const FLASH: u64 = 0xc000_0000_1fc0_0000;

// Widget and bridge registers, relative to a widget window.
const WIDGET_ID: u64 = 0x04;
const BRIDGE_INT_ENABLE_LO: u64 = 0x10c;
const BRIDGE_INT_RST_STAT_LO: u64 = 0x114;
const BRIDGE_INT_HOST_ERR_LO: u64 = 0x12c;
const PIC_INT_ENABLE: u64 = 0x108;
const PIC_INT_RESET: u64 = 0x110;
const PCI_CFG_SLOT_BASE: u64 = 0x2_0000;
const PCI_CFG_SLOT_STRIDE: u64 = 0x1000;
const PCI_CFG_STATUS_CMD: u64 = 0x04;
const PCI_CFG_CLASS_REV: u64 = 0x08;
const PCI_CFG_BAR0: u64 = 0x10;

// SGI's code finds its constants through a pointer table addressed from gp (flash 0xe5028).
const GP_STRINGS_A: i64 = -31184; // string pool at flash 0x6dfe8
const GP_STRINGS_B: i64 = -31200; // string pool at flash 0x65fe8
const GP_STRINGS_C: i64 = -31216; // string pool at flash 0x5dfe8
const GP_HUB_IIO_WCR: i64 = -30208; // 0x9200000001c00020: IIO_WCR through the node alias
const GP_WIDGET_8: i64 = -30200; // 0x9200000008000000: widget 8's window
const GP_HUB_PI: i64 = -30856; // 0x9200000001800000: PI block through the node alias
const GP_HUB_JUNK_UART: i64 = -30784; // 0x9200000001a20000: junk-bus UART (data +0, status +8)
const PI_CPU_NUM: u64 = 0x20;
const JUNK_UART_STATUS: u64 = 0x8;
const XKPHYS_UNCACHED: u64 = 0x9200_0000_0000_0000;

// Part numbers in the widget id word, bits 27:12; manufacturer is bits 11:1.
const PART_BRIDGE: u64 = 0xc002;
const PART_XBRIDGE: u64 = 0xd002;
const PART_PIC0: u64 = 0xd102;
const PART_PIC1: u64 = 0xd112;
const PART_NODE0: u64 = 0xd000;
const PART_NODE1: u64 = 0xd100;
const MFG_SGI: u32 = 36;

// PCI ids (device << 16 | vendor).
const PCI_ID_IOC3: u32 = 0x0003_10a9;
const PCI_ID_QLOGIC: u32 = 0x1020_1077;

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
#[inline(always)]
unsafe fn pool_b(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_B>() + (flash - 0x65fe8) }
}
#[inline(always)]
unsafe fn pool_c(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_C>() + (flash - 0x5dfe8) }
}
macro_rules! S_BAD_ID_LSB { () => { pool_a(0x71e80) }; }
macro_rules! S_BAD_ID { () => { pool_a(0x71eb0) }; }
macro_rules! S_GLC_PCIID { () => { pool_a(0x72d08) }; }
macro_rules! S_NO_IOC3_WARN { () => { pool_a(0x72d28) }; }
macro_rules! S_DIAG_NAME { () => { pool_a(0x6ff00) }; }
macro_rules! S_DIAG_EXC { () => { pool_a(0x6ff10) }; }
macro_rules! S_ERRSTATE_BEGIN { () => { pool_b(0x6a1e0) }; }
macro_rules! S_ERRSTATE_END { () => { pool_b(0x6a210) }; }
macro_rules! S_TOOK_EXC { () => { pool_a(0x6ff40) }; }
macro_rules! S_RUNNING { () => { pool_a(0x6ff58) }; }
macro_rules! S_QLOGIC { () => { pool_a(0x6ff88) }; }
macro_rules! S_DEVICE_LINE { () => { pool_a(0x6ff98) }; }
macro_rules! S_CMD_MISCOMPARE { () => { pool_a(0x6fff8) }; }
macro_rules! S_BAR_MISCOMPARE { () => { pool_a(0x70078) }; }
macro_rules! S_NO_IOC3 { () => { pool_a(0x70150) }; }
macro_rules! S_QLOGIC_COUNT { () => { pool_a(0x70178) }; }
macro_rules! S_SPACE { () => { pool_a(0x701b8) }; }
macro_rules! S_UNKNOWN { () => { pool_b(0x6ccc8) }; }
macro_rules! S_IOC3 { () => { pool_c(0x5dff8) }; }
macro_rules! S_DSC { () => { pool_b(0x6c5b8) }; }
macro_rules! S_EXC_PROBING { () => { pool_a(0x72c18) }; }
macro_rules! S_NO_CONSOLE { () => { pool_a(0x72c58) }; }
macro_rules! S_BRIDGE_SANITY { () => { pool_a(0x72c88) }; }
macro_rules! S_LASER { () => { pool_a(0x72cc0) }; }
macro_rules! S_IO6_SANITY { () => { pool_a(0x72cc8) }; }
// Tables in SGI's image that the 1-wire CRC code indexes: CRC-16 parity nibbles, CRC-8.
const CRC16_NIBBLES: u64 = FLASH + 0xd9720;
const CRC8_TABLE: u64 = FLASH + 0xd9620;

unsafe extern "C" {
    fn fn_57844(fmt: u64, ...) -> i64;
    fn fn_581b4(dst: u64, fmt: u64, a: u64, b: u64) -> i64;
    fn fn_5aee4(buf: u64, old: u64) -> i64;
    fn fn_5af4c(old: u64);
    fn fn_5ad4c() -> u64;
    fn fn_05ea8(node: u64) -> u64;
    fn fn_5485c(node: u64) -> u64;
    fn fn_40368(win: u64, slot: u64, off: u64, widget: u64, out: u64, one: u64) -> i64;
    fn fn_3f6b8(win: u64, a1: u64, slot: u64, a3: u64) -> u64;
    fn fn_3f410(addr: u64) -> i64;
    fn fn_27bdc(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64;
    fn fn_3ecfc();
    fn fn_3ecb8();
    fn fn_3ec74(begin: u64, end: u64);
    fn fn_58a40(name: u64, code: u64, text: u64);
    fn fn_548b0(name: u64, flags: u64);
    fn fn_444b0(a0: u64, a1: u64) -> i64;
    fn fn_443d0(win: u64, half: u64, word: u64);
    fn fn_41990(src: u64, dst: u64);
    fn fn_41538(s: u64, end: u64, base: u64) -> i64;
    fn fn_57afc(dst: u64, byte: u64, n: u64) -> u64;
    fn fn_4421c(win: u64, flags: u64);
    fn fn_4667c(dst: u64, n: u64);
    fn fn_549b8() -> u64;
    fn fn_54924(a0: u64, buf: u64);
    fn fn_549dc(dst: u64, src: u64, n: u64);
    fn fn_37944(addr: u64, out: u64, tmp: u64, a3: u64, a4: u64);
    fn fn_03f98() -> *const u64;
    fn fn_04010() -> u64;
    fn fn_26244(a0: u64) -> u64;
    fn fn_541c0(p: u64, a1: u64) -> i64;
    fn fn_53f34(p: u64, a1: u64, a2: u64, a3: u64) -> i64;
    fn fn_54e20(s: u64) -> u64;
    fn fn_1ad18(st: u64) -> i64;
    fn fn_1acec(port: u64) -> i64;
    fn fn_18ac8(port: u64, bit: u64) -> i64;
    fn fn_18b08(port: u64) -> i64;
    fn fn_4cf50(dst: u64, src: u64) -> u64;
    fn fn_045bc(n: u64);
}

/// The low 32 bits of `x`, zero-extended (SGI's dsll32/dsrl32 pair).
#[inline(always)]
fn zext32(x: u64) -> u64 {
    let r: u64;
    unsafe { core::arch::asm!("dsll32 {r}, {x}, 0", "dsrl32 {r}, {r}, 0", r = out(reg) r, x = in(reg) x, options(nomem, nostack, preserves_flags, pure)) };
    r
}

/// Byte at `p`, read through the aligned word the way SGI's string loops do.
#[inline(always)]
unsafe fn byte_via_word(p: u64) -> u32 {
    unsafe { (rd32(p & !3) << (((p & 3) << 3) as u32)) >> 24 }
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
            wr32(w + BRIDGE_INT_RST_STAT_LO, 0xffff);
        }
        wr32(w + BRIDGE_INT_HOST_ERR_LO, 0);
    }
}

/// strncmp that loads whole words; returns -1, 0 or 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3726c")]
#[unsafe(link_section = ".text.fn_3726c")]
pub unsafe extern "C" fn strncmp_words(a: u64, b: u64, n: u64) -> i64 {
    unsafe {
        if n == 0 {
            return 0;
        }
        let end = a + n;
        let (mut a, mut b) = (a, b);
        loop {
            let ca = byte_via_word(a);
            let cb = byte_via_word(b);
            a += 1;
            b += 1;
            if ca == 0 && cb == 0 {
                return 0;
            }
            if ca < cb {
                return -1;
            }
            if cb < ca {
                return 1;
            }
            if a == end {
                return 0;
            }
        }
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
            fn_57844(S_BAD_ID_LSB!(), name);
        }
        let part = ((id >> 12) & 0xffff) as u64;
        if part != PART_BRIDGE && part != PART_XBRIDGE && part != PART_PIC0 && part != PART_PIC1 {
            bad += 1;
            fn_57844(S_BAD_ID!(), name, PART_BRIDGE, PART_XBRIDGE, PART_PIC0, PART_PIC1, part);
        }
        if bad != 0 { -1 } else { part as i64 }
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
                    fn_3f6b8(win, a1, slot, a4);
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

/// Probes the PCI slots behind a bridge, compares each known device's command/status and BAR0
/// with their reset values (unless `flags` bit 6), resets BAR0, and counts IOC3 and Qlogic
/// devices. Returns 0, 53 after mismatches or 82 after an exception.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37594")]
#[unsafe(link_section = ".text.ovf.fn_37594")]
pub unsafe extern "C" fn io_config_space_diag(flags: u64, win: u64) -> i64 {
    unsafe {
        let mode = flags & 0xf;
        if mode == 2 {
            return 0;
        }
        let mut jmp = MaybeUninit::<[u64; 13]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        if fn_5aee4(jmp.as_mut_ptr() as u64, old.as_mut_ptr() as u64) != 0 {
            fn_57844(S_DIAG_EXC!(), S_DIAG_NAME!());
            fn_3ecfc();
            fn_3ecb8();
            fn_3ec74(S_ERRSTATE_BEGIN!(), S_ERRSTATE_END!());
            fn_58a40(S_DIAG_NAME!(), 82, S_TOOK_EXC!());
            fn_5af4c(read_volatile(old.as_ptr()));
            return 82;
        }
        let name = S_DIAG_NAME!();
        if flags & 1 != 0 {
            fn_57844(S_RUNNING!(), name, win);
        }
        let write_mode = flags & 0x40;
        let verbose = flags & 0x10;
        let widget = (win >> 24) & 0xff;
        let mut ioc3_count: i64 = 0;
        let mut qlogic_count: i64 = 0;
        let mut errors: u64 = 0;
        let mut cfg = win + PCI_CFG_SLOT_BASE;
        let mut slot = 0u64;
        while slot != 8 {
            let mut res: u32 = 0;
            if fn_40368(win, slot, 0, widget, &mut res as *mut u32 as u64, 1) != 0 {
                let id = read_volatile(&res);
                let known;
                let kind;
                let mut bar_exp = 0u32;
                let mut cmd_exp = 0u32;
                if id == PCI_ID_IOC3 {
                    known = true;
                    kind = S_IOC3!();
                    cmd_exp = 0x0280_0000;
                    ioc3_count += 1;
                } else if id == PCI_ID_QLOGIC {
                    known = true;
                    kind = S_QLOGIC!();
                    bar_exp = 1;
                    cmd_exp = 0x0200_0000;
                    qlogic_count += 1;
                } else {
                    known = false;
                    kind = S_UNKNOWN!();
                }
                if verbose != 0 || mode == 3 {
                    let rev = rd32(cfg + PCI_CFG_CLASS_REV) as i32 as i64 as u64;
                    fn_57844(S_DEVICE_LINE!(), name, slot, kind, id as i32 as i64 as u64, 0xff_ffff & rev);
                }
                if known {
                    if write_mode == 0 {
                        let cmd = rd32(cfg + PCI_CFG_STATUS_CMD);
                        if cmd != cmd_exp {
                            errors += 1;
                            fn_57844(
                                S_CMD_MISCOMPARE!(),
                                name,
                                slot,
                                kind,
                                cmd_exp as u64,
                                cmd as i32 as i64 as u64,
                                cmd_exp as u64,
                            );
                        }
                        let bar = rd32(cfg + PCI_CFG_BAR0);
                        if bar != bar_exp {
                            errors += 1;
                            fn_57844(S_BAR_MISCOMPARE!(), name, slot, kind, bar_exp as u64, bar as i32 as i64 as u64);
                        }
                    }
                    wr32(cfg + PCI_CFG_BAR0, bar_exp);
                }
            }
            slot += 1;
            cfg += PCI_CFG_SLOT_STRIDE;
        }
        if ioc3_count == 0 {
            fn_57844(S_NO_IOC3!(), name);
            errors += 1;
        }
        if qlogic_count <= 0 {
            fn_57844(S_QLOGIC_COUNT!(), name, qlogic_count as u64, 1);
            errors += 1;
        }
        fn_5af4c(read_volatile(old.as_ptr()));
        if errors != 0 {
            fn_58a40(name, 53, S_SPACE!());
            return 53;
        }
        if verbose != 0 || mode == 3 {
            fn_548b0(name, flags);
        }
        0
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
        let half = || (read_volatile(pair.as_ptr() as *const u16) as i16) as i64 as u64;
        let word = || read_volatile((pair.as_ptr() as *const u32).add(1)) as i32 as i64 as u64;
        if rd64(gp_ptr::<GP_HUB_IIO_WCR>() + (nasid << 32)) & (1 << 17) == 0 && fn_444b0(flags, win) != 0 {
            fn_443d0(win, pair_p, pair_p + 4);
            fn_57844(S_BRIDGE_SANITY!(), half(), word());
        }
        write_volatile(name_p as *mut u8, 0);
        fn_41990(win + 180, name_p);
        let kind = fn_41538(name_p, end.as_mut_ptr() as u64, 0);
        find_keyed_field(name_p, S_LASER!(), laser_p);
        let w24 = (win >> 24) & 0xff;
        if kind == 33 || (kind == 113 && w24 == 15) || (kind == 119 && w24 == 12) {
            if io_config_space_diag(flags, win) != 0 {
                fn_443d0(win, pair_p, pair_p + 4);
                fn_57844(S_IO6_SANITY!(), half(), word());
            }
            wr64(out + 40, fn_57afc(laser_p, 0, 16));
        }
        if a5 == 0 {
            fn_4421c(win, flags);
        }
        if kind == 33 || kind == 113 || kind == 119 {
            find_ioc3(win, kind as u64, out, a2, flags, a4);
        }
    }
}

/// Looks for an I/O console behind a node's widget 0 and fills `out`: the Crosstalk bridges go
/// to `probe_bridge_console`, the node-controller parts to the other prober. An exception while
/// reading widget 0's id prints a warning.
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
        fn_4667c(tmp_p, 56);
        if fn_5aee4(jmp.as_mut_ptr() as u64, old.as_mut_ptr() as u64) != 0 {
            fn_54924(fn_549b8(), when.as_mut_ptr() as u64);
            fn_57844(S_EXC_PROBING!(), when.as_mut_ptr() as u64);
            fn_57844(S_NO_CONSOLE!());
            fn_5af4c(read_volatile(old.as_ptr()));
            return;
        }
        let node = ((win >> 32) & 0xff) << 32;
        let widget0 = XKPHYS_UNCACHED + node;
        let part = ((rd32(widget0 + WIDGET_ID) >> 12) & 0xffff) as u64;
        fn_5af4c(read_volatile(old.as_ptr()));
        if part == PART_BRIDGE || part == PART_XBRIDGE {
            probe_bridge_console(gp_ptr::<GP_WIDGET_8>() + node, out, tmp_p, a2, u64::MAX, a4);
        } else if part == 0 || part == PART_NODE0 || part == PART_NODE1 {
            fn_37944(widget0, out, tmp_p, a2, a4);
        }
        if rd64(out) == 0 && a3 != 0 {
            fn_549dc(out, tmp_p, 56);
        }
    }
}

/// Calls the hook function whose pointer lives in the first doubleword the hook-table accessor
/// returns, if it is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37df0")]
#[unsafe(link_section = ".text.fn_37df0")]
pub unsafe extern "C" fn call_hook(a0: u64) {
    unsafe {
        let arg = a0;
        if read_volatile(fn_03f98()) != 0 {
            let f: unsafe extern "C" fn(u64) = core::mem::transmute(read_volatile(fn_03f98()));
            f(read_volatile(&arg));
        }
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_37e30")]
#[unsafe(link_section = ".text.fn_37e30")]
pub unsafe extern "C" fn call_with_display() -> u64 {
    unsafe { fn_26244(fn_04010()) }
}

/// Formats "dsc POS CHAR" into the L1 display buffer at `p + 440` and sends it; returns the first
/// negative status or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_38f24")]
#[unsafe(link_section = ".text.fn_38f24")]
pub unsafe extern "C" fn display_char(p: u64, pos: u64, ch: u64) -> i64 {
    unsafe {
        fn_581b4(p + 440, S_DSC!(), pos, ch);
        let r = fn_541c0(p, 0);
        if r < 0 {
            return r;
        }
        let r = fn_53f34(p, 0, 0, 0);
        if r < 0 {
            return r;
        }
        0
    }
}

/// Displays one hex digit; the case of a-f follows `upper` being zero (A-F) or not (a-f).
#[inline(never)]
#[unsafe(export_name = "rb_fn_38f98")]
#[unsafe(link_section = ".text.fn_38f98")]
pub unsafe extern "C" fn display_hex_digit(p: u64, pos: u64, digit: i32, upper: u64) -> i64 {
    unsafe {
        let ch = if digit < 10 {
            digit.wrapping_add(48)
        } else {
            let base: i32 = if upper == 0 { 65 } else { 97 };
            digit.wrapping_add(base).wrapping_sub(10)
        };
        let r = display_char(p, pos, ch as i64 as u64);
        core::arch::asm!("", options(nostack, preserves_flags)); // no tail call: SGI keeps a 16-byte frame
        r
    }
}

/// Reads one character-timeout-free byte from the junk-bus UART: waits for the bus-free code
/// pair of the node's I2C master; returns -11 (no L1), -4 (timeout), or 0/1 for the code seen.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3978c")]
#[unsafe(link_section = ".text.ovf.fn_3978c")]
pub unsafe extern "C" fn i2c_arb(node: u64, allow: u64, out: u64) -> i64 {
    unsafe {
        let start = fn_5ad4c();
        if fn_05ea8(node) == 0 {
            return -11;
        }
        let nshift = node << 32;
        let x1 = fn_5485c(node) & 0xf;
        let e1 = rd64(gp_ptr::<GP_HUB_PI>() + PI_CPU_NUM + nshift).wrapping_add((x1 + x1) as u32 as u64).wrapping_add(222);
        let x2 = fn_5485c(node) & 0xf;
        let e2 = rd64(gp_ptr::<GP_HUB_PI>() + PI_CPU_NUM + nshift).wrapping_add((x2 + x2) as u32 as u64).wrapping_add(230);
        let deadline = start.wrapping_add(allow);
        let uart = gp_ptr::<GP_HUB_JUNK_UART>() + nshift;
        loop {
            if rd64(uart + JUNK_UART_STATUS) & 1 != 0 {
                let d = rd64(uart) & 0xff;
                if d != e1 && d != e2 {
                    break;
                }
            }
            if deadline < fn_5ad4c() {
                return -4;
            }
        }
        loop {
            if out != 0 {
                wr64(out, fn_5ad4c());
            }
            let seen = loop {
                if rd64(uart + JUNK_UART_STATUS) & 1 != 0 {
                    let d = rd64(uart) & 0xff;
                    if d == e1 {
                        break e1;
                    }
                    if d == e2 {
                        break e2;
                    }
                }
                if deadline < fn_5ad4c() {
                    return -4;
                }
            };
            let stable_until = fn_5ad4c().wrapping_add(250);
            loop {
                if rd64(uart + JUNK_UART_STATUS) & 1 == 0 {
                    break;
                }
                if rd64(uart) & 0xff != seen {
                    break;
                }
                let t = fn_5ad4c();
                if deadline < t {
                    return -4;
                }
                if stable_until < t {
                    return (seen & 8 != 0) as i64;
                }
            }
        }
    }
}

/// Fills a reader record: two counters cleared, then pointer and length; calls its start hook.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e054")]
#[unsafe(link_section = ".text.fn_3e054")]
pub unsafe extern "C" fn reader_init(st: u64, ptr: u64, len: u64) -> i64 {
    unsafe {
        wr32(st + 20, 0);
        wr32(st + 16, 0);
        wr64(st + 8, len);
        wr64(st, ptr);
        fn_1ad18(st)
    }
}

// 0x3a980: reads a token through a reader record (spec-ip27prom-h.md). Hand assembly: a Rust frame of 128
// bytes would move the stack depth that fn_3e054 and fn_1b180 run at, since SGI's frame is 112.
core::arch::global_asm!(
    ".section .text.fn_3a980,\"ax\"",
    ".set noreorder",
    ".set noat",
    ".global fn_3a980",
    "fn_3a980:",
    "move $1, $5",
    "daddiu $29, $29, -112",
    "sb $0, 0($6)",
    "move $2, $4",
    "daddiu $4, $29, 0",
    "move $5, $2",
    "sd $16, 96($29)",
    "move $16, $6",
    "sd $31, 104($29)",
    "jal fn_3e054",
    "move $6, $1",
    "bltz $2, 2f",
    "nop",
    "daddiu $4, $29, 0",
    "1:",
    "jal fn_1b180",
    "move $5, $16",
    "beqz $2, 1b",
    "daddiu $4, $29, 0",
    "2:",
    "ld $31, 104($29)",
    "ld $16, 96($29)",
    "jr $31",
    "daddiu $29, $29, 112",
);

/// strcat: appends `src` to `dst` and returns `dst`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3aaf0")]
#[unsafe(link_section = ".text.fn_3aaf0")]
pub unsafe extern "C" fn strcat_bytes(dst: u64, src: u64) -> u64 {
    unsafe {
        let keep = dst;
        let mut end = dst;
        if read_volatile(end as *const u8) != 0 {
            loop {
                let c = read_volatile((end + 1) as *const u8);
                end += 1;
                if c == 0 {
                    break;
                }
            }
        }
        fn_4cf50(end, src);
        read_volatile(&keep)
    }
}

/// Shows `v` as two hex digits at display columns 2n-1 and 2n.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bc04")]
#[unsafe(link_section = ".text.ovf.fn_3bc04")]
pub unsafe extern "C" fn display_hex_byte(n: i32, v: u64) -> i64 {
    unsafe {
        let (n, v) = (n, v);
        display_hex_digit(
            fn_04010(),
            read_volatile(&n).wrapping_add(read_volatile(&n)).wrapping_sub(1) as i64 as u64,
            ((read_volatile(&v) >> 4) & 0xf) as i32,
            0,
        );
        display_hex_digit(
            fn_04010(),
            read_volatile(&n).wrapping_add(read_volatile(&n)) as i64 as u64,
            (read_volatile(&v) & 0xf) as i32,
            0,
        )
    }
}

/// Copies `len` bytes of `src` starting at index `start` into `dst` one at a time with a
/// 200-unit pause after each; refuses ranges ending at or above 32759.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c674")]
#[unsafe(link_section = ".text.ovf.fn_3c674")]
pub unsafe extern "C" fn copy_substring(src: u64, start: i32, len: i32, dst: u64) -> u64 {
    unsafe {
        let end = start.wrapping_add(len);
        if end >= 32759 {
            wr8(dst, 0);
            return 0;
        }
        if len != 0 {
            let mut i = start;
            let mut d = dst;
            loop {
                let b = byte_at(src, i as i64 as u64);
                wr8(d, b as u8);
                fn_045bc(200);
                i = i.wrapping_add(1);
                d += 1;
                if end == i {
                    break;
                }
            }
        }
        let term = dst + zext32(len as i64 as u64);
        wr8(term, 0);
        term
    }
}

/// `p[idx]`, or 0 when `p` is null; `idx` is taken as 32 bits.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c720")]
#[unsafe(link_section = ".text.ovf.fn_3c720")]
pub unsafe extern "C" fn byte_at(p: u64, idx: u64) -> u64 {
    unsafe {
        let mut r = 0;
        if p != 0 {
            r = read_volatile((p + zext32(idx)) as *const u8) as u64;
        }
        r
    }
}

/// Finds `key:value` in a `;`-separated list; copies up to 31 value bytes into `out` and returns
/// the start of the next entry, or 0 when there is none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3da74")]
#[unsafe(link_section = ".text.ovf.fn_3da74")]
pub unsafe extern "C" fn find_keyed_field(list: u64, key: u64, out: u64) -> u64 {
    unsafe {
        let klen = fn_54e20(key) as i32 as i64 as u64;
        if out != 0 {
            wr8(out, 0);
        }
        let mut p = list;
        if read_volatile(p as *const u8) == 0 {
            return 0;
        }
        loop {
            if strncmp_words(p, key, klen) == 0 {
                let q = p.wrapping_add(klen);
                if read_volatile(q as *const u8) == b':' {
                    let mut src = q + 1;
                    let mut n = 0i32;
                    let first = read_volatile(src as *const u8);
                    if first != 0 && first != b';' {
                        let mut dst = out;
                        let limit = out + 31;
                        loop {
                            wr8(dst, read_volatile(src as *const u8));
                            let next = read_volatile((src + 1) as *const u8);
                            n += 1;
                            src += 1;
                            dst += 1;
                            if next == 0 || next == b';' || dst >= limit {
                                break;
                            }
                        }
                    }
                    wr8(out.wrapping_add(n as i64 as u64), 0);
                    return if read_volatile(src as *const u8) == 0 { 0 } else { src + 1 };
                }
            }
            let mut c;
            loop {
                c = read_volatile(p as *const u8);
                if c == 0 {
                    break;
                }
                p += 1;
                if c == b';' {
                    c = read_volatile(p as *const u8);
                    break;
                }
            }
            if c == 0 {
                return 0;
            }
        }
    }
}

/// One step of the 1-wire CRC-16 over `byte`, updating the halfword at `crc`; the halfword is
/// stored three times as SGI's step stores it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3dd68")]
#[unsafe(link_section = ".text.fn_3dd68")]
pub unsafe extern "C" fn onewire_crc16_step(byte: u64, crc: u64) {
    unsafe {
        let c = rd16(crc) as u32;
        let idx = (byte as u32 ^ (c & 0xff)) & 0xff;
        let lo = rd32(CRC16_NIBBLES + 4 * (idx & 0xf) as u64);
        let hi = rd32(CRC16_NIBBLES + 4 * (idx >> 4) as u64);
        let mut v = c >> 8;
        wr16(crc, v as u16);
        if hi ^ lo != 0 {
            v ^= 0xc001;
            wr16(crc, v as u16);
        }
        wr16(crc, (v ^ (idx << 6) ^ (idx << 7)) as u16);
    }
}

/// Reads eight bits from a 1-wire port, least significant first; a negative bit read aborts.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ddf0")]
#[unsafe(link_section = ".text.fn_3ddf0")]
pub unsafe extern "C" fn onewire_read_byte(port: u64) -> i64 {
    unsafe {
        let mut acc: i64 = 0;
        let mut i = 0u32;
        while i != 8 {
            let bit = fn_1acec(port);
            if bit < 0 {
                return bit;
            }
            acc |= ((bit as i32) << i) as i64;
            i += 1;
        }
        acc
    }
}

/// Writes the eight bits of `byte` to a 1-wire port, least significant first; stops at a
/// negative status.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3de5c")]
#[unsafe(link_section = ".text.fn_3de5c")]
pub unsafe extern "C" fn onewire_write_byte(port: u64, byte: u64) -> i64 {
    unsafe {
        let mut i = 0u32;
        while i != 8 {
            let r = fn_18ac8(port, (byte & (1u64 << i)) & 0xff);
            if r < 0 {
                return r;
            }
            i += 1;
        }
        0
    }
}

/// Reads a 1-wire ROM code through the port record and checks its CRC-8; stores the six serial
/// bytes (reversed), the family code and the CRC byte through the non-null pointers. Returns 0, the
/// reset failure, or 3 for a bad CRC.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ded8")]
#[unsafe(link_section = ".text.fn_3ded8")]
pub unsafe extern "C" fn onewire_read_rom(port: u64, serial: u64, family: u64, crc: u64) -> i64 {
    unsafe {
        let r = fn_18b08(port);
        if r != 0 {
            return r;
        }
        let mut rom = MaybeUninit::<[u8; 8]>::uninit();
        let rom_p = rom.as_mut_ptr() as *mut u8;
        let mut i = 0usize;
        while i != 8 {
            write_volatile(rom_p.add(i), 0);
            i += 1;
        }
        let mut n = 0u64;
        while n != 64 {
            let bit = read_volatile((port + 32 + n) as *const u8);
            let slot = rom_p.add((n >> 3) as usize);
            let b = read_volatile(slot);
            write_volatile(slot, (b >> 1) | (bit << 7));
            n += 1;
        }
        let mut c: u32 = 0;
        let mut k = 0usize;
        while k != 8 {
            c = byte_via_word(CRC8_TABLE + (read_volatile(rom_p.add(k)) as u32 ^ c) as u64) & 0xff;
            k += 1;
        }
        if c != 0 {
            return 3;
        }
        let rb = |i: usize| read_volatile(rom_p.add(i));
        let fam = rb(0);
        let crc_byte = rb(7);
        if serial != 0 {
            wr8(serial, rb(6));
            wr8(serial + 5, rb(1));
            let (s5, s4, s3, s2) = (rb(5), rb(4), rb(3), rb(2));
            wr8(serial + 4, s2);
            wr8(serial + 3, s3);
            wr8(serial + 2, s4);
            wr8(serial + 1, s5);
        }
        if family != 0 {
            wr8(family, fam);
        }
        if crc != 0 {
            wr8(crc, crc_byte);
        }
        0
    }
}
