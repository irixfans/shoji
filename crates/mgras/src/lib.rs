//! The IMPACT (MGRAS) board's chip crate. Registers come from `mgras-defs`; the board is reached through
//! `mmio::Io`, so everything here runs on the recording double. Nothing in it initialises the board: bring-up is
//! the firmware's, and [`check_state`] only reads what it left.
//!
//! The packets are numeric register writes (software expectation, the public driver's and gr4's reading of it);
//! the GL command tokens are not defined in gr4 yet and are not encoded. The byte lane of a 64-bit packet store
//! is assumed to follow the lane the identity probe found, which a read cannot confirm (approximation).
#![no_std]

#[cfg(test)]
extern crate std;

mod fifo;
pub mod gdi;
mod ident;
mod packet;
mod state;

#[cfg(test)]
mod tests;

pub use fifo::{Fifo, LevelFlow, NotIdle, BURST, FLOW_HIGH, WAIT};
pub use ident::{probe_lane, read_identity, Identity, ProbeError, ID_OFFSET};
pub use packet::{
    fill, glyph, glyph_state, packed, packet, selector, Block, Op, Seq, ALIAS_BLOCK, EXECUTE, FILL_MODE_GLYPH_OPAQUE, FILL_MODE_SOLID,
    FRAMING, GLYPH_MAX_H, GLYPH_MAX_W, GLYPH_SEQ, PP1_FILL_COPY, PP1_FILL_XOR,
};
pub use state::{check_state, BoardState};
