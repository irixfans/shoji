//! Work package w: the KLCONFIG component builders (hub, memory banks, CPU, Bridge) and the IOC3 Ethernet loopback test.
//! Spec: docs/research/specs/spec-ip27prom-w.md.

#![allow(dead_code)]

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// The address `$off` bytes above the stack pointer: the frame slot SGI's routine uses.
macro_rules! sp_at {
    ($off:expr) => {{
        let r: u64;
        asm!("daddiu {r}, $sp, {o}", r = out(reg) r, o = const ($off) as i64, options(nomem, nostack, preserves_flags));
        r
    }};
}

/// Reserve a frame of `$n` doublewords, as SGI's routine has.
macro_rules! frame {
    ($f:ident, $n:expr) => {
        let mut $f = MaybeUninit::<[u64; $n]>::uninit();
        unsafe { asm!("/* {0} */", in(reg) $f.as_mut_ptr(), options(nostack)) };
    };
}

const FL: u64 = 0xc000_0000_1fc0_0000;
const POOL_A: u64 = FL + 0x6dfe8;
const POOL_B: u64 = FL + 0x65fe8;
/// The PROM's variable names (DisableA, Premium...) and one format.
const POOL_C: u64 = FL + 0x5dfe8;
const NODE_RAM: u64 = 0x9600_0000_0000_0000;
const MASK40: u64 = u64::MAX >> 24;
/// A node's boot-flash header window: the PROM keeps its CPU clock, the CPU's mode word and a serial number there.
const NODE_FLASH: u64 = 0x9000_0000_3000_0000;
/// The node's Hub processor-interface block (uncached); the node number goes in bits 39:32.
const PI_BASE: u64 = 0x9200_0000_0180_0000;
/// The node's Hub memory-and-directory block.
const MD_BASE: u64 = 0x9200_0000_01a0_0000;

