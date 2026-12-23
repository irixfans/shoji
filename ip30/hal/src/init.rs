//! Phase 0 of `HalInitSystem` (design 6), as one function over the backend and a small trait
//! for what the kernel offers, so the order is tested on the host.
use crate::cache;
use crate::clock::{self, Calibration};
use crate::console;
use crate::irq;
use bridge::pci::Windows;
use crate::platform::{Platform, MAX_EXPANSIONS};
use mmio::Backend;

pub const MISMATCHED_HAL: u32 = 0x79;
/// TLB entries and ASIDs of the R10000 (the kernel sets 64 for implementation 9).
pub const TB_ENTRIES: u32 = 64;
pub const PROCESS_IDS: u32 = 256;
/// `KeSetTimeIncrement(max, min)` in 100 ns units, as the shipped HALs.
pub const TIME_INCREMENT_MIN: u32 = 10_000;
/// NT's R10000 path writes this to FrameMask itself on every processor; the R12000 takes the generic path, which never does.
/// Without it NT's software bits 31:30 in a PTE become frame-number bits 37:36 of a TLB entry
/// the kernel writes outside the refill.
pub const FRAME_MASK: u32 = 0xf000;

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
pub const WHY_HEART_ERROR: u32 = 3;
pub const WHY_DMA_RANGE: u32 = 4;
/// An expansion's Bridge is in big-endian system mode; parameter 2 is its widget.
pub const WHY_EXPANSION_BIG_ENDIAN: u32 = 5;
/// Phase 1 could not reserve the 32 MiB of system PTEs the big BAR's wired page is cut from.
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
    pub platform: Platform,
    pub cal: Calibration,
    pub windows: Windows,
    /// The device windows of each expansion's Bridge, in `Platform::expansions` order.
    pub expansion_windows: [Option<Windows>; MAX_EXPANSIONS],
    pub uart: Option<u64>,
    /// The IOC3's BAR0 as the Bridge's configuration space holds it (a PCI address), 0 when never programmed.
    pub ioc3_bar: u32,
    pub banner: crate::banner::Info,
}

/// FrameMask is per processor and NT's kernel writes it only when PRId says R10000, so a further R12000 needs it from the HAL.
pub fn secondary<B: Backend>(b: &mut B) {
    b.set_frame_mask(FRAME_MASK);
}

pub fn phase0<B: Backend, K: Kernel>(b: &mut B, k: &mut K, p: &Platform) -> Result<Phase0, BugCheck> {
    let major = k.prcb_major_version();
    if major != 1 {
        return Err(BugCheck { code: MISMATCHED_HAL, a: 1, b: major as u32 });
    }
    k.set_tb_entries(TB_ENTRIES);
    k.set_process_ids(PROCESS_IDS);
    b.set_frame_mask(FRAME_MASK);
    k.install_irql_tables(irq::irql_mask(), irq::irql_table());
    k.install_error_routines();
    k.install_interrupt_entries();

    // The Bridge must be in its default system mode, and no device may swap bytes.
    let bridge_id = bridge::bridge32(b, p.bridge_widget, bridge::ID);
    if bridge::bridge32(b, p.bridge_widget, bridge::CONTROL) & bridge::CONTROL_SYS_END != 0 {
        return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: bridge_id });
    }
    for slot in 0..bridge::DEVICES {
        let old = bridge::bridge32(b, p.bridge_widget, bridge::device(slot));
        let want = old & !DEV_SWAPS | if p.slots().is_ioc3(b, slot) { DEV_DMA_SWAPS } else { 0 };
        if want != old {
            bridge::set_bridge32(b, p.bridge_widget, bridge::device(slot), want);
        }
    }
    // the direct map must reach HEART's widget; the stage set its offset
    let dm = bridge::bridge32(b, p.bridge_widget, bridge::DIRECT_MAP);
    let want = dm & !bridge::DIRECT_WIDGET | (p.heart_widget as u32) << 20;
    if dm != want {
        bridge::set_bridge32(b, p.bridge_widget, bridge::DIRECT_MAP, want);
    }
    let mut windows = Windows::from_bridge(b, p.bridge_widget);
    let mut expansion_windows = [None, None];
    for (slot, e) in p.expansions.iter().flatten().enumerate() {
        // PCI bus 0 is the onboard Bridge
        let slots = p.bus_slots(slot as u8 + 1).unwrap();
        expansion_windows[slot] = Some(adopt_expansion(b, p, e.widget, slots)?);
    }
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
        heart_id: heart::heart64(b, heart::WIDGET_ID) as u32,
        count_hz: cal.rate,
    };
    Ok(Phase0 { platform: *p, cal, windows, expansion_windows, uart, ioc3_bar: bar0, banner })
}

