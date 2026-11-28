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
}

pub const VERSION: u32 = 4;
pub const WORDS: usize = 11;
/// The PIC boards' block: version, board kind, PIC widget, Bedrock widget, nasid, CPU slice count,
/// IOC4 pin, IOC4 device, then the occupied-device masks of head 0 and head 1.
pub const PIC_VERSION: u32 = 5;
pub const PIC_WORDS: usize = 10;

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
    };

    /// Words: version, board kind (3 Origin 300, 5 Fuel), PCI head widget, IOC3 head widget, Bedrock
    /// widget, nasid, CPU slice count, IOC3 pin, IOC3 device, the masks of occupied device slots
    /// on the PCI head and on the IOC3 head. `None` when the block is short, of another version or names a value out of
    /// range, so a bad block is not half used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        if w.len() >= PIC_WORDS && w[0] == PIC_VERSION {
            let pic = small(w[2], 15).filter(|&v| v != 0 && v != w[3] as u8)?;
            return Some(Platform {
                board: (w[1] == 6).then_some(Board::Origin350)?,
                bridge_widget: pic,
                io_widget: pic,
                bedrock_widget: small(w[3], 15)?,
                nasid: small(w[4], 127)?,
                cpu_slices: small(w[5], 2).filter(|&v| v != 0)?,
                ioc3_pin: small(w[6], pic::PINS as u32 - 1)?,
                ioc3_device: small(w[7], pic::SLOTS as u32).filter(|&v| v != 0)?,
                pci_present: small(w[8], 0x1e).filter(|v| v & 1 == 0)?,
                io_present: small(w[9], 0x1e).filter(|v| v & 1 == 0)?,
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
        })
    }
}

impl Platform {
    /// The PCI head's slots as the PCI code sees them. The IOC3 is on the other head, so no slot is
    /// the IOC3's and nothing is skipped.
    pub fn slots(&self) -> bridge::pci::Slots {
        bridge::pci::Slots { widget: self.bridge_widget, head: self.board.is_pic().then_some(0), present: self.pci_present, skip: None, ioc3_device: NO_DEVICE, ioc3_pin: 0 }
    }
}

impl Platform {
    /// The IOC3 head's slots: PCI bus 1, where the IOC3 is.
    pub fn io_slots(&self) -> bridge::pci::Slots {
        bridge::pci::Slots { widget: self.io_widget, head: self.board.is_pic().then_some(1), present: self.io_present, skip: None, ioc3_device: self.ioc3_device, ioc3_pin: self.ioc3_pin }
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
        let mut w = [0u32; WORDS];
        for (i, v) in w.iter_mut().enumerate().take(size / 4) {
            *v = word(6 + i)?;
        }
        Platform::parse(&w[..(size / 4).min(WORDS)])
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