unsafe extern "C" {
    fn fn_5ac1c() -> u64;
    fn fn_456c4(nasid: u64, rec: u64);
    fn fn_03f58() -> u64;
    fn fn_41d20(nasid: u64) -> u64;
    fn fn_41b8c(nasid: u64, kind: u64, size: u64) -> i64;
    fn fn_57844(fmt: u64, ...) -> u64;
    fn fn_58b60(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    fn fn_46a90(v: u64) -> u64;
    fn fn_57afc(buf: u64, end: u64, base: u64) -> u64;
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_55590(s: u64) -> u64;
    fn fn_39f9c(id: u64) -> u64;
    fn fn_39f94(id: u64) -> u64;
    fn fn_39f6c(addr: u64, buf: u64);
    fn fn_58ac4(v: u64) -> u64;
    fn fn_581b4(buf: u64, fmt: u64, a: u64, b: u64, c: u64) -> u64;
    fn fn_55220(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64);
    fn fn_4cf50(dst: u64, src: u64);
    fn fn_54e20(s: u64) -> u64;
    fn fn_40510(nasid: u64, len: u64) -> u64;
    fn fn_41e5c(hay: u64, needle: u64) -> u64;
    fn fn_41990(a: u64, b: u64);
    fn fn_41538(a: u64, b: u64, c: u64) -> u64;
    fn fn_41094(bridge: u64, kind: u64) -> u64;
    fn fn_412e8(bridge: u64) -> u64;
    fn fn_411c0(bridge: u64) -> u64;
    fn fn_41410(bridge: u64) -> u64;
    fn fn_3f900(flags: u64, bridge: u64, slot: u64) -> u64;
    fn fn_40594(bridge: u64, node: u64, slot: u64) -> u64;
    fn fn_40e84(node: u64, bridge: u64, flags: u64, name: u64, a4: u64, out: u64) -> u64;
    fn fn_406bc(bridge: u64, rec: u64, flags: u64, a3: u64);
    fn fn_5aee4(buf: u64, saved: u64) -> u64;
    fn fn_5af4c(saved: u64);
    fn fn_5ad88(us: u64);
    fn fn_3e4d8(verbose: u64, go_on: u64, base: u64, index: u64, name: u64) -> u64;
    fn fn_3e6c8(base: u64, buf: u64);
    fn fn_3e758(base: u64);
    fn fn_3e78c(base: u64);
    fn fn_3e7cc(base: u64);
    fn fn_3e824(base: u64);
    fn fn_3e87c(buf: u64, index: u64);
    fn fn_3e8f4(buf: u64, count: u64);
    fn fn_3e918(bridge: u64, dev: u64) -> u64;
    fn fn_3e9ac(flags: u64, bridge: u64, dev: u64, name: u64, a4: u64) -> u64;
    fn fn_3ec74(a: u64, b: u64);
    fn fn_3ecb8();
    fn fn_3ecfc();
    fn fn_548b0(name: u64, flags: u64);
    fn fn_58a40(name: u64, code: u64, msg: u64);
}

/// A word the PROM stores in a component record, taken from a 32-bit result as SGI's `sw` does.
#[inline(always)]
fn lo32(v: i64) -> u32 {
    v as u32
}

/// A string in a node's RAM copy is addressed by its offset in that node's window.
#[inline(always)]
fn node_ram(nasid: u64, off: u64) -> u64 {
    NODE_RAM | (off.wrapping_add(nasid << 32) & MASK40)
}

/// 0x456c4: fills the CPU's clock and cache fields of component record `rec` from the mode word in the node's boot-flash header.
/// Bit 15 of the halfword at +58 is the stale stack value SGI's routine leaves there.
#[inline(never)]
#[unsafe(export_name = "rb_fn_456c4")]
#[unsafe(link_section = ".text.fn_456c4")]
pub unsafe extern "C" fn cpu_clock_fields(nasid: u64, rec: u64) {
    unsafe {
        frame!(f, 3);
        let _ = f.as_mut_ptr();
        let stale = rd16(sp_at!(0)) as u64;
        let base = NODE_FLASH.wrapping_add(nasid << 32);
        let clock = rd64(base + 112);
        let word = rd32(base + 100) as u64;
        let mhz: u64;
        asm!("ddivu $zero, {c}, {d}", "mflo {m}", c = in(reg) clock, d = in(reg) 1_000_000u64, m = out(reg) mhz, options(nomem, nostack));
        wr16(rec + 60, mhz as u16);
        let n = (word >> 19) & 7;
        let shift = (((word >> 16) & 7) as u32).wrapping_sub(1) & 31;
        let h = (stale & 0x8000)
            | (((word >> 22) & 1) << 14)
            | (((word >> 9) & 0xf) << 10)
            | (((word >> 14) & 1) << 9)
            | (n << 5)
            | (((word >> 25) & 0xf) << 1)
            | ((word >> 23) & 1);
        wr64(sp_at!(8), n);
        wr16(rec + 62, (1u32 << shift) as u16);
        wr64(sp_at!(16), h);
        wr16(rec + 58, h as u16);
        wr16(rec + 64, (((mhz as u16 as u32) * 2) / (n as u32 + 1)) as u16);
        let here = fn_5ac1c();
        if nasid == here {
            let rev = fn_03f58();
            let n = rd64(sp_at!(8));
            wr16(rec + 56, rev as u16);
            if (rev as u16) >> 8 == 15 && rd64(sp_at!(16)) & 1 != 0 && n > 0 && n < 5 {
                wr16(rec + 64, rd16(rec + 60) / 2);
            }
        } else {
            wr16(rec + 56, if rd16(rec + 60) < 251 { 0x0900 } else { 0x0e00 });
        }
        wr8(rec + 1, 2);
    }
}

/// 0x459ec: whether the node's board is the IP31 kind: reads its identity text (`name`, or the Hub's NIC register when 0) and
/// looks for "IP31". Gives -1 for another board or when the node's memory register nibble is 15; else 0, with the nibble stored at `out`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_459ec")]
#[unsafe(link_section = ".text.fn_459ec")]
pub unsafe extern "C" fn board_is_ip31(nasid: u64, out: u64, name: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if name != 0 {
            fn_4cf50(b, name);
        } else {
            fn_39f6c((nasid << 32).wrapping_add(MD_BASE | 0xa8), b);
        }
        if fn_41e5c(b, POOL_B + 21168) == 0 {
            return -1;
        }
        let reg = (nasid << 32).wrapping_add(MD_BASE | 0x2_0000) + 72;
        if (rd64(reg) >> 4) & 0xf == 15 {
            return -1;
        }
        if out != 0 {
            wr8(out, ((rd64(reg) >> 4) & 0xf) as u8);
        }
        0
    }
}

/// 0x45ad8: builds the memory-bank component record of a node (eight bank sizes decoded from the memory
/// configuration register); errors print and give up.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45ad8")]
#[unsafe(link_section = ".text.fn_45ad8")]
pub unsafe extern "C" fn memory_component(base: u64, node: u64, slot: u64) {
    unsafe {
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = fn_41d20(nasid);
        if rec == 0 {
            fn_57844(POOL_B + 21920, nasid);
            return;
        }
        wr32(rec + 28, u32::MAX);
        wr8(rec + 24, slot as u8);
        wr8(rec + 2, 1);
        let id = (base >> 32) & 0xff;
        wr8(rec, 3);
        wr8(rec + 1, 2);
        wr16(rec + 34, id as u16);
        let found = fn_58b60(id, POOL_C + 1472, 0, 0, 0);
        wr16(rec + 4, if found < 0 { 0 } else { 0xfe });
        wr16(rec + 76, 0);
        wr16(rec + 56, 0);
        let cfg = fn_46a90(rd64(base + 0x20_0018));
        wr16(rec + 58, ((cfg >> 32) & 3) as u16);
        let mut shift = 0u32;
        let mut p = rec + 60;
        while shift != 24 {
            let field = ((cfg >> shift) & 7) as u32;
            let size = if field != 0 { 4u32 << field } else { 0 } as u16;
            wr16(p, size);
            let total = rd16(rec + 56).wrapping_add(size);
            p += 2;
            shift += 3;
            wr16(rec + 56, total);
        }
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        let t = text.as_mut_ptr() as u64;
        if (cfg >> 28) & 1 != 0 {
            wr16(rec + 76, rd16(rec + 76) | 0x100);
        }
        fn_58b60(id, POOL_C + 1464, t, POOL_B + 21976, 0);
        let n = fn_57afc(t, 0, 16);
        wr16(rec + 76, rd16(rec + 76) | n as u16);
        let blk = fn_41b8c(nasid, 2, 32);
        wr32(rec + 48, lo32(blk));
        if blk as i32 == -1 {
            fn_57844(POOL_B + 21984, nasid);
        }
    }
}

