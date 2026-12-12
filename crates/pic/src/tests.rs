use super::*;
use mmio::rec::Recorder;
use std::collections::BTreeMap;
use std::vec::Vec;

/// A PIC head written from the register description: 64-bit registers that a little-endian CPU
/// sees byte-reversed while Control bit 9 is set, and plain once it is clear. The identity word is
/// read-only; a revision byte and every other register is storage.
struct Chip {
    base: u64,
    regs: BTreeMap<u64, u64>,
    log: Vec<(u64, u64)>,
    /// Control bits that stick.
    control_mask: u64,
}

impl Chip {
    fn new(widget: u8, head: u8, id: u32) -> Chip {
        let mut regs = BTreeMap::new();
        regs.insert(ID, id as u64);
        regs.insert(CONTROL, 0x0f00_320f);
        for s in 0..SLOTS {
            regs.insert(device(s), 0x1800_1000 | s as u64);
        }
        Chip { base: Head::new(widget, head).base(), regs, log: Vec::new(), control_mask: !0 }
    }
    fn be(&self) -> bool {
        self.regs[&CONTROL] & CONTROL_SYS_END != 0
    }
}

impl Io for Chip {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 8, "registers are reached by ld only");
        let v = self.regs.get(&(pa - self.base)).copied().unwrap_or(0);
        if self.be() { v.swap_bytes() } else { v }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 8, "registers are reached by sd only");
        let v = if self.be() { v.swap_bytes() } else { v };
        let off = pa - self.base;
        self.log.push((off, v));
        let v = if off == CONTROL { v & self.control_mask } else { v };
        if off != ID {
            self.regs.insert(off, v);
        }
    }
    fn sync(&mut self) {}
}

const CFG: Config = Config { bus: 0, bedrock_widget: 0xa, dma_offset: 0 };

#[test]
fn the_identity_word_names_a_pic() {
    let id = Id(0x3d10_2049);
    assert_eq!((id.revision(), id.part(), id.manufacturer()), (3, 0xd102, 0x24));
    assert!(id.is_pic());
    assert!(Id(0x3d11_2049).is_pic(), "head 1's part is accepted");
    assert!(!Id(0x0d10_2049).is_pic(), "revision 0");
    assert!(!Id(0x4d10_2049).is_pic(), "revision 4");
    assert!(!Id(0x3d00_2049).is_pic(), "an XBridge-family part");
    assert!(!Id(0x3d10_2049 ^ 2).is_pic(), "another manufacturer");
}

#[test]
fn heads_are_8_mib_apart_in_the_widget() {
    assert_eq!(Head::new(15, 0).base(), 0x0f00_0000);
    assert_eq!(Head::new(15, 1).base(), 0x0f80_0000);
    assert_eq!(Head::new(11, 1).base(), 0x0b80_0000);
}

#[test]
fn a_head_in_either_order_is_recognised() {
    let mut big = Chip::new(15, 0, 0x3d10_2049);
    assert_eq!(Head::new(15, 0).probe(&mut big), Ok((Id(0x3d10_2049), false)));
    let mut little = Chip::new(15, 0, 0x3d10_2049);
    little.regs.insert(CONTROL, 0x0f00_300f);
    assert_eq!(Head::new(15, 0).probe(&mut little), Ok((Id(0x3d10_2049), true)));
}

#[test]
fn something_that_is_not_a_pic_is_refused_untouched() {
    let mut c = Chip::new(15, 0, 0x2d00_2049);
    assert!(matches!(Head::new(15, 0).bring_up(&mut c, &CFG), Err(Error::NotAPic(_))));
    assert!(c.log.is_empty());
}

