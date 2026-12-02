//! The crosstalk subsystem (see subsystems.tsv): the widget numbers a brick's buses sit at, the widget register saves and
//! reports, and the port scans. Scenarios are in tools/ip27prom-diff/scenarios_ip35_unknown_r6.py and
//! scenarios_ip35_xtalk_r7.py.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd16, rd32, rd64, rd8};

const POOL: u64 = 0xC000_0000_1FC7_6FA8;
const TEXT_A: u64 = 0xC000_0000_1FC7_EFA8;
const TEXT_B: u64 = 0xC000_0000_1FC8_6FA8;
/// Where the PROM's own print routine sits, as the report routines hand it to the log drain.
const PRINT_ADDR: u64 = 0xC000_0000_1FC6_80CC;
/// The register space of widget 0 of node 0; a node's is 1 << 33 apart and a port's 1 << 24.
const WIDGETS: u64 = 0x9200_0000_0000_0000;
/// Words of the exception guard's context, and the one that holds the interrupted state.
const CATCH_WORDS: usize = 15;
const CATCH_SAVED: usize = 13;

unsafe extern "C" {
    fn fn_67d4c(fmt: u64, ...) -> u64;
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
    fn fn_58948(dst: u64, c: u64, n: u64);
    fn fn_53208(node: u64) -> u64;
    fn fn_4bdec(base: u64, first: u64) -> i64;
    fn fn_4bdd4(base: u64, n: u64) -> u64;
    fn fn_4c440(base: u64) -> u64;
    fn fn_4c830(dev: u64, arg: u64);
    fn fn_4ea30(node: u64, port: u64) -> u64;
    fn fn_4f3ec(w: u64, kind: u64) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_1755c(regs: u64, cfg: u64);
    fn fn_17440(call: u64, ctx: u64) -> u64;
    fn fn_17d1c(node: u64, rec: u64, port: u64, cfg: u64);
    fn fn_42020(obj: u64, node: u64, mode: u64, a: u64, b: u64);
    fn fn_4d20c(word: u64, port: u64, value: u64);
}

/// The report settings the error routines share: the print routine, a context for the drain and the wide-record flag.
#[repr(C)]
struct Report {
    call: u64,
    ctx: i32,
    wide: u32,
}

/// Hides a base address from constant folding, so each register read is one load off it rather than a rebuilt constant.
#[inline(always)]
fn opaque(mut x: u64) -> u64 {
    unsafe { asm!("/* {0} */", inout(reg) x, options(nomem, nostack, preserves_flags)) };
    x
}

/// The part numbers of the widgets that have registers worth saving: 0xc002, 0xd002, 0xd102 and 0xd112.
#[inline(always)]
fn is_saved_part(part: u32) -> bool {
    // Bit 12 is the only difference between 0xc002 and 0xd002, bit 4 between 0xd102 and 0xd112. Hidden from the compiler,
    // which would otherwise fold the shift into masks it holds in registers across the calls.
    let part = opaque(part as u64);
    (part & 0xefff == 0xc002) | (part & 0xffef == 0xd102)
}

/// Whether the widget at `x` has part number `part` and a manufacturer field of 36.
#[inline(always)]
unsafe fn has_part(x: u64, part: u32) -> bool {
    unsafe { (rd32(x + 4) >> 12) & 0xffff == part && (rd32(x + 4) >> 1) & 0x7ff == 36 }
}

/// The two part numbers (0xd102, 0xd112) a PCI-X bridge reports, each read afresh.
#[inline(always)]
unsafe fn is_bridge(x: u64) -> bool {
    unsafe { has_part(x, 0xd102) || has_part(x, 0xd112) }
}

/// 0xf640: The widget number of bus `bus` of the brick type `brick` (the letter `r` or `q`), after printing both when the
/// floating-point flag allows; -1 for a bus the type does not have.
#[unsafe(export_name = "rb_fn_0f640")]
#[unsafe(link_section = ".text.fn_0f640")]
#[inline(never)]
pub unsafe extern "C" fn bus_widget(brick: u64, bus: u64) -> i64 {
    unsafe {
        fn_67d4c(POOL + 13536, brick, bus);
        // An empty asm in each arm keeps the compiler from turning them into a data table the rebuild has no place for.
        if brick == 114 {
            if bus == 1 {
                asm!("");
                9
            } else if bus == 2 {
                asm!("");
                8
            } else if bus == 3 {
                asm!("");
                15
            } else if bus == 4 {
                asm!("");
                14
            } else if bus == 5 {
                asm!("");
                12
            } else if bus == 6 {
                asm!("");
                13
            } else {
                -1
            }
        } else if brick == 113 {
            if bus == 3 {
                15
            } else if bus == 4 {
                14
            } else {
                -1
            }
        } else {
            -1
        }
    }
}