/// 0x45d04: builds the hub component record of a node: its board text, the allocation for it and the two blocks
/// its record points at. Errors print and give up.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45d04")]
#[unsafe(link_section = ".text.fn_45d04")]
pub unsafe extern "C" fn hub_component(base: u64, node: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        wr8(b, 0);
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = fn_41d20(nasid);
        if rec == 0 {
            fn_57844(POOL_B + 21808, nasid);
            return;
        }
        let hi = base >> 32;
        let id = hi & 0xff;
        wr8(rec, 2);
        wr8(rec + 2, (nasid == id) as u8);
        wr32(rec + 28, u32::MAX);
        wr16(rec + 34, nasid as u16);
        wr16(rec + 60, 0xffff);
        wr8(rec + 24, hi as u8);
        let word = rd64(base.wrapping_add(0x60_0000));
        wr8(rec + 3, ((word >> 4) & 0xf) as u8);
        fn_39f6c((id << 32).wrapping_add(MD_BASE | 0xa8), b);
        let len = fn_54e20(b);
        let p = fn_40510(nasid, len as i32 as i64 as u64);
        wr32(rec + 80, p as u32);
        if p != 0 {
            fn_4cf50(node_ram(nasid, p), b);
        }
        let hdr = rd64(NODE_FLASH.wrapping_add(nasid << 32) + 120);
        wr64(rec + 88, hdr);
        let first = fn_41b8c(nasid, 2, 792);
        wr32(rec + 48, lo32(first));
        if first as i32 == -1 {
            fn_57844(POOL_B + 21864, nasid);
            return;
        }
        let second = fn_41b8c(nasid, 2, 192);
        let blk = node_ram(0, (rd32(rec + 48) as i32 as i64 as u64).wrapping_add(((node >> 32) & 0xff) << 32));
        wr32(blk + 788, second as u32);
        if second as i32 == -1 {
            fn_57844(POOL_B + 21864, nasid);
        }
    }
}

/// 0x45f18: builds the CPU component record of one of a node's two processors (`b` selects the second); `fill` also
/// decodes the CPU's clock and cache fields (0x456c4). Absent CPUs get the hardware-graph name or the revision text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45f18")]
#[unsafe(link_section = ".text.fn_45f18")]
pub unsafe extern "C" fn cpu_component(base: u64, node: u64, b: u64, fill: u64) {
    unsafe {
        frame!(f, 20);
        let _ = f.as_mut_ptr();
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = fn_41d20(nasid);
        if rec == 0 {
            fn_57844(POOL_B + 21696, nasid);
            return;
        }
        let id = (base >> 32) & 0xff;
        let sel = if b == 0 { 0x50 } else { 0x58 };
        wr8(rec, 1);
        let present = rd64((id << 32).wrapping_add(PI_BASE + sel)) != 0;
        wr8(rec + 2, present as u8);
        if !present {
            let name = if b == 0 { POOL_C + 1568 } else { POOL_C + 1584 };
            let id16 = (id as u16) as i16 as i64 as u64;
            let mut text = MaybeUninit::<[u64; 8]>::uninit();
            let t = text.as_mut_ptr() as u64;
            let mut line = MaybeUninit::<[u64; 8]>::uninit();
            let m = line.as_mut_ptr() as u64;
            if fn_58b60(id16, name, t, 0, 0) >= 0 {
                wr8(rec + 2, 2);
                let colon = fn_5566c(t, 58);
                if colon != 0 {
                    wr8(colon, 0);
                    let v = fn_55590(t);
                    wr16(rec + 4, v as u16);
                } else {
                    wr16(rec + 4, 253);
                }
            } else {
                let off = if b == 0 { 0x108 } else { 0x110 };
                let ident = rd64((id << 32).wrapping_add(PI_BASE + off)) & 0xff;
                let rev = fn_39f9c(ident);
                let rev16 = rev & 0xffff;
                let k = fn_58ac4(rev16);
                fn_581b4(m, POOL_C + 1552, rev16, ident, k);
                let known = fn_39f94(ident);
                if known == 0 {
                    fn_55220(id16, name, m, m, (ident == 180) as u64, 0);
                }
                wr16(rec + 4, rev as u16);
            }
        }
        wr32(rec + 28, u32::MAX);
        wr8(rec + 24, b as u8);
        if fill != 0 {
            fn_456c4((id as u16) as i16 as i64 as u64, rec);
        } else {
            wr16(rec + 60, 0xffff);
            wr16(rec + 56, 0xffff);
        }
        let r = fn_41b8c(nasid, 2, 64);
        wr32(rec + 48, lo32(r));
        if r as i32 == -1 {
            fn_57844(POOL_B + 21752, nasid);
        }
    }
}

