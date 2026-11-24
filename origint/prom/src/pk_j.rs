//! Work package j: flash 0x4421c to 0x474a8. The Bridge power-on sanity diagnostic and reset set-up,
//! the Hub I/O-interface (II) register helpers, two slot-code lookups and the byte fill.

use crate::hw::{rd32, rd64, wr32, wr64};
use core::arch::asm;
use core::mem::MaybeUninit;

// Hub register windows. A node's registers are reached at `nasid << 32` added to these bases.
const II_BASE: u32 = 0x01c0_0000; // I/O interface registers (II), the node-indexed alias
const PI_BASE: u32 = 0x0180_0000; // processor interface registers (PI)
const II_IBLS_0: u32 = 0x01c1_0000; // II block at +0x410000
const II_IBLS_1: u32 = 0x01c2_0000; // II block at +0x420000
const II_BLOCK_3: u32 = 0x01c3_0000; // II block at +0x430000, not named in chips
const FLASH_HUB_MACHINE_TYPE: u64 = 0x9000_0000_1000_0090; // nonzero on an Origin 200
const FLASH_HUB_CONFIG_FLAGS: u64 = 0x9000_0000_1000_00a8; // bit 0 clear on a deskside

// II registers (offset in the II block; chips lists them at 0x400000 plus this).
const IIO_WCR: u64 = 0x20;
const IIO_ILAPR: u64 = 0x100;
const IIO_IOWA: u64 = 0x110;
const IIO_IIWA: u64 = 0x118;
const IIO_ILCSR: u64 = 0x128;
const IIO_ILLR: u64 = 0x130;
const IIO_IGFX_0: u64 = 0x140;
const IIO_IGFX_1: u64 = 0x148;
const IIO_TTE_0: u64 = 0x160; // translation table entries 0 to 6, 8 bytes apart
const IIO_IOPRB_0: u64 = 0x198; // then ioprb 8 to f, 8 bytes apart
const IIO_PRTE_0: u64 = 0x308; // 8 entries

// PI registers.
const PI_IO_PROTECT: u64 = 0x10;
const PI_INT_PEND_MOD: u64 = 0x90;
const PI_INT_PEND0: u64 = 0x98;

// Bridge registers: 32-bit values in the low word of each 8-byte slot (offset + 4).
const BR_WID_ID: u64 = 0x04;
const BR_WID_STAT: u64 = 0x0c;
const BR_WID_CONTROL: u64 = 0x24;
const BR_WID_REQ_TIMEOUT: u64 = 0x2c;
const BR_WID_INT_UPPER: u64 = 0x34;
const BR_WID_INT_LOWER: u64 = 0x3c;
const BR_WID_ERR_CMDWORD: u64 = 0x44;
const BR_WID_LLP: u64 = 0x4c;
const BR_SCRATCH_7C: u64 = 0x7c; // slot 0x78, not named in chips
const BR_DIR_MAP: u64 = 0x84;
const BR_ARB: u64 = 0xa4;
const BR_BUS_TIMEOUT: u64 = 0xc4;
const BR_INT_STATUS: u64 = 0x104;
const BR_INT_ENABLE: u64 = 0x10c;
const BR_INT_RST_STAT: u64 = 0x114;
const BR_INT_HOST_ERR: u64 = 0x12c;
const BR_DEVICE_0: u64 = 0x204; // device(n) at 0x204 + 8 * n
const BR_RRB_MAP_0: u64 = 0x284;
const BR_RRB_MAP_1: u64 = 0x28c;

// Part numbers in the widget id register (bits 27:12).
const PART_BRIDGE: i64 = 0xc002;
const PART_XBRIDGE: u64 = 0xd002;
const PART_PIC: u64 = 0xd102;
const PART_PBRIDGE: u64 = 0xd112;

// Message text stays in SGI's image: flash addresses of its strings, read by printf.
const MSG: u64 = 0xc000_0000_1fc6_dfe8;
const MSG2: u64 = 0xc000_0000_1fc6_5fe8;
// Per-slot tables of 32-bit words in SGI's image, read in place.
const SLOT_TABLE: u64 = 0xc000_0000_1fcd_4cc8;

