//! Finding the board: the widget identity word and the strap word, both read-only, and the byte-lane rule that makes the
//! identity read right. The design's other discriminator (the microcode ready word) needs a loaded program, so it is
//! [`microcode_ready`], for the bring-up to call.
use crate::Window;
use mmio::{Io, Lane};
use odsy_defs::board::{strap, BOARD_LEVELS_STRAPS, BOARD_STARTUP_PROBE_POS, BOARD_STARTUP_PROBE_VALUE, BOARD_WIDGET_ID};
use odsy_defs::board::{WIDGET_ID_TYPE_A_FIRST, WIDGET_ID_TYPE_A_LAST, WIDGET_ID_TYPE_B_FIRST, WIDGET_ID_TYPE_B_LAST};
use odsy_defs::board::{WIDGET_ID_TYPE_MASK, WIDGET_ID_TYPE_SHIFT, WIDGET_MFR, WIDGET_PART};

/// The lane rules a little-endian CPU may meet, in the order the probe tries them.
pub const LANES: [Lane; 3] = [Lane::Through, Lane::Xor4, Lane::Reversed];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    /// The identity word's revision nibble, one the shipped driver accepts.
    pub revision: u32,
    /// Board memory in megabytes, from the strap word.
    pub memory_mb: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeError {
    /// The identity word at the widget's id register is not the board's part and manufacturer.
    NotOdyssey(u32),
    /// The part and manufacturer match but the revision nibble is one the shipped driver refuses.
    Revision(u32),
    /// No lane rule reads the identity.
    NoLane,
    /// More than one lane rule reads the identity, so the probe cannot choose.
    AmbiguousLane,
}

/// The identity word's fields: revision nibble 31:28, part 27:12, manufacturer 11:1.
fn decode(id: u32) -> Result<u32, ProbeError> {
    let (part, mfr) = ((id >> 12) & 0xffff, (id >> 1) & 0x7ff);
    if part != WIDGET_PART || mfr != WIDGET_MFR {
        return Err(ProbeError::NotOdyssey(id));
    }
    let rev = (id >> WIDGET_ID_TYPE_SHIFT) & WIDGET_ID_TYPE_MASK;
    let ok = (WIDGET_ID_TYPE_A_FIRST..=WIDGET_ID_TYPE_A_LAST).contains(&rev) || (WIDGET_ID_TYPE_B_FIRST..=WIDGET_ID_TYPE_B_LAST).contains(&rev);
    if ok {
        Ok(rev)
    } else {
        Err(ProbeError::Revision(rev))
    }
}

/// Reads the identity and the strap word through `win`'s lane rule.
pub fn probe<B: Io>(b: &mut B, win: &Window) -> Result<Board, ProbeError> {
    let revision = decode(win.rd(b, BOARD_WIDGET_ID))?;
    let memory_mb = match strap::sdram_size::get(win.rd(b, BOARD_LEVELS_STRAPS)) {
        strap::sdram_size::MB64 => 64,
        strap::sdram_size::MB128 => 128,
        // 0 and the alternate 3 both mean the smallest board
        _ => 32,
    };
    Ok(Board { revision, memory_mb })
}

/// The one lane rule under which the identity word reads as the board's. Reads only the identity register under each
/// rule; a rule that reads a different register or swapped bytes fails the part and manufacturer test.
pub fn probe_lane<B: Io>(b: &mut B, base: u64) -> Result<Lane, ProbeError> {
    let mut found = None;
    for lane in LANES {
        let id = Window { base, lane }.rd(b, BOARD_WIDGET_ID);
        if decode(id).is_ok() {
            if found.is_some() {
                return Err(ProbeError::AmbiguousLane);
            }
            found = Some(lane);
        }
    }
    found.ok_or(ProbeError::NoLane)
}

/// Whether the board's start-up probe word reads as a loaded microcode leaves it. A wrong lane rule breaks the load
/// that sets it (inferred), so the bring-up checks it after its first load and tries the other rule on failure.
pub fn microcode_ready<B: Io>(b: &mut B, win: &Window) -> bool {
    win.rd(b, BOARD_STARTUP_PROBE_POS) == BOARD_STARTUP_PROBE_VALUE
}