/// 0x40594: builds the Bridge component record of the widget at `bridge` (its ID word gives the part and revision); gives the
/// record, or 0 when none could be allocated.
#[inline(never)]
#[unsafe(export_name = "rb_fn_40594")]
#[unsafe(link_section = ".text.fn_40594")]
pub unsafe extern "C" fn bridge_component(bridge: u64, node: u64, slot: u64) -> u64 {
    unsafe {
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = fn_41d20(nasid);
        if rec == 0 {
            fn_57844(POOL_B + 22232, nasid);
            return 0;
        }
        wr8(rec + 2, 1);
        wr8(rec + 1, 2);
        wr8(rec, 5);
        wr64(rec + 16, rd64(node + 24));
        wr8(rec + 24, slot as u8);
        wr32(rec + 28, u32::MAX);
        wr16(rec + 34, rd16(node + 32));
        wr8(rec + 32, (bridge >> 24) as u8);
        let id = rd32(bridge + 4);
        wr8(rec + 57, 7);
        wr8(rec + 56, 255);
        wr16(rec + 10, (id >> 12) as u16);
        wr8(rec + 3, (id >> 28) as u8);
        let r = fn_41b8c(nasid, 2, 104);
        wr32(rec + 48, lo32(r));
        if r as i32 == -1 {
            fn_57844(POOL_B + 22288, nasid);
        }
        rec
    }
}

/// 0x40e84: describes the widget at `bridge`: parses the board text's Laser part number into `node`, builds its Bridge record
/// (0x40594) and copies the text to the node's RAM. Gives 1 when status bit 5 (+12) is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_40e84")]
#[unsafe(link_section = ".text.fn_40e84")]
pub unsafe extern "C" fn describe_widget(node: u64, bridge: u64, flags: u64, name: u64, text: u64, out: u64) -> u64 {
    unsafe {
        if bridge == 0 {
            fn_57844(POOL_A + 18960);
            return 0;
        }
        if node == 0 {
            fn_57844(POOL_A + 19008);
            return 0;
        }
        let idw = rd32(bridge + 4) as u64;
        if name != 0 {
            let p = fn_41e5c(name, POOL_B + 21176);
            if p != 0 {
                wr64(node + 24, fn_57afc(p + 6, 0, 16));
            }
        }
        fn_4cf50(node + 153, text);
        let part = (idw >> 12) & 0xffff;
        let mut slot = (bridge >> 24) & 0xff;
        if part == 0xd112 && (idw >> 1) & 0x7ff == 36 {
            slot += 16;
        }
        let rec = fn_40594(bridge, node, slot);
        if rec == 0 {
            fn_57844(POOL_A + 19056);
            return 0;
        }
        let len = fn_54e20(name);
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let p = fn_40510(nasid, len as i32 as i64 as u64);
        wr32(rec + 136, p as u32);
        if p != 0 {
            let nasid = rd16(node + 32) as i16 as i64 as u64;
            fn_4cf50(node_ram(nasid, p), name);
        }
        let status = rd32(bridge + 12);
        wr64(out, rec);
        if status & 0x20 != 0 {
            return 1;
        }
        if flags & 1 != 0 {
            fn_57844(POOL_A + 19096);
        }
        0
    }
}

/// 0x43274: builds the record of the Bridge-family widget at `bridge` by the board kind its NIC text names, describes it
/// (0x40e84) and probes its PCI devices (0x406bc); the XBridge and PIC also get the second half at +0x800000.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43274")]
#[unsafe(link_section = ".text.ovf.fn_43274")]
pub unsafe extern "C" fn bridge_widget(bridge: u64, flags: u64) -> u64 {
    unsafe {
        let mut f = MaybeUninit::<[u64; 135]>::uninit();
        let fr = f.as_mut_ptr() as u64;
        let (b0, name, aux, out1, out2) = (fr, fr + 8, fr + 1032, fr + 1064, fr + 1072);
        wr8(b0, 0);
        let idw = rd32(bridge + 4) as u64;
        wr8(name, 0);
        fn_41990(bridge + 180, name);
        let kind = fn_41538(name, b0, aux);
        let verbose = flags & 1 != 0;
        if verbose {
            fn_57844(POOL_A + 19192, (bridge >> 24) & 0xff, name);
        }
        let rec = match kind {
            0x21 => {
                let r = fn_41410(bridge);
                wr8(r + 9, rd8(r + 9) | rd8(b0));
                r
            }
            0x22 => fn_412e8(bridge),
            0x23 => fn_411c0(bridge),
            _ => {
                if verbose {
                    fn_57844(POOL_A + 19216, name);
                }
                fn_41094(bridge, kind)
            }
        };
        if fn_40e84(rec, bridge, flags, name, aux, out1) == 0 {
            return 0;
        }
        let part = (idw >> 12) & 0xffff;
        let wide = part | 0x10 == 0xd112 && (idw >> 1) & 0x7ff == 36;
        if wide && fn_40e84(0, bridge + 0x80_0000, flags, name, aux, out2) == 0 {
            return 0;
        }
        if kind != 0x74 {
            fn_406bc(bridge, rec, flags, rd64(out1) + 72);
            if wide {
                fn_406bc(bridge + 0x80_0000, 0, flags, rd64(out2) + 72);
            }
        }
        rec
    }
}

