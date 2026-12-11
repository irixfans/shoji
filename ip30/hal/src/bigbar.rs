//! A memory BAR too big for a Bridge device window (2 to 16 MiB: QEMU's VGA card's frame buffer is 16 MiB). The planner moves it to
//! `BIG_BASE` in the Bridge's PCI memory space and the HAL reaches it through the widget's 2 GiB window, which only a wired TLB entry
//! can map. At most one, on the onboard Bridge, as on the Origins; a second is left to the packer, which refuses it.
use bridge::pci::{Big, Slots, BARS, BIG_BASE, BIG_MAX, BIG_MIN};
use mips_cpu::{wired, Cp0, Tlb64};
use mmio::Io;

const CMD: u16 = 4;
/// The widget's 2 GiB window: bit 35, the widget in bits 34:31 (QEMU `ip30.rst`, physical address map; IRIX reaches a Bridge's PCI memory
/// through it, inferred to be what HEART decodes, since nothing measured it).
pub const fn large_window(widget: u8) -> u64 {
    (1 << 35) | (widget as u64) << 31
}

/// A Bridge's PCI memory begins at widget offset `0x40000000`, so PCI address `pci` is at `page_of(widget, pci)`; a 16 MiB-aligned `pci`
/// gives the 16 MiB page a wired entry maps.
pub const fn page_of(widget: u8, pci: u32) -> u64 {
    large_window(widget) + 0x4000_0000 + pci as u64
}

/// Finds the first memory BAR of a present card that no device window holds (2 to 16 MiB), writes it at `BIG_BASE` and returns where it
/// is. Decode is off while it moves; `assign_slot` turns it back on. As `bridge::pci::plan_big`, which aims a Hub big window the
/// Octane does not have.
pub fn plan<B: Io>(b: &mut B, s: &Slots) -> Option<Big> {
    for device in 0..bridge::DEVICES as u32 {
        let dev = device as u8;
        if s.present >> device & 1 == 0 || s.skip == Some(dev) || s.cfg32(b, dev, 0) as u16 == 0xffff {
            continue;
        }
        let cmd = s.cfg32(b, dev, CMD);
        s.set_cfg32(b, dev, CMD, cmd & 0xf8);
        let mut i = 0;
        while i < BARS {
            let reg = 0x10 + 4 * i as u16;
            let orig = s.cfg32(b, dev, reg);
            s.set_cfg32(b, dev, reg, 0xffff_ffff);
            let probe = s.cfg32(b, dev, reg);
            s.set_cfg32(b, dev, reg, orig);
            let wide = probe & 1 == 0 && (probe >> 1) & 3 == 2;
            if probe & 1 == 0 && probe != 0 && probe != 0xffff_ffff {
                let size = (!(probe & !0xf)).wrapping_add(1);
                if (BIG_MIN..=BIG_MAX).contains(&size) && size.is_power_of_two() {
                    s.set_cfg32(b, dev, reg, BIG_BASE | (orig & 0xf));
                    if wide {
                        s.set_cfg32(b, dev, reg + 4, 0);
                    }
                    s.set_cfg32(b, dev, CMD, cmd);
                    return Some(Big { slot: device, va: 0, pci: BIG_BASE, size, window: 0, io_page: page_of(s.widget, BIG_BASE) });
                }
            }
            i += if wide { 2 } else { 1 };
        }
        s.set_cfg32(b, dev, CMD, cmd);
    }
    None
}

/// Global, valid, dirty and cache algorithm 2 (uncached) with the uncached attribute bits clear: the plain uncached access the HAL's
/// `Mmio` makes through xkphys `0x9000...`, which is how every other Octane device is reached.
const ENTRY_UNCACHED: u64 = 0x17;
const ENTRY_G: u64 = 1;

/// The EntryLo of a 16 MiB page at physical `page`.
pub const fn entry_lo(page: u64) -> u64 {
    ((page >> 12) << 6) | ENTRY_UNCACHED
}