#[test]
fn bring_up_takes_a_big_endian_head_to_little_endian_with_bit_9_last() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(device(2), 0x1800_1002 | DEVICE_SWAPS);
    let info = Head::new(15, 0).bring_up(&mut c, &CFG).unwrap();
    assert_eq!(info, Info { id: Id(0x3d10_2049), mode: BusMode::Pci, speed: 0 });
    assert!(!c.be());
    let ctl: Vec<u64> = c.log.iter().filter(|(o, _)| *o == CONTROL).map(|(_, v)| *v).collect();
    assert_eq!(ctl.len(), 2, "one write for the fields, one clearing bit 9");
    assert_eq!(ctl[0] & CONTROL_SYS_END, CONTROL_SYS_END);
    assert_eq!(ctl[1], ctl[0] & !CONTROL_SYS_END);
    let swap = c.log.iter().position(|(o, v)| *o == device(2) && v & DEVICE_SWAPS == 0).unwrap();
    let first_ctl = c.log.iter().position(|(o, _)| *o == CONTROL).unwrap();
    assert!(swap < first_ctl, "swappers off before the mode changes");
    assert_eq!(c.regs[&device(2)], 0x1800_1002, "other Device bits kept");
    assert_eq!(c.regs[&device(0)], 0x1800_1000, "an untouched slot is not rewritten");
    assert_eq!(c.log.iter().filter(|(o, _)| *o == device(0)).count(), 0);
}

#[test]
fn control_carries_the_widget_the_bus_and_the_constants() {
    let mut c = Chip::new(11, 1, 0x3d11_2049);
    c.regs.insert(CONTROL, 0x0f00_320f | 3 << 61 | 0x5a << 40 | 1 << 21 | CONTROL_MEM_SWAP | 0x12 << 48);
    Head::new(11, 1).bring_up(&mut c, &Config { bus: 3, ..CFG }).unwrap();
    let ctl = c.regs[&CONTROL];
    assert_eq!(ctl & 0xf, 11);
    assert_eq!(ctl >> 48 & 0xff, 3);
    assert_eq!(ctl & (3 << 61 | 0xff << 40 | 1 << 21 | CONTROL_MEM_SWAP | CONTROL_SYS_END), 0);
    assert_eq!(ctl & (3 << 30 | 1 << 29), 3 << 30 | 1 << 29, "bits 31:29 on a revision 3");
}

#[test]
fn revision_1_keeps_bit_29_clear_and_sets_the_request_timeout() {
    let mut c = Chip::new(15, 0, 0x1d10_2049);
    c.regs.insert(CONTROL, 0x0f00_320f);
    Head::new(15, 0).bring_up(&mut c, &CFG).unwrap();
    assert_eq!(c.regs[&CONTROL] & 1 << 29, 0);
    assert_eq!(c.regs[&REQ_TIMEOUT], 0x750);
    let mut r3 = Chip::new(15, 0, 0x3d10_2049);
    Head::new(15, 0).bring_up(&mut r3, &CFG).unwrap();
    assert!(!r3.regs.contains_key(&REQ_TIMEOUT));
}

#[test]
fn interrupts_are_masked_and_cleared_and_the_direct_map_names_the_bedrock() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(INT_ENABLE, 0xff);
    Head::new(15, 0).bring_up(&mut c, &CFG).unwrap();
    assert_eq!(c.regs[&INT_ENABLE], 0);
    assert_eq!(c.regs[&INT_RESET], !0);
    assert_eq!(c.regs[&INT_HOST_ERR], 0);
    assert_eq!(c.regs[&DIRECT_MAP], 0x00a0_0000, "the Tezro's value for node 0");
    assert_eq!((c.regs[&RRB_EVEN], c.regs[&RRB_ODD]), (RRB_DEFAULT, RRB_DEFAULT));
}

#[test]
fn a_head_already_little_endian_is_not_flipped_back() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(CONTROL, 0x0f00_300f);
    Head::new(15, 0).bring_up(&mut c, &CFG).unwrap();
    assert!(!c.be());
    let ctl: Vec<u64> = c.log.iter().filter(|(o, _)| *o == CONTROL).map(|(_, v)| *v).collect();
    assert_eq!(ctl.len(), 1);
    assert!(ctl.iter().all(|v| v & CONTROL_SYS_END == 0), "bit 9 is never set on the way");
}

