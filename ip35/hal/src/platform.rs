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
    /// The IOC3's (a PIC board's IOC4's) interrupt pin and device number. On an XBridge board the pin is the
    /// SuperIO line that ioc3ser and ioc3kbd share.
    pub ioc3_pin: u8,
    /// The pin of the IOC3's Ethernet INTA: head F input 4 on the Origin 300's IO-8 and the Fuel (QEMU `baseio`, rated an
    /// approximation). Unused on a PIC board, which has no IOC3.
    pub ioc3_eth_pin: u8,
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
    /// A bridge on the first PIC's head 0 (a Tezro's PCI2050) and the bus behind it, which NT sees as the bus after the heads.
    pub behind: Option<pic::behind::Behind>,
    /// Per PIC head, the functions above 0 the stage found answering (see `pic::block::Block::functions`); the HAL reads no others.
    pub functions: [u32; 4],
}

/// The IO-8's and the Fuel's IOC3 Ethernet INTA, head F input 4.
const XBRIDGE_IOC3_ETH_PIN: u8 = 4;
pub const VERSION: u32 = 4;
pub const WORDS: usize = 11;
/// The PIC boards' block: version, board kind, PIC widget, Bedrock widget, nasid, CPU slice count,
/// IOC4 pin, IOC4 device, then the occupied-device masks of head 0 and head 1.
pub const PIC_VERSION: u32 = pic::block::VERSION;
pub const PIC_WORDS: usize = pic::block::WORDS;
/// The same with a second PIC.
pub const PIC2_VERSION: u32 = pic::block::VERSION_2;
pub const PIC2_WORDS: usize = pic::block::WORDS_2;
/// The same with a bridge.
pub const PIC3_VERSION: u32 = pic::block::VERSION_3;
pub const PIC3_WORDS: usize = pic::block::WORDS_3;
/// The same with the functions the stage found answering.
pub const PIC4_VERSION: u32 = pic::block::VERSION_4;
pub const PIC4_WORDS: usize = pic::block::WORDS_4;

impl Platform {
    pub const ORIGIN300: Platform = Platform {
        board: Board::Origin300,
        bridge_widget: 14,
        io_widget: 15,
        bedrock_widget: 0xa,
        nasid: 0,
        cpu_slices: 1,
        ioc3_pin: 0,
        ioc3_eth_pin: XBRIDGE_IOC3_ETH_PIN,
        ioc3_device: 4,
        pci_present: 0b0000_0000,
        io_present: 0b0001_0000,
        second_widget: 0,
        second_present: [0; 2],
        behind: None,
        functions: [0; 4],
    };

    /// Words: version, board kind (3 Origin 300, 5 Fuel), PCI head widget, IOC3 head widget, Bedrock
    /// widget, nasid, CPU slice count, IOC3 pin, IOC3 device, the masks of occupied device slots
    /// on the PCI head and on the IOC3 head. `None` when the block is short, of another version or names a value out of
    /// range, so a bad block is not half used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        if matches!(w.first(), Some(&PIC_VERSION | &PIC2_VERSION | &PIC3_VERSION | &PIC4_VERSION)) {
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
                ioc3_eth_pin: 0,
                ioc3_device: b.ioc4_device,
                pci_present: b.present[0],
                io_present: b.present[1],
                second_widget: second.widget,
                second_present: second.present,
                behind: b.behind,
                functions: b.functions,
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
            ioc3_eth_pin: XBRIDGE_IOC3_ETH_PIN,
            ioc3_device: small(w[8], bridge::DEVICES as u32 - 1)?,
            pci_present: small(w[9], 0xff)?,
            io_present: small(w[10], 0xff)?,
            second_widget: 0,
            second_present: [0; 2],
            behind: None,
            functions: [0; 4],
        })
    }
}

impl Platform {
    /// The memory window (base, limit) of the bridge behind head 0 as the stage programmed it, or the fixed one when it reads as
    /// off or outside the one head window the HAL serves.
    pub fn behind_mem_range<B: mmio::Io>(&self, b: &mut B) -> (u32, u32) {
        use pic::behind::{MEM_BASE, MEM_LIMIT, MEM_MAX};
        let programmed = self.behind.zip(self.pics().head(0)).and_then(|(x, head)| head.bridge_mem_window(b, x.bridge));
        programmed.filter(|&(base, limit)| base == MEM_BASE && limit >= MEM_LIMIT && limit - MEM_BASE < MEM_MAX).unwrap_or((MEM_BASE, MEM_LIMIT))
    }