unsafe extern "C" {
    fn fn_045bc(count: u64);
    fn fn_371ac(bridge: u64);
    fn fn_37314(bridge: u64, name: u64) -> i64;
    fn fn_3ec74(a: u64, b: u64);
    fn fn_3ecb8();
    fn fn_3ecfc();
    fn fn_44d8c(nasid: u64);
    fn fn_44dcc(nasid: u64) -> i64;
    fn fn_157fc(a0: u64, a1: u64, a2: u64) -> u64;
    fn fn_548b0(name: u64, flags: u64);
    fn fn_5485c(node: u64) -> u64;
    fn fn_549b8() -> u64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_58a40(name: u64, code: u64, msg: u64);
    fn fn_5ad88(count: u64);
    fn fn_5aee4(buf: *mut u64, save: *mut u64) -> u64;
    fn fn_5af4c(save: u64);
    fn fn_47364(p: u64, c: u64, len: u64) -> u64;
    fn fn_451ac(nasid: u64);
}

/// Reserve `$n` doublewords of frame so a callee's stack slots land where they do under SGI's code.
macro_rules! pad_frame {
    ($n:expr) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        unsafe { asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack)) };
    };
}

/// A 32-bit load as the register holds it: sign-extended to 64 bits.
#[inline(always)]
unsafe fn lw(addr: u64) -> u64 {
    unsafe { rd32(addr) as i32 as i64 as u64 }
}

/// `x`, opaque to the optimiser, so SGI's two-short-constants way of building an address survives.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

/// `!x`, opaque to the optimiser, as the `nor` SGI's code uses.
#[inline(always)]
fn opaque_not(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("nor {0}, {0}, $zero", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

/// Uncached I/O address of a register window on node `nasid`.
#[inline(always)]
fn node_window(nasid: u64, window: u32) -> u64 {
    (nasid << 32) + (opaque(0x9200_0000u32 as i32 as i64 as u64) << 32 | opaque(window as u64))
}

#[inline(always)]
fn ii(nasid: u64) -> u64 {
    node_window(nasid, II_BASE)
}

/// 0x44cb8: let every widget in (inbound widget access = 0xff01).
#[unsafe(export_name = "rb_fn_44cb8")]
#[unsafe(link_section = ".text.fn_44cb8")]
#[inline(never)]
pub unsafe extern "C" fn ii_open_inbound_widgets(nasid: u64) {
    unsafe { wr64(ii(nasid) + IIO_IIWA, 0xff01) }
}

/// 0x44cdc: set link control bit 8, written twice with a delay after each.
#[unsafe(export_name = "rb_fn_44cdc")]
#[unsafe(link_section = ".text.fn_44cdc")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_set_bit8(nasid: u64) {
    unsafe {
        let a = ii(nasid) + IIO_ILCSR;
        let v = rd64(a) | 0x100;
        wr64(a, v);
        fn_045bc(10000);
        wr64(a, v);
        fn_045bc(10000);
    }
}

/// 0x44d38: widget control bits 15:13 = `v`, then wait.
#[unsafe(export_name = "rb_fn_44d38")]
#[unsafe(link_section = ".text.fn_44d38")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_field(nasid: u64, v: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, (rd64(a) & !0xe000) | ((v & 7) << 13));
        fn_045bc(10000);
    }
}

/// 0x450f4: byte from the per-slot table for a slot code, 0xff when the slot is out of range.
#[unsafe(export_name = "rb_fn_450f4")]
#[unsafe(link_section = ".text.fn_450f4")]
#[inline(never)]
pub unsafe extern "C" fn slot_table_byte(code: u64) -> u64 {
    unsafe {
        let n = code & 0xf;
        if n >= 8 {
            return 0xff;
        }
        let t = SLOT_TABLE + n * 4;
        if code & 0xf0 == 0x50 {
            return rd32(t - 11812) as u64 & 0xff;
        }
        if rd32(FLASH_HUB_MACHINE_TYPE) == 0 {
            rd32(t - 11836) as u64 & 0xff
        } else {
            rd32(t - 11820) as u64 & 0xff
        }
    }
}