#[test]
fn a_head_that_keeps_bit_9_is_reported() {
    struct Stuck(Chip);
    impl Io for Stuck {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.0.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            let keep = pa - self.0.base == CONTROL;
            let be = self.0.be();
            self.0.io_write(pa, bytes, v);
            if keep && be {
                // bit 9 sticks
                let c = self.0.regs[&CONTROL];
                self.0.regs.insert(CONTROL, c | CONTROL_SYS_END);
            }
        }
        fn sync(&mut self) {}
    }
    let mut s = Stuck(Chip::new(15, 0, 0x3d10_2049));
    assert!(matches!(Head::new(15, 0).bring_up(&mut s, &CFG), Err(Error::ControlReadback(_))));
}

#[test]
fn a_part_that_drops_the_bits_nobody_here_reads_still_comes_up() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.control_mask = 0x0f00_f20f;
    let info = Head::new(15, 0).bring_up(&mut c, &CFG).unwrap();
    assert_eq!(info.mode, BusMode::Pci);
    assert!(!c.be());
}

#[test]
fn check_refuses_a_big_endian_head_and_leaves_it_alone() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    assert_eq!(Head::new(15, 0).check(&mut c, 0xa), Err(Error::BigEndian(Id(0x3d10_2049))));
    assert!(c.log.is_empty());
}

#[test]
fn the_bedrock_widget_is_read_from_the_proms_direct_map_in_either_byte_order() {
    for widget in [0xa, 0xb] {
        let mut big = Chip::new(15, 0, 0x3d10_2049);
        big.regs.insert(DIRECT_MAP, (widget as u64) << 20 | 0x2_0000);
        assert_eq!(Head::new(15, 0).prom_bedrock_widget(&mut big), Ok(widget));
        let mut little = Chip::new(15, 0, 0x3d10_2049);
        little.regs.insert(CONTROL, 0x0f00_300f);
        little.regs.insert(DIRECT_MAP, (widget as u64) << 20);
        assert_eq!(Head::new(15, 0).prom_bedrock_widget(&mut little), Ok(widget));
        assert!(big.log.is_empty() && little.log.is_empty(), "reading writes nothing");
    }
}

#[test]
fn a_direct_map_that_names_no_crossbar_port_is_refused() {
    // an unwritten register, a widget below the I/O ports, and the head's own widget
    for dm in [0, 0x0070_0000, 0x00f0_0000] {
        let mut c = Chip::new(15, 0, 0x3d10_2049);
        c.regs.insert(DIRECT_MAP, dm);
        assert_eq!(Head::new(15, 0).prom_bedrock_widget(&mut c), Err(Error::DirectMap(dm)), "{dm:#x}");
    }
    let mut c = Chip::new(15, 0, 0x2d00_2049);
    assert!(matches!(Head::new(15, 0).prom_bedrock_widget(&mut c), Err(Error::NotAPic(_))));
}

#[test]
fn check_clears_swappers_and_points_the_direct_map_at_the_bedrock() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(CONTROL, 0x0f00_300f);
    c.regs.insert(device(1), 0x1800_1001 | DEVICE_SWAPS);
    c.regs.insert(DIRECT_MAP, 0x0002_0000);
    assert_eq!(Head::new(15, 0).check(&mut c, 0xa), Ok(Id(0x3d10_2049)));
    assert_eq!(c.regs[&device(1)], 0x1800_1001);
    assert_eq!(c.regs[&DIRECT_MAP], 0x00a2_0000);
    assert_eq!(c.log.len(), 2, "nothing else is rewritten");
}

#[test]
fn the_speed_and_the_bus_mode_are_read() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(CONTROL, 0x0f00_3000 | 0xf | 2 << 4);
    c.regs.insert(STATUS, STATUS_PCIX);
    let info = Head::new(15, 0).bring_up(&mut c, &CFG).unwrap();
    assert_eq!((info.mode, info.speed), (BusMode::PciX, 2));
}

#[test]
fn registers_are_only_ever_touched_by_doubleword() {
    let mut r = Recorder::new();
    let h = Head::new(15, 0);
    h.write(&mut r, INT_ENABLE, 1);
    h.read(&mut r, INT_STATUS);
    assert_eq!(r.io_writes(), [(0x0f00_0108, 8, 1)]);
    assert_eq!(r.io_reads(), [(0x0f00_0100, 8)]);
}