    /// The PICs of a PIC board, first PIC first.
    pub fn pics(&self) -> pic::Pics {
        pic::Pics::new(self.bridge_widget, (self.second_widget != 0).then_some(self.second_widget))
    }

    /// PCI heads NT sees: the heads of the PICs on a PIC board, else the two XBridge heads.
    pub fn buses(&self) -> u8 {
        if self.board.is_pic() { self.pics().buses() } else { 2 }
    }

    /// The NT bus number of the bus behind the bridge: the first one after the heads, so a driver that scans buses upward from 0
    /// reaches it before the first bus number that does not exist.
    pub fn secondary_bus(&self) -> Option<u8> {
        self.behind.map(|_| self.buses())
    }

    /// Whether `HalAssignSlotResources` serves PCI bus `bus`: both heads of an XBridge board, every PIC head and the bus behind its bridge.
    pub fn assignable_bus(&self, bus: u32) -> bool {
        bus < self.buses() as u32 || self.secondary_bus().is_some_and(|s| s as u32 == bus)
    }

    /// Whether the card in `slot` of `bus` may be assigned: the IOC3 on an XBridge board's bus 1 is set up by the stage and the HAL, so a
    /// driver asking for its resources is refused as before. PIC boards' IOC4 is on head 0 as an ordinary device.
    pub fn assignable_slot(&self, bus: u32, slot: u32) -> bool {
        let ioc3 = !self.board.is_pic() && bus == 1 && (slot & 31) as u8 == self.ioc3_device;
        self.assignable_bus(bus) && !ioc3
    }

    /// The occupied-device mask of PCI bus `bus`.
    pub fn present(&self, bus: u8) -> u8 {
        match bus {
            0 => self.pci_present,
            1 => self.io_present,
            _ => self.second_present[bus as usize & 1],
        }
    }

    /// PCI bus `bus`'s slots as the PCI code sees them (a head's, or the bus behind the bridge); `None` for a bus the board lacks. Only an XBridge board's bus 1 names the IOC3.
    pub fn bus_slots(&self, bus: u8) -> Option<bridge::pci::Slots> {
        if let (Some(x), Some(_)) = (self.behind, self.secondary_bus().filter(|&s| s == bus)) {
            return bridge::pci::Slots::pic_behind(&self.pics(), 0, x);
        }
        if bus >= self.buses() {
            return None;
        }
        if self.board.is_pic() {
            return bridge::pci::Slots::pic_bus(&self.pics(), bus, self.present(bus), self.functions[bus as usize & 3]);
        }
        let (widget, io) = if bus == 0 { (self.bridge_widget, false) } else { (self.io_widget, true) };
        let (ioc3_device, ioc3_pin) = if io { (self.ioc3_device, self.ioc3_pin) } else { (NO_DEVICE, 0) };
        Some(bridge::pci::Slots { widget, head: None, present: self.present(bus), skip: None, ioc3_device, ioc3_pin })
    }

    /// Whether `HalTranslateBusAddress` refuses `addr` on PCI bus `bus`: the legacy VGA decode on a PIC head with no VGA card. A head has
    /// four device windows, and vga.sys probes bus 0 before bus 1, so answering it would spend one of them on nothing.
    pub fn refuses_vga_probe<B: mmio::Io>(&self, b: &mut B, bus: u32, interface: u32, addr: u64, space: u32) -> bool {
        self.board.is_pic()
            && u8::try_from(bus).ok().and_then(|n| self.bus_slots(n)).is_some_and(|p| bridge::pci::vga_absent(b, &p, interface, addr, space))
    }

