//! Phase 0 of `HalInitSystem` (design 4.2), as one function over the backend and a small trait
//! for what the kernel offers, so the order is tested on the host.
use crate::cache;
use crate::clock::{self, Calibration};
use crate::console;
use crate::irq;
use bridge::pci::Windows;
use crate::platform::Platform;
use bedrock::pi;
use mmio::Backend;

pub const MISMATCHED_HAL: u32 = 0x79;
/// TLB entries of the R14000 and R16000 (the kernel seeds 48 on its generic R4000 path, which
/// their processor id selects; the R10000's own path sets 64).
pub const TB_ENTRIES: u32 = 64;
pub const PROCESS_IDS: u32 = 256;
/// `KeSetTimeIncrement(max, min)` in 100 ns units, as the shipped HALs.
pub const TIME_INCREMENT_MIN: u32 = 10_000;
/// The R10000 path writes this to FrameMask itself (kernel `0x1226b8`); the generic path never does.
/// Without it NT's software bits 31:30 in a PTE become frame-number bits 37:36 of a TLB entry
/// the kernel writes outside the refill.
pub const FRAME_MASK: u32 = 0xf000;

/// XBridge Device register swap bits: translated, direct and programmed (bits 20, 19, 13).
const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BugCheck {
    pub code: u32,
    pub a: u32,
    pub b: u32,
}

/// Bug checks the HAL raises itself, parameter 1 naming the cause.
pub const HAL_BUGCHECK: u32 = 0x4f52_4947;
pub const WHY_BRIDGE_BIG_ENDIAN: u32 = 1;
pub const WHY_CACHE_ERROR: u32 = 2;
pub const WHY_HUB_ERROR: u32 = 3;
pub const WHY_DMA_RANGE: u32 = 4;
/// A PIC head did not answer as one.
pub const WHY_NOT_A_PIC: u32 = 7;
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
    pub platform: Platform,
    pub cal: Calibration,
    /// The PCI head's device windows.
    pub windows: Windows,
    /// The IOC3 head's, which only the HAL's own console and clock use.
    pub io_windows: Windows,
    pub uart: Option<console::Uart>,
    pub banner: crate::banner::Info,
}

/// One XBridge head must be in its default system mode (the firmware stage clears `SYS_END`), no
/// device may swap bytes, and the direct map must name the Bedrock's crossbar widget. Returns the
/// head's identification word.
fn check_head<B: Backend>(b: &mut B, p: &Platform, widget: u8) -> Result<u32, BugCheck> {
    let id = bridge::bridge32(b, widget, bridge::ID);
    if bridge::bridge32(b, widget, bridge::CONTROL) & bridge::CONTROL_SYS_END != 0 {
        return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: id });
    }
    for slot in 0..bridge::DEVICES {
        let old = bridge::bridge32(b, widget, bridge::device(slot));
        if old & DEV_SWAPS != 0 {
            bridge::set_bridge32(b, widget, bridge::device(slot), old & !DEV_SWAPS);
        }
    }
    let dm = bridge::bridge32(b, widget, bridge::DIRECT_MAP);
    let want = dm & !bridge::DIRECT_WIDGET | (p.bedrock_widget as u32) << 20;
    if dm != want {
        bridge::set_bridge32(b, widget, bridge::DIRECT_MAP, want);
    }
    Ok(id)
}

/// Both heads of the PIC, which the firmware stage brought up little-endian. Returns head 0's
/// identification word.
fn check_pic<B: Backend>(b: &mut B, p: &Platform) -> Result<u32, BugCheck> {
    let mut first = 0;
    for head in 0..2 {
        let id = pic::Head::new(p.bridge_widget, head).check(b, p.bedrock_widget).map_err(|e| match e {
            pic::Error::BigEndian(id) => BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: id.0 },
            pic::Error::NotAPic(v) | pic::Error::ControlReadback(v) => BugCheck { code: HAL_BUGCHECK, a: WHY_NOT_A_PIC, b: v as u32 },
        })?;
        if head == 0 {
            first = id.0;
        }
    }
    Ok(first)
}