#[test]
fn the_interrupt_line_byte_is_the_pin_plus_one_and_absent_without_a_pin() {
    // the NEC card at device 2 has INTA and INTC on input 1, INTB on input 5
    assert_eq!([1, 2, 3].map(|p| irq::line_of(2, p)), [Some(2), Some(6), Some(2)]);
    assert_eq!((irq::line_of(2, 0), irq::line_of(2, 5), irq::line_of(0, 1), irq::line_of(5, 1)), (None, None, None, None));
}

#[test]
fn a_pin_is_the_slot_xor_4_for_b_and_d() {
    assert_eq!([0, 1, 2, 3].map(|x| irq::pin_of(1, x)), [0, 4, 0, 4]);
    assert_eq!([0, 1, 2, 3].map(|x| irq::pin_of(3, x)), [2, 6, 2, 6]);
    assert_eq!(irq::pin_of(4, 0), 3);
    assert_eq!((0..8).map(irq::slot_of_pin).collect::<Vec<_>>(), [0, 1, 2, 3, 0, 1, 2, 3]);
}

#[test]
fn levels_follow_the_heads_in_order() {
    assert_eq!((irq::level(0, 0), irq::level(0, 7), irq::level(1, 0)), (16, 23, 24));
    assert_eq!(irq::level(3, 7), 47, "a Tezro's last pin");
}

#[test]
fn the_packet_goes_to_the_nodes_pending_modify_register() {
    assert_eq!(irq::packet_address(0, 0), 0x8000_0180_0090);
    assert_eq!(irq::packet_address(0, 1), 0x8000_01a0_0090);
    assert_eq!(irq::packet_address(1, 0), 0x8080_0180_0090);
}

#[test]
fn a_pin_word_is_the_level_and_the_address_with_the_top_byte_kept() {
    let w = irq::pin_word(0xab00_0000_0000_0000 | 0x1234, 16, 0x8000_0180_0090);
    assert_eq!(w, 0xab10_8000_0180_0090);
}

#[test]
fn route_pins_programs_every_pin_the_widget_and_the_device_word() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    let h = Head::new(15, 0);
    h.bring_up(&mut c, &CFG).unwrap();
    c.regs.insert(int_addr(2), 0xcd00_0000_0000_0000);
    h.route_pins(&mut c, 0xa, 0, irq::packet_address(0, 0));
    assert_eq!(c.regs[&INT_DEST_WIDGET] >> 48 & 0xf, 0xa);
    for pin in 0..PINS {
        let w = c.regs[&int_addr(pin)];
        assert_eq!(w >> 48 & 0xff, 16 + pin as u64);
        assert_eq!(w & 0xffff_ffff_ffff, 0x8000_0180_0090);
    }
    assert_eq!(c.regs[&int_addr(2)] >> 56, 0xcd);
    assert_eq!(c.regs[&INT_DEVICE], 0b011_010_001_000_011_010_001_000);
    assert_eq!(c.regs[&INT_MODE], 0xff);
    assert_eq!(c.regs[&INT_ENABLE], 0, "routing enables nothing");
}

#[test]
fn a_pin_still_active_after_its_handlers_is_posted_again() {
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    let h = Head::new(15, 0);
    h.bring_up(&mut c, &CFG).unwrap();
    c.log.clear();
    assert!(!h.repost(&mut c, 3));
    assert!(c.log.is_empty(), "an idle pin is not forced");
    c.regs.insert(INT_STATUS, 1 << 3);
    assert!(h.repost(&mut c, 3));
    assert_eq!(c.log, [(force_pin(3), 1)]);
    assert!(!h.repost(&mut c, 2), "another pin's level is not ours");
}