/// 0x17d1c: Under the exception guard, copies registers of widget `port` of node `node` into `rec` + 8 (+ 144 when bit 0 of
/// the word at `cfg` + 12 is set) after clearing 136 bytes; a bridge (0xd102 or 0xd112 with manufacturer 36) also gets
/// its flag, its error words and 11 more doublewords. An exception says so instead.
#[unsafe(export_name = "rb_fn_17d1c")]
#[unsafe(link_section = ".text.fn_17d1c")]
#[inline(never)]
pub unsafe extern "C" fn save_widget_registers(node: u64, rec: u64, port: u64, cfg: u64) {
    unsafe {
        let mut c = MaybeUninit::<[u64; CATCH_WORDS]>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let slot = cp.add(CATCH_WORDS - 1);
        slot.write_volatile(cfg);
        if fn_6b934(cp as u64, cp.add(CATCH_SAVED) as u64) != 0 {
            fn_680cc(TEXT_A + 11216, node, port);
            fn_680cc(TEXT_A + 11288);
        } else {
            let wide = rd32(slot.read_volatile() + 12) & 1 != 0;
            let dst = rec + if wide { 144 } else { 8 };
            fn_58948(dst, 0, 136);
            let x = opaque((node << 33) + (port << 24) + WIDGETS);
            let w = dst as *mut u32;
            let d = dst as *mut u64;
            w.write_volatile(rd32(x + 0x14));
            w.add(1).write_volatile(rd32(x + 0x1c));
            w.add(2).write_volatile(rd32(x + 0x44));
            w.add(3).write_volatile(rd32(x + 0x5c));
            w.add(4).write_volatile(rd32(x + 0x64));
            w.add(5).write_volatile(rd32(x + 0x6c));
            w.add(6).write_volatile(rd32(x + 0x94));
            w.add(7).write_volatile(rd32(x + 0xd4));
            w.add(8).write_volatile(rd32(x + 0xdc));
            d.add(5).write_volatile(rd32(x + 0x104) as u64);
            if is_bridge(x) {
                w.add(12).write_volatile(is_bridge(x) as u32);
                // SGI keeps only the low word of this masked doubleword, which is always 0.
                let bit = if is_bridge(x) { rd64(x + 8) & (1 << 33) } else { 0 };
                w.add(13).write_volatile(bit as u32);
                w.add(14).write_volatile(rd32(x + 0xa4));
                d.add(8).write_volatile(rd64(x + 0x78));
                d.add(9).write_volatile(rd64(x + 0xb0));
                d.add(10).write_volatile(rd64(x + 0x630));
                d.add(11).write_volatile(rd64(x + 0x628));
                d.add(12).write_volatile(rd64(x + 0x618));
                d.add(13).write_volatile(rd64(x + 0x620));
                d.add(14).write_volatile(rd64(x + 0x600));
                d.add(15).write_volatile(rd64(x + 0x608));
                d.add(16).write_volatile(rd64(x + 0x610));
                d.add(5).write_volatile(rd64(x + 0x100));
            }
        }
        fn_6b99c(cp.add(CATCH_SAVED).read_volatile());
    }
}

/// 0x18008: Under the exception guard, saves and reports the registers of `node`'s widget 8 when its part number is one of
/// the saved ones, or of every other ready port of a crossbar (part 0, 0xd000 or 0xd100) whose widget is one of them, then
/// drains the message log.
#[unsafe(export_name = "rb_fn_18008")]
#[unsafe(link_section = ".text.fn_18008")]
#[inline(never)]
pub unsafe extern "C" fn report_widget_errors(node: u64) {
    unsafe {
        fn_53208(node);
        let cfg = Report { call: PRINT_ADDR, ctx: 0, wide: 1 };
        let mut c = MaybeUninit::<[u64; CATCH_WORDS]>::uninit();
        let cp = c.as_mut_ptr().cast::<u64>();
        let mut rec = MaybeUninit::<[u64; 36]>::uninit();
        let r = rec.as_mut_ptr() as u64;
        let cfg_addr = &cfg as *const Report as u64;
        if fn_6b934(cp as u64, cp.add(CATCH_SAVED) as u64) != 0 {
            fn_680cc(POOL + 11984, node);
            fn_680cc(POOL + 12048);
            fn_6b99c(cp.add(CATCH_SAVED).read_volatile());
            return;
        }
        let x = opaque((node << 33) + WIDGETS);
        let part = (rd32(x + 4) >> 12) & 0xffff;
        if is_saved_part(part) {
            fn_17d1c(node, r, 8, cfg_addr);
            fn_1755c(r, cfg_addr);
        } else if part == 0 || part == 0xd000 || part == 0xd100 {
            let mut port = fn_4bdec(x, 0);
            while port >= 0 {
                let p = port as u64;
                if fn_53208(node) != p {
                    let dev = fn_4ea30(node, p);
                    if is_saved_part((dev as u32 >> 12) & 0xffff) {
                        fn_17d1c(node, r, p, cfg_addr);
                        fn_1755c(r, cfg_addr);
                    }
                }
                port = fn_4bdec(x, p + 1);
            }
        }
        fn_17440(cfg.call, cfg.ctx as i64 as u64);
        fn_6b99c(cp.add(CATCH_SAVED).read_volatile());
    }
}

