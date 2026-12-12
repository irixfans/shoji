//! A memory BAR no device window of an XBridge head holds (the Origin 300's and Fuel's head E, QEMU's Cirrus card has a 32 MiB one),
//! reached through the head's 32-bit memory alias and a Bedrock big window as `pic::big` does for a PIC.
//! The alias is the XBridge specification's (widget offset `0x4000_0000` for PCI memory 0); that IRIX's XBridge branch reaches it through a
//! big window is inferred from its PIC branch (chips `platforms/ip35/pic-alias-big-window.md`).
use crate::pci::{Big, Slots, BARS};
use bedrock::big::Table;
use mmio::Backend;
use pic::big::{alias_address, BIG_BASE, BIG_MAX, BIG_MIN};

const CMD: u16 = 0x04;
const MEMORY_DECODE_OFF: u32 = 0xf8;
const INVALID_VENDOR: u16 = 0xffff;

/// Finds the first memory BAR of a present card on the head `s` that no device window holds (2 MiB to `BIG_MAX`), moves it to
/// `BIG_BASE` (a 64-bit BAR's upper half to 0) and aims a big window of `table` at it. The card's decode is off while the BAR moves and as
/// it was after. `va` is left 0 for the HAL to fill in with its wired page.
pub fn plan<B: Backend>(b: &mut B, s: &Slots, nasid: u8, table: &mut Table) -> Option<Big> {
    for device in 0..crate::DEVICES {
        if s.present & (1 << device) == 0 || s.skip == Some(device) || s.cfg32(b, device, 0) as u16 == INVALID_VENDOR {
            continue;
        }
        let cmd = s.cfg32(b, device, CMD);
        s.set_cfg32(b, device, CMD, cmd & MEMORY_DECODE_OFF);
        let mut i = 0;
        while i < BARS {
            let reg = 0x10 + 4 * i as u16;
            let orig = s.cfg32(b, device, reg);
            s.set_cfg32(b, device, reg, 0xffff_ffff);
            let probe = s.cfg32(b, device, reg);
            s.set_cfg32(b, device, reg, orig);
            let wide = probe & 1 == 0 && (probe >> 1) & 3 == 2;
            if probe & 1 == 0 && probe != 0 && probe != 0xffff_ffff {
                let size = (!(probe & !0xf)).wrapping_add(1);
                if (BIG_MIN..=BIG_MAX).contains(&size) && size.is_power_of_two() {
                    let x = alias_address(0, false, BIG_BASE, size)?;
                    let Some(window) = table.acquire(b, s.widget, x, size as u64) else {
                        s.set_cfg32(b, device, CMD, cmd);
                        return None;
                    };
                    s.set_cfg32(b, device, reg, BIG_BASE | (orig & 0xf));
                    if wide {
                        s.set_cfg32(b, device, reg + 4, 0);
                    }
                    s.set_cfg32(b, device, CMD, cmd);
                    let io_page = bedrock::big::phys(nasid, window, x & (bedrock::big::WINDOW_SIZE - 1));
                    return Some(Big { slot: device as u32, va: 0, pci: BIG_BASE, size, window: window as u32, io_page });
                }
            }
            i += if wide { 2 } else { 1 };
        }
        s.set_cfg32(b, device, CMD, cmd);
    }
    None
}

#[cfg(all(test, not(feature = "spike-model")))]
mod tests {
    use super::*;
    use mmio::rec::Recorder;
    use std::vec::Vec;

    const WIDGET: u8 = 14;
    const SLOTS: Slots = Slots { widget: WIDGET, head: None, present: 1 << 3, skip: None, ioc3_device: 0xff, ioc3_pin: 0 };

    /// A card at device 3 whose BAR0 probes as `mask`, with the memory command bit set.
    fn card(r: &mut Recorder, mask: u64) -> u64 {
        let c = crate::cfg_addr(WIDGET, 3, 0, 0);
        r.regs.insert(c, 0x00b8_1013);
        r.regs.insert(c + 4, 0x6);
        r.regs.insert(c + 0x10, 0x8);
        r.masked.insert(c + 0x10, (mask, 0x8));
        c
    }

    #[test]
    fn a_32_mib_bar_goes_to_big_base_through_the_xbridges_alias_and_the_first_big_window() {
        let mut r = Recorder::new();
        let c = card(&mut r, 0xfe00_0000);
        let mut t = Table::new(0);
        let g = plan(&mut r, &SLOTS, 0, &mut t).unwrap();
        // alias 0x4000_0000 + 0x3000_0000 = 0x7000_0000: slice 3, 0x1000_0000 into the window
        assert_eq!(g, Big { slot: 3, va: 0, pci: 0x3000_0000, size: 32 << 20, window: 0, io_page: 0x2000_0000 + 0x1000_0000 });
        let wrote = r.io_writes().into_iter().find(|w| w.0 == c + 0x10 && w.2 != 0xffff_ffff && w.2 != 0x8).unwrap();
        assert_eq!(wrote.2 as u32, 0x3000_0008, "prefetchable bit kept");
        assert!(r.io_writes().contains(&(0x01c0_0160, 8, bedrock::big::entry(WIDGET, 0x7000_0000).swap_bytes())));
        assert_eq!(bedrock::big::entry(WIDGET, 0x7000_0000), 0xe03);
    }

    #[test]
    fn decoding_is_off_while_the_bar_moves_and_back_as_it_was() {
        let mut r = Recorder::new();
        let c = card(&mut r, 0xfe00_0000);
        plan(&mut r, &SLOTS, 0, &mut Table::new(0)).unwrap();
        let cmd: Vec<u64> = r.io_writes().iter().filter(|w| w.0 == c + 4).map(|w| w.2).collect();
        assert_eq!(cmd, [0x0, 0x6], "I/O, memory and mastering off, then the old command");
    }

    #[test]
    fn a_bar_a_device_window_holds_an_empty_slot_and_an_oversize_bar_are_left_alone() {
        let mut t = Table::new(0);
        let mut r = Recorder::new();
        card(&mut r, 0xfff0_0000);
        assert_eq!(plan(&mut r, &SLOTS, 0, &mut t), None, "1 MiB");
        let mut r = Recorder::new();
        card(&mut r, 0xfe00_0000);
        assert_eq!(plan(&mut r, &Slots { present: 0, ..SLOTS }, 0, &mut t), None);
        assert!(r.io_writes().is_empty(), "an unmarked slot is not read");
        let mut r = Recorder::new();
        card(&mut r, 0xe000_0000);
        assert_eq!(plan(&mut r, &SLOTS, 0, &mut t), None, "512 MiB");
    }
}