#[test]
fn the_direct_window_is_2_gib_from_the_offset_and_absent_in_pci_x() {
    use dma::logical;
    assert_eq!(logical(0x0010_0000, 0x00a0_0000, BusMode::Pci), Some(0x8010_0000));
    assert_eq!(logical(0x7fff_f000, 0x00a0_0000, BusMode::Pci), Some(0xffff_f000));
    assert_eq!(logical(0x8000_0000, 0x00a0_0000, BusMode::Pci), None);
    assert_eq!(logical(0x8000_1000, 0x00a0_0001, BusMode::Pci), Some(0x8000_1000));
    assert_eq!(logical(0x0010_0000, 0x00a0_0000, BusMode::PciX), None);
    assert_eq!(logical(0x2000_0000, 0x00a2_0000, BusMode::Pci), Some(0x8000_0000), "the 512 MiB add");
}

#[test]
fn configuration_cycles_are_dword_accesses_at_the_devices_window() {
    assert_eq!(cfg::offset(1, 0, 0x10), 0x2_1010);
    assert_eq!(cfg::offset(4, 1, 0), 0x2_4100);
    assert_eq!(cfg::device_of_slot(2), 3);
    assert!(cfg::answers(1) && cfg::answers(4) && !cfg::answers(0) && !cfg::answers(5));
    let mut r = Recorder::new();
    let h = Head::new(15, 0);
    r.regs.insert(h.base() + 0x2_3004, 0xaabb_ccdd);
    assert_eq!(h.cfg_read16(&mut r, 3, 0, 6), 0xaabb);
    assert_eq!(h.cfg_read8(&mut r, 3, 0, 5), 0xcc);
    h.cfg_write8(&mut r, 3, 0, 4, 0x11);
    assert_eq!(r.regs[&(h.base() + 0x2_3004)], 0xaabb_cc11);
    h.cfg_write16(&mut r, 3, 0, 6, 0x1234);
    assert_eq!(r.regs[&(h.base() + 0x2_3004)], 0x1234_cc11);
    assert!(r.io_reads().iter().all(|&(_, b)| b == 4));
    assert!(r.io_writes().iter().all(|&(_, b, _)| b == 4));
}

#[test]
fn the_stage_places_the_onboard_bars_so_a_vga_miniport_still_finds_a_free_window() {
    // a driver reads the BCM5701's BAR0 from configuration space; unplaced it reads 0 and the chip is mapped at bus address 0
    let eth = cfg::onboard_bar(0x1645_14e4).expect("the IO9's BCM5701 gets a BAR");
    assert_eq!(eth.reg, 0x10);
    let (console, disk) = (cfg::onboard_bar(0x100a_10a9).unwrap(), cfg::onboard_bar(0x1216_1077).unwrap());
    assert_eq!(cfg::onboard_bar(0x0000_0000), None);
    // the console has a megabyte to itself; the disk and the ethernet sit in megabyte 0 below the VGA aperture, beside the window
    // `vga.sys` makes for it, so the head's four windows hold the console, the aperture, the VGA ports and one more
    assert!(console.addr % (1 << 20) == 0 && console.addr >> 20 != 0);
    for b in [disk, eth] {
        assert!(b.addr != 0 && b.addr >> 20 == 0, "{b:x?}");
    }
    assert!(disk.addr + 0x1_0000 <= eth.addr && eth.addr % 0x1_0000 == 0 && eth.addr + 0x1_0000 <= 0xa_0000);
}

#[test]
fn placing_a_bar_writes_it_and_turns_on_memory_and_bus_master() {
    let mut r = Recorder::new();
    let h = Head::new(15, 0);
    h.place_bar(&mut r, 4, cfg::Bar { reg: 0x10, addr: 0x1040_0000 });
    assert_eq!(r.regs[&(h.base() + cfg::offset(4, 0, 0x10))], 0x1040_0000);
    assert_eq!(r.regs[&(h.base() + cfg::offset(4, 0, 0x04))], 0x6);
}

#[test]
fn the_four_windows_sit_where_the_xbridge_scheme_puts_them() {
    use window::{offset, size_mib};
    assert_eq!([offset(0), offset(1), offset(2), offset(3)], [0x20_0000, 0x40_0000, 0x60_0000, 0x70_0000]);
    assert_eq!([size_mib(0), size_mib(1), size_mib(2), size_mib(3)], [2, 2, 1, 1]);
    assert_eq!(offset(3) + (1 << 20), 0x80_0000, "the last window ends at the next head");
}