/// Where the PROM keeps its scratch buffers: a table of 64-bit slots in flash.
const SLOT_TABLE: u64 = FL + 0xd4cc8;

/// 0x3f900: the IOC3 serial DMA diagnostic (spec-ip27prom-w): letter patterns through both ports in loopback, polled for
/// 50,000 tries of 100 us. Gives 0, 52 (no IOC3 base), 85 (exception) or the pattern-check codes.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f900")]
#[unsafe(link_section = ".text.fn_3f900")]
pub unsafe extern "C" fn serial_dma_diag(flags: u64, bridge: u64, dev: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let name = POOL_A + 9288;
        let kind = flags & 0xf;
        if kind == 2 {
            return 0;
        }
        if fn_5aee4(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            fn_57844(POOL_A + 7976, name);
            fn_3ecfc();
            fn_3ecb8();
            fn_3ec74(POOL_B + 16888, POOL_B + 16936);
            fn_58a40(name, 85, POOL_A + 8024);
            fn_5af4c(core::ptr::read_volatile(&saved));
            return 85;
        }
        if flags & 1 != 0 {
            fn_57844(POOL_A + 9304, name, bridge, dev);
        }
        if fn_3e9ac(flags, bridge, dev, POOL_A + 8824, 1) != 0 {
            return 0;
        }
        let r = fn_3e9ac(flags, bridge, dev, name, 0);
        if r != 0 {
            fn_5af4c(core::ptr::read_volatile(&saved));
            return r;
        }
        fn_5ad88(100_000);
        let base = fn_3e918(bridge, dev);
        if base == 0 {
            fn_57844(POOL_A + 9360, name);
            fn_5af4c(core::ptr::read_volatile(&saved));
            fn_58a40(name, 52, POOL_A + 8656);
            return 52;
        }
        let buf = (rd64(SLOT_TABLE + 11080) + 4096) & !4095;
        fn_3e8f4(buf, 4);
        fn_3e87c(buf, 0);
        fn_3e87c(buf, 1);
        let w = rd32(base + 44);
        wr32(base + 44, w & !0x4000_0000);
        wr32(base + 40, 0x7ae5e);
        wr32(base + 60, 0);
        wr32(base + 52, 0x30_00c0);
        fn_3e824(base);
        if flags & 0x40 != 0 {
            fn_3e7cc(base);
        }
        let u = base + 0x2_0000;
        wr8(u + 377, 0);
        wr8(u + 383, 8);
        wr8(u + 380, 3);
        wr8(u + 378, 7);
        wr8(u + 378, 1);
        wr8(u + 369, 0);
        wr8(u + 375, 8);
        wr8(u + 372, 3);
        wr8(u + 370, 7);
        wr8(u + 370, 1);
        fn_3e78c(base);
        fn_3e758(base);
        let (a, b) = if kind == 4 {
            let a = rd8(u + 380) & 0xef;
            wr8(u + 380, a);
            wr32(base + 208, (a as u32) << 24);
            let b = rd8(u + 372) & 0xef;
            wr8(u + 372, b);
            wr32(base + 236, (b as u32) << 24);
            (a, b)
        } else {
            let a = rd8(u + 380) | 0x10;
            wr8(u + 380, a);
            wr32(base + 208, (a as u32) << 24);
            let b = rd8(u + 372) | 0x10;
            wr8(u + 372, b);
            wr32(base + 236, (b as u32) << 24);
            (a, b)
        };
        let _ = (a, b);
        fn_3e6c8(base, buf);
        wr32(base + 188, 0x3f8);
        wr32(base + 216, 0x3f8);
        const DONE: u64 = 0x8080_8080;
        let mut i = 0u64;
        if rd64(buf + 2024) & DONE != DONE {
            loop {
                fn_5ad88(100);
                let v = rd64(buf + 2024) & DONE;
                i += 1;
                if v == DONE || i >= 50_000 {
                    break;
                }
            }
        }
        let mut j = 0u64;
        if rd64(buf + 4072) & DONE != DONE {
            loop {
                fn_5ad88(100);
                let v = rd64(buf + 4072) & DONE;
                j += 1;
                if v == DONE || j >= 50_000 {
                    break;
                }
            }
        }
        wr32(base + 184, 0);
        wr8(u + 380, rd8(u + 380) & 0xef);
        wr32(base + 212, 0);
        wr8(u + 372, rd8(u + 372) & 0xef);
        if i == 50_000 {
            fn_57844(POOL_A + 9408, name);
        }
        if j == 50_000 {
            fn_57844(POOL_A + 9440, name);
        }
        let verbose = flags & 0x10 != 0 || kind == 3;
        let go_on = flags & 0x20 != 0 || kind == 3;
        let first = fn_3e4d8(verbose as u64, go_on as u64, buf, 0, name);
        let mut code = if first == 0 { 0 } else { 75 };
        let second = fn_3e4d8(verbose as u64, go_on as u64, buf, 1, name);
        if second != 0 {
            code |= 0x4c;
        }
        fn_5af4c(core::ptr::read_volatile(&saved));
        if first.wrapping_add(second) != 0 {
            fn_58a40(name, code, POOL_A + 8656);
            return code;
        }
        if flags & 0x10 != 0 || kind == 3 {
            fn_548b0(name, flags);
        }
        0
    }
}

