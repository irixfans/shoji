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
/// The most memory the window may grow to: head 0's window 0 or 1 is 2 MiB, and one window serves it.
pub const MEM_MAX: u32 = 2 << 20;

/// The bridge's window granularity: base and limit name whole megabytes.
const MIB: u32 = 1 << 20;
const COMMAND: u16 = 0x04;
const BUS_NUMBERS: u16 = 0x18;
const IO_WINDOW: u16 = 0x1c;
const MEM_WINDOW: u16 = 0x20;
const PREFETCH_WINDOW: u16 = 0x24;
const IO_UPPER: u16 = 0x30;
/// I/O space, memory space and bus master.
const COMMAND_ON: u32 = 7;

/// The memory window (base, limit) for memory BARs of these sizes placed in order from `MEM_BASE`, each at a multiple of its size,
/// in whole megabytes; one megabyte for no BARs. `None` if a size is not a power of two or they do not fit `MEM_MAX`. A driver that
/// claims its slots in another order may need more room than this: the HAL then fails that assignment instead of overlapping.
pub fn mem_window(sizes: &[u32]) -> Option<(u32, u32)> {
    let mut end = 0u32;
    for &size in sizes {
        if !size.is_power_of_two() || size > MEM_MAX {
            return None;
        }
        end = end.div_ceil(size) * size + size;
    }
    let total = end.max(1).div_ceil(MIB) * MIB;
    (total <= MEM_MAX).then(|| (MEM_BASE, MEM_BASE + total - 1))
}

/// The size of a 32-bit memory BAR from what it reads after all ones were written; `None` for an I/O BAR, an unimplemented BAR
/// or a 64-bit one (the caller skips its upper dword), which this window does not place.
pub fn mem_bar_size(readback: u32) -> Option<u32> {
    let flags = readback & 0xf;
    (readback & 1 == 0 && flags & 0x6 == 0 && readback & !0xf != 0).then(|| (!(readback & !0xf)).wrapping_add(1))
}