/// 0x45184: the slot table byte for the slot code of `node`.
#[unsafe(export_name = "rb_fn_45184")]
#[unsafe(link_section = ".text.fn_45184")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_table_byte(node: u64) -> u64 {
    unsafe { slot_table_byte(fn_5485c(node) & 0xff) & 0xff }
}

// 0x451ac: clear CRB registers a, b, c, d (0x400 + 0x20 per entry) of the 15 entries of node a0. Hand assembly: the
// compiler cannot fill the loop's branch delay slot with the last store, and the function would not fit.
core::arch::global_asm!(
    ".section .text.fn_451ac,\"ax\"",
    ".set noreorder",
    ".globl fn_451ac",
    "fn_451ac:",
    "dsll32 $8, $4, 0",
    "lui $6, 0x9200",
    "lui $9, 0x1c0",
    "dsll32 $6, $6, 0",
    "daddiu $7, $8, 480",
    "or $6, $6, $9",
    "daddu $7, $6, $7",
    "daddu $6, $6, $8",
    "1:",
    "sd $0, 1024($6)",
    "sd $0, 1032($6)",
    "daddiu $6, $6, 32",
    "sd $0, 1008($6)",
    "bne $6, $7, 1b",
    "sd $0, 1016($6)",
    "jr $31",
    "nop",
    ".set reorder",
);

/// 0x451ec: set a node's II up for the widget id found in its first widget slot.
#[unsafe(export_name = "rb_fn_451ec")]
#[unsafe(link_section = ".text.fn_451ec")]
#[inline(never)]
pub unsafe extern "C" fn ii_widget_setup(nasid: u64, id: u64) -> i64 {
    pad_frame!(4);
    unsafe {
        let part = ((id as i32) >> 12) as u64 & 0xffff;
        let mut ret: i64 = 1;
        if part == 0 {
            ret = fn_44dcc(nasid);
            let rev = id as u32 >> 28;
            if rev >= 2 {
                fn_44d8c(nasid);
            }
            ii_wcr_set_field(nasid, if rev >= 3 { 4 } else { 3 });
            if ret < 0 {
                return ret;
            }
        } else if part == PART_BRIDGE as u64 || part == PART_XBRIDGE {
            ii_link_set_bit8(nasid);
            ii_wcr_set_bit17(nasid, 1);
            ii_wcr_set_field(nasid, 3);
            ii_link_set_bit10(nasid);
        } else if part == 0xc003 || part == 0xc102 {
            ii_link_set_bit8(nasid);
            ii_wcr_set_bit17(nasid, 1);
            ii_wcr_set_field(nasid, 4);
            ii_link_set_bit10(nasid);
        }
        ii_open_inbound_widgets(nasid);
        ret
    }
}

/// 0x45334: 0x157fc with its third argument 1.
#[unsafe(export_name = "rb_fn_45334")]
#[unsafe(link_section = ".text.fn_45334")]
#[inline(never)]
pub unsafe extern "C" fn call_157fc_with_1(a0: u64, a1: u64) -> u64 {
    unsafe { fn_157fc(a0, a1, 1) }
}

/// 0x45390: set link control bit 10, then wait.
#[unsafe(export_name = "rb_fn_45390")]
#[unsafe(link_section = ".text.fn_45390")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_set_bit10(nasid: u64) {
    unsafe {
        let a = ii(nasid) + IIO_ILCSR;
        wr64(a, rd64(a) | 0x400);
        fn_045bc(10000);
    }
}

/// 0x453d0: widget control low nibble = `v`, bit 4 cleared, then wait.
#[unsafe(export_name = "rb_fn_453d0")]
#[unsafe(link_section = ".text.fn_453d0")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_nibble(nasid: u64, v: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, ((v & 0xf) | (rd64(a) & !0xf)) & !0x10);
        fn_045bc(10000);
    }
}