unsafe extern "C" {
    fn fn_40368(bridge: u64, slot: u64, func: u64, wid: u64, out: u64, one: u64) -> u64;
    fn fn_402e8(bridge: u64, slot: u64, func: u64, wid: u64) -> u64;
    fn fn_40264(bridge: u64, slot: u64, wid: u64) -> u64;
    fn fn_41efc(base: u64, rec: u64, slot: u64, kind: u64, probe: u64) -> u64;
    fn fn_3eebc(bridge: u64, kind: u64, slot: u64, func: u64, id: u64, flags: u64);
    fn fn_3ed94(bridge: u64, rec: u64, slot: u64, kind: u64, x: u64) -> u64;
    fn fn_3f410(addr: u64) -> u64;
    fn fn_3f6b8(bridge: u64, kind: u64, slot: u64, flags: u64);
    fn fn_3f4e4(bridge: u64, slot: u64);
    fn fn_3f1a8(bridge: u64, rec: u64, slot: u64) -> u64;
    fn fn_3ff10(dev: u64, cfg: u64, a: u64, b: u64, flags: u64) -> u64;
    fn fn_3f7cc(nasid: u64);
    fn fn_443d0(bridge: u64, a: u64, b: u64);
}

const ID_SGI5: u64 = 0x5_10a9;
const ID_SGI2: u64 = 0x2_10a9;
const ID_IOC3: u64 = 0x3_10a9;
const ID_TUNDRA: u64 = 0x10e3;
const ID_QLOGIC: u64 = 0x1020_1077;
const ID_3DLABS: u64 = 0x9_3d3d;
const ID_ADAPTEC: u64 = 0x1160_9004;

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
            if fn_40368(bridge, slot, 0, wid, idp, 1) != 0 {
                let r17 = fn_402e8(bridge, slot, 0, wid);
                let two = fn_40264(bridge, slot, wid);
                let nfun = if two != 0 { 2 } else { 1 };
                wr32(tbl + 4, r17 as u32);
                wr32(tbl, rd32(idp));
                let mut func = 0u64;
                while func != nfun {
                    'next: {
                        if two != 0 {
                            if fn_40368(bridge, slot, func, wid, idp, 1) == 0 {
                                break 'next;
                            }
                            fn_402e8(bridge, slot, func, wid);
                        }
                        if verbose {
                            fn_57844(POOL_C + 1020);
                            fn_57844(POOL_A + 19248, name, wid);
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
                fn_57844(POOL_A + 19328, slot, id, s);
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
                made = fn_41efc(bridge, rec, slot, 0, 0);
            } else if id > ID_SGI2 {
                if id != ID_IOC3 {
                    say(POOL_A + 19464);
                    made = fn_41efc(bridge, rec, slot, 0, 0);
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
                            if fn_3ff10(dev_addr, cfg, rd64(rec + 24), 0, flags) != 0 {
                                old = fn_3f900(flags, bridge, slot);
                                fn_3f7cc(((nasid as u16) as i16) as i64 as u64);
                            }
                        }
                        if rd32(0x9000_0000_1000_0090) != 0 && !*flag128 {
                            if rd32(cfg + 16) == 0 {
                                fn_3f6b8(bridge, kind, slot, flags);
                            }
                            fn_3f4e4(bridge, slot);
                            *flag128 = true;
                        }
                    }
                    fn_3f6b8(bridge, kind, slot, flags);
                    if fn_3f410(dev_addr) != 0 {
                        return;
                    }
                    made = fn_3f1a8(bridge, rec, slot);
                    if made != 0 {
                        wr16(made + 4, old as u16);
                    }
                    if old != 0 {
                        fn_443d0(bridge, out, out + 4);
                        fn_57844(POOL_A + 19368, rd16(out) as i16 as i64 as u64, rd32(out + 4) as i32 as i64 as u64);
                    }
                }
            } else {
                say(POOL_A + 19440);
                made = fn_41efc(bridge, rec, slot, 0, 1);
                wr8(made + 3, rd8(made + 3).wrapping_add(1));
            }
        } else if id > ID_SGI5 {
            if id < ID_QLOGIC {
                if id == ID_3DLABS {
                    if rd32(seen) != 0 {
                        say(POOL_A + 19464);
                        made = fn_41efc(bridge, rec, slot, 0, 0);
                    } else {
                        wr32(seen, 1);
                        say(POOL_A + 19456);
                        fn_3eebc(bridge, rd8(rec + 5) as u64, slot, func, id, flags);
                        made = fn_41efc(bridge, rec, slot, 7, 0);
                    }
                } else {
                    say(POOL_A + 19464);
                    made = fn_41efc(bridge, rec, slot, 0, 0);
                }
            } else if id > ID_QLOGIC {
                if id == ID_ADAPTEC {
                    if verbose {
                        fn_57844(POOL_A + 19264, slot, id, POOL_A + 19304);
                    }
                    made = fn_41efc(bridge, rec, slot, 25, 0);
                } else {
                    say(POOL_A + 19464);
                    made = fn_41efc(bridge, rec, slot, 0, 0);
                }
            } else {
                say(POOL_A + 19424);
                fn_3eebc(bridge, rd8(rec + 5) as u64, slot, func, id, flags);
                made = fn_3ed94(bridge, rec, slot, 11, 0);
            }
        } else {
            say(POOL_A + 19360);
            made = fn_41efc(bridge, rec, slot, 22, 0);
        }
        if made != 0 {
            let a = rd16(made + 36) as u64;
            wr16(made + 36, (((two & 1) << 11) | (a & 0xf7ff)) as u16);
            let b = rd16(made + 36) as u64;
            wr16(made + 36, ((b & 0xf8ff) | ((func & 7) << 8)) as u16);
        }
    }
}

