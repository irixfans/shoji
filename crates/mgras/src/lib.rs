//! The IMPACT (MGRAS) board's chip crate. Registers come from `mgras-defs`; the board is reached through
//! `mmio::Io`, so everything here runs on the recording double. Only [`start_desktop`] writes the board's
//! set-up, and it sets no video timing; [`check_state`] only reads.
//!
//! The packets are numeric register writes (software expectation, the public driver's and gr4's reading of it);
//! the GL command stream is `token` and `stream`. The byte lane of a 64-bit packet store
//! is assumed to follow the lane the identity probe found, which a read cannot confirm (approximation).
#![no_std]

#[cfg(test)]
extern crate std;

pub mod display;
pub mod download;
mod fifo;
pub mod gdi;
pub mod gio;
#[path = "gio_raster.rs"]
mod raster;
pub mod head;
mod ident;
mod layout;
pub mod loader;
mod packet;
mod start;
mod state;
mod takeback;
pub mod stream;
pub mod token;
pub mod ucode;
mod variant;
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub mod kx;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod token_tests;
#[cfg(test)]
mod ucode_tests;

pub use cmd_core::Stall;
pub use fifo::{Fifo, LevelFlow, NotIdle, BURST, FLOW_HIGH, WAIT};
pub use ident::{probe_lane, probe_lane_on, read_identity, read_identity_on, Identity, ProbeError, ID_OFFSET};
pub use layout::{Host, Layout};
pub use packet::{
    fill, glyph, glyph_state, packed, packet, selector, Block, Op, Seq, ALIAS_BLOCK, EXECUTE, FILL_MODE_GLYPH_OPAQUE, FILL_MODE_SOLID,
    FRAMING, GLYPH_MAX_H, GLYPH_MAX_W, GLYPH_SEQ, PP1_FILL_COPY, PP1_FILL_XOR,
};
pub use start::{start_desktop, StartError, CONTEXT_WORDS, FIFO_THRESHOLDS, MAIN_MODE_RGB, RASTER_STATE, VC3_CURSOR_OFF, VC3_DISPLAY_ON, VC3_INDEX_DATA_OFFSET};
pub use state::{check_state, check_state_on, BoardState};
pub use takeback::{take_back, TakeBack};
pub use stream::StreamError;
pub use variant::{read_variant, Variant, VariantError};
