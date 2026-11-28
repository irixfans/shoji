//! The platform configuration data (design 6): little-endian words on the ARC system node that
//! tell the HAL what the firmware stage found. Without the block the Octane's defaults apply.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    /// The Octane and the Octane2 (IP30).
    Octane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub board: Board,
    /// The onboard Bridge's widget (15): the slots NT sees as PCI bus 0.
    pub bridge_widget: u8,
    /// HEART's Crossbow widget (8), which the Bridge's interrupt packets and direct map name.
    pub heart_widget: u8,
    pub cpus: u8,
    /// Bridge pin of the IOC3 SuperIO interrupt: 4 on the Octane.
    pub ioc3_pin: u8,
    pub ioc3_device: u8,
    /// Bit n set: a card sits in device slot n. The firmware stage probes; the HAL must not, since
    /// an empty slot's configuration read ends in a bus error that NT 4.0's R10000 kernel path
    /// turns into a bug check.
    pub pci_present: u8,
}

pub const VERSION: u32 = 4;
pub const WORDS: usize = 8;

impl Platform {
    pub const OCTANE: Platform = Platform {
        board: Board::Octane,
        bridge_widget: 15,
        heart_widget: heart::WIDGET,
        cpus: 1,
        ioc3_pin: 4,
        ioc3_device: 2,
        pci_present: 0b0000_1111,
    };

    /// Words: version, board kind (4 Octane), Bridge widget, HEART widget, CPU count, IOC3 pin, IOC3
    /// device, the mask of occupied device slots. `None` when the block is short, of another version
    /// or names a value out of range, so a bad block is not half used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        if w.len() < WORDS || w[0] != VERSION {
            return None;
        }
        let board = match w[1] {
            4 => Board::Octane,
            _ => return None,
        };
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        Some(Platform {
            board,
            bridge_widget: small(w[2], 15).filter(|&v| v != 0)?,
            heart_widget: small(w[3], 15).filter(|&v| v != 0)?,
            cpus: small(w[4], 1).filter(|&v| v != 0)?,
            ioc3_pin: small(w[5], bridge::PINS as u32 - 1)?,
            ioc3_device: small(w[6], bridge::DEVICES as u32 - 1)?,
            pci_present: small(w[7], 0xff)?,
        })
    }

    /// The Bridge's slots as the PCI code sees them. Every present slot is a function NT may see:
    /// the two ISP1040s, the IOC3 and the audio chip.
    pub fn slots(&self) -> bridge::pci::Slots {
        bridge::pci::Slots { widget: self.bridge_widget, head: None, present: self.pci_present, skip: None, ioc3_device: self.ioc3_device, ioc3_pin: self.ioc3_pin }
    }
}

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
        if size < 4 * WORDS || data.len() < 24 + size {
            return None;
        }
        let mut w = [0u32; WORDS];
        for (i, v) in w.iter_mut().enumerate() {
            *v = word(6 + i)?;
        }
        Platform::parse(&w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: [u32; WORDS] = [4, 4, 15, 8, 1, 4, 2, 0x0f];

    #[test]
    fn a_block_parses_into_the_platform() {
        let p = Platform::parse(&[4, 4, 15, 8, 1, 4, 2, 0x07]).unwrap();
        assert_eq!((p.bridge_widget, p.heart_widget, p.cpus, p.ioc3_pin, p.ioc3_device), (15, 8, 1, 4, 2));
        assert_eq!(p.pci_present, 0x07);
        assert_eq!(Platform::parse(&DEFAULT), Some(Platform::OCTANE));
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        assert_eq!(Platform::parse(&DEFAULT[..4]), None);
        assert_eq!(Platform::parse(&[3, 4, 15, 8, 1, 4, 2, 0x0f]), None, "the Origin 300's layout");
        assert_eq!(Platform::parse(&[4, 1, 15, 8, 1, 4, 2, 0x0f]), None, "no such board");
        assert_eq!(Platform::parse(&[4, 4, 0, 8, 1, 4, 2, 0x0f]), None, "no Bridge");
        assert_eq!(Platform::parse(&[4, 4, 15, 0, 1, 4, 2, 0x0f]), None, "no HEART");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 2, 4, 2, 0x0f]), None, "one processor only");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 1, 8, 2, 0x0f]), None, "pin out of range");
        assert_eq!(Platform::parse(&[4, 4, 15, 8, 1, 4, 2, 0x1ff]), None, "slot mask out of range");
    }

    fn list(words: &[u32]) -> std::vec::Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_block_the_stage_publishes_parses_out_of_its_resource_list() {
        let d = list(&[0x0002_0001, 1, 5, 32, 0, 0, 4, 4, 15, 8, 1, 4, 2, 0x0f]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.bridge_widget, p.heart_widget, p.ioc3_device, p.pci_present), (15, 8, 2, 0x0f));
    }

    #[test]
    fn a_node_without_the_block_has_none() {
        assert_eq!(Platform::from_resource_list(&[]), None);
        // a serial controller's list: three descriptors, the first a port
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 3, 0x0003_0001, 0, 0, 0x1000])), None);
        // the right descriptor but a short data area
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 1, 5, 8, 0, 0, 4, 4])), None);
    }
}