/// What every further processor needs of the mask: FrameMask is per processor, and a processor
/// the HAL does not write it on enters kernel-written entries with the PTE's software bits.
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

    let (bridge_id, windows, io_windows, uart) = if p.board.is_pic() {
        let id = check_pic(b, p)?;
        let mut windows = Windows::pic(pic::Head::new(p.bridge_widget, 0));
        let io_windows = Windows::pic(pic::Head::new(p.bridge_widget, 1));
        // the IOC4 is device `ioc3_device` of head 0, where the firmware put its BAR0
        let bar0 = p.slots().cfg32(b, p.ioc3_device, 0x10) & !0xf;
        let uart = console::uart_0(b, &mut windows, bar0);
        (id, windows, io_windows, uart)
    } else {
        let id = check_head(b, p, p.bridge_widget)?;
        check_head(b, p, p.io_widget)?;
        let windows = Windows::from_bridge(b, p.bridge_widget);
        let mut io_windows = Windows::from_bridge(b, p.io_widget);
        let bar0 = bridge::cfg32(b, p.io_widget, p.ioc3_device, 0x10) & !0xf;
        let uart = console::uart_a(b, &mut io_windows, bar0);
        (id, windows, io_windows, uart)
    };
    irq::quiesce(b, p, uart.and_then(console::Uart::ioc3_bar));
    irq::program_pins(b, p);

    let cal = clock::calibrate(b);
    k.set_stall_scale(cal.stall_scale);
    k.set_dispatch_table_version(1);
    k.set_time_increment(hal_common::clock::TIME_INCREMENT, TIME_INCREMENT_MIN);
    k.set_dma_io_coherency(cache::DMA_COHERENCY);

    let banner = crate::banner::Info {
        bridge_id,
        bridge: if p.board.is_pic() { "PIC" } else { "XBridge" },
        bridge_widget: p.bridge_widget,
        bedrock_id: bedrock::bedrock64(b, bedrock::II_WIDGET_ID) as u32,
        nasid: p.nasid,
        cpu: (bedrock::bedrock64(b, bedrock::PI + pi::CPU_NUM) & 1) as u8,
        count_hz: cal.rate,
    };
    Ok(Phase0 { platform: *p, cal, windows, io_windows, uart, banner })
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

    const E: u64 = 0x0e00_0000;
    const F: u64 = 0x0f00_0000;

    /// An Origin 300 after the firmware stage: both XBridge heads with SYS_END clear and the direct
    /// map reset, the IOC3's BAR0 at PCI 0x10000000 behind head F's window 2, a 250 MHz Count.
    fn machine() -> Recorder {
        let mut r = bedrock::recorder_with_clock(250_000_000);
        for head in [E, F] {
            r.regs.insert(head, 0x2d00_2049);
            r.regs.insert(head + 0x20, 0x0f00_300f);
            r.regs.insert(head + 0x80, 0x0002_0000);
            for slot in 0..8u64 {
                let base = [0x002u64, 0x004, 0x005, 6, 7, 8, 9, 0][slot as usize];
                r.regs.insert(head + 0x200 + 8 * slot, 0x1800_1000 | base);
            }
        }
        r.regs.insert(F + 0x200 + 16, 0x1800_1100);
        r.regs.insert(F + 0x2_0000 + 4 * 0x1000 + 0x10, 0x1000_0000);
        r.regs.insert(0x0140_0000, 0x2c11_006cu64.swap_bytes());
        r
    }

    const PIC_HEAD: [u64; 2] = [0x0f00_0000, 0x0f80_0000];
    const PIC_PLATFORM: Platform = Platform {
        board: crate::platform::Board::Origin350,
        bridge_widget: 15,
        io_widget: 15,
        ioc3_device: 1,
        ..Platform::ORIGIN300
    };

    /// A PIC the stage brought up: little-endian, identity at revision 3, one device with a swapper on.
    fn pic_machine() -> Recorder {
        let mut r = bedrock::recorder_with_clock(250_000_000);
        for (n, head) in PIC_HEAD.iter().enumerate() {
            r.regs.insert(*head, 0x3d10_2049 | (n as u64) << 16);
            r.regs.insert(head + 0x20, 0x0f00_300f);
            r.regs.insert(head + 0x80, 0x0002_0000);
        }
        r.regs.insert(PIC_HEAD[1] + 0x208, 0x1800_1001 | 1 << 13);
        r
    }

    fn phase0_pic(r: &mut Recorder) -> BugCheck {
        phase0(r, &mut Kern { major: 1, ..Default::default() }, &PIC_PLATFORM).err().unwrap()
    }

    #[test]
    fn a_pic_board_is_checked_routed_and_prints_on_the_ioc4() {
        let mut r = pic_machine();
        // the IOC4 is configuration device 1 of head 0, its BAR0 at PCI 0x1000_0000
        r.regs.insert(PIC_HEAD[0] + 0x2_0000 + 0x1000 + 0x10, 0x1000_0000);
        let ph = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &PIC_PLATFORM).ok().unwrap();
        assert_eq!(ph.uart, Some(console::Uart::Ioc4(PIC_HEAD[0] + 0x60_0000 + 0x380)), "UART 0 in the first 1 MiB window");
        assert_eq!(r.regs[&(PIC_HEAD[0] + 0x210)] & 0x1fff, 0x1100, "Device(2): memory, PCI megabyte 0x100");
        assert_eq!((ph.banner.bridge, ph.banner.bridge_id), ("PIC", 0x3d10_2049));
        assert_eq!(r.regs[&(PIC_HEAD[1] + 0x208)], 0x1800_1001, "the swapper is cleared");
        for head in PIC_HEAD {
            assert_eq!(r.regs[&(head + 0x80)] & 0x00f0_0000, 0xa << 20);
            assert_eq!(r.regs[&(head + 0x108)], 0, "pins masked");
            assert_eq!(r.regs[&(head + 0x130)] >> 48 & 0xff, if head == PIC_HEAD[0] { 16 } else { 24 });
        }
    }

    #[test]
    fn a_pic_head_still_big_endian_stops_the_boot() {
        let mut r = pic_machine();
        r.regs.insert(PIC_HEAD[1], 0x3d10_2049u64.swap_bytes());
        r.regs.insert(PIC_HEAD[1] + 0x20, 0x0f00_320f);
        assert_eq!(phase0_pic(&mut r), BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: 0x3d10_2049 });
    }

    #[test]
    fn something_else_at_the_pics_widget_stops_the_boot() {
        let mut r = pic_machine();
        r.regs.insert(PIC_HEAD[0], 0x2d00_2049);
        let e = phase0_pic(&mut r);
        assert_eq!((e.a, e.b), (WHY_NOT_A_PIC, 0x2d00_2049));
    }

    #[test]
    fn a_wrong_prcb_version_is_the_first_and_only_thing() {
        let mut r = machine();
        let mut k = Kern { major: 2, ..Default::default() };
        let e = phase0(&mut r, &mut k, &Platform::ORIGIN300).err().unwrap();
        assert_eq!(e, BugCheck { code: 0x79, a: 1, b: 2 });
        assert!(k.log.is_empty() && r.ops.is_empty());
    }

    #[test]
    fn phase_0_follows_the_design_order() {
        let mut r = machine();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k, &Platform::ORIGIN300).ok().unwrap();
        let log: Vec<&str> = k.log.iter().map(|s| s.as_str()).collect();
        assert_eq!(log[0], "tb 64");
        assert_eq!(log[1], "pid 256");
        assert!(log[2].starts_with("irql 3 [255, 254, 252, 248, 248, 248, 248, 0, 0]"));
        assert_eq!(&log[3..5], ["errors", "entries"]);
        assert_eq!(log[5], "stall 250");
        assert_eq!(&log[6..], ["dispatch 1", "increment 100000 10000", "coherency 7"]);
        assert_eq!(ph.uart, Some(console::Uart::Ioc3(F + 0x60_0000 + 0x2_0178)));
        assert!((ph.cal.rate as i64 - 250_000_000).abs() < 250_000);
    }

    #[test]
    fn the_frame_mask_is_written_before_any_device_is_touched() {
        let mut r = machine();
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::ORIGIN300).ok().unwrap();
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
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::ORIGIN300).ok().unwrap();
        let first_rt = r.ops.iter().position(|o| matches!(o, Op::IoRead { pa: 0x0103_0100, .. })).unwrap();
        let quiet = r.ops.iter().position(|o| *o == Op::IoWrite { pa: E + 0x108, bytes: 4, v: 0 }).unwrap();
        assert!(quiet < first_rt, "XBridge INT_ENABLE is cleared first");
        assert!(r.ops.iter().all(|o| !matches!(o, Op::SetStatus(_))), "phase 0 never touches Status itself");
    }

    #[test]
    fn a_big_endian_head_stops_the_boot() {
        for head in [E, F] {
            let mut r = machine();
            r.regs.insert(head + 0x20, 0x0f00_320f);
            let e = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::ORIGIN300).err().unwrap();
            assert_eq!(e, BugCheck { code: HAL_BUGCHECK, a: WHY_BRIDGE_BIG_ENDIAN, b: 0x2d00_2049 });
        }
    }

    #[test]
    fn device_swap_bits_are_cleared_and_other_bits_kept() {
        let mut r = machine();
        r.regs.insert(E + 0x200 + 8, (0x1800_1004 | DEV_SWAPS) as u64);
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::ORIGIN300).ok().unwrap();
        assert_eq!(r.regs[&(E + 0x208)], 0x1800_1004);
        assert_eq!(r.regs[&(E + 0x200)], 0x1800_1002, "an untouched register is not rewritten");
    }

    #[test]
    fn both_direct_maps_name_the_bedrocks_crossbar_widget() {
        let mut r = machine();
        phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::ORIGIN300).ok().unwrap();
        for head in [E, F] {
            assert_eq!(r.regs[&(head + 0x80)] & 0x00f0_0000, 0xa << 20);
        }
    }

    #[test]
    fn the_banner_reports_what_phase_0_read() {
        let mut r = machine();
        let ph = phase0(&mut r, &mut Kern { major: 1, ..Default::default() }, &Platform::ORIGIN300).ok().unwrap();
        assert_eq!((ph.banner.bridge_id, ph.banner.bedrock_id, ph.banner.cpu), (0x2d00_2049, 0x2c11_006c, 0));
    }
}
