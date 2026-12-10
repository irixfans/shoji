//! The IOC3's MicroLAN (one-wire) master and a read of the Ethernet-address part behind it, which
//! holds the board's station address. The control register layout and the part's read framing
//! follow Linux's `sgi_w1` and `w1_ds250x` drivers (software expectation); OpenBSD's bit-banging
//! agrees on the register. The part is addressed with Skip ROM, as Linux does for a bus with one
//! part. Launcher `docs/datasheets/ioc3.md`, "The Ethernet-address NIC's read protocol".
use ndis_eth::addr::Mac;

use crate::{reg, Bus};

/// Pin control bit that routes the MicroLAN engine to pin 8; nothing works on the bus until set.
const GPCR_MLAN_EN: u32 = 0x20_0000;
const RD_DATA: u32 = 0x1;
const DONE: u32 = 0x2;
/// Polls of the done bit, 10 microseconds apart: well past the longest slot, the reset's 585.
const POLLS: u32 = 200;

const SKIP_ROM: u8 = 0xcc;
/// Read Memory with CRC: a CRC-8 of the command and address, 32 bytes, then a CRC-8 of those.
const READ_MEMORY_CRC: u8 = 0xc3;
const PAGE: usize = 32;
/// Byte 0 of the page is a fixed marker; the station address is bytes 5 to 10, reversed.
const MARKER: u8 = 0x0a;
const EMBEDDED: usize = 13;
const CRC16_RESIDUE: u16 = 0xb001;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No presence pulse after the reset: no part is fitted, or the bus is not routed.
    NoPart,
    /// The master never reported a finished slot.
    Timeout,
    /// A CRC-8 the part sent did not match what was read.
    Crc,
    /// The page is not an Ethernet-address page: wrong marker or embedded CRC-16.
    NotAddressPage,
}

impl Error {
    pub fn reason(&self) -> &'static str {
        match self {
            Error::NoPart => "no one-wire part answered the reset",
            Error::Timeout => "the one-wire master never finished a slot",
            Error::Crc => "the one-wire part's CRC did not match",
            Error::NotAddressPage => "the one-wire part holds no station address page",
        }
    }
}

/// Dallas/Maxim CRC-8, polynomial x^8+x^5+x^4+1 (reflected 0x8c), seed 0, sent as computed.
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8c } else { crc >> 1 };
        }
    }
    crc
}

/// CRC-16 with the reflected polynomial 0xa001, as Linux's `crc16`.
pub fn crc16(mut crc: u16, data: &[u8]) -> u16 {
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xa001 } else { crc >> 1 };
        }
    }
    crc
}

fn stall<B: Bus>(io: &mut B, mut us: u32) {
    // NT asks that a stall stay under 50 microseconds
    while us > 0 {
        let n = us.min(50);
        io.stall_us(n);
        us -= n;
    }
}

/// One slot: the bus is held low for `pulse` microseconds, and the rest of the slot to `sample`.
/// Returns the level sampled from the bus.
fn slot<B: Bus>(io: &mut B, bar: u64, pulse: u32, sample: u32) -> Result<bool, Error> {
    io.write32(bar + reg::MLAN, pulse << 10 | sample << 2);
    for _ in 0..POLLS {
        let v = io.read32(bar + reg::MLAN);
        if v & DONE != 0 {
            return Ok(v & RD_DATA != 0);
        }
        io.stall_us(10);
    }
    Err(Error::Timeout)
}

fn reset<B: Bus>(io: &mut B, bar: u64) -> Result<(), Error> {
    let level = slot(io, bar, 520, 65)?;
    stall(io, 500);
    // a part answers by holding the line low
    if level {
        Err(Error::NoPart)
    } else {
        Ok(())
    }
}

/// Writes a 1 or a 0, or with `true` reads a bit: a read slot is a write-1 slot.
fn bit<B: Bus>(io: &mut B, bar: u64, v: bool) -> Result<bool, Error> {
    let level = if v { slot(io, bar, 6, 13)? } else { slot(io, bar, 80, 30)? };
    if v {
        stall(io, 100);
    }
    Ok(level)
}

fn write_byte<B: Bus>(io: &mut B, bar: u64, b: u8) -> Result<(), Error> {
    for i in 0..8 {
        bit(io, bar, b >> i & 1 != 0)?;
    }
    Ok(())
}

fn read_byte<B: Bus>(io: &mut B, bar: u64) -> Result<u8, Error> {
    let mut b = 0;
    for i in 0..8 {
        b |= (bit(io, bar, true)? as u8) << i;
    }
    Ok(b)
}

/// The station address from the part's first page. `bar` is the register block's offset in `io`.
/// A bus with more than one part is not handled: Skip ROM would make them answer together.
pub fn read_station_address<B: Bus>(io: &mut B, bar: u64) -> Result<Mac, Error> {
    io.write32(bar + reg::GPCR_S, GPCR_MLAN_EN);
    reset(io, bar)?;
    let cmd = [READ_MEMORY_CRC, 0, 0];
    write_byte(io, bar, SKIP_ROM)?;
    for b in cmd {
        write_byte(io, bar, b)?;
    }
    if read_byte(io, bar)? != crc8(&cmd) {
        return Err(Error::Crc);
    }
    let mut page = [0u8; PAGE];
    for b in page.iter_mut() {
        *b = read_byte(io, bar)?;
    }
    if read_byte(io, bar)? != crc8(&page) {
        return Err(Error::Crc);
    }
    station_address(&page)
}

/// Checks a page and takes the address out of it: byte 0 is the marker, bytes 11 and 12 an
/// inverted CRC-16 of bytes 0 to 10 (so the CRC-16 over all 13 is the fixed residue), and bytes 10
/// down to 5 are the octets in order. Only Linux checks the CRC-16; OpenBSD reads the same bytes.
pub fn station_address(page: &[u8; PAGE]) -> Result<Mac, Error> {
    if page[0] != MARKER || crc16(0, &page[..EMBEDDED]) != CRC16_RESIDUE {
        return Err(Error::NotAddressPage);
    }
    let mut mac = [0u8; 6];
    for (i, m) in mac.iter_mut().enumerate() {
        *m = page[10 - i];
    }
    Ok(mac)
}
