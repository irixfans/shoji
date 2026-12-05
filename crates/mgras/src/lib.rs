//! The IMPACT (MGRAS) board's chip crate. Registers come from `mgras-defs`; the board is reached through
//! `mmio::Io`, so everything here runs on the recording double. Only [`start_desktop`] writes the board's
//! set-up, and it sets no video timing; [`check_state`] only reads.
//!
//! The packets are numeric register writes (software expectation, the public driver's and gr4's reading of it);
//! the GL command tokens are not defined in gr4 yet and are not encoded. The byte lane of a 64-bit packet store
//! is assumed to follow the lane the identity probe found, which a read cannot confirm (approximation).
#![no_std]

#[cfg(test)]
extern crate std;

pub mod display;
mod fifo;
pub mod gdi;
pub mod head;
mod ident;
mod packet;
mod start;
mod state;
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub mod kx;

#[cfg(test)]
mod tests;

pub use cmd_core::Stall;
pub use fifo::{Fifo, LevelFlow, NotIdle, BURST, FLOW_HIGH, WAIT};
pub use ident::{probe_lane, read_identity, Identity, ProbeError, ID_OFFSET};
pub use packet::{
    fill, glyph, glyph_state, packed, packet, selector, Block, Op, Seq, ALIAS_BLOCK, EXECUTE, FILL_MODE_GLYPH_OPAQUE, FILL_MODE_SOLID,
    FRAMING, GLYPH_MAX_H, GLYPH_MAX_W, GLYPH_SEQ, PP1_FILL_COPY, PP1_FILL_XOR,
};
pub use start::{start_desktop, CONTEXT_WORDS, FIFO_THRESHOLDS, MAIN_MODE_RGB, RASTER_STATE, VC3_CURSOR_OFF, VC3_DISPLAY_ON, VC3_INDEX_DATA_OFFSET};
pub use state::{check_state, BoardState};