#[test]
fn a_window_is_aimed_at_a_megabyte_and_keeps_the_other_device_bits() {
    use window::{Space, Windows};
    let h = Head::new(15, 1);
    let mut c = Chip::new(15, 1, 0x3d11_2049);
    c.regs.insert(CONTROL, 0x0f00_300f);
    c.regs.insert(device(2), 0x1800_0000 | 1 << 16);
    let mut w = Windows::new(h);
    let pa = w.physical(&mut c, 0x0c00_1234, Space::Memory).unwrap();
    assert_eq!(pa, h.base() + 0x60_0000 + 0x1234, "a 1 MiB window first");
    assert_eq!(c.regs[&device(2)], 0x1800_0000 | 1 << 16 | window::MEMORY | 0xc0, "base 0xc0, memory");
    assert_eq!(w.physical(&mut c, 0x0c00_5678, Space::Memory), Some(h.base() + 0x60_0000 + 0x5678), "reused");
    assert_eq!(c.log.iter().filter(|(o, _)| *o == device(2)).count(), 1);
}

#[test]
fn memory_and_io_do_not_share_a_window_and_a_big_one_is_aligned() {
    use window::{Space, Windows};
    let h = Head::new(15, 0);
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(CONTROL, 0x0f00_300f);
    let mut w = Windows::new(h);
    assert_eq!(w.alloc(&mut c, 0x0a00_0010, Space::Io), Some(2));
    assert_eq!(c.regs[&device(2)] & (window::MEMORY | window::BASE_MASK), 0xa0);
    assert_eq!(w.find(0x0a00_0010, Space::Memory), None);
    assert_eq!(w.alloc(&mut c, 0x0a00_0010, Space::Memory), Some(3));
    assert_eq!(w.alloc(&mut c, 0x0d10_0000, Space::Memory), Some(0), "the 2 MiB windows after the others");
    assert_eq!(c.regs[&device(0)] & window::BASE_MASK, 0xd0, "odd megabyte 0xd1 rounds down to the even one");
    assert_eq!(w.find(0x0d1f_ffff, Space::Memory), Some(0), "both its megabytes answer");
    assert_eq!(w.physical(&mut c, 0x0d10_0000, Space::Memory), Some(h.base() + 0x20_0000 + 0x10_0000));
}

#[test]
fn a_fifth_range_finds_no_window() {
    use window::{Space, Windows};
    let mut c = Chip::new(15, 0, 0x3d10_2049);
    c.regs.insert(CONTROL, 0x0f00_300f);
    let mut w = Windows::new(Head::new(15, 0));
    for n in 0..4u32 {
        assert!(w.physical(&mut c, 0x0c00_0000 + n * 0x10_0000 * 4, Space::Memory).is_some());
    }
    assert_eq!(w.physical(&mut c, 0x0f00_0000, Space::Memory), None);
}

#[test]
fn a_raw_identity_word_is_recognised_in_either_order_and_nothing_else_is() {
    assert_eq!(Id::identify(0x3d10_2049), Some((Id(0x3d10_2049), true)));
    assert_eq!(Id::identify(0x3d10_2049u64.swap_bytes()), Some((Id(0x3d10_2049), false)));
    assert_eq!(Id::identify(0), None, "an absent widget reads zero");
    assert_eq!(Id::identify(0x2d00_2049), None);
}

#[test]
fn bus_numbers_run_over_the_pics_heads_in_order() {
    let one = Pics::new(15, None);
    assert_eq!((one.buses(), one.head(0), one.head(1), one.head(2)), (2, Some(Head::new(15, 0)), Some(Head::new(15, 1)), None));
    let two = Pics::new(15, Some(SECOND_WIDGET));
    assert_eq!(two.buses(), 4);
    assert_eq!([2, 3].map(|b| two.head(b)), [Some(Head::new(11, 0)), Some(Head::new(11, 1))]);
    assert_eq!(two.head(4), None);
    for bus in 0..4 {
        assert_eq!(two.bus_of(two.head(bus).unwrap()), Some(bus));
    }
    assert_eq!(two.bus_of(Head::new(14, 0)), None);
    assert_eq!(one.bus_of(Head::new(11, 0)), None, "a PIC the board lacks has no bus");
}

