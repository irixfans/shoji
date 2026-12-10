//! The platform configuration data (design 4.2): little-endian words on the ARC system node that
//! tell the HAL what the firmware stage found. Without the block the Origin 300's defaults apply.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Origin300,
    Fuel,
    /// The PIC machines (IO9 behind a PIC instead of two XBridge heads); version 5 of the block.
    Origin350,
}

impl Board {
    pub const fn is_pic(self) -> bool {
        matches!(self, Board::Origin350)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub board: Board,
    /// The XBridge head whose slots NT sees as PCI bus 0: head E (widget 14), the option slots.
    /// On a PIC board, the PIC's widget, whose head 0 is bus 0.
    pub bridge_widget: u8,
    /// The head holding the IOC3: head F (widget 15), the IO-8's onboard devices. On a PIC board
    /// the same widget as `bridge_widget`: head 1 is bus 1.
    pub io_widget: u8,
    /// The crossbar widget the Bedrock enters at, as the bridges' packets name it.
    pub bedrock_widget: u8,
    pub nasid: u8,
    pub cpu_slices: u8,
    /// The IOC3's (a PIC board's IOC4's) interrupt pin and device number.
    pub ioc3_pin: u8,
    pub ioc3_device: u8,
    /// Bit n set: a card sits in device slot n of the PCI head (a PIC board: configuration device
    /// n, 1 to 4). The firmware stage probes; the HAL
    /// must not, since an empty slot's configuration read ends in a bus error that NT 4.0's
    /// kernel turns into a bug check.
    pub pci_present: u8,
    /// The same for the IOC3 head, which NT sees as PCI bus 1.
    pub io_present: u8,
    /// A Tezro's second PIC: its widget (0: none) and the occupied-device masks of its heads, PCI buses 2 and 3.
    pub second_widget: u8,
    pub second_present: [u8; 2],
}

pub const VERSION: u32 = 4;
pub const WORDS: usize = 11;
/// The PIC boards' block: version, board kind, PIC widget, Bedrock widget, nasid, CPU slice count,
/// IOC4 pin, IOC4 device, then the occupied-device masks of head 0 and head 1.
pub const PIC_VERSION: u32 = pic::block::VERSION;
pub const PIC_WORDS: usize = pic::block::WORDS;
/// The same with a second PIC.
pub const PIC2_VERSION: u32 = pic::block::VERSION_2;
pub const PIC2_WORDS: usize = pic::block::WORDS_2;

impl Platform {
    pub const ORIGIN300: Platform = Platform {
        board: Board::Origin300,
        bridge_widget: 14,
        io_widget: 15,
        bedrock_widget: 0xa,
        nasid: 0,
        cpu_slices: 1,
        ioc3_pin: 0,
        ioc3_device: 4,
        pci_present: 0b0000_0000,
        io_present: 0b0001_0000,
        second_widget: 0,
        second_present: [0; 2],
    };

    /// Words: version, board kind (3 Origin 300, 5 Fuel), PCI head widget, IOC3 head widget, Bedrock
    /// widget, nasid, CPU slice count, IOC3 pin, IOC3 device, the masks of occupied device slots
    /// on the PCI head and on the IOC3 head. `None` when the block is short, of another version or names a value out of
    /// range, so a bad block is not half used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        if matches!(w.first(), Some(&PIC_VERSION | &PIC2_VERSION)) {
            let b = pic::block::Block::decode(w)?;
            let second = b.second.unwrap_or(pic::block::Second { widget: 0, present: [0; 2] });
            return Some(Platform {
                board: Board::Origin350,
                bridge_widget: b.widget,
                io_widget: b.widget,
                bedrock_widget: b.bedrock_widget,
                nasid: b.nasid,
                cpu_slices: b.cpu_slices,
                ioc3_pin: b.ioc4_pin,
                ioc3_device: b.ioc4_device,
                pci_present: b.present[0],
                io_present: b.present[1],
                second_widget: second.widget,
                second_present: second.present,
            });
        }
        if w.len() < WORDS || w[0] != VERSION {
            return None;
        }
        let board = match w[1] {
            3 => Board::Origin300,
            5 => Board::Fuel,
            _ => return None,
        };
        Some(Platform {
            board,
            // the two heads share one wired TLB pair: an even widget and the odd one after it
            bridge_widget: small(w[2], 14).filter(|&v| v != 0 && v % 2 == 0)?,
            io_widget: small(w[3], 15).filter(|&v| v == w[2] as u8 + 1)?,
            bedrock_widget: small(w[4], 15)?,
            nasid: small(w[5], 127)?,
            cpu_slices: small(w[6], 2).filter(|&v| v != 0)?,
            ioc3_pin: small(w[7], bridge::PINS as u32 - 1)?,
            ioc3_device: small(w[8], bridge::DEVICES as u32 - 1)?,
            pci_present: small(w[9], 0xff)?,
            io_present: small(w[10], 0xff)?,
            second_widget: 0,
            second_present: [0; 2],
        })
    }
}

