//! A memory BAR no device window holds, reached through a PIC memory alias and a Bedrock big window (IRIX 6.5.30's route;
//! chips `platforms/ip35/pic-alias-big-window.md`). The aliases are widget offsets: head 0 at `0x4000_0000` (32-bit PCI memory
//! space) and `0x8000_0000` (64-bit), head 1 at `0xc000_0000` and `0x1_0000_0000`, each at most 1 GiB of PCI memory.
use crate::{Head, SLOTS};
use bedrock::big::Table;
use mmio::Backend;

/// Widget offset of PCI memory address 0 in head `head`'s 32-bit alias, or its 64-bit one when `wide`.
pub const fn alias_base(head: u8, wide: bool) -> u64 {
    match (head, wide) {
        (0, false) => 0x4000_0000,
        (0, true) => 0x8000_0000,
        (_, false) => 0xc000_0000,
        (_, true) => 0x1_0000_0000,
    }
}

/// Bytes of PCI memory an alias covers.
pub const ALIAS_SIZE: u64 = 1 << 30;

/// The widget offset of the `len` bytes at PCI memory address `pci`, if they are inside the alias.
pub const fn alias_address(head: u8, wide: bool, pci: u32, len: u32) -> Option<u64> {
    if len == 0 || pci as u64 + len as u64 > ALIAS_SIZE {
        return None;
    }
    Some(alias_base(head, wide) + pci as u64)
}

/// BARs from this size up do not fit a device window (1 MiB; 2 MiB for devices 0 and 1 of the head). The HAL wires one 16 MiB page
/// (`BIG_PAGE`), so the first 16 MiB of a larger BAR are reachable and the rest is not (a HAL limit; the card still decodes it).
pub const BIG_MIN: u32 = 2 << 20;
pub const BIG_PAGE: u32 = 16 << 20;
/// The largest BAR placed: QEMU's Cirrus CL-GD5446 has a 32 MiB one, and `BIG_BASE` plus 256 MiB ends at the 1 GiB alias's end.
pub const BIG_MAX: u32 = 256 << 20;
/// Where a big BAR is placed in PCI memory: aligned for every size up to `BIG_MAX` and clear of the device windows' megabytes.
pub const BIG_BASE: u32 = 0x3000_0000;

const CMD: u16 = 0x04;
const BARS: usize = 6;
const MEMORY_DECODE_OFF: u32 = 0xf8;

/// A BAR placed for a big window: the configuration device, its PCI address and size, the window and the processor's physical
/// address of the BAR's first byte (the HAL wires the 16 MiB page there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planned {
    pub device: u8,
    pub pci: u32,
    pub size: u32,
    pub window: usize,
    pub io_page: u64,
}

