//! Seeq 8003 (80C03 here) registers and bits: an 8-bit device, one register per
//! word, reached by byte at the lane (data sheet pp. 1-5 to 1-7). Bank select and
//! the control register are Linux `sgiseeq`'s, a software expectation. The NIC logic that runs it
//! with the HPC3's Ethernet channels is [`enet`].
#![no_std]

#[cfg(test)]
mod enet_tests;
#[cfg(test)]
mod station_tests;

pub mod enet;
pub mod enet_cfg;

use hpc3::Regs;
use mmio::Block;

/// One register per word.
const STRIDE: u32 = 4;

pub mod reg {
    /// Station address 0 to 5 (write only; read in bank 0 gives collision counters on the 80C03).
    pub const STATION: u8 = 0;
    /// Bank 2 writes: multicast high 0 and 1, frame gap, control.
    pub const FRAME_GAP: u8 = 2;
    pub const CONTROL: u8 = 3;
    /// Read: receive status. Write: receive command.
    pub const RX: u8 = 6;
    /// Read: transmit status. Write: transmit command and register bank.
    pub const TX: u8 = 7;
}

pub mod rx_cmd {
    pub const INT_CRC: u8 = 0x02;
    pub const INT_DRIBBLE: u8 = 0x04;
    pub const INT_SHORT: u8 = 0x08;
    pub const INT_EOF: u8 = 0x10;
    pub const INT_GOOD: u8 = 0x20;
    /// The HPC3 wants every one of these on (HPC3 2.4.4.1).
    pub const INT_ALL: u8 = INT_CRC | INT_DRIBBLE | INT_SHORT | INT_EOF | INT_GOOD;
    pub const MATCH_ALL: u8 = 0x40;
    pub const MATCH_BROADCAST: u8 = 0x80;
    pub const MATCH_MULTICAST: u8 = 0xc0;
    /// Receiver disabled.
    pub const MATCH_NONE: u8 = 0x00;
}

pub mod rx_stat {
    pub const OVERFLOW: u8 = 0x01;
    pub const CRC: u8 = 0x02;
    pub const DRIBBLE: u8 = 0x04;
    pub const SHORT: u8 = 0x08;
    pub const END: u8 = 0x10;
    pub const GOOD: u8 = 0x20;
}

pub mod tx_cmd {
    pub const INT_UNDERFLOW: u8 = 0x01;
    pub const INT_COLLISION: u8 = 0x02;
    pub const INT_16TRY: u8 = 0x04;
    pub const INT_GOOD: u8 = 0x08;
    pub const INT_ALL: u8 = INT_UNDERFLOW | INT_COLLISION | INT_16TRY | INT_GOOD;
    pub const BANK0: u8 = 0x00;
    pub const BANK2: u8 = 0x40;
}

pub mod tx_stat {
    pub const UNDERFLOW: u8 = 0x01;
    pub const COLLISION: u8 = 0x02;
    pub const TRY16: u8 = 0x04;
    pub const GOOD: u8 = 0x08;
    pub const LATE_COLLISION: u8 = 0x10;
}

/// 80C03 control register, bank 2 (software expectation: Linux `sgiseeq`).
pub mod control {
    pub const COLLISION_COUNT: u8 = 0x01;
    pub const ALL_COLLISIONS: u8 = 0x02;
    pub const SQE_FLAG: u8 = 0x04;
    /// Receive multicast through the hash filter; IRIX adds it only when it uses the hash.
    pub const MULTICAST_HASH: u8 = 0x08;
    pub const SHORT_FRAMES: u8 = 0x10;
    pub const CARRIER: u8 = 0x20;
    /// 0x37, the byte IRIX's Indy driver loads.
    pub const DEFAULT: u8 = COLLISION_COUNT | ALL_COLLISIONS | SQE_FLAG | SHORT_FRAMES | CARRIER;
}

/// Frame-gap register (bank 2, register 2) for an extra gap in microseconds: the high nibble is the
/// negated count of 1.6 us steps, as IRIX's `seeq_init` writes it (the unit is inferred).
pub fn frame_gap(ipg_us: i32) -> u8 {
    if ipg_us <= 0 {
        return 0;
    }
    let g = ((10 * ipg_us as i64 + 8) / 16).min(15) as u8;
    0u8.wrapping_sub(g) << 4
}

/// The chip's registers through the HPC3's PIO window.
pub trait SeeqRegs {
    fn seeq_read(&mut self, r: u8) -> u8;
    fn seeq_write(&mut self, r: u8, v: u8);
}

impl<B: Block> SeeqRegs for Regs<B> {
    #[inline]
    fn seeq_read(&mut self, r: u8) -> u8 {
        let o = self.layout.wd + r as u32 * STRIDE;
        self.dev8_read(o)
    }

    #[inline]
    fn seeq_write(&mut self, r: u8, v: u8) {
        let o = self.layout.wd + r as u32 * STRIDE;
        self.dev8_write(o, v);
    }
}
