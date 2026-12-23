//! Phase 0 of `HalInitSystem` (design 4.2), as one function over the backend and a small trait
//! for what the kernel offers, so the order is tested on the host.
use crate::cache;
use crate::clock::{self, Calibration};
use crate::console;
use crate::irq;
use bridge::pci::Windows;
use crate::platform::{Platform, HUB_WIDGET_AUTO};
use hub::pi;
use mmio::Backend;

pub const MISMATCHED_HAL: u32 = 0x79;
/// TLB entries and ASIDs of the R10000 (the kernel sets 64 for implementation 9).
pub const TB_ENTRIES: u32 = 64;
pub const PROCESS_IDS: u32 = 256;
/// `KeSetTimeIncrement(max, min)` in 100 ns units, as the shipped HALs.
pub const TIME_INCREMENT_MIN: u32 = 10_000;

/// Bridge Device register swap bits: translated, direct and programmed (bits 20, 19, 13).
const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
/// The DMA swap bits alone. The IOC3 gets them set: its DMA reads and writes memory in a big-endian
/// word layout, which with a little-endian Bridge only a word reversal at the Bridge turns into a byte
/// stream (QEMU's IOC3 model composes it that way; the chip's own lane placement is not known).
const DEV_DMA_SWAPS: u32 = (1 << 20) | (1 << 19);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BugCheck {
    pub code: u32,
    pub a: u32,
    pub b: u32,
}

/// `OrigiNT` bug checks the HAL raises itself, parameter 1 naming the cause.
pub const HAL_BUGCHECK: u32 = 0x4f52_4947;
pub const WHY_BRIDGE_BIG_ENDIAN: u32 = 1;
pub const WHY_CACHE_ERROR: u32 = 2;
pub const WHY_HUB_ERROR: u32 = 3;
pub const WHY_DMA_RANGE: u32 = 4;
/// The platform words ask for the Hub's Crossbow port and no single port besides the BaseIO is up.
/// Parameter 2 is the mask of ports that are.
pub const WHY_NO_HUB_WIDGET: u32 = 5;
/// Phase 1 could not reserve the 64 MiB of system PTEs the wired window is cut from.
pub const WHY_NO_WIRED_RANGE: u32 = 6;

pub trait Kernel {
    fn prcb_major_version(&self) -> u16;
    fn set_tb_entries(&mut self, n: u32);
    fn set_process_ids(&mut self, n: u32);
    fn install_irql_tables(&mut self, mask: [u8; 32], table: [u8; 9]);
    /// The data and instruction bus error routines and the cache error routine.
    fn install_error_routines(&mut self);
    /// The IRQL 3 and IRQL 7 slots of `PCR.InterruptRoutine`.
    fn install_interrupt_entries(&mut self);
    fn set_stall_scale(&mut self, scale: u32);
    fn set_dma_io_coherency(&mut self, bits: u32);
    fn set_dispatch_table_version(&mut self, v: u32);
    fn set_time_increment(&mut self, max: u32, min: u32);
}

pub struct Phase0 {
    /// The platform words with the Hub's widget filled in when the firmware left it to the HAL.
    pub platform: Platform,
    pub cal: Calibration,
    pub windows: Windows,
    /// The carrier Bridge's device windows, when the platform has one.
    pub carrier_windows: Option<Windows>,
    pub uart: Option<u64>,
    pub banner: crate::banner::Info,
}

/// Checks that a Bridge is in its default system mode with 4 KiB translation pages, and clears the swap bits of its devices
/// (an IOC3 keeps the DMA ones). Returns its identification register.
fn prepare_bridge<B: Backend>(b: &mut B, slots: bridge::pci::Slots) -> Result<u32, BugCheck> {
    let widget = slots.widget;
    let id = bridge::bridge32(b, widget, bridge::ID);
    if bridge::bridge32(b, widget, bridge::CONTROL) & bridge::CONTROL_SYS_END != 0 {
        return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: id });
    }
    // map registers are 4 KiB translation pages
    let ctl = bridge::bridge32(b, widget, bridge::CONTROL);
    if ctl & bridge::CONTROL_PAGE_16K != 0 {
        bridge::set_bridge32(b, widget, bridge::CONTROL, ctl & !bridge::CONTROL_PAGE_16K);
    }
    for slot in 0..bridge::DEVICES {
        let old = bridge::bridge32(b, widget, bridge::device(slot));
        let want = old & !DEV_SWAPS | if slots.is_ioc3(b, slot) { DEV_DMA_SWAPS } else { 0 };
        if want != old {
            bridge::set_bridge32(b, widget, bridge::device(slot), want);
        }
    }
    Ok(id)
}