/// 0x1dc54: Calls 0x42020 with its fourth argument 1 and `b` as its fifth.
#[unsafe(export_name = "rb_fn_1dc54")]
#[unsafe(link_section = ".text.fn_1dc54")]
#[inline(never)]
pub unsafe extern "C" fn dispatch_by_mode_with_flag(obj: u64, node: u64, mode: u64, b: u64) {
    unsafe { fn_42020(obj, node, mode, 1, b) }
}

/// 0x4c4c0: When the flagged port of `w` is node `w`'s own nibble, calls 0x4c830 on every port from 0x4bdec whose bit
/// (0x4bdd4) is clear and whose widget has one of the saved part numbers.
#[unsafe(export_name = "rb_fn_4c4c0")]
#[unsafe(link_section = ".text.fn_4c4c0")]
#[inline(never)]
pub unsafe extern "C" fn init_ready_devices(w: u64, arg: u64) {
    unsafe {
        let node = (w >> 33) & 0x7f;
        if fn_4c440(w) != fn_53208(node) {
            return;
        }
        let mut port = fn_4bdec(w, 0);
        while port >= 0 {
            let p = port as u64;
            if fn_4bdd4(w, p) == 0 {
                let dev = (node << 33) + (p << 24) + WIDGETS;
                let id = fn_4ea30(node, p);
                if is_saved_part((id as u32 >> 12) & 0xffff) {
                    fn_4c830(dev, arg);
                }
            }
            port = fn_4bdec(w, p + 1);
        }
    }
}

/// 0x4dc10: Sets the port entry of node `node`'s widget 0 to port 0 and value 0x4003200.
#[unsafe(export_name = "rb_fn_4dc10")]
#[unsafe(link_section = ".text.fn_4dc10")]
#[inline(never)]
pub unsafe extern "C" fn set_node_port_entry(node: u64) {
    unsafe { fn_4d20c((node << 33) + WIDGETS, 0, 0x4003200) }
}

/// 0x4f588: The widget of the table entry that leads to the same node as the link of node `w`'s crossbar, or -1 (printing
/// why) when the link, the table or its match is missing; -1 at once when 0x4f3ec refuses `w` for `kind` (10 asks it
/// about 11).
#[unsafe(export_name = "rb_fn_4f588")]
#[unsafe(link_section = ".text.fn_4f588")]
#[inline(never)]
pub unsafe extern "C" fn read_link_nasid(w: u64, kind: u64) -> i64 {
    unsafe {
        let local = fn_6b5d0();
        if fn_4f3ec(w, if kind == 10 { 11 } else { 10 }) == 0 {
            return -1;
        }
        let tab = 0xA800_0000_0200_0000 | (local << 33);
        let node = ((w >> 33) & 0x7f) as i64;
        let nb = (node as u64) << 33;
        let text = opaque(TEXT_B);
        let nreg = opaque(WIDGETS + nb);
        let mut link = (rd64(nreg + 0x01c0_0150) >> 11) as i16 as i64;
        let mut chan = (rd64(nreg + 0x01e0_8000) >> 48) as i8 as i64;
        let mut count: i32;
        if link == -2 || link == 0 {
            fn_680cc(text + 7208);
            count = rd32(tab + 8) as i32;
            let mut i = 0;
            while i < count {
                let e = tab + 1024 * i as u64;
                if rd8(e + 32) == 1 && rd16(e + 34) as i16 as i64 == node {
                    chan = rd8(e + 40) as i8 as i64;
                    link = rd16(e + 44) as i16 as i64;
                    break;
                }
                i += 1;
            }
            if link == -2 {
                fn_680cc(text + 7264);
                return -1;
            }
        } else {
            count = rd32(tab + 8) as i32;
        }
        let mut i = 0;
        if count > 0 {
            let mut e = tab;
            loop {
                if rd8(e + 32) == 1 {
                    let wid = rd16(e + 34) as i16 as i64;
                    let wb = (wid as u64) << 33;
                    if wid != node && (rd64(opaque(WIDGETS + wb) + 0x01e0_8000) >> 48) as i8 as i64 == chan {
                        let v = (rd64(opaque(WIDGETS + wb) + 0x01c0_0150) >> 11) as i16 as i64;
                        let other = if v == -2 || v == 0 {
                            fn_680cc(text + 7312);
                            if rd64(opaque(0x9000_0000_3400_0000 + nb)) & 0xf000 == 0xc000 {
                                rd16(e + 44) as i16 as i64
                            } else {
                                let wb2 = (rd16(e + 34) as i16 as i64 as u64) << 33;
                                rd16((0xA800_0000_0200_0000 | wb2) + 44) as i16 as i64
                            }
                        } else {
                            v
                        };
                        if link == other {
                            return rd16(e + 34) as i16 as i64;
                        }
                        count = rd32(tab + 8) as i32;
                    }
                }
                i += 1;
                if i >= count {
                    break;
                }
                e += 1024;
            }
        }
        fn_680cc(text + 7368);
        -1
    }
}
