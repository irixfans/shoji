//! The platform configuration data (design 6.1): little-endian words on the ARC system node that
//! tell the HAL what the firmware stage found. The layout is a placeholder agreed with the
//! firmware stage; without the block (devarc today) the Origin 200 defaults apply.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Origin200,
    Origin2000,
    /// An Origin 2000 with an InfiniteReality pipe on the Crossbow.
    Onyx2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub board: Board,
    pub bridge_widget: u8,
    pub hub_widget: u8,
    pub nasid: u8,
    pub cpu_slices: u8,
    /// Bridge pin of the IOC3 SuperIO interrupt: 3 on an Origin 200, 4 on a BaseIO.
    pub ioc3_pin: u8,
    pub ioc3_device: u8,
    /// Bit n set: a card sits in device slot n. The firmware stage probes; the HAL must not, since
    /// an empty slot's configuration read ends in a bus error that NT 4.0's R10000 kernel path
    /// turns into a bug check.
    pub pci_present: u8,
    /// A second Bridge on an XIO board (the Origin 2000's PCI carrier), PCI bus 1.
    pub carrier: Option<Carrier>,
    /// Bit n set: widget 8 + n holds an XIO board that is neither the Hub nor a Bridge (an IMPACT graphics board), so the search
    /// for the Hub's port leaves it out.
    pub xio_boards: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carrier {
    pub widget: u8,
    /// Bit n set: a card sits in device slot n of the carrier's Bridge.
    pub present: u8,
}

pub const VERSION: u32 = 2;
/// A Hub widget word of `HUB_WIDGET_AUTO` asks the HAL to find it on the Crossbow.
pub const HUB_WIDGET_AUTO: u32 = 0xff;
pub const WORDS: usize = 9;
/// Two more words follow when the machine has a carrier: its Bridge widget (0 for none) and its mask of occupied slots.
const WORDS_WITH_CARRIER: usize = 11;
/// One more follows the carrier's two when the machine has XIO boards of other kinds: the mask of their widgets.
const WORDS_WITH_XIO: usize = 12;

impl Platform {
    pub const ORIGIN200: Platform = Platform {
        board: Board::Origin200,
        bridge_widget: bridge::WIDGET,
        hub_widget: 0,
        nasid: 0,
        cpu_slices: 1,
        ioc3_pin: 3,
        ioc3_device: ioc3::DEVICE,
        pci_present: 0b0000_0111,
        carrier: None,
        xio_boards: 0,
    };

    /// Words: version, board kind (1 Origin 200, 2 Origin 2000, 3 Onyx2), Bridge widget, Hub widget (or
    /// `HUB_WIDGET_AUTO`), nasid,
    /// CPU slice count, IOC3 pin, IOC3 device, the mask of occupied device slots, and optionally the carrier's Bridge widget and
    /// slot mask, and then the mask of widgets holding other XIO boards (bit n for widget 8 + n). `None` when the block is short, of another version or names a value out of range, so a bad block is not half
    /// used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        if w.len() < WORDS || w[0] != VERSION {
            return None;
        }
        let board = match w[1] {
            1 => Board::Origin200,
            2 => Board::Origin2000,
            3 => Board::Onyx2,
            _ => return None,
        };
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        Some(Platform {
            board,
            bridge_widget: small(w[2], 15).filter(|&v| v != 0)?,
            hub_widget: if w[3] == HUB_WIDGET_AUTO { HUB_WIDGET_AUTO as u8 } else { small(w[3], 15)? },
            nasid: small(w[4], 127)?,
            cpu_slices: small(w[5], 2).filter(|&v| v != 0)?,
            ioc3_pin: small(w[6], bridge::PINS as u32 - 1)?,
            ioc3_device: small(w[7], bridge::DEVICES as u32 - 1)?,
            pci_present: small(w[8], 0xff)?,
            carrier: match w.get(9..WORDS_WITH_CARRIER) {
                Some(&[widget, present]) if widget != 0 => Some(Carrier { widget: small(widget, 15).filter(|&v| v != 0)?, present: small(present, 0xff)? }),
                _ => None,
            },
            xio_boards: match w.get(WORDS_WITH_CARRIER) {
                Some(&m) => small(m, 0xff)?,
                None => 0,
            },
        })
    }
}