/// The (base, limit) a memory window register holds (bits 15:4 base and 31:20 limit of address bits 31:20); `None` if the base is above
/// the limit, which switches the window off.
pub fn decode_mem_window(reg: u32) -> Option<(u32, u32)> {
    let (base, limit) = ((reg & 0xfff0) << 16, (reg >> 16 & 0xfff0) << 16 | (MIB - 1));
    (base <= limit).then_some((base, limit))
}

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
        self.program_bridge_mem(b, device, MEM_LIMIT);
    }

    /// `program_bridge` with the memory window ending at `mem_limit` (a megabyte's last byte).
    pub fn program_bridge_mem<B: Io>(self, b: &mut B, device: u8, mem_limit: u32) {
        self.cfg_write32(b, device, 0, COMMAND, 0);
        // primary 0 (head 0), secondary and subordinate the same bus
        self.cfg_write32(b, device, 0, BUS_NUMBERS, (SECONDARY_BUS as u32) << 8 | (SECONDARY_BUS as u32) << 16);
        // 32-bit I/O addressing reads 1 in the low nibble of each byte; the secondary status half is written 0
        let io = |a: u32| (a >> 8 & 0xf0) | 1;
        self.cfg_write32(b, device, 0, IO_WINDOW, io(IO_BASE) | io(IO_LIMIT) << 8);
        self.cfg_write32(b, device, 0, IO_UPPER, IO_BASE >> 16 | (IO_LIMIT >> 16) << 16);
        self.cfg_write32(b, device, 0, MEM_WINDOW, (MEM_BASE >> 16 & 0xfff0) | (mem_limit >> 16 & 0xfff0) << 16);
        self.cfg_write32(b, device, 0, PREFETCH_WINDOW, 0xfff0);
        self.cfg_write32(b, device, 0, 0x28, 0);
        self.cfg_write32(b, device, 0, 0x2c, 0);
        self.cfg_write32(b, device, 0, COMMAND, COMMAND_ON);
    }

    /// The memory window the bridge at `device` is set to, as the stage left it.
    pub fn bridge_mem_window<B: Io>(self, b: &mut B, device: u8) -> Option<(u32, u32)> {
        decode_mem_window(self.cfg_read32(b, device, 0, MEM_WINDOW))
    }

    /// The sizes of the 32-bit memory BARs of the devices of `behind` that answered, read through the bridge by writing all ones and
    /// restoring each BAR. The bridge must already forward; `out` takes at most its length and the count is returned.
    pub fn behind_mem_bars<B: Io>(self, b: &mut B, behind: Behind, out: &mut [u32]) -> usize {
        let mut n = 0;
        for device in (0..DEVICES).filter(|&d| behind.answers(d)) {
            let mut reg = 0x10;
            while reg < 0x28 {
                let old = self.cfg1_read32(b, behind.bus, device, 0, reg);
                self.cfg1_write32(b, behind.bus, device, 0, reg, 0xffff_ffff);
                let back = self.cfg1_read32(b, behind.bus, device, 0, reg);
                self.cfg1_write32(b, behind.bus, device, 0, reg, old);
                // a 64-bit BAR takes the next register for its upper half
                let wide = back & 1 == 0 && back & 0x6 == 0x4;
                if let (Some(size), true) = (mem_bar_size(back), n < out.len()) {
                    out[n] = size;
                    n += 1;
                }
                reg += if wide { 8 } else { 4 };
            }
        }
        n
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
        /// Each BAR's size, a power of two: a write of all ones reads back as its mask, as the specification has it.
        bar_sizes: BTreeMap<u16, u32>,
        bar_flags: BTreeMap<u16, u32>,
    }

    impl Fabric {
        fn new() -> Fabric {
            let bridge = BTreeMap::from([(0, ID), (4, 0x0280_0000), (8, 0x0604_0001), (0xc, 0x0001_0000)]);
            let card = BTreeMap::from([(0, 0x1724_1412), (4, 0x0210_0000)]);
            Fabric { head: Head::new(15, 0), selector: 0, bridge, card, bar_sizes: BTreeMap::new(), bar_flags: BTreeMap::new() }
        }
        /// The low flag bits a BAR reads back with: 0 for 32-bit memory, 1 for I/O, 4 for 64-bit memory.
        fn card_flags(&self, reg: u16) -> u32 {
            self.bar_flags.get(&reg).copied().unwrap_or(0)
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
                    let v = self.card.get(&reg).copied().unwrap_or(0);
                    return match self.bar_sizes.get(&reg) {
                        Some(&size) if v == 0xffff_ffff => (!(size - 1) & !0xf) as u64 | (self.card_flags(reg) as u64),
                        _ => v as u64,
                    };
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
            } else if off >> 12 == 0x28 {
                let (bus, dev) = ((self.selector >> 16) as u8, (self.selector >> 11 & 0x1f) as u8);
                if self.forwards(bus) && dev == 2 {
                    self.card.insert((off & 0xff) as u16, v as u32);
                }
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

    #[test]
    fn the_window_is_whole_megabytes_big_enough_for_the_bars_in_order() {
        assert_eq!(mem_window(&[]), Some((MEM_BASE, MEM_LIMIT)), "no memory BARs: the one megabyte it has always had");
        assert_eq!(mem_window(&[0x1000, 0x4000]), Some((MEM_BASE, MEM_LIMIT)));
        assert_eq!(mem_window(&[0x8_0000, 0x10_0000]), Some((MEM_BASE, MEM_BASE + 0x1f_ffff)), "the 1 MiB BAR goes to the next megabyte");
        assert_eq!(mem_window(&[0x10_0000, 0x10_0000]), Some((MEM_BASE, MEM_BASE + 0x1f_ffff)));
        assert_eq!(mem_window(&[0x10_0000, 0x10_0000, 0x1000]), None, "past the two megabytes a head window serves");
        assert_eq!(mem_window(&[0x30_0000]), None, "not a power of two");
        assert_eq!(mem_window(&[4 << 20]), None);
    }

    #[test]
    fn a_bar_size_is_read_from_the_mask_it_answers_all_ones_with() {
        assert_eq!(mem_bar_size(0xffff_f000), Some(0x1000));
        assert_eq!(mem_bar_size(0xffff_f008), Some(0x1000), "prefetchable");
        assert_eq!(mem_bar_size(0xfff0_0000), Some(0x10_0000));
        assert_eq!(mem_bar_size(0xffff_ff01), None, "an I/O BAR");
        assert_eq!(mem_bar_size(0), None, "no BAR");
        assert_eq!(mem_bar_size(0xffff_f004), None, "a 64-bit BAR");
    }

    #[test]
    fn a_window_register_decodes_to_its_range_and_a_base_above_the_limit_is_off() {
        assert_eq!(decode_mem_window(0x0d00_0d00), Some((MEM_BASE, MEM_LIMIT)));
        assert_eq!(decode_mem_window(0x0d10_0d00), Some((MEM_BASE, MEM_BASE + 0x1f_ffff)));
        assert_eq!(decode_mem_window(0x0000_fff0), None, "the cleared value");
    }

    #[test]
    fn the_bridge_is_programmed_to_the_window_the_bars_need_and_reads_back_as_it() {
        let mut f = Fabric::new();
        let h = f.head;
        h.program_bridge_mem(&mut f, 2, MEM_BASE + 0x1f_ffff);
        assert_eq!(h.bridge_mem_window(&mut f, 2), Some((MEM_BASE, MEM_BASE + 0x1f_ffff)));
        h.program_bridge(&mut f, 2);
        assert_eq!(h.bridge_mem_window(&mut f, 2), Some((MEM_BASE, MEM_LIMIT)));
    }

    #[test]
    fn the_memory_bars_behind_the_bridge_are_sized_and_left_as_they_were() {
        let mut f = Fabric::new();
        let h = f.head;
        h.program_bridge(&mut f, 2);
        // BAR0 a 4 KiB memory BAR, BAR1 an I/O BAR, BAR2 a 64-bit 1 MiB BAR whose upper dword is BAR3
        f.card.extend([(0x10, 0xa000_0000), (0x14, 0x1001), (0x18, 0xb000_0004), (0x1c, 0)]);
        f.bar_sizes.extend([(0x10, 0x1000), (0x14, 0x100), (0x18, 0x10_0000)]);
        f.bar_flags.extend([(0x14, 1), (0x18, 4)]);
        let behind = Behind::new(2, SECONDARY_BUS, 1 << 2).unwrap();
        let mut sizes = [0u32; 8];
        assert_eq!(h.behind_mem_bars(&mut f, behind, &mut sizes), 1, "the 64-bit BAR is not placed");
        assert_eq!(sizes[0], 0x1000);
        assert_eq!((f.card[&0x10], f.card[&0x14], f.card[&0x18]), (0xa000_0000, 0x1001, 0xb000_0004), "restored");
    }
}