unsafe extern "C" {
    fn fn_43274(bridge: u64, flags: u64) -> u64;
    fn fn_4629c(nasid: u64) -> u64;
    fn fn_474a8(rec: u64, from: u64, kind: u64) -> u64;
    fn fn_458ec(nasid: u64, rec: u64) -> u64;
    fn fn_50fc0(nasid: u64) -> u64;
    fn fn_42024(base: u64, rec: u64);
    fn fn_41df4(text: u64, dst: u64);
    fn fn_4291c(base: u64, part: u64, flags: u64) -> u64;
    fn fn_42b64(base: u64, part: u64, flags: u64) -> u64;
    fn fn_42d2c(base: u64, flags: u64, node: u64, part: u64) -> u64;
    fn fn_461fc(v: u64) -> u64;
    fn fn_549b8() -> u64;
    fn fn_54924(slot: u64, out: u64);
    fn fn_45f18(base: u64, node: u64, b: u64, fill: u64);
    fn fn_45d04(base: u64, node: u64);
    fn fn_45ad8(base: u64, node: u64, slot: u64);
    fn fn_459ec(nasid: u64, out: u64, name: u64) -> i64;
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
            fn_57844(POOL_A + 18664);
            if flags & 1 != 0 {
                fn_57844(POOL_C + 1020);
            }
            (flags, false)
        } else {
            (flags & !0x100, true)
        };
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let base0 = (nasid << 32).wrapping_add(0x9200_0000_0000_0000);
        if fn_5aee4(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            fn_57844(POOL_A + 18712);
            let slot = fn_549b8();
            fn_54924(slot, t);
            fn_57844(POOL_A + 18720, t);
            fn_57844(POOL_A + 18792);
            fn_5af4c(core::ptr::read_volatile(&saved));
            return 0;
        }
        wr32(t + 4, rd32(base0 + 4));
        let part = (rd32(t + 4) >> 12) as u64 & 0xffff;
        fn_5af4c(core::ptr::read_volatile(&saved));
        let made = match part {
            0xc002 | 0xd002 => {
                let b = (nasid << 32).wrapping_add(0x9200_0000_0800_0000);
                wr32(t + 4, rd32(b + 4));
                Some(fn_43274(b, fl))
            }
            0xc003 | 0xc013 => Some(fn_4291c(base0, part, fl)),
            0xc102 => Some(fn_42b64(base0, part, fl)),
            0 | 0xd000 | 0xd100 => Some(fn_42d2c(base0, fl, node, part)),
            0xc101 => None,
            _ => {
                if fl & 1 != 0 {
                    fn_57844(POOL_A + 18840, rd32(t + 4) as i32 as i64 as u64);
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
            fn_57844(POOL_C + 2392);
        }
        1
    }
}