impl Platform {
    /// The Bridge's slots as the PCI code sees them. The Origin 200's slot 3 holds a placeholder.
    pub fn slots(&self) -> bridge::pci::Slots {
        bridge::pci::Slots {
            widget: self.bridge_widget,
            head: None,
            present: self.pci_present,
            skip: (self.board == Board::Origin200).then_some(3),
            ioc3_device: self.ioc3_device,
            ioc3_pin: self.ioc3_pin,
        }
    }

    /// The carrier's Bridge as PCI bus 1: no IOC3 and no placeholder slot.
    pub fn carrier_slots(&self) -> Option<bridge::pci::Slots> {
        let c = self.carrier?;
        Some(bridge::pci::Slots { widget: c.widget, head: None, present: c.present, skip: None, ioc3_device: bridge::DEVICES, ioc3_pin: 0 })
    }
}

/// The stage keeps its page in the first 256 MiB, inside KSEG1's reach.
const RAM_LIMIT: u32 = 256 << 20;

/// The stage's environment page, (physical address, size): the two words after the XIO mask. `None` for a stage that has no page.
pub fn env_page(data: &[u8]) -> Option<(u32, u32)> {
    let word = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    Platform::from_resource_list(data)?;
    let (page, size) = (word(6 + WORDS_WITH_XIO)?, word(7 + WORDS_WITH_XIO)?);
    (word(3)? as usize >= 4 * (WORDS_WITH_XIO + 2) && page != 0 && page % 4 == 0 && page.checked_add(size)? <= RAM_LIMIT).then_some((page, size))
}

/// `CmResourceTypeDeviceSpecific` in a `CM_PARTIAL_RESOURCE_DESCRIPTOR`.
const DEVICE_SPECIFIC: u8 = 5;

impl Platform {
    /// Reads the platform words out of the system node's configuration data: a partial resource
    /// list (version and revision, a count) whose one descriptor is device specific, with the
    /// words after its 12-byte header (data size and two reserved words). `None` for anything
    /// else, so a node without the block falls back to the Origin 200 defaults.
    pub fn from_resource_list(data: &[u8]) -> Option<Platform> {
        let word = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if word(1)? != 1 || word(2)? as u8 != DEVICE_SPECIFIC {
            return None;
        }
        let size = word(3)? as usize;
        if size < 4 * WORDS || data.len() < 24 + size {
            return None;
        }
        let mut w = [0u32; WORDS_WITH_XIO];
        let n = (size / 4).min(WORDS_WITH_XIO);
        for (i, v) in w[..n].iter_mut().enumerate() {
            *v = word(6 + i)?;
        }
        Platform::parse(&w[..n])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_parses_into_the_platform() {
        let p = Platform::parse(&[2, 2, 8, 0, 0, 2, 4, 2, 0x44]).unwrap();
        assert_eq!((p.board, p.bridge_widget, p.cpu_slices, p.ioc3_pin), (Board::Origin2000, 8, 2, 4));
        assert_eq!(p.pci_present, 0x44);
        assert_eq!(Platform::parse(&[2, 1, 8, 0, 0, 1, 3, 2, 7]), Some(Platform::ORIGIN200));
    }

    #[test]
    fn board_kind_3_is_an_onyx2_with_the_origin_2000s_base_io() {
        let p = Platform::parse(&[2, 3, 8, 0xff, 0, 2, 4, 2, 0x24, 0, 0, 0x80]).unwrap();
        assert_eq!((p.board, p.ioc3_pin, p.xio_boards), (Board::Onyx2, 4, 0x80));
        assert_eq!(p.slots().skip, None, "only the Origin 200 has the placeholder slot");
        let d = list(&[0x0002_0001, 1, 5, 48, 0, 0, 2, 3, 8, 0xff, 0, 1, 4, 2, 7, 0, 0, 0x80]);
        assert_eq!(Platform::from_resource_list(&d).unwrap().board, Board::Onyx2);
    }

    #[test]
    fn a_block_may_name_a_carrier_bridge() {
        let p = Platform::parse(&[2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 12, 0x01]).unwrap();
        assert_eq!(p.carrier, Some(Carrier { widget: 12, present: 1 }));
        assert_eq!(Platform::parse(&[2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 0, 0]).unwrap().carrier, None, "widget 0 is none");
        assert_eq!(Platform::parse(&[2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 16, 1]), None, "no such widget");
    }

    #[test]
    fn a_block_may_name_the_widgets_of_other_xio_boards() {
        let p = Platform::parse(&[2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 0, 0, 0x80]).unwrap();
        assert_eq!((p.carrier, p.xio_boards), (None, 0x80), "widget 15");
        assert_eq!(Platform::parse(&[2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 0, 0]).unwrap().xio_boards, 0, "the 11-word block has none");
        assert_eq!(Platform::parse(&[2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 0, 0, 0x100]), None, "no such widget");
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        assert_eq!(Platform::parse(&[2, 1, 8]), None);
        assert_eq!(Platform::parse(&[1, 1, 8, 0, 0, 1, 3, 2, 7]), None, "the old layout");
        assert_eq!(Platform::parse(&[2, 4, 8, 0, 0, 1, 3, 2, 7]), None, "no such board");
        assert_eq!(Platform::parse(&[2, 1, 0, 0, 0, 1, 3, 2, 7]), None, "no Bridge widget");
        assert_eq!(Platform::parse(&[2, 1, 8, 0, 0, 3, 3, 2, 7]), None, "three CPU slices");
        assert_eq!(Platform::parse(&[2, 1, 8, 0, 0, 1, 8, 2, 7]), None, "pin out of range");
        assert_eq!(Platform::parse(&[2, 1, 8, 0, 0, 1, 3, 2, 0x1ff]), None, "slot mask out of range");
    }

    fn list(words: &[u32]) -> std::vec::Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_block_devarc_publishes_parses_out_of_its_resource_list() {
        let d = list(&[0x0002_0001, 1, 5, 36, 0, 0, 2, 1, 8, 0, 0, 1, 3, 2, 7]);
        assert_eq!(Platform::from_resource_list(&d), Some(Platform::ORIGIN200));
    }

    #[test]
    fn the_origin_2000_block_devarc_publishes_names_the_hubs_crossbow_widget() {
        let d = list(&[0x0002_0001, 1, 5, 36, 0, 0, 2, 2, 8, 9, 0, 1, 4, 2, 7]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.board, p.bridge_widget, p.hub_widget, p.ioc3_pin), (Board::Origin2000, 8, 9, 4));
    }