impl Head {
    /// Finds the first memory BAR of a present card among the configuration devices in `present` that is 2 MiB to `BIG_MAX`, moves it to
    /// `BIG_BASE` (a 64-bit BAR's upper half to 0: the 32-bit alias serves it; whether the 64-bit alias takes other addresses is
    /// unknown) and aims a big window of `table` at it. The card's decode is off while the BAR moves and as it was after.
    pub fn plan_big<B: Backend>(self, b: &mut B, present: u32, nasid: u8, table: &mut Table) -> Option<Planned> {
        for device in crate::cfg::device_of_slot(0)..=SLOTS {
            if present & 1 << device == 0 || self.cfg_read32(b, device, 0, 0) as u16 == 0xffff {
                continue;
            }
            let cmd = self.cfg_read32(b, device, 0, CMD);
            self.cfg_write32(b, device, 0, CMD, cmd & MEMORY_DECODE_OFF);
            let mut i = 0;
            while i < BARS {
                let reg = 0x10 + 4 * i as u16;
                let orig = self.cfg_read32(b, device, 0, reg);
                self.cfg_write32(b, device, 0, reg, 0xffff_ffff);
                let probe = self.cfg_read32(b, device, 0, reg);
                self.cfg_write32(b, device, 0, reg, orig);
                let wide = probe & 1 == 0 && (probe >> 1) & 3 == 2;
                if probe & 1 == 0 && probe != 0 && probe != 0xffff_ffff {
                    let size = (!(probe & !0xf)).wrapping_add(1);
                    if (BIG_MIN..=BIG_MAX).contains(&size) && size.is_power_of_two() {
                        let x = alias_address(self.head, false, BIG_BASE, size)?;
                        let Some(window) = table.acquire(b, self.widget, x, size as u64) else {
                            self.cfg_write32(b, device, 0, CMD, cmd);
                            return None;
                        };
                        self.cfg_write32(b, device, 0, reg, BIG_BASE | (orig & 0xf));
                        if wide {
                            self.cfg_write32(b, device, 0, reg + 4, 0);
                        }
                        self.cfg_write32(b, device, 0, CMD, cmd);
                        let io_page = bedrock::big::phys(nasid, window, x & (bedrock::big::WINDOW_SIZE - 1));
                        return Some(Planned { device, pci: BIG_BASE, size, window, io_page });
                    }
                }
                i += if wide { 2 } else { 1 };
            }
            self.cfg_write32(b, device, 0, CMD, cmd);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn the_four_aliases_are_where_the_published_header_and_the_kernel_put_them() {
        assert_eq!([(0, false), (0, true), (1, false), (1, true)].map(|(h, w)| alias_base(h, w)), [0x4000_0000, 0x8000_0000, 0xc000_0000, 0x1_0000_0000]);
        assert_eq!(alias_address(0, false, 0x10_0000, 0x1000), Some(0x4010_0000));
        assert_eq!(alias_address(1, false, 0x20_0000, 0x1000), Some(0xc020_0000));
        assert_eq!(alias_address(1, true, 0, 1), Some(0x1_0000_0000));
    }

    #[test]
    fn a_range_may_not_run_past_the_aliass_gibibyte() {
        assert_eq!(alias_address(0, false, 0x3fff_f000, 0x1000), Some(0x7fff_f000));
        assert_eq!(alias_address(0, false, 0x3fff_f000, 0x1001), None);
        assert_eq!(alias_address(0, false, 0, 0), None);
    }

    /// Head 1 of the PIC at widget 15, one card at configuration device 3 whose BAR0 is `bar0` (a probe mask) and BAR1 a 4 KiB one.
    fn card(r: &mut Recorder, head: Head, mask: u64, ty: u64) {
        let c = head.base() + 0x2_0000 + 3 * 0x1000;
        r.regs.insert(c, 0x1216_1077);
        r.regs.insert(c + 4, 0x6);
        r.regs.insert(c + 0x10, ty);
        r.masked.insert(c + 0x10, (mask, ty));
        r.regs.insert(c + 0x14, 0xdead_0000);
    }

    #[test]
    fn a_4_mib_bar_goes_to_big_base_through_the_next_free_window_and_the_card_decodes_as_before() {
        let head = Head::new(15, 1);
        let mut r = Recorder::new();
        card(&mut r, head, 0xffc0_0000, 0);
        let c = head.base() + 0x2_0000 + 3 * 0x1000;
        let mut t = Table::new(0);
        let p = head.plan_big(&mut r, 1 << 3, 0, &mut t).unwrap();
        // the alias is 0xc000_0000 + 0x3000_0000 = 0xf000_0000: slice 7, 0x1000_0000 into the window
        assert_eq!(p, Planned { device: 3, pci: 0x3000_0000, size: 4 << 20, window: 0, io_page: 0x2000_0000 + 0x1000_0000 });
        assert_eq!(r.regs[&(c + 0x10)], 0x3000_0000);
        assert_eq!(r.regs[&(c + 4)], 0x6, "decode as it was");
        assert!(r.io_writes().contains(&(0x01c0_0160, 8, bedrock::big::entry(15, 0xf000_0000).swap_bytes())));
        assert_eq!(bedrock::big::entry(15, 0xf000_0000), 0xf07);
    }

    #[test]
    fn a_64_bit_bar_gets_its_upper_half_cleared() {
        let head = Head::new(15, 0);
        let mut r = Recorder::new();
        card(&mut r, head, 0xff00_0000, 4);
        let c = head.base() + 0x2_0000 + 3 * 0x1000;
        r.regs.insert(c + 0x14, 0x1);
        let mut t = Table::new(0);
        let p = head.plan_big(&mut r, 1 << 3, 0, &mut t).unwrap();
        assert_eq!((p.size, p.pci), (16 << 20, 0x3000_0000));
        assert_eq!((r.regs[&(c + 0x10)], r.regs[&(c + 0x14)]), (0x3000_0004, 0));
    }

    #[test]
    fn a_bar_a_device_window_holds_a_card_not_marked_present_and_an_oversize_bar_are_left_alone() {
        let head = Head::new(15, 0);
        let mut r = Recorder::new();
        card(&mut r, head, 0xfff0_0000, 0);
        let mut t = Table::new(0);
        assert_eq!(head.plan_big(&mut r, 1 << 3, 0, &mut t), None, "1 MiB");
        let mut r = Recorder::new();
        card(&mut r, head, 0xffc0_0000, 0);
        assert_eq!(head.plan_big(&mut r, 0, 0, &mut t), None);
        assert!(r.io_writes().is_empty(), "an unmarked slot is not read");
        let mut r = Recorder::new();
        card(&mut r, head, 0xe000_0000, 0);
        assert_eq!(head.plan_big(&mut r, 1 << 3, 0, &mut t), None, "512 MiB is past BIG_MAX");
    }

    #[test]
    fn a_32_mib_bar_is_placed_whole_and_the_wired_page_serves_its_first_16_mib() {
        let head = Head::new(15, 1);
        let mut r = Recorder::new();
        card(&mut r, head, 0xfe00_0000, 8);
        let c = head.base() + 0x2_0000 + 3 * 0x1000;
        let mut t = Table::new(0);
        let p = head.plan_big(&mut r, 1 << 3, 0, &mut t).unwrap();
        assert_eq!((p.size, p.pci), (32 << 20, 0x3000_0000));
        assert_eq!(r.regs[&(c + 0x10)], 0x3000_0008, "prefetchable bit kept");
        assert_eq!(p.io_page, bedrock::big::phys(0, p.window, 0x1000_0000));
        assert_eq!(BIG_PAGE, 16 << 20);
    }

    #[test]
    fn with_every_window_taken_the_bar_stays_where_it_was() {
        let head = Head::new(15, 0);
        let mut r = Recorder::new();
        card(&mut r, head, 0xffc0_0000, 0);
        let c = head.base() + 0x2_0000 + 3 * 0x1000;
        let mut t = Table::new(0);
        for i in 0..6u64 {
            t.acquire(&mut r, 14, 0x4000_0000 + i * (1 << 29), 4096).unwrap();
        }
        assert_eq!(head.plan_big(&mut r, 1 << 3, 0, &mut t), None);
        assert_eq!(r.regs[&(c + 0x10)], 0, "BAR0 untouched");
    }
}