/// 0x45424: the slot table byte of `node`, through a wrapper SGI keeps separate.
#[unsafe(export_name = "rb_fn_45424")]
#[unsafe(link_section = ".text.fn_45424")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_table_byte_wrapper(node: u64) -> u64 {
    unsafe { local_slot_table_byte(node) }
}

/// 0x45440: widget control bit 17 = `v`, then wait.
#[unsafe(export_name = "rb_fn_45440")]
#[unsafe(link_section = ".text.fn_45440")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_bit17(nasid: u64, v: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, (rd64(a) & opaque_not(0x20000)) | ((v & 1) << 17));
        fn_045bc(10000);
    }
}

/// 0x45494: whether link control reports the link up; warns and returns 0 if not.
#[unsafe(export_name = "rb_fn_45494")]
#[unsafe(link_section = ".text.fn_45494")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_is_up(nasid: u64) -> u64 {
    unsafe {
        if (rd64(ii(nasid) + IIO_ILCSR) >> 12) & 2 != 0 {
            return 1;
        }
        fn_57844(MSG + 8664);
        0
    }
}

/// 0x454fc: open the protection and widget access masks wide.
#[unsafe(export_name = "rb_fn_454fc")]
#[unsafe(link_section = ".text.fn_454fc")]
#[inline(never)]
pub unsafe extern "C" fn ii_open_access(nasid: u64) {
    unsafe {
        let i = ii(nasid);
        wr64(i + IIO_ILAPR, u64::MAX);
        wr64(node_window(nasid, PI_BASE) + PI_IO_PROTECT, u64::MAX);
        wr64(i + IIO_IOWA, 0xff01);
        wr64(i + IIO_IIWA, 0xff01);
    }
}

/// 0x4553c: put a node's II registers back to their cleared state.
#[unsafe(export_name = "rb_fn_4553c")]
#[unsafe(link_section = ".text.fn_4553c")]
#[inline(never)]
pub unsafe extern "C" fn ii_reset_registers(nasid: u64) {
    unsafe {
        let i = ii(nasid);
        let mut a = i;
        loop {
            a += 8;
            let _ = rd64(a + IIO_PRTE_0 - 8);
            wr64(a + IIO_PRTE_0 - 8, 0);
            if a == i + 0x40 {
                break;
            }
        }
        let blk3 = node_window(nasid, II_BLOCK_3);
        let _ = rd64(blk3 + 8);
        wr64(blk3, 0);
        wr64(i + 8, 0);
        wr64(i + IIO_IGFX_0, 0);
        wr64(i + IIO_IGFX_1, 0);
        let mut a = i;
        loop {
            a += 8;
            wr64(a + IIO_TTE_0 - 8, 0);
            if a == i + 0x38 {
                break;
            }
        }
        let b0 = node_window(nasid, II_IBLS_0);
        let b1 = node_window(nasid, II_IBLS_1);
        let _ = rd64(b0 + 0x18);
        let _ = rd64(b1 + 0x18);
        let _ = rd64(b0);
        let _ = rd64(b1);
        wr64(b0, 0);
        wr64(b0 + 8, 0);
        wr64(b0 + 0x10, 0);
        wr64(b0 + 0x20, 0);
        wr64(b0 + 0x28, 0);
        wr64(b1, 0);
        wr64(b1 + 8, 0);
        wr64(b1 + 0x10, 0);
        wr64(b1 + 0x20, 0);
        wr64(b1 + 0x28, 0);
        wr64(i + IIO_ILLR, 0);
        fn_451ac(nasid);
        let mut k = 0;
        loop {
            let a = i + IIO_IOPRB_0 + 8 * k;
            wr64(a, rd64(a) | 1 << 42);
            k += 1;
            if k == 9 {
                break;
            }
        }
    }
}

