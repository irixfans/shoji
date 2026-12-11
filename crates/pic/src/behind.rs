//! The PCI-to-PCI bridge behind a PIC head: a Tezro's TI PCI2050 (104c:ac28) at head 0 device 2, with the audio chip on the bus
//! behind it. The stage numbers the bus and sets the bridge's windows to the fixed ranges below, and the HAL places the
//! card's BARs inside them. Register layout is the PCI-to-PCI bridge specification's type-1 header (the PCI2050 manual, p. 4-2 to 4-15).
use crate::Head;
use mmio::Io;

/// The bridge's identity word, vendor in the low half.
pub const ID: u32 = 0xac28_104c;
/// The bus number the stage gives the bus behind the bridge: clear of the head numbers.
pub const SECONDARY_BUS: u8 = 16;
/// Secondary devices 0 to 15 each have an IDSEL line (the PCI2050 manual, p. 3-4).
pub const DEVICES: u8 = 16;
/// I/O space behind the bridge: two 4 KiB pages, next to the two the head's own cards use (`bridge::pci::IO_BASE`).
pub const IO_BASE: u32 = 0x0a00_2000;
pub const IO_LIMIT: u32 = 0x0a00_3fff;
/// Memory behind the bridge: one megabyte, one device window of the head, far above the head's own bump range.
pub const MEM_BASE: u32 = 0x0d00_0000;
pub const MEM_LIMIT: u32 = 0x0d0f_ffff;

const COMMAND: u16 = 0x04;
const BUS_NUMBERS: u16 = 0x18;
const IO_WINDOW: u16 = 0x1c;
const MEM_WINDOW: u16 = 0x20;
const PREFETCH_WINDOW: u16 = 0x24;
const IO_UPPER: u16 = 0x30;
/// I/O space, memory space and bus master.
const COMMAND_ON: u32 = 7;

/// A bridge on a head and the bus behind it, as the stage found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behind {
    /// The bridge's configuration device on the head, 1 to 4.
    pub bridge: u8,
    pub bus: u8,
    /// Bit n: secondary device n answered.
    pub present: u16,
}

impl Behind {
    /// `None` for a value out of range, so a bad block is not half used.
    pub fn new(bridge: u8, bus: u8, present: u16) -> Option<Behind> {
        (crate::cfg::answers(bridge) && bus != 0 && present != 0).then_some(Behind { bridge, bus, present })
    }

    pub const fn answers(self, device: u8) -> bool {
        device < DEVICES && self.present & 1 << device != 0
    }
}

/// The Bedrock pin INTx of secondary `device` reaches: the bridge passes it on as INT(x + device) mod 4 of its own device.
pub const fn pin_of(bridge: u8, device: u8, intx: u8) -> u8 {
    crate::irq::pin_of(bridge, (intx + device) & 3)
}

impl Head {
    /// Numbers the bus behind the bridge at `device`, points its windows at the fixed ranges, switches off its prefetchable window
    /// (base above limit) and turns on forwarding and mastering. The command register goes last so nothing forwards half set up.
    pub fn program_bridge<B: Io>(self, b: &mut B, device: u8) {
        self.cfg_write32(b, device, 0, COMMAND, 0);
        // primary 0 (head 0), secondary and subordinate the same bus
        self.cfg_write32(b, device, 0, BUS_NUMBERS, (SECONDARY_BUS as u32) << 8 | (SECONDARY_BUS as u32) << 16);
        // 32-bit I/O addressing reads 1 in the low nibble of each byte; the secondary status half is written 0
        let io = |a: u32| (a >> 8 & 0xf0) | 1;
        self.cfg_write32(b, device, 0, IO_WINDOW, io(IO_BASE) | io(IO_LIMIT) << 8);
        self.cfg_write32(b, device, 0, IO_UPPER, IO_BASE >> 16 | (IO_LIMIT >> 16) << 16);
        self.cfg_write32(b, device, 0, MEM_WINDOW, (MEM_BASE >> 16 & 0xfff0) | (MEM_LIMIT >> 16 & 0xfff0) << 16);
        self.cfg_write32(b, device, 0, PREFETCH_WINDOW, 0xfff0);
        self.cfg_write32(b, device, 0, 0x28, 0);
        self.cfg_write32(b, device, 0, 0x2c, 0);
        self.cfg_write32(b, device, 0, COMMAND, COMMAND_ON);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg;
    use std::collections::BTreeMap;

    /// Head 0 with a PCI2050 at device 2 and a card at secondary device 2. A type-1 cycle reaches the card only while the
    /// bridge's secondary number is the selected bus and its command register forwards, as the bridge specification has it.
    struct Fabric {
        head: Head,
        selector: u64,
        bridge: BTreeMap<u16, u32>,
        card: BTreeMap<u16, u32>,
    }

    impl Fabric {
        fn new() -> Fabric {
            let bridge = BTreeMap::from([(0, ID), (4, 0x0280_0000), (8, 0x0604_0001), (0xc, 0x0001_0000)]);
            let card = BTreeMap::from([(0, 0x1724_1412), (4, 0x0210_0000)]);
            Fabric { head: Head::new(15, 0), selector: 0, bridge, card }
        }
        fn forwards(&self, bus: u8) -> bool {
            let n = self.bridge.get(&0x18).copied().unwrap_or(0);
            let (sec, sub) = ((n >> 8) as u8, (n >> 16) as u8);
            sec != 0 && (sec..=sub).contains(&bus) && self.bridge.get(&4).copied().unwrap_or(0) & 7 != 0
        }
    }

    impl Io for Fabric {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            let off = pa - self.head.base();
            if bytes == 8 {
                return if off == cfg::CFG1_SELECT { self.selector } else { 0 };
            }
            let reg = (off & 0xff) as u16;
            if off >> 12 == 0x22 {
                return self.bridge.get(&reg).copied().unwrap_or(0) as u64;
            }
            if off >> 12 == 0x28 {
                let (bus, dev) = ((self.selector >> 16) as u8, (self.selector >> 11 & 0x1f) as u8);
                if self.forwards(bus) && dev == 2 {
                    return self.card.get(&reg).copied().unwrap_or(0) as u64;
                }
                return 0xffff_ffff;
            }
            panic!("unexpected read at {off:#x}");
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            let off = pa - self.head.base();
            if bytes == 8 {
                assert_eq!(off, cfg::CFG1_SELECT);
                self.selector = v;
            } else if off >> 12 == 0x22 {
                self.bridge.insert((off & 0xff) as u16, v as u32);
            } else {
                panic!("unexpected write at {off:#x}");
            }
        }
        fn sync(&mut self) {}
    }