    /// Sets the Interrupt Line byte of a configuration read of the IOC3 to the bus level of its Ethernet INTA pin, as assignment writes it for the cards it
    /// serves. The IOC3 is set up by the stage and the HAL, so nothing else would, and a miniport has no other way to learn the pin.
    pub fn ioc3_interrupt_line(&self, bus: u32, slot: u32, offset: u32, buf: &mut [u8]) {
        let (device, function) = bridge::pci::split_slot(slot);
        let at = 0x3c_u32.wrapping_sub(offset) as usize;
        if !self.board.is_pic() && bus == 1 && device == self.ioc3_device as u32 && function == 0 && at < buf.len() {
            buf[at] = bridge::pci::bus_level(self.ioc3_eth_pin) as u8;
        }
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
        let mut w = [0u32; PIC4_WORDS];
        for (i, v) in w.iter_mut().enumerate().take(size / 4) {
            *v = word(6 + i)?;
        }
        Platform::parse(&w[..(size / 4).min(PIC4_WORDS)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bridge::pci::Space;

    const DEFAULT: [u32; WORDS] = [4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10];

    #[test]
    fn the_bridges_window_is_what_the_stage_programmed_and_the_fixed_one_when_that_is_off_or_odd() {
        use mmio::rec::Recorder;
        let mut p = Platform::ORIGIN300;
        p.board = Board::Origin350;
        p.bridge_widget = 15;
        p.behind = pic::behind::Behind::new(2, 16, 0b100);
        let reg = pic::Head::new(15, 0).base() + pic::cfg::offset(2, 0, 0x20);
        let fixed = (pic::behind::MEM_BASE, pic::behind::MEM_LIMIT);
        let mut r = Recorder::new();
        r.regs.insert(reg, 0x0d10_0d00);
        assert_eq!(p.behind_mem_range(&mut r), (pic::behind::MEM_BASE, pic::behind::MEM_BASE + 0x1f_ffff));
        r.regs.insert(reg, 0x0000_fff0);
        assert_eq!(p.behind_mem_range(&mut r), fixed, "window off");
        r.regs.insert(reg, 0x0e10_0e00);
        assert_eq!(p.behind_mem_range(&mut r), fixed, "not the range the head window serves");
        p.behind = None;
        assert_eq!(p.behind_mem_range(&mut r), fixed, "no bridge");
    }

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

    #[test]
    fn the_iocs_interrupt_line_reads_as_the_bus_level_of_its_ethernet_pin() {
        let line = |p: &Platform, bus, slot, offset, len| {
            let mut b = [0xeeu8; 8];
            p.ioc3_interrupt_line(bus, slot, offset, &mut b[..len]);
            b
        };
        // INTA is head F input 4 (level 5) on the Origin 300 and the Fuel; the SuperIO line (ioc3_pin) is input 0, level 1
        let fuel = Platform::parse(&[4, 5, 14, 15, 0xa, 0, 1, 0, 4, 0, 0x10]).unwrap();
        for p in [Platform::ORIGIN300, fuel] {
            assert_eq!((p.ioc3_pin, bridge::pci::bus_level(p.ioc3_pin)), (0, 1), "the SuperIO line");
            assert_eq!(line(&p, 1, 4, 0x3c, 4)[..4], [5, 0xee, 0xee, 0xee], "{:?}: INTA, not the SuperIO line", p.board);
            assert_eq!(line(&p, 1, 4, 0x38, 8)[4], 5, "inside a longer read");
        }
        let published = Platform::parse(&[4, 3, 14, 15, 0xa, 0, 1, 1, 4, 0, 0x10]).unwrap();
        assert_eq!(line(&published, 1, 4, 0x3c, 1)[0], 5, "whatever SuperIO pin the stage publishes");
        // anything else is left as the chip answered
        for (bus, slot, offset, len) in [(0, 4, 0x3c, 4), (1, 3, 0x3c, 4), (1, 4 | 1 << 5, 0x3c, 4), (1, 4, 0x3d, 3), (1, 4, 0x30, 12), (1, 4, 0x3c, 0)] {
            assert_eq!(line(&fuel, bus, slot, offset, len.min(8)), [0xee; 8], "{bus} {slot:#x} {offset:#x} {len}");
        }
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
        assert_eq!((p.slots().head.map(|h| h.head), p.io_slots().head.map(|h| h.head)), (Some(0), Some(1)));
        assert_eq!((p.slots().widget, p.io_slots().widget), (15, 15));
        assert_eq!((Platform::ORIGIN300.slots().head, Platform::ORIGIN300.io_slots().head), (None, None));
    }

    #[test]
    fn a_pic_boards_every_head_takes_slot_resources_and_so_does_an_xbridge_boards_bus_1_but_not_for_its_ioc3() {
        let one = Platform::parse(&PIC).unwrap();
        assert_eq!([0, 1, 2].map(|b| one.assignable_bus(b)), [true, true, false]);
        let two = Platform::parse(&TWO_PICS).unwrap();
        assert_eq!([0, 1, 2, 3, 4].map(|b| two.assignable_bus(b)), [true, true, true, true, false]);
        assert_eq!([0, 1, 2].map(|b| Platform::ORIGIN300.assignable_bus(b)), [true, true, false]);
        // device 4 of head F is the IOC3; its neighbours, a disk and the USB card, are cards like any other
        assert_eq!([1, 4, 5].map(|d| Platform::ORIGIN300.assignable_slot(1, d)), [true, false, true]);
        assert_eq!(Platform::ORIGIN300.assignable_slot(0, 4), true, "head E has no IOC3");
        assert_eq!(one.assignable_slot(1, 1), true, "a PIC board's head 1 has no IOC3 rule");
    }

    /// The Origin 300's USB card at device 5 of head F, which polls for want of an interrupt: assignment places its BAR and writes the
    /// Interrupt Line byte as the bus level of XBridge input 5, which `HalGetInterruptVector` turns back into that input's vector.
    #[test]
    fn the_usb_card_on_head_f_gets_its_bar_and_the_pin_plus_one_as_its_interrupt_line() {
        use mmio::rec::Recorder;
        let p = Platform { io_present: 0b0011_0000, ..Platform::ORIGIN300 };
        let s = p.bus_slots(1).unwrap();
        let mut r = Recorder::new();
        let at = |reg: u16| bridge::cfg_addr(s.widget, 5, 0, reg);
        r.regs.insert(at(0), 0x0035_1033);
        r.regs.insert(at(0x10), 0);
        r.masked.insert(at(0x10), (0xffff_f000, 0));
        r.regs.insert(at(0x3c), 0x0100);
        let w = bridge::pci::Windows::from_bridge(&mut r, s.widget);
        let (mut io, mut mem) = (bridge::pci::IoPacker::new(bridge::pci::IO_BASE), bridge::pci::MemPacker::new());
        let a = bridge::pci::assign_slot_routed(&mut r, &s, &w, None, &mut io, &mut mem, 5, p.pin_rule(1)).unwrap();
        assert_eq!((a.mems[0].1, a.pin), (0x1000, Some(5)));
        assert_eq!(bridge::cfg32(&mut r, s.widget, 5, 0x3c) & 0xff, 6, "pin 5 plus one");
        assert_eq!(crate::irq::from_bus_level(1, 6).map(|v| v.0), Some(crate::irq::vector(crate::irq::Source::IoPin(5))));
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
    fn the_functions_the_stage_recorded_reach_each_buss_slots_and_an_old_block_records_none() {
        // device 2 of head 0 answered with functions 1 and 2
        let w = [8, 6, 15, 0xa, 0, 1, 0, 1, 0x1a | 4, 0, 0, 0, 0, 0, 0, 0, 0x0600, 0, 0, 0];
        let p = Platform::parse(&w).unwrap();
        assert_eq!(p.bus_slots(0).map(|s| s.head.map(|h| h.functions)), Some(Some(0x0600)));
        assert_eq!(p.bus_slots(1).map(|s| s.head.map(|h| h.functions)), Some(Some(0)));
        assert_eq!(Platform::parse(&PIC).unwrap().bus_slots(0).map(|s| s.head.map(|h| h.functions)), Some(Some(0)));
        // out of the node's resource list, where a block of version 8 is longer than any before it
        let mut words = std::vec![0x0002_0001, 1, 5, 4 * (w.len() as u32 + 3), 0, 0];
        words.extend_from_slice(&w);
        words.extend_from_slice(&[0x1000, 4096, 0x8000_0000]);
        let p = Platform::from_resource_list(&list(&words)).expect("a version 8 block parses");
        assert_eq!((p.board, p.functions[0]), (Board::Origin350, 0x0600));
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
        let at = |bus| p.bus_slots(bus).map(|s| (s.widget, s.head.map(|h| h.head), s.present, s.ioc3_device));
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

    /// A Tezro's one-PIC block with the PCI2050 at device 2 of head 0 and the audio chip at secondary device 2, as the stage writes it.
    fn tezro_words() -> std::vec::Vec<u32> {
        let block = pic::block::Block {
            widget: 15,
            bedrock_widget: 0xa,
            nasid: 0,
            cpu_slices: 1,
            ioc4_pin: 0,
            ioc4_device: 1,
            present: [0x16, 0],
            second: None,
            behind: pic::behind::Behind::new(2, 16, 0b100),
            functions: [0; 4],
        };
        let (w, n) = block.words();
        let mut words = std::vec![0x0002_0001, 1, 5, 4 * (n as u32 + 3), 0, 0];
        words.extend_from_slice(&w[..n]);
        words.extend_from_slice(&[0x1000, 4096, 0x8000_0000]);
        words
    }

    #[test]
    fn the_bus_behind_the_bridge_is_the_first_one_after_the_heads() {
        let p = Platform::from_resource_list(&list(&tezro_words())).unwrap();
        assert_eq!((p.buses(), p.secondary_bus()), (2, Some(2)), "the heads are 0 and 1");
        assert_eq!([0, 1, 2, 3].map(|b| p.assignable_bus(b)), [true, true, true, false]);
        let s = p.bus_slots(2).unwrap();
        assert_eq!((s.widget, s.head.map(|h| h.head), s.head.and_then(|h| h.behind).map(|x| (x.bridge, x.bus, x.present))), (15, Some(0), Some((2, 16, 0b100))));
        assert_eq!(p.bus_slots(3), None);
        let none = Platform::parse(&PIC).unwrap();
        assert_eq!((none.secondary_bus(), none.assignable_bus(2), none.bus_slots(2)), (None, false, None));
    }

    #[test]
    fn a_second_pic_pushes_the_bus_behind_the_bridge_past_its_heads() {
        let mut w = tezro_words();
        let mut block = pic::block::Block::decode(&w[6..22]).unwrap();
        block.second = Some(pic::block::Second { widget: 11, present: [0x06, 0x02] });
        let (words, n) = block.words();
        w.splice(6..22, words[..n].iter().copied());
        let p = Platform::parse(&w[6..6 + n]).unwrap();
        assert_eq!((p.buses(), p.secondary_bus(), p.second_widget), (4, Some(4), 11));
        assert_eq!(p.bus_slots(4).and_then(|s| s.head).and_then(|h| h.behind).map(|x| x.bus), Some(16));
        assert_eq!(p.bus_slots(3).and_then(|s| s.head).map(|h| (h.head, h.behind)), Some((1, None)), "bus 3 is still the second PIC's head 1");
    }

    /// What the NT driver's bus scan sees through the HAL's own configuration path: the card is found on the bus after the heads, and the
    /// scan ends on the bus after that, as `ice1724::find_on_buses` needs (slot 0 of a bus that does not exist returns nothing).
    #[test]
    fn a_bus_scan_through_the_hal_reaches_the_card_behind_the_bridge() {
        use mmio::rec::Recorder;
        let p = Platform::from_resource_list(&list(&tezro_words())).unwrap();
        let mut r = Recorder::new();
        let head0 = pic::Head::new(15, 0).base();
        r.regs.insert(head0 + pic::cfg::offset(2, 0, 0), 0xac28_104c);
        r.regs.insert(head0 + pic::cfg::CFG1, 0x1724_1412);
        let mut found = None;
        let mut ended = None;
        for bus in 0..8u32 {
            let Some(s) = p.bus_slots(bus as u8) else {
                ended = Some(bus);
                break;
            };
            for slot in 0..32 {
                let mut b = [0u8; 4];
                let n = bridge::pci::config_read(&mut r, &s, slot, 0, &mut b);
                if n == 4 && u32::from_le_bytes(b) == 0x1724_1412 {
                    found = Some((bus, slot));
                }
            }
        }
        assert_eq!((found, ended), (Some((2, 2)), Some(3)));
    }

    /// Head 0's four windows with the display on head 1, in the order a boot asks for them (HAL trace of `tezro-two-pic-desktop`): the
    /// disk assigned and mapped, the IOC4's memory and UART ports, vga.sys's port probe, the ethernet. `extra` is the board's fifth
    /// request on head 0, a Tezro's DM8 ports or an Onyx 350's USB card.
    fn head_0_boot(present: u32, extra: (u32, Space)) -> std::vec::Vec<Option<u64>> {
        use bridge::pci::{translate, IoPacker, MemPacker, SmallWindow, Windows, IO_BASE};
        use mmio::rec::Recorder;
        let p = Platform::parse(&[5, 6, 15, 0xa, 0, 1, 0, 1, present, 0x04]).unwrap();
        let (h0, h1) = (pic::Head::new(15, 0).base(), pic::Head::new(15, 1).base());
        let mut r = Recorder::new();
        for (dev, id, class) in [(1, 0x100a_10a9, 0x0700), (2, 0x0035_1033, 0x0c03), (3, 0x1216_1077, 0x0100), (4, 0x1645_14e4, 0x0200)] {
            r.regs.insert(h0 + pic::cfg::offset(dev, 0, 0), id);
            r.regs.insert(h0 + pic::cfg::offset(dev, 0, 8), class << 16);
        }
        r.regs.insert(h1 + pic::cfg::offset(2, 0, 0), 0x00b8_1013);
        r.regs.insert(h1 + pic::cfg::offset(2, 0, 8), 0x0300 << 16);
        // the disk's I/O BAR and its memory BAR where the stage put it
        let isp = h0 + pic::cfg::offset(3, 0, 0);
        r.regs.insert(isp + 0x10, 1);
        r.masked.insert(isp + 0x10, (0xffff_ff00, 1));
        r.regs.insert(isp + 0x14, pic::cfg::ISP12160_BAR1.into());
        r.masked.insert(isp + 0x14, (0xffff_f000, 0));
        r.regs.insert(isp + 0x3c, 0x0100);
        let mut w = Windows::pic(pic::Head::new(15, 0));
        let (mut io, mut mem) = (IoPacker::new(IO_BASE), MemPacker::new());
        let small = Some(SmallWindow { va: 0xc400_0000, small_window: 0x0f00_0000 });
        let disk = bridge::pci::assign_slot_routed(&mut r, &p.bus_slots(0).unwrap(), &w, None, &mut io, &mut mem, 3, p.pin_rule(0)).unwrap().mems[0].0;
        let space = |sp| if sp == Space::Io { bridge::pci::SPACE_IO } else { bridge::pci::SPACE_MEMORY };
        let asks = [(disk, Space::Memory), (0x1000_0000, Space::Memory), (0x1000_0388, Space::Io), (0x3b0, Space::Io), (pic::cfg::BCM5701_BAR0, Space::Memory), extra];
        let mut out = std::vec::Vec::new();
        for (a, sp) in asks {
            let (a, sp) = (u64::from(a), space(sp));
            out.push(if p.refuses_vga_probe(&mut r, 0, bridge::pci::PCI_BUS, a, sp) { None } else { translate(&mut r, &mut w, small, None, bridge::pci::PCI_BUS, 0, a, sp).map(|t| t.0) });
        }
        // and the head has no window left for another megabyte
        assert_eq!(translate(&mut r, &mut w, small, None, bridge::pci::PCI_BUS, 0, 0x2000_0000, space(Space::Memory)), None, "four windows used");
        out
    }

    #[test]
    fn the_ethernet_maps_on_head_0_when_the_display_is_on_head_1() {
        // a Tezro's PCI2050 at device 2, its DM8 behind it with I/O BARs at 0x0a002000; an Onyx 350's NEC USB card at device 2
        for (present, extra) in [(0x1a, (0x0a00_2000, Space::Io)), (0x1e, (0x1060_8000, Space::Memory))] {
            let got = head_0_boot(present, extra);
            assert_eq!(got.iter().map(Option::is_some).collect::<std::vec::Vec<_>>(), [true, true, true, false, true, true], "{present:#x}: {got:x?}");
        }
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