/// An expansion's Bridge gets what the onboard one does: it must be in default system mode, only an IOC3 card swaps
/// DMA words and the direct map reaches HEART's widget, whose offset the stage set. Returns its device windows.
fn adopt_expansion<B: Backend>(b: &mut B, p: &Platform, widget: u8, slots: bridge::pci::Slots) -> Result<Windows, BugCheck> {
    if bridge::bridge32(b, widget, bridge::CONTROL) & bridge::CONTROL_SYS_END != 0 {
        return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_EXPANSION_BIG_ENDIAN, b: widget as u32 });
    }
    for slot in 0..bridge::DEVICES {
        let old = bridge::bridge32(b, widget, bridge::device(slot));
        let want = old & !DEV_SWAPS | if slots.is_ioc3(b, slot) { DEV_DMA_SWAPS } else { 0 };
        if want != old {
            bridge::set_bridge32(b, widget, bridge::device(slot), want);
        }
    }
    let dm = bridge::bridge32(b, widget, bridge::DIRECT_MAP);
    let want = dm & !bridge::DIRECT_WIDGET | (p.heart_widget as u32) << 20;
    if dm != want {
        bridge::set_bridge32(b, widget, bridge::DIRECT_MAP, want);
    }
    Ok(Windows::from_bridge(b, widget))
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

    const BR: u64 = 0x1f00_0000;

    /// The Octane after the stage: Bridge ID, SYS_END clear, the direct map at widget 8 and the wrapped
    /// bank, the IOC3's BAR0 at PCI 0x10000000 behind window 2, a 97.5 MHz Count.
    fn machine() -> Recorder {
        let mut r = heart::recorder_with_clock(97_500_000);
        r.regs.insert(BR, 0x4c00_206d);
        r.regs.insert(BR + 0x20, 0x7f00_31ff);
        r.regs.insert(BR + 0x80, 0x0080_0008);
        for slot in 0..8u64 {
            let base = [0x082u64, 0x084, 0x086, 5, 6, 7, 8, 9][slot as usize];
            r.regs.insert(BR + 0x200 + 8 * slot, 0x1800_1000 | base);
        }
        r.regs.insert(BR + 0x2_0000 + 2 * 0x1000 + 0x10, 0x0860_0000);
        r.regs.insert(0x1800_0000, 0x6c00_106du64.swap_bytes());
        r
    }

    #[test]
    fn a_wrong_prcb_version_is_the_first_and_only_thing() {
        let mut r = machine();
        let mut k = Kern { major: 2, ..Default::default() };
        let e = phase0(&mut r, &mut k, &Platform::OCTANE).err().unwrap();
        assert_eq!(e, BugCheck { code: 0x79, a: 1, b: 2 });
        assert!(k.log.is_empty() && r.ops.is_empty());
    }

    #[test]
    fn phase_0_follows_the_design_order() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k, &Platform::OCTANE).ok().unwrap();
        let log: Vec<&str> = k.log.iter().map(|s| s.as_str()).collect();
        assert_eq!(log[0], "tb 64");
        assert_eq!(log[1], "pid 256");
        assert!(log[2].starts_with("irql 3 [255, 254, 252, 248, 248, 248, 248, 0, 0]"));
        assert_eq!(&log[3..5], ["errors", "entries"]);
        assert_eq!(log[5], "stall 98", "a 97.5 MHz Count rounds up");
        assert_eq!(&log[6..], ["dispatch 1", "increment 100000 10000", "coherency 7"]);
        assert_eq!(ph.uart, Some(BR + 0x60_0000 + 0x2_0178));
        assert_eq!(ph.ioc3_bar, 0x0860_0000, "the PCI address, not the window's");
        assert!((ph.cal.rate as i64 - 97_500_000).abs() < 100_000);
    }

    #[test]
    fn the_frame_mask_is_written_before_any_device_is_touched() {
        let mut r = machine();
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::OCTANE).ok().unwrap();
        let mask = r.ops.iter().position(|o| *o == Op::SetFrameMask(FRAME_MASK)).unwrap();
        let first_device = r.ops.iter().position(|o| matches!(o, Op::IoRead { .. })).unwrap();
        assert!(mask < first_device);
    }

    #[test]
    fn a_further_processor_gets_the_frame_mask_too() {
        let mut r = machine();
        secondary(&mut r);
        assert_eq!(r.ops, [Op::SetFrameMask(FRAME_MASK)]);
    }

    #[test]
    fn interrupts_are_quiet_before_the_clock_is_calibrated() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::OCTANE).ok().unwrap();
        let first_count = r.ops.iter().position(|o| matches!(o, Op::IoRead { pa: 0x0ff2_0000, .. })).unwrap();
        let quiet = r.ops.iter().position(|o| *o == Op::IoWrite { pa: BR + 0x108, bytes: 4, v: 0 }).unwrap();
        assert!(quiet < first_count, "Bridge INT_ENABLE is cleared first");
        assert!(r.ops.iter().all(|o| !matches!(o, Op::SetStatus(_))), "phase 0 never touches Status itself");
    }

    #[test]
    fn a_big_endian_bridge_stops_the_boot() {
        let mut r = machine();
        r.regs.insert(BR + 0x20, 0x7f00_33ff);
        let mut k = Kern { major: 1, ..Default::default() };
        let e = phase0(&mut r, &mut k, &Platform::OCTANE).err().unwrap();
        assert_eq!(e, BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: 0x4c00_206d });
    }

    #[test]
    fn device_swap_bits_are_cleared_and_other_bits_kept() {
        let mut r = machine();
        r.regs.insert(BR + 0x200 + 8, (0x1800_1084 | DEV_SWAPS) as u64);
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::OCTANE).ok().unwrap();
        assert_eq!(r.regs[&(BR + 0x208)], 0x1800_1084);
        assert_eq!(r.regs[&(BR + 0x200)], 0x1800_1082, "an untouched register is not rewritten");
    }

    #[test]
    fn the_ioc3_swaps_dma_words_and_no_other_device_swaps() {
        let mut r = machine();
        r.regs.insert(BR + 0x200 + 8 * 2, 0x1800_1084);
        r.regs.insert(BR + 0x200 + 8 * 5, (0x1800_1084 | DEV_DMA_SWAPS) as u64);
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k, &Platform::OCTANE).ok().unwrap();
        assert_eq!(r.regs[&(BR + 0x200 + 8 * 2)], (0x1800_1084 | DEV_DMA_SWAPS) as u64, "device 2 is the IOC3");
        assert_eq!(r.regs[&(BR + 0x200 + 8 * 5)], 0x1800_1084, "a card does not");
    }

    #[test]
    fn the_direct_map_is_pointed_at_heart_and_its_offset_kept() {
        let mut r = machine();
        r.regs.insert(BR + 0x80, 0x0010_0008);
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::OCTANE).ok().unwrap();
        assert_eq!(r.regs[&(BR + 0x80)], 0x0080_0008);
        let mut r = machine();
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::OCTANE).ok().unwrap();
        assert!(r.io_writes().iter().all(|w| w.0 != BR + 0x80), "an already right map is not rewritten");
    }

    #[test]
    fn the_banner_reports_what_phase_0_read() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k, &Platform::OCTANE).ok().unwrap();
        assert_eq!((ph.banner.bridge_id, ph.banner.heart_id), (0x4c00_206d, 0x6c00_106d));
    }

    const MB: u64 = 0x1d00_0000;

    /// The Octane with a PCI module: its Bridge as the stage left it, the direct map at the wrapped bank and a card behind the
    /// window the firmware moved.
    fn with_module() -> (Recorder, Platform) {
        let mut r = machine();
        r.regs.insert(MB, 0x4c00_206d);
        r.regs.insert(MB + 0x20, 0x7f00_31ff);
        r.regs.insert(MB + 0x80, 0x0080_0008);
        for slot in 0..8u64 {
            let base = [0x082u64, 0x084, 0x086, 5, 6, 7, 8, 9][slot as usize];
            r.regs.insert(MB + 0x200 + 8 * slot, 0x1800_1000 | base);
        }
        let p = Platform { expansions: [Some(crate::platform::Expansion { widget: 13, present: 0b1110 }), None], ..Platform::OCTANE };
        (r, p)
    }

    #[test]
    fn an_expansions_bridge_is_checked_and_its_windows_read() {
        let (mut r, p) = with_module();
        r.regs.insert(MB + 0x200 + 8 * 3, 0x1800_1000 | 0x0a3);
        let ph = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &p).ok().unwrap();
        let Some(Windows::Bridge(w)) = &ph.expansion_windows[0] else { panic!("the module's windows") };
        assert_eq!((w.widget, w.w[3].base_mib, w.w[3].claimed, w.w[4].claimed), (13, 0x0a3, true, false));
        assert!(ph.expansion_windows[1].is_none());
        assert!(Platform::OCTANE.expansions.iter().all(Option::is_none));
    }

    #[test]
    fn a_big_endian_expansion_stops_the_boot() {
        let (mut r, p) = with_module();
        r.regs.insert(MB + 0x20, 0x7f00_33ff);
        let e = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &p).err().unwrap();
        assert_eq!(e, BugCheck { code: HAL_BUGCHECK, a: WHY_EXPANSION_BIG_ENDIAN, b: 13 });
    }

    #[test]
    fn an_expansions_swap_bits_go_and_its_direct_map_names_heart() {
        let (mut r, p) = with_module();
        r.regs.insert(MB + 0x200 + 8 * 2, (0x1800_1084 | DEV_SWAPS) as u64);
        r.regs.insert(MB + 0x80, 0x0010_0008);
        // an IOC3 card in device 3
        r.regs.insert(MB + 0x2_0000 + 3 * 0x1000, 0x0003_10a9);
        r.regs.insert(MB + 0x200 + 8 * 3, 0x1800_1005);
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &p).ok().unwrap();
        assert_eq!(r.regs[&(MB + 0x200 + 8 * 2)], 0x1800_1084, "a device that is no IOC3 loses its swaps");
        assert_eq!(r.regs[&(MB + 0x200 + 8 * 3)], (0x1800_1005 | DEV_DMA_SWAPS) as u64);
        assert_eq!(r.regs[&(MB + 0x80)], 0x0080_0008);
        assert_eq!(r.regs[&(MB + 0x200)], 0x1800_1082, "an untouched register is not rewritten");
    }

    #[test]
    fn an_expansions_interrupts_are_quiet_before_the_clock_is_calibrated() {
        let (mut r, p) = with_module();
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &p).ok().unwrap();
        let first_count = r.ops.iter().position(|o| matches!(o, Op::IoRead { pa: 0x0ff2_0000, .. })).unwrap();
        let quiet = r.ops.iter().position(|o| *o == Op::IoWrite { pa: MB + 0x108, bytes: 4, v: 0 }).unwrap();
        assert!(quiet < first_count);
    }
}