/// Writes this processor's wired entry: the page at `va` (32 MiB aligned, the first half of the pair), the second half invalid. The kernel
/// leaves entry 4 to the HAL; Wired is raised past it if the kernel left less.
pub fn install<B: Cp0 + Tlb64>(b: &mut B, va: u32, page: u64) {
    b.tlb_write_sized(wired::FIRST_ENTRY, va, wired::MASK_16M, entry_lo(page), ENTRY_G);
    if b.wired() <= wired::FIRST_ENTRY {
        b.set_wired(wired::FIRST_ENTRY + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::{Op, Recorder};

    const WIDGET: u8 = 15;
    const BR: u64 = 0x1f00_0000;
    const SLOTS: Slots = Slots { widget: WIDGET, head: None, present: 0b10_0100, skip: None, ioc3_device: 2, ioc3_pin: 4 };

    fn cfg(device: u64, reg: u64) -> u64 {
        BR + 0x2_0000 + device * 0x1000 + reg
    }

    /// QEMU's VGA card in slot 5: a 16 MiB prefetchable BAR 0 and a 4 KiB register BAR 2; the IOC3's slot has a 1 MiB BAR.
    fn board() -> Recorder {
        let mut r = Recorder::new();
        r.regs.insert(cfg(5, 0), 0x1111_1234);
        r.regs.insert(cfg(5, 4), 7);
        r.regs.insert(cfg(5, 0x10), 0x0c00_0008);
        r.masked.insert(cfg(5, 0x10), (0xff00_0000, 8));
        r.regs.insert(cfg(5, 0x18), 0x0d00_0000);
        r.masked.insert(cfg(5, 0x18), (0xffff_f000, 0));
        r.regs.insert(cfg(2, 0), 0x0003_10a9);
        r.regs.insert(cfg(2, 0x10), 0x1000_0000);
        r.masked.insert(cfg(2, 0x10), (0xfff0_0000, 0));
        r
    }

    #[test]
    fn a_2_to_16_mib_memory_bar_moves_to_the_big_base_and_the_page_is_the_widgets_2_gib_window_plus_the_pci_memory_offset() {
        let mut r = board();
        let g = plan(&mut r, &SLOTS).unwrap();
        assert_eq!((g.slot, g.pci, g.size, g.va), (5, 0x3000_0000, 16 << 20, 0));
        assert_eq!(g.io_page, 0xf_f000_0000, "2^35 + 15 * 2^31 + 0x40000000 + 0x30000000");
        assert_eq!(r.regs[&cfg(5, 0x10)], 0x3000_0008, "the prefetch bit stays");
        assert_eq!(r.regs[&cfg(5, 4)], 7, "decode is back on");
        assert_eq!(r.regs[&cfg(5, 0x18)], 0x0d00_0000, "the register BAR is left to the packer");
    }

    #[test]
    fn a_bar_that_fits_a_device_window_or_a_slot_nobody_marked_is_not_moved() {
        let mut r = board();
        let only_ioc3 = Slots { present: 0b100, ..SLOTS };
        assert_eq!(plan(&mut r, &only_ioc3), None, "the IOC3's 1 MiB BAR has a window of its own");
        assert_eq!(r.regs[&cfg(2, 0x10)], 0x1000_0000);
        let unmarked = Slots { present: 0, ..SLOTS };
        assert_eq!(plan(&mut board(), &unmarked), None);
        let mut gone = board();
        gone.regs.insert(cfg(5, 0), 0xffff_ffff);
        assert_eq!(plan(&mut gone, &SLOTS), None, "a marked slot that answers no vendor is not touched");
    }

    #[test]
    fn a_64_bit_bar_gets_a_zero_upper_dword() {
        let mut r = board();
        r.regs.insert(cfg(5, 0x10), 0x0c00_000c);
        r.masked.insert(cfg(5, 0x10), (0xff00_0000, 0xc));
        r.regs.insert(cfg(5, 0x14), 0x55);
        let g = plan(&mut r, &SLOTS).unwrap();
        assert_eq!(g.pci, 0x3000_0000);
        assert_eq!(r.regs[&cfg(5, 0x14)], 0);
    }

    #[test]
    fn the_wired_entry_maps_the_page_uncached_in_the_first_half_of_a_16_mib_pair_at_the_hals_entry() {
        let mut r = Recorder::new();
        r.wired = 5;
        install(&mut r, 0xc200_0000, 0xf_f000_0000);
        assert_eq!(
            r.ops,
            [Op::TlbWrite { index: 4, hi: 0xc200_0000, mask: 0x01ff_e000, lo0: 0x3fc0_0000 | 0x17, lo1: 1 }]
        );
        assert_eq!(entry_lo(0xf_f000_0000), (0xf_f000_0000u64 >> 12 << 6) | 0x17);
        assert_eq!(r.wired, 5, "the kernel's Wired already covers entry 4");
    }

    #[test]
    fn wired_is_raised_past_the_entry_when_the_kernel_left_less() {
        let mut r = Recorder::new();
        r.wired = 4;
        install(&mut r, 0xc200_0000, 0xf_f000_0000);
        assert_eq!(r.wired, 5);
    }
}