    #[test]
    fn the_block_the_arc_stage_publishes_names_the_carrier() {
        let d = list(&[0x0002_0001, 1, 5, 44, 0, 0, 2, 2, 8, 0xff, 0, 1, 4, 2, 7, 12, 1]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.hub_widget, p.carrier), (0xff, Some(Carrier { widget: 12, present: 1 })));
        let old = list(&[0x0002_0001, 1, 5, 36, 0, 0, 2, 2, 8, 9, 0, 1, 4, 2, 7]);
        assert_eq!(Platform::from_resource_list(&old).unwrap().carrier, None);
    }

    #[test]
    fn the_block_the_arc_stage_publishes_carries_the_xio_mask() {
        let d = list(&[0x0002_0001, 1, 5, 48, 0, 0, 2, 2, 8, 0xff, 0, 1, 4, 2, 7, 0, 0, 0x80]);
        let p = Platform::from_resource_list(&d).unwrap();
        assert_eq!((p.hub_widget, p.carrier, p.xio_boards), (0xff, None, 0x80));
    }

    #[test]
    fn a_node_without_the_block_has_none() {
        assert_eq!(Platform::from_resource_list(&[]), None);
        // a serial controller's list: three descriptors, the first a port
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 3, 0x0003_0001, 0, 0, 0x1000])), None);
        // the right descriptor but a short data area
        assert_eq!(Platform::from_resource_list(&list(&[0x0002_0001, 1, 5, 8, 0, 0, 2, 1])), None);
    }

    #[test]
    fn the_environment_page_follows_the_xio_mask() {
        let block = |page: u32, size: u32| list(&[0x0002_0001, 1, 5, size, 0, 0, 2, 2, 8, 0xff, 0, 2, 4, 2, 0x04, 0, 0, 0, page, 0x1000]);
        assert_eq!(env_page(&block(0x8_3000, 56)), Some((0x8_3000, 0x1000)));
        assert!(Platform::from_resource_list(&block(0x8_3000, 56)).is_some());
        assert_eq!(env_page(&block(0x8_3000, 48)), None, "a stage without the page");
        assert_eq!(env_page(&block(0x0fff_f800, 56)), None, "past KSEG1's reach");
    }
}