/// 0x461fc: byte from the per-slot table for a local slot value.
#[unsafe(export_name = "rb_fn_461fc")]
#[unsafe(link_section = ".text.fn_461fc")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_byte(v: u64) -> u64 {
    unsafe {
        if rd32(FLASH_HUB_MACHINE_TYPE) != 0 {
            return (2 - ((v >> 7) & 1)) & 0xff;
        }
        let t = SLOT_TABLE + (v & 7) * 4;
        if rd32(FLASH_HUB_CONFIG_FLAGS) & 1 == 0 {
            rd32(t - 11896) as u64 & 0xff
        } else {
            rd32(t - 11864) as u64 & 0xff
        }
    }
}

/// 0x4667c: zero `len` bytes at `p`.
#[unsafe(export_name = "rb_fn_4667c")]
#[unsafe(link_section = ".text.fn_4667c")]
#[inline(never)]
pub unsafe extern "C" fn bzero(p: u64, len: u64) -> u64 {
    unsafe { fn_47364(p, 0, len) }
}

/// 0x47364: fill `len` bytes at `p` with the byte `c`: bytes up to an 8-byte boundary, then 32 bytes
/// (four doublewords, highest first) at a time, then doublewords, then the tail bytes.
#[unsafe(export_name = "rb_fn_47364")]
#[unsafe(link_section = ".text.fn_47364")]
#[inline(never)]
pub unsafe extern "C" fn memset(p: u64, c: u64, len: u64) -> u64 {
    unsafe {
        let ret = p;
        let mut p = p;
        let mut len = len;
        let b = c & 0xff;
        let mut w = opaque(b << 8) | b;
        w |= w << 16;
        w |= w << 32;
        if len >= 8 {
            if p & 7 != 0 {
                loop {
                    len -= 1;
                    core::ptr::write_volatile(p as *mut u8, b as u8);
                    p += 1;
                    if len == 0 || p & 7 == 0 {
                        break;
                    }
                }
            }
            let mut blocks = 0;
            if len >= 32 {
                let mut q = p;
                let mut rest = len;
                loop {
                    q += 32;
                    core::ptr::write_volatile((q - 8) as *mut u64, w);
                    rest -= 32;
                    core::ptr::write_volatile((q - 16) as *mut u64, w);
                    core::ptr::write_volatile((q - 24) as *mut u64, w);
                    blocks += 1;
                    core::ptr::write_volatile((q - 32) as *mut u64, w);
                    if rest < 32 {
                        break;
                    }
                }
            }
            let done = blocks << 5;
            let mut rest = len - done;
            let base = done + p;
            let mut words = 0;
            if rest >= 8 {
                let mut q = base;
                loop {
                    rest -= 8;
                    q += 8;
                    words += 1;
                    core::ptr::write_volatile((q - 8) as *mut u64, w);
                    if rest < 8 {
                        break;
                    }
                }
            }
            p = (words << 3) + base;
            len = rest;
        }
        if len != 0 {
            let end = p + len;
            loop {
                p += 1;
                core::ptr::write_volatile((p - 1) as *mut u8, b as u8);
                if p == end {
                    break;
                }
            }
        }
        opaque(ret)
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
        fn_045bc(2000);
        wr32(b + BR_WID_CONTROL, ctl | 0x0f00_0000);
        let _ = rd32(b + BR_WID_CONTROL);
        wr32(b + BR_WID_ERR_CMDWORD, 0);
        fn_371ac(b);
        let slot = slot_table_byte(fn_549b8());
        let part = (id >> 12) & 0xffff;
        wr32(b + BR_DIR_MAP, ((slot & 0xff) << 20) as u32);
        if (id >> 28 | part << 4) < 0xc0022 {
            fn_57844(MSG + 12192);
            wr32(b + BR_ARB, 0x2ff08);
        }
        let mut wide = false;
        if (rd32(b + BR_WID_ID) >> 12) & 0xffff == PART_PIC as u32 {
            wide = (rd32(b + BR_WID_ID) >> 1) & 0x7ff == 36;
        }
        if !wide && (rd32(b + BR_WID_ID) >> 12) & 0xffff == PART_PBRIDGE as u32 {
            wide = (rd32(b + BR_WID_ID) >> 1) & 0x7ff == 36;
        }
        let rrb = if opaque(wide as u64) != 0 { 0x8888_9999 } else { 0xba98 };
        wr32(b + BR_RRB_MAP_0, rrb);
        wr32(b + BR_RRB_MAP_1, rrb);
        wr32(b + BR_BUS_TIMEOUT, rd32(b + BR_BUS_TIMEOUT) | 0x3ff);
        let v = rd32(b + BR_WID_LLP);
        wr32(b + BR_WID_LLP, v & 0xffff_fc00 | 0x3e0);
    }
}