/// 0x50d6c: builds the midplane board record of a node from its module ID text (the module and serial strings, the Laser
/// part number) and files it in the node's board list. Gives the filed record, or 0 when none could be allocated.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50d6c")]
#[unsafe(link_section = ".text.ovf.fn_50d6c")]
pub unsafe extern "C" fn midplane_board(base: u64, node: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 2]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let nasid = ((base >> 32) & 0xff) as u16 as i16 as i64 as u64;
        let rec = fn_4629c(nasid);
        if rec == 0 {
            fn_57844(POOL_B + 22832);
            return 0;
        }
        wr8(rec + 5, 65);
        wr8(rec + 10, 48);
        let w90 = rd32(0x9000_0000_1000_0090);
        let wa8 = rd32(0x9000_0000_1000_00a8);
        if w90 != 0 || wa8 & 1 != 0 {
            if fn_50fc0(nasid) != 0 {
                fn_42024(base, rec);
            }
        } else {
            fn_42024(base, rec);
        }
        let new = fn_41efc(base, rec, 0, 26, 0);
        wr8(new + 2, 0);
        wr8(rec + 23, rd8(rec + 23).wrapping_sub(1));
        if rd32(0x9000_0000_1000_0090) == 0 {
            parse_module_text(nasid, node, rec, new, b);
        }
        fn_458ec(nasid, rec)
    }
}

/// The module ID text of the node's board: the serial number text (copied up to ten characters, to a ';') goes to `new`'s name,
/// the part number after "Laser:" into the record. Does nothing when the node has no such text.
#[inline(always)]
unsafe fn parse_module_text(nasid: u64, node: u64, rec: u64, new: u64, buf: u64) {
    unsafe {
        let t = fn_474a8(node, 0, 2);
        if t == 0 {
            return;
        }
        let off = rd32(t + 80) as i32 as i64 as u64;
        if off == 0 {
            return;
        }
        let text = NODE_RAM | (off.wrapping_add((rd16(node + 32) as i16 as i64 as u64) << 32) & MASK40);
        let m = fn_41e5c(text, POOL_C + 9376);
        if m == 0 {
            return;
        }
        let m2 = fn_41e5c(m, POOL_C + 9392);
        let lim = buf + 10;
        let mut p = m2;
        if rd8(p + 7) == b';' {
            wr8(buf, 0);
        } else {
            let mut d = buf + 1;
            let mut nxt = p + 1;
            let mut more = d < lim;
            let mut n = 1u64;
            let c = rd8(p + 7);
            p = nxt;
            wr8(d - 1, c);
            if more {
                loop {
                    let c = rd8(nxt + 7);
                    nxt = p + 1;
                    d += 1;
                    more = d < lim;
                    if c == b';' {
                        break;
                    }
                    n += 1;
                    let c = rd8(p + 7);
                    p = nxt;
                    wr8(d - 1, c);
                    if !more {
                        break;
                    }
                }
            }
            if n < 10 {
                wr8(buf + n, 0);
            }
        }
        fn_41df4(buf, new + 56);
        let mut r = m2;
        if r != 0 {
            r = fn_41e5c(r, POOL_C + 9400);
        }
        if r != 0 {
            let l = fn_41e5c(r, POOL_B + 21176);
            if l != 0 {
                wr64(rec + 24, fn_57afc(l + 6, 0, 16));
            }
        }
        let _ = nasid;
    }
}

/// 0x50ff8: builds the node board record (the IP27 or IP31 board) and files it: the CPU, hub and memory components,
/// the board's text copied from the node's identity text or the IP31 default.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50ff8")]
#[unsafe(link_section = ".text.ovf.fn_50ff8")]
pub unsafe extern "C" fn node_board(base: u64) -> u64 {
    unsafe {
        let nasid = ((base >> 32) & 0xff) as u16 as i16 as i64 as u64;
        let rec = fn_4629c(nasid);
        if rec == 0 {
            fn_57844(POOL_B + 21480);
            return 0;
        }
        let flag = rd32(0x9000_0000_1000_00a8) & 1;
        let word = rd32(got_word());
        if flag != 0 {
            wr16(rec + 14, 1);
        }
        wr8(rec + 5, 17);
        if rd8(rec + 6) < 3 {
            wr8(rec + 6, 3);
        }
        let v = rd64(base + 0x60_0000);
        wr8(rec + 7, ((v >> 4) & 0xf) as u8);
        if word == 0 {
            let w = rd64(base + 0x22_0048) & 0xff;
            wr8(rec + 10, fn_461fc(w) as u8);
        }
        let which = rd64(base + 32) as u16 as i16 as i64 as u64;
        if rd64(base + 64) != 0 {
            fn_45f18(base, rec, 0, (which == 0) as u64);
        }
        if rd64(base + 72) != 0 {
            fn_45f18(base, rec, 1, ((which ^ 1) == 0) as u64);
        }
        fn_45d04(base, rec);
        fn_45ad8(base, rec, 3);
        let t = fn_474a8(rec, 0, 2);
        let name = if t != 0 {
            let off = rd32(t + 80) as i32 as i64 as u64;
            if off == 0 { 0 } else { node_ram(nasid, off) }
        } else {
            0
        };
        let kind = if fn_459ec(nasid, 0, name) != 0 { POOL_B + 21160 } else { POOL_B + 21168 };
        fn_4cf50(rec + 153, kind);
        fn_458ec(nasid, rec)
    }
}

/// The PROM global word at +20528 of its data page: zero until the board has been described.
#[inline(always)]
fn got_word() -> u64 {
    FL + 0xd1cf8
}