impl Platform {
    /// The PICs of a PIC board, first PIC first.
    pub fn pics(&self) -> pic::Pics {
        pic::Pics::new(self.bridge_widget, (self.second_widget != 0).then_some(self.second_widget))
    }

    /// PCI buses NT sees: the heads of the PICs on a PIC board, else the two XBridge heads.
    pub fn buses(&self) -> u8 {
        if self.board.is_pic() { self.pics().buses() } else { 2 }
    }

    /// Whether `HalAssignSlotResources` serves PCI bus `bus`: every PIC head, but an XBridge board's bus 1 is the IOC3 head.
    pub fn assignable_bus(&self, bus: u32) -> bool {
        bus == 0 || (self.board.is_pic() && bus < self.buses() as u32)
    }

    /// The occupied-device mask of PCI bus `bus`.
    pub fn present(&self, bus: u8) -> u8 {
        match bus {
            0 => self.pci_present,
            1 => self.io_present,
            _ => self.second_present[bus as usize & 1],
        }
    }

    /// PCI bus `bus`'s slots as the PCI code sees them; `None` for a bus the board lacks. Only an XBridge board's bus 1 names the IOC3.
    pub fn bus_slots(&self, bus: u8) -> Option<bridge::pci::Slots> {
        if bus >= self.buses() {
            return None;
        }
        if self.board.is_pic() {
            return bridge::pci::Slots::pic_bus(&self.pics(), bus, self.present(bus));
        }
        let (widget, io) = if bus == 0 { (self.bridge_widget, false) } else { (self.io_widget, true) };
        let (ioc3_device, ioc3_pin) = if io { (self.ioc3_device, self.ioc3_pin) } else { (NO_DEVICE, 0) };
        Some(bridge::pci::Slots { widget, head: None, present: self.present(bus), skip: None, ioc3_device, ioc3_pin })
    }

    /// The Bridge pin rule of PCI bus `bus`: the Fuel's option head has its own map, every other bus the default.
    pub fn pin_rule(&self, bus: u32) -> fn(&bridge::pci::Slots, u8, u8) -> Option<u8> {
        if self.board == Board::Fuel && bus == 0 { bridge::pci::fuel_head_e_pin } else { bridge::pci::interrupt_pin }
    }

    /// The PCI head's slots, bus 0.
    pub fn slots(&self) -> bridge::pci::Slots {
        self.bus_slots(0).unwrap()
    }

    /// The IOC3 head's slots, bus 1: on a PIC board its second head, where nothing is the IOC4.
    pub fn io_slots(&self) -> bridge::pci::Slots {
        self.bus_slots(1).unwrap()
    }
}

/// A device number no slot has.
const NO_DEVICE: u8 = 0xff;

/// `CmResourceTypeDeviceSpecific` in a `CM_PARTIAL_RESOURCE_DESCRIPTOR`.
const DEVICE_SPECIFIC: u8 = 5;