#[test]
fn the_configuration_tree_names_bus_0_and_each_later_bus_with_a_card() {
    let two = Pics::new(15, Some(SECOND_WIDGET));
    assert_eq!(two.described_buses(&[0x0c, 0, 0, 0]), 0b0001);
    assert_eq!(two.described_buses(&[0x1e, 0x04, 0, 0]), 0b0011, "a card on head 1");
    assert_eq!(two.described_buses(&[0, 0x04, 0, 0x02]), 0b1011);
    assert_eq!(Pics::new(15, None).described_buses(&[0x1e, 0x04, 0x02, 0x02]), 0b0011, "no bus a board lacks");
}

#[test]
fn a_pins_level_is_16_plus_pin_and_8_more_on_each_later_head() {
    let two = Pics::new(15, Some(SECOND_WIDGET));
    assert_eq!([0, 1, 2, 3].map(|b| two.level(b, 0)), [Some(16), Some(24), Some(32), Some(40)]);
    assert_eq!(two.level(3, 7), Some(47));
    assert_eq!(two.level(4, 0), None);
    assert_eq!(Pics::new(15, None).level(2, 0), None);
    assert_eq!(two.level(0, 8), None, "eight pins");
}

#[test]
fn the_second_pics_heads_come_up_on_their_own_buses() {
    for bus in [2u8, 3] {
        let head = Pics::new(15, Some(SECOND_WIDGET)).head(bus).unwrap();
        let mut c = Chip::new(head.widget, head.head, 0x3d10_2049);
        head.bring_up(&mut c, &Config { bus, ..CFG }).unwrap();
        assert_eq!(c.regs[&CONTROL] >> 48 & 0xff, bus as u64);
        assert_eq!(c.regs[&CONTROL] & 0xf, 11);
        assert_eq!(c.regs[&DIRECT_MAP] >> 20 & 0xf, 0xa);
    }
}

mod block_tests {
    use crate::behind::Behind;
    use crate::block::*;

    const ONE: Block = Block { widget: 15, bedrock_widget: 0xa, nasid: 0, cpu_slices: 1, ioc4_pin: 0, ioc4_device: 1, present: [0x1a, 0], second: None, behind: None, functions: [0; 4] };
    const TWO: Block = Block { second: Some(Second { widget: 11, present: [0x06, 0x02] }), cpu_slices: 2, ..ONE };

    #[test]
    fn one_pic_is_version_5_exactly_as_before() {
        let (w, n) = ONE.words();
        assert_eq!(&w[..n], &[5, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0]);
        assert_eq!(Block::decode(&w[..n]), Some(ONE));
    }

    #[test]
    fn a_second_pic_is_version_6_and_round_trips() {
        let (w, n) = TWO.words();
        assert_eq!(&w[..n], &[6, 6, 15, 0xa, 0, 2, 0, 1, 0x1a, 0, 11, 0x06, 0x02]);
        assert_eq!(Block::decode(&w[..n]), Some(TWO));
    }

    #[test]
    fn a_version_5_block_with_trailing_words_still_decodes_as_one_pic() {
        let (w, n) = ONE.words();
        let mut long = w[..n].to_vec();
        long.extend([0x3000, 0x1000, 0]);
        assert_eq!(Block::decode(&long), Some(ONE));
    }

    #[test]
    fn version_6_names_no_second_pic_with_widget_0() {
        let none = [6, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0, 0, 0];
        assert_eq!(Block::decode(&none), Some(ONE));
        assert_eq!(Block::decode(&[6, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0, 0x02, 0]), None, "devices with no PIC");
    }

