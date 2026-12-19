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

/// The Indigo2's PORT_CONFIG byte: serial-port bits and, for the two graphics slots, the board reset and retrace latch
/// clear lines (chips platforms/ip22/gio-graphics-slots.md, established). It sits at INT2 + 0x1c for a little-endian CPU
/// (0x1fbd901f for a big-endian one).
pub const INT2_PORT_CONFIG: u32 = INT2 + 0x1c;

/// PORT_CONFIG bits for the graphics slot (SG) and the first expansion slot (S0), all active low.
pub mod port_config {
    pub const SG_RESET_N: u8 = 0x02;
    pub const S0_RESET_N: u8 = 0x04;
    pub const CLR_SG_RETRACE_N: u8 = 0x08;
    pub const CLR_S0_RETRACE_N: u8 = 0x10;
}

/// The Indy's IOC2 general-control byte. Bit 0 clears an Express board's retrace latch; the Express driver is the only
/// software that uses it (chips platforms/ip22/graphics-reset-and-retrace-latch.md, software expectation).
pub const GEN_CONTROL: u32 = IOC + 0x4c;
pub const GEN_CONTROL_RETRACE_CLEAR_N: u8 = 0x01;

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
/// Read register 1 bit 0: the buffer and the shift register are both empty.
const RR1_ALL_SENT: u8 = 1 << 0;

/// Polled transmit on channel B. The PROM left it configured, so nothing is programmed here.
pub fn scc_put<H: Io>(h: &mut H, c: u8) {
    while h.read8(SCC_B_CMD) & RR0_TX_EMPTY == 0 {}
    h.write8(SCC_B_DATA, c);
}

/// Waits until channel B has sent everything, shift register included. TX-empty only means the buffer can take
/// another character, so power-off straight after the last `scc_put` would cut the tail.
pub fn scc_flush<H: Io>(h: &mut H) {
    loop {
        h.write8(SCC_B_CMD, 1);
        if h.read8(SCC_B_CMD) & RR1_ALL_SENT != 0 {
            return;
        }
    }
}

pub fn scc_poll<H: Io>(h: &mut H) -> Option<u8> {
    if h.read8(SCC_B_CMD) & RR0_RX_AVAIL != 0 {
        Some(h.read8(SCC_B_DATA))
    } else {
        None
    }
}
