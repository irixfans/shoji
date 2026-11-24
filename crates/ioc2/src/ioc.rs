//! IOC registers: system ID, front panel, serial channel B, keyboard controller and the 8254
//! (IOC specification, section 4). Every register is 8 bits wide and reached by a byte access at
//! word offset +0 (design section 3); a word read would return the byte four times.

use mmio::Io;

/// The IOC block, 0x1fbd9800 on both boards.
pub const IOC: u32 = 0x1fbd_9800;
/// Indy (IOC2): INT3 inside the IOC.
pub const INT3: u32 = IOC + 0x80;
/// Indigo2: a separate INT2 block. Its register layout beyond the address is unknown.
pub const INT2: u32 = 0x1fbd_9000;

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
            Board::Indy => INT3,
            Board::Indigo2 => INT2,
        }
    }
}

pub fn sysid<H: Io>(h: &mut H) -> u8 {
    h.read8(SYSID)
}

/// Chip revision (bits 7:5) and board revision (bits 4:1), for the banner.
pub fn revisions(sysid: u8) -> (u8, u8) {
    (sysid >> 5, (sysid >> 1) & 0xf)
}

/// Turns the supply off. Does not return on hardware.
pub fn power_off<H: Io>(h: &mut H) {
    h.write8(PANEL, 0);
    h.sync();
}

/// Z85C30 read register 0 bits.
const RR0_RX_AVAIL: u8 = 1 << 0;
const RR0_TX_EMPTY: u8 = 1 << 2;

/// Polled transmit on channel B. The PROM left it configured, so nothing is programmed here.
pub fn scc_put<H: Io>(h: &mut H, c: u8) {
    while h.read8(SCC_B_CMD) & RR0_TX_EMPTY == 0 {}
    h.write8(SCC_B_DATA, c);
}

pub fn scc_poll<H: Io>(h: &mut H) -> Option<u8> {
    if h.read8(SCC_B_CMD) & RR0_RX_AVAIL != 0 {
        Some(h.read8(SCC_B_DATA))
    } else {
        None
    }
}