pub fn phase0<B: Backend, K: Kernel>(b: &mut B, k: &mut K, p: &Platform) -> Result<Phase0, BugCheck> {
    let major = k.prcb_major_version();
    if major != 1 {
        return Err(BugCheck { code: MISMATCHED_HAL, a: 1, b: major as u32 });
    }
    k.set_tb_entries(TB_ENTRIES);
    k.set_process_ids(PROCESS_IDS);
    k.install_irql_tables(irq::irql_mask(), irq::irql_table());
    k.install_error_routines();
    k.install_interrupt_entries();

    // The Bridge must be in its default system mode, and no device may swap bytes.
    let bridge_id = prepare_bridge(b, p.slots())?;
    if let Some(c) = p.carrier_slots() {
        prepare_bridge(b, c)?;
    }
    let found;
    let p = if p.hub_widget == HUB_WIDGET_AUTO as u8 {
        match xbow::hub_widget(b, p.bridge_widget, p.xio_boards | p.carrier.and_then(|c| c.widget.checked_sub(8)).map_or(0, |n| 1 << n)) {
            Some(w) => {
                found = Platform { hub_widget: w, ..*p };
                // the firmware that left the widget to us has not pointed the direct map at it
                let dm = bridge::bridge32(b, p.bridge_widget, bridge::DIRECT_MAP);
                bridge::set_bridge32(b, p.bridge_widget, bridge::DIRECT_MAP, dm & !bridge::DIRECT_WIDGET | (w as u32) << 20);
                &found
            }
            None => return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_NO_HUB_WIDGET, b: xbow::alive_links(b) as u32 }),
        }
    } else {
        p
    };
    if let Some(c) = p.carrier {
        // a card behind the carrier DMAs through its own Bridge's direct map, and the HAL's logical addresses are the first's
        let dm = bridge::bridge32(b, p.bridge_widget, bridge::DIRECT_MAP);
        bridge::set_bridge32(b, c.widget, bridge::DIRECT_MAP, dm);
    }
    let mut windows = Windows::from_bridge(b, p.bridge_widget);
    let carrier_windows = p.carrier.map(|c| Windows::from_bridge(b, c.widget));
    let bar0 = bridge::cfg32(b, p.bridge_widget, p.ioc3_device, 0x10) & !0xf;
    let uart = console::uart_a(b, &mut windows, bar0);
    let ioc3_bar = uart.map(|u| u - ioc3::UART_A);
    irq::quiesce(b, p, ioc3_bar);
    irq::program_pins(b, p);

    let cal = clock::calibrate(b);
    k.set_stall_scale(cal.stall_scale);
    k.set_dispatch_table_version(1);
    k.set_time_increment(hal_common::clock::TIME_INCREMENT, TIME_INCREMENT_MIN);
    k.set_dma_io_coherency(cache::DMA_COHERENCY);

    let banner = crate::banner::Info {
        bridge_id,
        bridge_widget: p.bridge_widget,
        hub_id: hub::hub64(b, hub::HUB_II_WIDGET_ID) as u32,
        nasid: p.nasid,
        cpu: (hub::hub64(b, hub::HUB_PI + pi::CPU_NUM) & 1) as u8,
        count_hz: cal.rate,
    };
    Ok(Phase0 { platform: *p, cal, windows, carrier_windows, uart, banner })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use mmio::rec::{Op, Recorder};

    #[derive(Default)]
    struct Kern {
        major: u16,
        log: std::vec::Vec<std::string::String>,
    }

    impl Kernel for Kern {
        fn prcb_major_version(&self) -> u16 {
            self.major
        }
        fn set_tb_entries(&mut self, n: u32) {
            self.log.push(std::format!("tb {n}"));
        }
        fn set_process_ids(&mut self, n: u32) {
            self.log.push(std::format!("pid {n}"));
        }
        fn install_irql_tables(&mut self, mask: [u8; 32], table: [u8; 9]) {
            self.log.push(std::format!("irql {} {:?}", mask[16 + 4], table));
        }
        fn install_error_routines(&mut self) {
            self.log.push("errors".into());
        }
        fn install_interrupt_entries(&mut self) {
            self.log.push("entries".into());
        }
        fn set_stall_scale(&mut self, s: u32) {
            self.log.push(std::format!("stall {s}"));
        }
        fn set_dma_io_coherency(&mut self, bits: u32) {
            self.log.push(std::format!("coherency {bits}"));
        }
        fn set_dispatch_table_version(&mut self, v: u32) {
            self.log.push(std::format!("dispatch {v}"));
        }
        fn set_time_increment(&mut self, a: u32, b: u32) {
            self.log.push(std::format!("increment {a} {b}"));
        }
    }

    const BR: u64 = 0x0800_0000;

    /// The Origin 200 after the PROM and the shim: Bridge ID, SYS_END clear, IOC3 BAR0 at
    /// 0x08600000 behind window 2, a 97.5 MHz Count.
    fn machine() -> Recorder {
        let mut r = hub::recorder_with_clock(97_500_000);
        r.regs.insert(BR, 0x4c00_206d);
        r.regs.insert(BR + 0x20, 0x7f00_31ff);
        for slot in 0..8u64 {
            let base = [0x082u64, 0x084, 0x086, 5, 6, 7, 8, 9][slot as usize];
            r.regs.insert(BR + 0x200 + 8 * slot, 0x1800_1000 | base);
        }
        r.regs.insert(BR + 0x2_0000 + 2 * 0x1000 + 0x10, 0x0860_0000);
        r.regs.insert(0x0140_0000, 0x1c10_1001u64.swap_bytes());
        r
    }

    #[test]
    fn a_wrong_prcb_version_is_the_first_and_only_thing() {
        let mut r = machine();
        let mut k = Kern { major: 2, ..Default::default() };
        let e = phase0(&mut r, &mut k, &Platform::ORIGIN200).err().unwrap();
        assert_eq!(e, BugCheck { code: 0x79, a: 1, b: 2 });
        assert!(k.log.is_empty() && r.ops.is_empty());
    }

    #[test]
    fn phase_0_follows_the_design_order() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k, &Platform::ORIGIN200).ok().unwrap();
        let log: Vec<&str> = k.log.iter().map(|s| s.as_str()).collect();
        assert_eq!(log[0], "tb 64");
        assert_eq!(log[1], "pid 256");
        assert!(log[2].starts_with("irql 3 [255, 254, 252, 248, 248, 248, 248, 0, 0]"));
        assert_eq!(&log[3..5], ["errors", "entries"]);
        assert_eq!(log[5], "stall 98", "a 97.5 MHz Count rounds up");
        assert_eq!(&log[6..], ["dispatch 1", "increment 100000 10000", "coherency 7"]);
        assert_eq!(ph.uart, Some(BR + 0x60_0000 + 0x2_0178));
        assert!((ph.cal.rate as i64 - 97_500_000).abs() < 100_000);
    }

    #[test]
    fn interrupts_are_quiet_before_the_clock_is_calibrated() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::ORIGIN200).ok().unwrap();
        let first_rt = r.ops.iter().position(|o| matches!(o, Op::IoRead { pa: 0x0103_0100, .. })).unwrap();
        let quiet = r.ops.iter().position(|o| *o == Op::IoWrite { pa: BR + 0x108, bytes: 4, v: 0 }).unwrap();
        assert!(quiet < first_rt, "Bridge INT_ENABLE is cleared first");
        assert!(r.ops.iter().all(|o| !matches!(o, Op::SetStatus(_))), "phase 0 never touches Status itself");
    }

    /// An Origin 2000 node: ports 0 and 1 of the Crossbow up (status read byte-reversed).
    fn deskside() -> Recorder {
        let mut r = machine();
        for n in 0..8u64 {
            let st: u32 = if n < 2 { 0x8000_0000 } else { 0x20 };
            r.regs.insert(0x100 + 0x40 * n + 0x10 + 4, st.swap_bytes() as u64);
        }
        r
    }

    #[test]
    fn a_hub_widget_left_to_the_hal_is_found_on_the_crossbow_and_names_the_interrupt_target() {
        let auto = Platform { hub_widget: HUB_WIDGET_AUTO as u8, board: crate::platform::Board::Origin2000, ..Platform::ORIGIN200 };
        let mut r = deskside();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k, &auto).ok().unwrap();
        assert_eq!(ph.platform.hub_widget, 9);
        assert_eq!(r.regs[&(BR + 0x80)] & 0x00f0_0000, 9 << 20, "the direct map names the Hub's port too");
        let dest = r.io_writes().iter().find(|w| w.0 == BR + 0x30 + 4 || w.0 == BR + 0x30).map(|w| w.2).unwrap();
        assert_eq!(dest >> 16 & 0xf, 9, "Bridge interrupt destination upper word carries the widget: {dest:#x}");
    }

    #[test]
    fn the_carrier_bridge_dmas_to_the_hub_as_the_baseio_does() {
        let auto = Platform { hub_widget: HUB_WIDGET_AUTO as u8, board: crate::platform::Board::Origin2000, carrier: Some(crate::platform::Carrier { widget: 12, present: 1 }), ..Platform::ORIGIN200 };
        let mut r = deskside();
        r.regs.insert(0x0c00_0020, 0x7f00_31ff);
        // a Bridge's reset direct map: 512 MiB added, widget 0
        r.regs.insert(0x0c00_0080, 0x0002_0000);
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &auto).ok().unwrap();
        assert_eq!(r.regs[&0x0c00_0080], r.regs[&(BR + 0x80)], "one direct map for both Bridges: the logical addresses the HAL hands out are computed from the first's");
        assert_eq!(r.regs[&0x0c00_0080] & 0x00f0_0000, 9 << 20);
    }

    #[test]
    fn with_no_port_besides_the_baseio_up_the_boot_stops_naming_the_ports_that_are() {
        let auto = Platform { hub_widget: HUB_WIDGET_AUTO as u8, ..Platform::ORIGIN200 };
        let mut r = deskside();
        r.regs.insert(0x100 + 0x40 + 0x10 + 4, 0x20u64.swap_bytes() >> 32);
        let e = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &auto).err().unwrap();
        assert_eq!(e, BugCheck { code: HAL_BUGCHECK, a: WHY_NO_HUB_WIDGET, b: 1 });
    }

    #[test]
    fn the_carrier_bridge_is_held_to_the_same_rules() {
        let carrier = Platform { carrier: Some(crate::platform::Carrier { widget: 12, present: 1 }), ..Platform::ORIGIN200 };
        let mut r = machine();
        r.regs.insert(0x0c00_0020, 0x7f00_31ff);
        r.regs.insert(0x0c00_0200, (0x1800_1000 | DEV_SWAPS) as u64);
        let ph = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &carrier).ok().unwrap();
        assert_eq!(r.regs[&0x0c00_0200], 0x1800_1000, "its device swap bits clear");
        assert!(ph.carrier_windows.is_some());
        r.regs.insert(0x0c00_0020, 0x7f00_33ff);
        let e = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &carrier).err().unwrap();
        assert_eq!((e.code, e.a), (HAL_BUGCHECK, WHY_BRIDGE_BIG_ENDIAN));
    }

    #[test]
    fn a_big_endian_bridge_stops_the_boot() {
        let mut r = machine();
        r.regs.insert(BR + 0x20, 0x7f00_33ff);
        let mut k = Kern { major: 1, ..Default::default() };
        let e = phase0(&mut r, &mut k, &Platform::ORIGIN200).err().unwrap();
        assert_eq!(e, BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: 0x4c00_206d });
    }

    #[test]
    fn device_swap_bits_are_cleared_and_other_bits_kept() {
        let mut r = machine();
        r.regs.insert(BR + 0x200 + 8, (0x1800_1084 | DEV_SWAPS) as u64);
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::ORIGIN200).ok().unwrap();
        assert_eq!(r.regs[&(BR + 0x208)], 0x1800_1084);
        assert_eq!(r.regs[&(BR + 0x200)], 0x1800_1082, "an untouched register is not rewritten");
    }

    #[test]
    fn translation_pages_are_4_kib() {
        let mut r = machine();
        let ctl = BR + bridge::CONTROL + bridge::BRIDGE_REG_LANE;
        r.regs.insert(ctl, 0x0020_1000);
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::ORIGIN200).ok().unwrap();
        assert_eq!(r.regs[&ctl], 0x1000, "bit 21 clears, the rest stays");
    }

    #[test]
    fn the_ioc3_swaps_dma_words_and_no_other_device_swaps() {
        let mut r = machine();
        r.regs.insert(BR + 0x200 + 8 * 2, 0x1800_1084);
        r.regs.insert(BR + 0x200 + 8 * 5, (0x1800_1084 | DEV_DMA_SWAPS) as u64);
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::ORIGIN200).ok().unwrap();
        assert_eq!(r.regs[&(BR + 0x200 + 8 * 2)], (0x1800_1084 | DEV_DMA_SWAPS) as u64, "device 2 is the IOC3");
        assert_eq!(r.regs[&(BR + 0x200 + 8 * 5)], 0x1800_1084, "a card does not");
    }

    #[test]
    fn an_ioc3_card_gets_the_dma_swaps_too_on_either_bridge() {
        const CARRIER: u64 = 0x0c00_0000;
        let mut r = machine();
        r.regs.insert(CARRIER + 0x20, 0x7f00_31ff);
        for bridge in [BR, CARRIER] {
            r.regs.insert(bridge + 0x2_0000 + 0x1000, 0x0003_10a9);
            r.regs.insert(bridge + 0x208, 0x1800_1084);
        }
        let p = Platform { carrier: Some(crate::platform::Carrier { widget: 12, present: 0b10 }), ..Platform::ORIGIN200 };
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &p).ok().unwrap();
        assert_eq!(r.regs[&(BR + 0x208)], (0x1800_1084 | DEV_DMA_SWAPS) as u64);
        assert_eq!(r.regs[&(CARRIER + 0x208)], (0x1800_1084 | DEV_DMA_SWAPS) as u64);
    }

    #[test]
    fn the_banner_reports_what_phase_0_read() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k, &Platform::ORIGIN200).ok().unwrap();
        assert_eq!((ph.banner.bridge_id, ph.banner.hub_id, ph.banner.cpu), (0x4c00_206d, 0x1c10_1001, 0));
    }
}
