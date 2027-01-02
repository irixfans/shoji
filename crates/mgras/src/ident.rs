//! The board's identity word and the probe that picks the byte-lane rule from it.
use mgras_defs::mgras::{hq_revision, HQ_ID_MANUFACTURER_EXPECTED, HQ_ID_PART_EXPECTED};
use mmio::{Io, Lane};

use crate::layout::Host;

/// The identity word's offset in the board's window.
pub const ID_OFFSET: u64 = 0;

/// The word at +0 as software reads it. On an XIO board: revision in 31:28, part in 27:12, manufacturer in 11:1. On a GIO board it
/// is the GIO product identification word, which carries none of those fields (they read 0 here); only `raw` says what it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub host: Host,
    pub raw: u32,
    pub hq_revision: u32,
    pub part: u32,
    pub manufacturer: u32,
}

impl Identity {
    pub const fn decode(raw: u32) -> Identity {
        Identity::decode_on(Host::Xio, raw)
    }

    pub const fn decode_on(host: Host, raw: u32) -> Identity {
        match host {
            Host::Xio => Identity { host, raw, hq_revision: hq_revision::hq_revision::get(raw), part: (raw >> 12) & 0xffff, manufacturer: (raw >> 1) & 0x7ff },
            Host::Gio => Identity { host, raw, hq_revision: 0, part: 0, manufacturer: 0 },
        }
    }

    /// The pair the diagnostic and the public driver accept (software expectation); on a GIO board the product word the IRIX kernel's
    /// and PROM's probe test (gr4 `indigo2-second-board.md`, established as the probe).
    pub const fn is_impact(&self) -> bool {
        match self.host {
            Host::Xio => self.part == HQ_ID_PART_EXPECTED && self.manufacturer == HQ_ID_MANUFACTURER_EXPECTED,
            Host::Gio => self.raw & 0x7f == GIO_PRODUCT && self.raw & GIO_64BIT != 0 && self.raw & GIO_ROM == 0 && self.raw >> 18 == 1,
        }
    }
}

/// The GIO product code bits 6:0 must read, the 64-bit-interface bit that must be set and the ROM bit that must be clear.
const GIO_PRODUCT: u32 = 0x10;
const GIO_64BIT: u32 = 1 << 16;
const GIO_ROM: u32 = 1 << 17;

pub fn read_identity<B: Io>(b: &mut B, lane: Lane, base: u64) -> Identity {
    read_identity_on(b, Host::Xio, lane, base)
}

pub fn read_identity_on<B: Io>(b: &mut B, host: Host, lane: Lane, base: u64) -> Identity {
    let id = Identity::decode_on(host, lane.read32(b, base + ID_OFFSET));
    // which half of the doubleword a GIO board puts its product word on is unknown, so either will do
    if host == Host::Gio && !id.is_impact() {
        return Identity::decode_on(host, lane.read32(b, base + ID_OFFSET + 4));
    }
    id
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeError {
    /// No candidate rule makes the word read as an IMPACT identity.
    NoMatch,
    /// More than one rule does, so the read cannot tell them apart.
    Ambiguous,
}

/// The rules in the order they are tried.
const CANDIDATES: [Lane; 3] = [Lane::Through, Lane::Reversed, Lane::Xor4];

/// Finds the lane rule under which the identity word reads as an IMPACT board's. Reads only. A 64-bit store's lanes
/// cannot be probed by reading, so the rule found here is assumed to hold for the packet port (approximation).
pub fn probe_lane<B: Io>(b: &mut B, base: u64) -> Result<(Lane, Identity), ProbeError> {
    probe_lane_on(b, Host::Xio, base)
}

pub fn probe_lane_on<B: Io>(b: &mut B, host: Host, base: u64) -> Result<(Lane, Identity), ProbeError> {
    let mut found = None;
    // the product word cannot tell a GIO board's rules apart: `gio::probe_lane` does, once the board may be written
    let candidates: &[Lane] = if host == Host::Gio { &[Lane::Through] } else { &CANDIDATES };
    for &lane in candidates {
        let id = read_identity_on(b, host, lane, base);
        if id.is_impact() {
            if found.is_some() {
                return Err(ProbeError::Ambiguous);
            }
            found = Some((lane, id));
        }
    }
    found.ok_or(ProbeError::NoMatch)
}
