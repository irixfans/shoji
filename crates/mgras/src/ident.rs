//! The board's identity word and the probe that picks the byte-lane rule from it.
use mgras_defs::mgras::{hq_revision, HQ_ID_MANUFACTURER_EXPECTED, HQ_ID_PART_EXPECTED};
use mmio::{Io, Lane};

/// The identity word's offset in the board's window.
pub const ID_OFFSET: u64 = 0;

/// The word at +0 as software reads it: revision in 31:28, part in 27:12, manufacturer in 11:1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub raw: u32,
    pub hq_revision: u32,
    pub part: u32,
    pub manufacturer: u32,
}

impl Identity {
    pub const fn decode(raw: u32) -> Identity {
        Identity { raw, hq_revision: hq_revision::hq_revision::get(raw), part: (raw >> 12) & 0xffff, manufacturer: (raw >> 1) & 0x7ff }
    }

    /// The pair the diagnostic and the public driver accept (software expectation).
    pub const fn is_impact(&self) -> bool {
        self.part == HQ_ID_PART_EXPECTED && self.manufacturer == HQ_ID_MANUFACTURER_EXPECTED
    }
}

pub fn read_identity<B: Io>(b: &mut B, lane: Lane, base: u64) -> Identity {
    Identity::decode(lane.read32(b, base + ID_OFFSET))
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
    let mut found = None;
    for lane in CANDIDATES {
        let id = read_identity(b, lane, base);
        if id.is_impact() {
            if found.is_some() {
                return Err(ProbeError::Ambiguous);
            }
            found = Some((lane, id));
        }
    }
    found.ok_or(ProbeError::NoMatch)
}
