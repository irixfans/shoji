//! The Origin 2000's Crossbow, widget 0: which port is this node's Hub. The Hub's own widget register holds only
//! its reset value until a PROM writes it, so the link status registers say which ports are up.
#![no_std]

#[cfg(test)]
extern crate std;

use hub::{hub64, widget_base, HUB_II, HUB_REG_SWAP};
use mmio::Backend;

/// Crossbow port n is widget `FIRST_WIDGET + n`.
pub const FIRST_WIDGET: u8 = 8;
pub const LINKS: u8 = 8;
const LINK_STATUS: u64 = 0x100 + 0x10;
const LINK_STRIDE: u64 = 0x40;
const LINK_ALIVE: u32 = 1 << 31;
/// The Hub's widget control register, in its I/O block; the low four bits are its widget number once a PROM has set it.
const HUB_WIDGET_CONTROL: u64 = HUB_II + 0x20;

/// A Crossbow register answers a 32-bit read at offset 4 of its slot only, reversed for a little-endian CPU.
fn reg32<B: Backend>(b: &mut B, reg: u64) -> u32 {
    let v = b.io_read(widget_base(0) + reg + 4, 4) as u32;
    if HUB_REG_SWAP { v.swap_bytes() } else { v }
}

/// Bit n set: the link to widget `FIRST_WIDGET + n` is up.
pub fn alive_links<B: Backend>(b: &mut B) -> u8 {
    (0..LINKS).fold(0, |m, n| m | ((reg32(b, LINK_STATUS + n as u64 * LINK_STRIDE) & LINK_ALIVE != 0) as u8) << n)
}

/// The Hub's widget: the one port besides the BaseIO's and the `other` Bridge's (a PCI carrier) that is up, else the one
/// its own register names that is up. Hubs cannot be told apart by identity: the Hub's widget bus-errors a read through its
/// own Crossbow (model).
pub fn hub_widget<B: Backend>(b: &mut B, io_widget: u8, other: Option<u8>) -> Option<u8> {
    let up = alive_links(b) as u32;
    let mut mine = up & !(1 << io_widget.checked_sub(FIRST_WIDGET)?);
    if let Some(o) = other {
        mine &= !(1 << o.checked_sub(FIRST_WIDGET)?);
    }
    let programmed = (hub64(b, HUB_WIDGET_CONTROL) & 0xf) as u8;
    let named = programmed.checked_sub(FIRST_WIDGET).filter(|&n| n < LINKS && mine & 1 << n != 0);
    match (mine.count_ones(), named) {
        (1, _) => Some(FIRST_WIDGET + mine.trailing_zeros() as u8),
        (_, Some(n)) => Some(FIRST_WIDGET + n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    /// QEMU's one-node Origin 2000 under devarc: ports 0 and 1 up, 2 to 7 failed (0x20), the Hub's
    /// widget register at its reset value 0x4001 (read by the probe in the notebook).
    fn deskside(up: &[u8], programmed: u64) -> Recorder {
        let mut r = Recorder::new();
        for n in 0..LINKS {
            let st = if up.contains(&n) { 0x8000_0000u32 } else { 0x20 };
            r.regs.insert(LINK_STATUS + n as u64 * LINK_STRIDE + 4, st.swap_bytes() as u64);
        }
        r.regs.insert(HUB_WIDGET_CONTROL, programmed.swap_bytes());
        r
    }

    #[test]
    fn the_up_links_are_read_from_the_crossbow_at_offset_4_as_32_bits() {
        let mut r = deskside(&[0, 1], 0x4001);
        assert_eq!(alive_links(&mut r), 0b11);
        assert!(r.io_reads().iter().all(|&(pa, bytes)| bytes == 4 && pa % 8 == 4 && pa < 0x1000));
    }

    #[test]
    fn the_hub_is_the_one_port_up_besides_the_baseio() {
        assert_eq!(hub_widget(&mut deskside(&[0, 1], 0x4001), 8, None), Some(9));
        assert_eq!(hub_widget(&mut deskside(&[0, 3], 0x4001), 8, None), Some(11), "wherever it is wired");
    }

    #[test]
    fn a_pci_carrier_is_not_the_hub() {
        assert_eq!(hub_widget(&mut deskside(&[0, 1, 4], 0x4001), 8, Some(12)), Some(9));
        assert_eq!(hub_widget(&mut deskside(&[0, 1, 4], 0x4001), 8, None), None, "unnamed, three ports are up");
    }

    #[test]
    fn two_candidates_need_the_hubs_own_register_and_none_is_a_failure() {
        assert_eq!(hub_widget(&mut deskside(&[0, 1, 2], 0x4001), 8, None), None, "the reset value names no port");
        assert_eq!(hub_widget(&mut deskside(&[0, 1, 2], 0x400a), 8, None), Some(10), "a PROM-programmed Hub names its port");
        assert_eq!(hub_widget(&mut deskside(&[0, 1, 2], 0x4000 | 12), 8, None), None, "a port that is down is not named");
        assert_eq!(hub_widget(&mut deskside(&[0], 0x4001), 8, None), None, "nothing else is up");
        assert_eq!(hub_widget(&mut deskside(&[1], 0x4001), 7, None), None, "BaseIO is not a Crossbow widget");
    }
}
