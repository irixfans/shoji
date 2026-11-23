//! IOC registers: system ID, front panel, serial channel B, keyboard controller and the 8254
//! (IOC specification, section 4). Every register is 8 bits wide and reached by a byte access at
//! word offset +0 (design section 3); a word read would return the byte four times.

use crate::hw::Hw;
use crate::map::IOC;

pub const SYSID: u32 = IOC + 0x58;
pub const PANEL: u32 = IOC + 0x50;
/// Serial channel B (the PROM console) at the lower address; A at +8 (IOC 4.1).
pub const SCC_B_CMD: u32 = IOC + 0x30;
pub const SCC_B_DATA: u32 = IOC + 0x34;

pub mod panel {
    /// Active low power state: clearing it turns the supply off. The interrupt bits (1, 4, 6)
    /// clear when written with a one, so the power-off write leaves them zero.
    pub const POWER_ON: u8 = 1 << 0;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Indy,
    Indigo2,
}

impl Board {
    /// Bit 0 of the system ID register: 0 for the Indy's IOC, 1 for the Indigo2's.
    pub fn from_sysid(v: u8) -> Board {
        if v & 1 == 0 {
            Board::Indy
        } else {
            Board::Indigo2
        }
    }

    pub fn int_base(self) -> u32 {
        match self {
            Board::Indy => crate::map::INT3,
            Board::Indigo2 => crate::map::INT2,
        }
    }
}

pub fn sysid<H: Hw>(h: &mut H) -> u8 {
    h.read8(SYSID)
}

/// Chip revision (bits 7:5) and board revision (bits 4:1), for the banner.
pub fn revisions(sysid: u8) -> (u8, u8) {
    (sysid >> 5, (sysid >> 1) & 0xf)
}

/// Turns the supply off. Does not return on hardware.
pub fn power_off<H: Hw>(h: &mut H) {
    h.write8(PANEL, 0);
    h.sync();
}

/// Z85C30 read register 0 bits.
const RR0_RX_AVAIL: u8 = 1 << 0;
const RR0_TX_EMPTY: u8 = 1 << 2;

/// Polled transmit on channel B. The PROM left it configured, so nothing is programmed here.
pub fn scc_put<H: Hw>(h: &mut H, c: u8) {
    while h.read8(SCC_B_CMD) & RR0_TX_EMPTY == 0 {}
    h.write8(SCC_B_DATA, c);
}

pub fn scc_poll<H: Hw>(h: &mut H) -> Option<u8> {
    if h.read8(SCC_B_CMD) & RR0_RX_AVAIL != 0 {
        Some(h.read8(SCC_B_DATA))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::{Op, Recorder};

    const SYSID_ADDR: u32 = 0x1fbd_9858;

    #[test]
    fn the_board_comes_from_bit_0_of_the_system_id() {
        assert_eq!(Board::from_sysid(0x20), Board::Indy);
        assert_eq!(Board::from_sysid(0x03), Board::Indigo2);
        assert_eq!(revisions(0x6a), (3, 5));
        assert_eq!(Board::Indy.int_base(), 0x1fbd_9880);
        let mut r = Recorder::new();
        r.set(8, SYSID_ADDR, 0x21);
        assert_eq!(sysid(&mut r), 0x21);
    }


    #[test]
    fn serial_output_waits_for_the_transmitter_and_writes_one_byte() {
        let mut r = Recorder::new();
        r.queue(8, SCC_B_CMD, 0);
        r.set(8, SCC_B_CMD, 4);
        scc_put(&mut r, b'x');
        assert_eq!(r.writes8(), [(SCC_B_DATA, b'x')]);
        assert_eq!(r.ops.iter().filter(|o| matches!(o, Op::Read8(..))).count(), 2);
    }

    #[test]
    fn power_off_clears_the_supply_bit_and_no_interrupt_bit() {
        let mut r = Recorder::new();
        power_off(&mut r);
        assert_eq!(r.writes8(), [(PANEL, 0)]);
    }
}