impl Platform {
    /// Reads the platform words out of the system node's configuration data: a partial resource
    /// list (version and revision, a count) whose one descriptor is device specific, with the
    /// words after its 12-byte header (data size and two reserved words). `None` for anything
    /// else, so a node without the block falls back to the defaults.
    pub fn from_resource_list(data: &[u8]) -> Option<Platform> {
        let word = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if word(1)? != 1 || word(2)? as u8 != DEVICE_SPECIFIC {
            return None;
        }
        let size = word(3)? as usize;
        if size < 4 * PIC_WORDS.min(WORDS) || data.len() < 24 + size {
            return None;
        }
        let mut w = [0u32; PIC2_WORDS];
        for (i, v) in w.iter_mut().enumerate().take(size / 4) {
            *v = word(6 + i)?;
        }
        Platform::parse(&w[..(size / 4).min(PIC2_WORDS)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: [u32; WORDS] = [4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10];

    #[test]
    fn a_block_parses_into_the_platform() {
        let p = Platform::parse(&[4, 3, 14, 15, 0xa, 0, 2, 1, 4, 0x06, 0x32]).unwrap();
        assert_eq!((p.bridge_widget, p.io_widget, p.bedrock_widget, p.cpu_slices, p.ioc3_pin), (14, 15, 0xa, 2, 1));
        assert_eq!((p.pci_present, p.io_present), (0x06, 0x32));
        assert_eq!(Platform::parse(&DEFAULT), Some(Platform::ORIGIN300));
    }

    #[test]
    fn the_fuel_block_names_the_fuel() {
        let p = Platform::parse(&[4, 5, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10]).unwrap();
        assert_eq!((p.board, p.cpu_slices), (Board::Fuel, 1));
    }

    #[test]
    fn the_fuels_head_e_routes_all_four_pins_of_devices_1_and_2() {
        let fuel = Platform::parse(&[4, 5, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10]).unwrap();
        let pins = |p: &Platform, bus, dev| [1, 2, 3, 4].map(|i| p.pin_rule(bus as u32)(&p.bus_slots(bus).unwrap(), dev, i));
        // INTA and INTC reach input d, INTB and INTD input d ^ 4 (OpenBSD's xbridge and Linux)
        assert_eq!(pins(&fuel, 0, 1), [Some(1), Some(5), Some(1), Some(5)]);
        assert_eq!(pins(&fuel, 0, 2), [Some(2), Some(6), Some(2), Some(6)]);
        assert_eq!(pins(&fuel, 0, 3), [None; 4], "no map past device 2");
        // each input is the NT vector of its bus level
        for (pin, vector) in [(1, 0x31), (2, 0x32), (5, 0x35), (6, 0x36)] {
            assert_eq!(crate::irq::from_bus_level(0, bridge::pci::bus_level(pin)).map(|v| v.0), Some(vector));
        }
        // the Origin 300's riser and the Fuel's onboard head keep their rule
        assert_eq!(pins(&Platform::ORIGIN300, 0, 2), [Some(2), Some(6), None, None]);
        assert_eq!(pins(&fuel, 1, 1), [Some(1), Some(5), None, None]);
    }

    const PIC: [u32; PIC_WORDS] = [5, 6, 15, 0xa, 0, 1, 0, 1, 0x0c, 0x06];

    #[test]
    fn the_pic_block_names_the_origin_350() {
        let p = Platform::parse(&PIC).unwrap();
        assert_eq!((p.board, p.bridge_widget, p.io_widget, p.bedrock_widget, p.cpu_slices), (Board::Origin350, 15, 15, 0xa, 1));
        assert_eq!((p.ioc3_pin, p.ioc3_device, p.pci_present, p.io_present), (0, 1, 0x0c, 0x06));
        assert!(p.board.is_pic() && !Board::Fuel.is_pic());
    }

    #[test]
    fn a_pic_boards_two_buses_are_its_two_heads_and_an_xbridge_boards_have_none() {
        let p = Platform::parse(&PIC).unwrap();
        assert_eq!((p.slots().head, p.io_slots().head), (Some(0), Some(1)));
        assert_eq!((p.slots().widget, p.io_slots().widget), (15, 15));
        assert_eq!((Platform::ORIGIN300.slots().head, Platform::ORIGIN300.io_slots().head), (None, None));
    }

    #[test]
    fn a_pic_boards_every_head_takes_slot_resources_but_an_xbridge_boards_bus_1_does_not() {
        let one = Platform::parse(&PIC).unwrap();
        assert_eq!([0, 1, 2].map(|b| one.assignable_bus(b)), [true, true, false]);
        let two = Platform::parse(&TWO_PICS).unwrap();
        assert_eq!([0, 1, 2, 3, 4].map(|b| two.assignable_bus(b)), [true, true, true, true, false]);
        assert_eq!([0, 1, 2].map(|b| Platform::ORIGIN300.assignable_bus(b)), [true, false, false]);
    }

    #[test]
    fn a_bad_pic_block_is_refused_whole() {
        let with = |i: usize, v: u32| {
            let mut w = PIC;
            w[i] = v;
            Platform::parse(&w)
        };
        assert_eq!(Platform::parse(&PIC[..9]), None);
        assert_eq!(with(1, 3), None, "an XBridge kind in a PIC block");
        assert_eq!(with(2, 0), None, "no PIC");
        assert_eq!(with(2, 0xa), None, "the PIC on the Bedrock's widget");
        assert_eq!(with(5, 3), None, "three CPU slices");
        assert_eq!(with(6, 8), None, "pin out of range");
        assert_eq!(with(7, 0), None, "device 0 is the PIC itself");
        assert_eq!(with(7, 5), None, "only devices 1 to 4 answer");
        assert_eq!(with(8, 0x01), None, "a card in device 0");
        assert_eq!(with(9, 0x20), None, "a card in device 5");
    }

    #[test]
    fn the_pic_block_parses_out_of_its_resource_list() {
        let mut words = std::vec![0x0002_0001, 1, 5, 40, 0, 0];
        words.extend_from_slice(&PIC);
        assert_eq!(Platform::from_resource_list(&list(&words)).map(|p| p.board), Some(Board::Origin350));
    }

    const TWO_PICS: [u32; PIC2_WORDS] = [6, 6, 15, 0xa, 0, 2, 0, 1, 0x1a, 0, 11, 0x06, 0x02];

    #[test]
    fn the_two_pic_block_names_the_second_pic_and_a_one_pic_block_has_none() {
        let p = Platform::parse(&TWO_PICS).unwrap();
        assert_eq!((p.board, p.bridge_widget, p.second_widget, p.second_present), (Board::Origin350, 15, 11, [0x06, 0x02]));
        assert_eq!((p.pci_present, p.io_present, p.cpu_slices), (0x1a, 0, 2));
        assert_eq!((p.buses(), p.pics().buses()), (4, 4));
        let one = Platform::parse(&PIC).unwrap();
        assert_eq!((one.second_widget, one.second_present, one.buses()), (0, [0, 0], 2), "an old block is one PIC");
    }

    #[test]
    fn a_block_with_the_second_pic_left_out_parses_as_one() {
        let w = [6, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0, 0, 0];
        assert_eq!(Platform::parse(&w).map(|p| (p.second_widget, p.buses())), Some((0, 2)));
    }

    #[test]
    fn a_bad_second_pic_refuses_the_whole_block() {
        for (i, v) in [(10, 16), (10, 15), (10, 0xa), (11, 1), (12, 0x20), (1, 3)] {
            let mut w = TWO_PICS;
            w[i] = v;
            assert_eq!(Platform::parse(&w), None, "word {i} = {v}");
        }
        assert_eq!(Platform::parse(&TWO_PICS[..12]), None);
    }

    #[test]
    fn each_pic_bus_has_its_own_slots_and_the_ioc4_is_on_none_of_them() {
        let p = Platform::parse(&TWO_PICS).unwrap();
        let at = |bus| p.bus_slots(bus).map(|s| (s.widget, s.head, s.present, s.ioc3_device));
        assert_eq!(at(0), Some((15, Some(0), 0x1a, 0xff)));
        assert_eq!(at(1), Some((15, Some(1), 0, 0xff)), "head 1 holds no IOC4, so its device 1 is a card");
        assert_eq!(at(2), Some((11, Some(0), 0x06, 0xff)));
        assert_eq!(at(3), Some((11, Some(1), 0x02, 0xff)));
        assert_eq!(at(4), None);
        assert_eq!(p.io_slots().ioc3_device, 0xff);
        assert_eq!(Platform::parse(&PIC).unwrap().bus_slots(2), None);
    }

    #[test]
    fn an_xbridge_boards_io_head_keeps_the_ioc3() {
        let s = Platform::ORIGIN300.io_slots();
        assert_eq!((s.widget, s.head, s.ioc3_device), (15, None, 4));
        assert_eq!(Platform::ORIGIN300.bus_slots(2), None);
    }

    #[test]
    fn the_two_pic_block_parses_out_of_its_resource_list() {
        let mut words = std::vec![0x0002_0001, 1, 5, 64, 0, 0];
        words.extend_from_slice(&TWO_PICS);
        words.extend_from_slice(&[0x3000, 0x1000, 0]);
        let d = list(&words);
        assert_eq!(Platform::from_resource_list(&d).map(|p| p.second_widget), Some(11));
        assert_eq!(crate::bootvars::StageWords::from_resource_list(&d).map(|w| w.page), Some((0x3000, 0x1000)));
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        assert_eq!(Platform::parse(&DEFAULT[..4]), None);
        assert_eq!(Platform::parse(&[3, 3, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "the first Origin 300 layout");
        assert_eq!(Platform::parse(&[4, 1, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "no such board");
        assert_eq!(Platform::parse(&[4, 4, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "the Octane's kind is not this HAL's");
        assert_eq!(Platform::parse(&[4, 3, 0, 15, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "no PCI head");
        assert_eq!(Platform::parse(&[4, 3, 14, 0, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "no IOC3 head");
        assert_eq!(Platform::parse(&[4, 3, 14, 13, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "the heads are not an even-odd pair");
        assert_eq!(Platform::parse(&[4, 3, 13, 14, 0xa, 0, 1, 0, 4, 0, 0x10]), None, "an odd PCI head");
        assert_eq!(Platform::parse(&[4, 3, 14, 15, 0xa, 0, 3, 0, 4, 0, 0x10]), None, "three CPU slices");
        assert_eq!(Platform::parse(&[4, 3, 14, 15, 0xa, 0, 1, 8, 4, 0, 0x10]), None, "pin out of range");
        assert_eq!(Platform::parse(&[4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0x1ff, 0x10]), None, "slot mask out of range");
        assert_eq!(Platform::parse(&[4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x1ff]), None, "IOC3 head slot mask out of range");
    }

    fn list(words: &[u32]) -> std::vec::Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_block_the_stage_publishes_parses_out_of_its_resource_list() {
        let d = list(&[0x0002_0001, 1, 5, 44, 0, 0, 4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0x02, 0x32]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.bridge_widget, p.io_widget, p.ioc3_device, p.pci_present, p.io_present), (14, 15, 4, 0x02, 0x32));
    }

    #[test]
    fn the_block_the_pic_stage_publishes_parses_out_of_its_resource_list() {
        // what devarc's `pic` build writes for the model's IO9: the IOC4 at device 1, the ISP12160 at 3 and the BCM5701 at 4 of head 0
        let d = list(&[0x0002_0001, 1, 5, 40, 0, 0, 5, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.board, p.bridge_widget, p.ioc3_pin, p.ioc3_device, p.pci_present, p.io_present), (Board::Origin350, 15, 0, 1, 0x1a, 0));
    }

    #[test]
    fn a_node_without_the_block_has_none() {
        assert_eq!(Platform::from_resource_list(&[]), None);
        // a serial controller's list: three descriptors, the first a port
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 3, 0x0003_0001, 0, 0, 0x1000])), None);
        // the right descriptor but a short data area
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 1, 5, 8, 0, 0, 3, 3])), None);
    }
}
