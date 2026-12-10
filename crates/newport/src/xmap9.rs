//! XMAP9 pixel-format chips (XMAP9 specification 3.1). Two sit on the display
//! bus, one per pixel column parity, and take the same writes.

use mmio::Block;
use crate::rex3::{dcb, reg, Lanes, Rex3, Timeout};

pub mod crs {
    pub const CONFIG: u32 = 0;
    pub const FIFO_AVAIL: u32 = 2;
    pub const CURSOR_CMAP_MSB: u32 = 3;
    pub const MODE_TABLE: u32 = 5;
    pub const MODE_ADDR: u32 = 7;
}

/// Configuration register bit 2: set on an 8-bit system, clear on a 24-bit one. The firmware writes it to match the depth it found.
pub const CONFIG_8BIT_SYSTEM: u8 = 1 << 2;

/// What IRIX writes to the cursor colour-map MSB: with the 2-bit cursor code it addresses colour-map entries 0x1CE0 to 0x1CE3.
pub const CURSOR_CMAP_MSB: u8 = 0xe7;

/// Mode-register entries; the display ID from the VC2 picks one.
pub const ENTRIES: u32 = 32;

/// One entry: colour index, 8 bits per pixel, colour map base 0, gamma bypassed
/// so the palette reaches the DAC unchanged.
pub const MODE_CI8: u32 = 0x404;

/// 24-bit RGB through colour-map ramp 2, gamma bypassed: pixel size 3 (bits 11:10), pixel mode 3 (bits 9:8), the same
/// value NetBSD writes. Valid only on a 24-bit system (XMAP9 specification table 3d).
pub const MODE_RGB24: u32 = 0xf04;

/// Mode writes cross from the GIO clock to the pixel clock without an
/// acknowledge, so the strobe is stretched for the slowest pixel clock.
const WRITE_TIMING: u32 = dcb::cycles(12, 12, 0);
const READ_TIMING: u32 = dcb::cycles(2, 1, 3);

/// Polls for a free mode-table FIFO slot: entries only drain in blanking.
const FIFO_POLLS: u32 = 400_000;

pub fn write_reg<B: Block>(r: &mut Rex3<B>, slave: u32, crs: u32, v: u8) {
    r.dcb_write(dcb::mode(slave, crs, WRITE_TIMING | dcb::W1), (v as u32) << 24);
}

pub fn read_reg<B: Block>(r: &mut Rex3<B>, slave: u32, crs: u32) -> u8 {
    (r.dcb_read(dcb::mode(slave, crs, READ_TIMING | dcb::W1)) >> 24) as u8
}

/// The configuration register of the first chip, as the firmware left it.
pub fn read_config<B: Block>(r: &mut Rex3<B>) -> u8 {
    read_reg(r, dcb::XMAP0, crs::CONFIG)
}

/// Wait until both chips have a free FIFO slot (0 means full).
fn wait_fifo<B: Block>(r: &mut Rex3<B>) -> Result<(), Timeout> {
    r.wait_backend_idle()?;
    for chip in [dcb::XMAP0, dcb::XMAP1] {
        let mut polls = 0;
        while read_reg(r, chip, crs::FIFO_AVAIL) & 7 == 0 {
            polls += 1;
            if polls == FIFO_POLLS {
                return Err(Timeout);
            }
        }
    }
    Ok(())
}

/// The entry number rides in the top byte of one four-byte write.
pub fn write_mode<B: Block>(r: &mut Rex3<B>, entry: u32, mode: u32) -> Result<(), Timeout> {
    wait_fifo(r)?;
    r.dcb_write(dcb::mode(dcb::XMAP_ALL, crs::MODE_TABLE, WRITE_TIMING | dcb::W4), entry << 24 | (mode & 0xff_ffff));
    Ok(())
}

/// Which lanes REX3 takes a one-byte display-bus write from: a word with the byte in bits 7:0 (numeric) or in
/// bits 31:24 (the big-endian drivers' form), tried against the cursor colour-map MSB, an 8-bit register nothing
/// else changes. Only one form may stick: neither or both settle nothing, and `None` says so. Leaves the register 0.
pub fn probe_lanes<B: Block>(r: &mut Rex3<B>) -> Result<Option<Lanes>, Timeout> {
    const PATTERN: u32 = 0x5a;
    let write = dcb::mode(dcb::XMAP0, crs::CURSOR_CMAP_MSB, WRITE_TIMING | dcb::W1);
    let read = dcb::mode(dcb::XMAP0, crs::CURSOR_CMAP_MSB, READ_TIMING | dcb::W1);
    let stick = |r: &mut Rex3<B>, word: u32| -> Result<u32, Timeout> {
        for v in [0, word] {
            r.wait_backend_idle()?;
            r.set(reg::DCBMODE, write);
            r.set(reg::DCBDATA0, v);
        }
        r.wait_backend_idle()?;
        r.set(reg::DCBMODE, read);
        Ok(r.get(reg::DCBDATA0))
    };
    let low = stick(r, PATTERN)?;
    let high = stick(r, PATTERN << 24)?;
    r.wait_backend_idle()?;
    r.set(reg::DCBMODE, write);
    r.set(reg::DCBDATA0, 0);
    let numeric = low & 0xff == PATTERN && high & 0xff == 0;
    let fixed = high >> 24 == PATTERN && low >> 24 == 0;
    Ok(match (numeric, fixed) {
        (true, false) => Some(Lanes::Numeric),
        (false, true) => Some(Lanes::Fixed),
        _ => None,
    })
}