/// 0x444b0: the Bridge sanity diagnostic. `flags` bit 0 prints, 0x10 and kind 3 hand the name to the
/// summary, 0x20 keeps going after an error, 0x40 skips the reset-value checks; `bridge` is its address.
/// Returns 0, 51 when a check failed and 81 when it took an exception.
#[unsafe(export_name = "rb_fn_444b0")]
#[unsafe(link_section = ".text.fn_444b0")]
#[inline(never)]
pub unsafe extern "C" fn bridge_sanity(flags: u64, bridge: u64) -> u64 {
    unsafe {
        let mut jb = core::mem::MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let name = MSG + 21408;
        if fn_5aee4(jb.as_mut_ptr() as *mut u64, &mut saved) != 0 {
            fn_57844(MSG + 21360, name);
            fn_3ecfc();
            fn_3ecb8();
            fn_3ec74(MSG2 + 16888, MSG2 + 16936);
            fn_58a40(name, 81, MSG + 8024);
            fn_5af4c(core::ptr::read_volatile(&saved));
            return 81;
        }
        let kind = flags & 0xf;
        if kind == 2 {
            fn_5af4c(core::ptr::read_volatile(&saved));
            return 0;
        }
        if flags & 1 != 0 {
            fn_57844(MSG + 21424, name, bridge);
        }
        let part = fn_37314(bridge, name);
        let mut errs: u64 = (part < 0) as u64;
        if part == PART_BRIDGE && lw(bridge + BR_WID_STAT) & 0x20 == 0 {
            errs += 1;
            fn_57844(MSG + 21464, name);
        }
        let mask: u64 = 0xf_ffff;
        if flags & 0x40 == 0 {
            let t = lw(bridge + BR_WID_REQ_TIMEOUT);
            if mask & t != mask {
                errs += 1;
                fn_57844(MSG + 21504, name, mask, t);
            }
            let part = part as u64;
            let ctl = lw(bridge + BR_WID_CONTROL);
            let wide_part = part == PART_XBRIDGE || part == PART_PIC || part == PART_PBRIDGE;
            let (exp_a, exp_b, got) = if wide_part {
                (0x0f00_3200u64, 0x0f00_4200u64, ctl & !0xff)
            } else {
                (0x7f00_33ffu64, 0x7f00_43ffu64, ctl)
            };
            if exp_a != got && exp_b != got {
                errs += 1;
                if wide_part {
                    fn_57844(
                        MSG + 21544,
                        name,
                        (exp_a as u32 >> 8) as u64,
                        (exp_b as u32 >> 8) as u64,
                        got,
                    );
                } else {
                    fn_57844(MSG + 21600, name, exp_a, exp_b, got);
                }
            }
            let a2 = 0x1800_1000u64;
            let a3 = lw(bridge + BR_DEVICE_0);
            if a2 != a3 {
                errs += 1;
                fn_57844(MSG + 21656, name, a2, a3);
            }
            let a2 = 0x1800_1002u64;
            let a3 = lw(bridge + BR_DEVICE_0 + 8);
            if a2 != a3 {
                errs += 1;
                fn_57844(MSG + 21656, name, a2, a3);
            }
            let n = if part == PART_PIC || part == PART_PBRIDGE { 4 } else { 8 };
            let mut i = 0;
            while i < n - 2 {
                let exp = 0x1800_1004u64 + i;
                let got = lw(bridge + BR_DEVICE_0 + 16 + 8 * i);
                if exp != got {
                    errs += 1;
                    fn_57844(MSG + 21656, name, exp, got);
                }
                i += 1;
            }
        }
        if lw(bridge + BR_INT_STATUS) != 0 {
            errs += 1;
            fn_57844(MSG + 21704, name, lw(bridge + BR_INT_STATUS));
        }
        wr32(bridge + BR_WID_INT_LOWER, 0xa5a5_a5a5);
        wr32(bridge + BR_WID_INT_UPPER, 0x5a5a_5a5a);
        let t = lw(bridge + BR_WID_INT_LOWER);
        if t != 0xffff_ffff_a5a5_a5a5 {
            errs += 1;
            fn_57844(MSG + 21760, name, 0xffff_ffff_a5a5_a5a5u64, t);
        }
        let t = lw(bridge + BR_WID_INT_UPPER) & mask;
        if t != 0xa_5a5a {
            errs += 1;
            fn_57844(MSG + 21760, name, 0xa_5a5au64, t);
        }
        let node = (bridge >> 32) & 0xff;
        let wid = rd64(ii(node) + IIO_WCR) & 0xf;
        let pi = node_window(node, PI_BASE);
        wr32(
            bridge + BR_WID_INT_UPPER,
            ((node << 6 | 0x8000) & 0xffff | wid << 16) as u32,
        );
        wr32(bridge + BR_WID_INT_LOWER, (pi + PI_INT_PEND_MOD) as u32);
        wr32(bridge + BR_INT_ENABLE, 0x100_0000);
        let mut irq = 0u64;
        while irq != 20 {
            if irq > 0 && irq < 7 {
                irq += 1;
                continue;
            }
            wr32(bridge + BR_INT_HOST_ERR, irq as u32);
            if lw(bridge + BR_INT_HOST_ERR) == irq {
                wr32(bridge + BR_SCRATCH_7C, 0xdead_beef);
            }
            let want = 0x100_0000u64;
            if rd32(bridge + BR_INT_STATUS) as u64 != want {
                let mut tries = 0;
                loop {
                    fn_5ad88(100);
                    let t = rd32(bridge + BR_INT_STATUS) as u64;
                    tries += 1;
                    if t == want || tries >= 1000 {
                        break;
                    }
                }
            }
            let got = lw(bridge + BR_INT_STATUS);
            if got as u32 as u64 != want {
                errs += 1;
                fn_57844(MSG + 21800, name, want, got);
            }
            let bit = 1u64 << (irq & 63);
            let mut pend;
            let mut spins = 0u64;
            loop {
                pend = rd64(pi + PI_INT_PEND0);
                if pend & bit == bit {
                    break;
                }
                fn_5ad88(100);
                spins += 1;
                if spins == 1000 {
                    errs += 1;
                    fn_57844(MSG + 21872, name, irq, bit, pend);
                    break;
                }
            }
            wr32(bridge + BR_INT_RST_STAT, 8);
            wr64(pi + PI_INT_PEND_MOD, irq);
            let _ = rd64(pi + PI_INT_PEND0);
            if flags & 0x20 == 0 && kind != 3 && errs != 0 {
                break;
            }
            irq += 1;
        }
        wr32(bridge + BR_INT_ENABLE, 0);
        wr32(bridge + BR_WID_INT_UPPER, 0);
        wr32(bridge + BR_WID_INT_LOWER, 0);
        fn_5af4c(core::ptr::read_volatile(&saved));
        if errs != 0 {
            fn_58a40(name, 51, MSG + 8656);
            fn_57844(MSG + 21944, name, errs);
            return 51;
        }
        if flags & 0x10 != 0 || kind == 3 {
            fn_548b0(name, flags);
        }
        0
    }
}