    #[test]
    fn a_bridge_makes_it_version_7_with_or_without_a_second_pic() {
        let x = Behind::new(2, 16, 0b100).unwrap();
        for (block, second) in [(Block { behind: Some(x), ..ONE }, None), (Block { behind: Some(x), ..TWO }, TWO.second)] {
            let (w, n) = block.words();
            assert_eq!((w[0], n, w[13..16].to_vec()), (7, WORDS_3, [2, 16, 0b100].to_vec()));
            assert_eq!(Block::decode(&w[..n]), Some(block));
            assert_eq!(Block::decode(&w[..n]).unwrap().second, second);
        }
        assert_eq!(ONE.words().1, WORDS, "no bridge, no second PIC: still version 5");
        assert_eq!(TWO.words().1, WORDS_2, "a second PIC alone: still version 6");
    }

    #[test]
    fn a_bad_bridge_refuses_the_whole_block() {
        let with = |i: usize, v: u32| {
            let mut w = Block { behind: Behind::new(2, 16, 0b100), ..ONE }.words().0;
            w[i] = v;
            Block::decode(&w)
        };
        assert_eq!(Block::decode(&Block { behind: Behind::new(2, 16, 4), ..ONE }.words().0[..15]), None, "short");
        assert_eq!(with(13, 0), None, "device 0 is the PIC");
        assert_eq!(with(13, 5), None);
        assert_eq!(with(14, 0), None, "the head's own bus");
        assert_eq!(with(14, 256), None);
        assert_eq!(with(15, 0), None, "nothing behind it");
        assert_eq!(with(15, 0x1_0000), None, "a mask wider than the 16 devices");
    }

    #[test]
    fn a_bad_second_pic_refuses_the_whole_block() {
        let with = |i: usize, v: u32| {
            let mut w = TWO.words().0;
            w[i] = v;
            Block::decode(&w)
        };
        assert_eq!(Block::decode(&TWO.words().0[..12]), None, "short");
        assert_eq!(with(10, 16), None);
        assert_eq!(with(10, 15), None, "the first PIC's widget");
        assert_eq!(with(10, 0xa), None, "the Bedrock's widget");
        assert_eq!(with(11, 0x01), None, "a card in device 0");
        assert_eq!(with(12, 0x20), None, "a card in device 5");
        assert_eq!(with(1, 3), None, "an XBridge kind");
        assert_eq!(with(0, 9), None, "a version that does not exist");
    }

    /// Device 2 of head 0 with functions 1 and 2 (the Onyx 350's USB card), in version 8's byte for device 2.
    const NEC: [u32; 4] = [0x0000_0600, 0, 0, 0];

    #[test]
    fn answering_functions_make_it_version_8_with_or_without_a_bridge_or_a_second_pic() {
        let x = Behind::new(2, 16, 0b100).unwrap();
        for block in [Block { functions: NEC, present: [0x16, 0], ..ONE }, Block { functions: NEC, present: [0x16, 0], behind: Some(x), ..TWO }, Block { functions: [0, 0, 0x0000_0400, 0], present: [0x16, 0], ..TWO }] {
            let (w, n) = block.words();
            assert_eq!((w[0], n), (8, WORDS_4));
            assert_eq!(Block::decode(&w[..n]), Some(block));
        }
        let (w, n) = Block { functions: NEC, present: [0x16, 0], ..ONE }.words();
        assert_eq!(&w[..n], &[8, 6, 15, 0xa, 0, 1, 0, 1, 0x16, 0, 0, 0, 0, 0, 0, 0, 0x600, 0, 0, 0], "no bridge and no second PIC are zero words");
    }

    #[test]
    fn a_function_the_stage_cannot_have_recorded_refuses_the_whole_block() {
        let with = |i: usize, v: u32| {
            let mut w = Block { functions: NEC, present: [0x16, 0], ..ONE }.words().0;
            w[i] = v;
            Block::decode(&w)
        };
        assert_eq!(Block::decode(&Block { functions: NEC, present: [0x16, 0], ..ONE }.words().0[..19]), None, "short");
        assert_eq!(with(16, 0x0000_0700), None, "function 0 is the device's own mask bit");
        assert_eq!(with(16, 0x0006_0000), None, "device 3 did not answer");
        assert_eq!(with(17, 0x0000_0600), None, "head 1 has no devices");
        assert_eq!(with(18, 0x0000_0600), None, "no second PIC");
        assert!(with(16, 0x0000_0600).is_some());
    }
}