    #[test]
    fn a_type_1_cycle_names_its_bus_and_device_in_the_selector() {
        assert_eq!(cfg::select(16, 2), 0x0010_1000);
        let mut f = Fabric::new();
        let h = f.head;
        h.program_bridge(&mut f, 2);
        assert_eq!(h.cfg1_read32(&mut f, SECONDARY_BUS, 2, 0, 0), 0x1724_1412);
        assert_eq!(f.selector, 0x0010_1000);
    }

    #[test]
    fn nothing_is_forwarded_until_the_bus_is_numbered_and_the_command_register_is_on() {
        let mut f = Fabric::new();
        let h = f.head;
        assert_eq!(h.cfg1_read32(&mut f, SECONDARY_BUS, 2, 0, 0), 0xffff_ffff);
        h.program_bridge(&mut f, 2);
        assert_eq!(f.bridge[&4] & 7, 7, "I/O, memory and bus master");
        assert_eq!(h.cfg1_read32(&mut f, SECONDARY_BUS, 2, 0, 0) as u16, 0x1412);
        assert_eq!(h.cfg1_read32(&mut f, SECONDARY_BUS, 3, 0, 0), 0xffff_ffff, "an empty slot");
        assert_eq!(h.cfg1_read32(&mut f, SECONDARY_BUS + 1, 2, 0, 0), 0xffff_ffff, "past the subordinate bus");
    }

    #[test]
    fn the_windows_cover_the_fixed_ranges_and_the_prefetchable_one_is_off() {
        let mut f = Fabric::new();
        let h = f.head;
        h.program_bridge(&mut f, 2);
        assert_eq!(f.bridge[&0x18], 0x0010_1000, "primary 0, secondary and subordinate 16");
        // I/O base and limit bytes name 4 KiB pages with the 32-bit flag; the upper halves are 0x0a00
        assert_eq!(f.bridge[&0x1c], 0x3121);
        assert_eq!(f.bridge[&0x30], 0x0a00_0a00);
        assert_eq!(f.bridge[&0x20], 0x0d00_0d00);
        assert_eq!(f.bridge[&0x24] as u16, 0xfff0);
        assert_eq!(f.bridge[&0x24] >> 16, 0, "base above limit: no prefetchable window");
        // the ranges the registers describe: the base's page from the byte and upper half, the limit's page filled to its end
        let (lo, up) = (f.bridge[&0x1c], f.bridge[&0x30]);
        assert_eq!((up & 0xffff) << 16 | (lo & 0xf0) << 8, IO_BASE);
        assert_eq!((up >> 16) << 16 | (lo >> 8 & 0xf0) << 8 | 0xfff, IO_LIMIT);
        let mem = f.bridge[&0x20];
        assert_eq!(((mem & 0xfff0) << 16, (mem >> 16 & 0xfff0) << 16 | 0xf_ffff), (MEM_BASE, MEM_LIMIT));
    }

    #[test]
    fn a_card_behind_the_bridge_reaches_the_pin_of_its_swizzled_line() {
        // the audio chip at secondary device 2, INTA: line (0 + 2) mod 4 = C of the bridge's device 2, which is the PIC's pin 1
        assert_eq!(pin_of(2, 2, 0), 1);
        assert_eq!(pin_of(2, 3, 0), 5, "device 3's INTA is the bridge's INTD");
        assert_eq!(pin_of(2, 0, 0), 1, "device 0's INTA is the bridge's INTA, pin = slot 1");
        assert_eq!(pin_of(2, 1, 0), 5);
    }

    #[test]
    fn a_bad_description_of_the_bridge_is_refused() {
        assert_eq!(Behind::new(2, 16, 0b100), Some(Behind { bridge: 2, bus: 16, present: 0b100 }));
        assert_eq!(Behind::new(0, 16, 0b100), None, "device 0 is the PIC");
        assert_eq!(Behind::new(5, 16, 0b100), None);
        assert_eq!(Behind::new(2, 0, 0b100), None, "the head's own bus");
        assert_eq!(Behind::new(2, 16, 0), None, "nothing behind it");
        let b = Behind::new(2, 16, 0x8004).unwrap();
        assert!(b.answers(2) && b.answers(15) && !b.answers(3) && !b.answers(16));
    }
}
