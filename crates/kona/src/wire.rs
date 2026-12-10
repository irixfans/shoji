//! Wire lengths of the X commands and the finish rule for a cut one, as data, plus the writer's
//! flow status and framing over them.
use crate::lanes::Lanes;
use crate::xg::hip;
use cmd_core::{Flow, Framer};
use kona_defs::hip::host_gfifo_level;
use kona_defs::token as t;
use mmio::Io;

/// The word a cut command is finished with; one more than it owes is token 0 and loses the ARM.
pub const PAD_WORD: u32 = 0;
/// The FIFO's working size in words (inferred from the level mask, not demonstrated).
pub const FIFO_WORDS: u32 = 1024;

/// One command's wire length. The token comes from kona-defs's descriptive names, which are not
/// the header names this table is written in; that map is part of request K14 and unconfirmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireLen {
    pub name: &'static str,
    pub token: u32,
    /// Payload words after the token, as the X module sends them. For a pixel write, those before its pixels.
    pub words: u32,
    /// Pixel words follow the fixed part and are counted by the caller.
    pub pixels: bool,
}

const fn w(name: &'static str, token: u32, words: u32) -> WireLen {
    WireLen { name, token, words, pixels: false }
}

pub const PIX_WRITE: u32 = t::WINDOW_SYSTEM_PIXEL_WRITE;

pub const WIRE: [WireLen; 13] = [
    w("X_LOADGC", t::WINDOW_SYSTEM_GRAPHICS_CONTEXT_LOAD, 13),
    w("X_LOADPOS", t::WINDOW_SYSTEM_DRAWABLE_ORIGIN_SIZE_LOAD, 4),
    w("X_LOADCLIP", t::WINDOW_SYSTEM_CLIP_LOAD, 5),
    w("X_LOADSCISSOR", t::WINDOW_SYSTEM_SCISSOR_LOAD, 4),
    w("X_BOX", t::FILL_BOXES, 2),
    w("X_BOX6", t::FILL_BOXES_155, 12),
    w("X_RECT", t::FILL_RECTANGLES, 2),
    w("X_PIX_SETUP", t::WINDOW_SYSTEM_PIXEL_PATH_SET_UP, 7),
    w("X_PIX_COPY", t::WINDOW_SYSTEM_PIXEL_COPY, 4),
    w("X_PIX_READ", t::WINDOW_SYSTEM_PIXEL_READ, 2),
    w("X_PIX_FINISH", t::WINDOW_SYSTEM_PIXEL_PATH_FINISH, 1),
    WireLen { name: "X_PIX_WRITE", token: PIX_WRITE, words: 2, pixels: true },
    w("DISPMODE", t::SET_PER_DISPLAY_ID_MODE_BYTE, 3),
];

/// Words a command still owes after `sent` of its words (the token counts) are out, or `None` for a token the table
/// does not hold. `pixels` is the pixel-word count of a pixel write and ignored otherwise.
pub fn owed(token: u32, sent: u32, pixels: u32) -> Option<u32> {
    let e = WIRE.iter().find(|e| e.token == token)?;
    let total = 1 + e.words + if e.pixels { pixels } else { 0 };
    Some(total.saturating_sub(sent))
}

/// Whether a command that began with `token` can owe `owed` words: it is in the table and the count is within its length,
/// which a pixel write's has no fixed bound. A zero count always fits.
pub fn owed_fits(token: u32, owed: u32) -> bool {
    owed == 0 || WIRE.iter().find(|e| e.token == token).is_some_and(|e| e.pixels || owed <= e.words)
}

/// Frames commands by the table, then the GL tokens' ([`crate::glwire`]). A pixel write's length depends on its payload, so the caller sets
/// `pixels` before sending one.
#[derive(Clone, Copy, Debug, Default)]
pub struct XFramer {
    pub pixels: u32,
}

impl Framer for XFramer {
    fn len(&self, first: u32) -> u32 {
        match WIRE.iter().find(|e| e.token == first) {
            Some(e) if e.pixels => 1 + e.words + self.pixels,
            Some(e) => 1 + e.words,
            // an ICD's GL commands go through the same writer
            None => crate::glwire::command_len(first).unwrap_or(0) as u32,
        }
    }
}

/// Flow status: the FIFO's room, from the held-word count in `HH_GFIFO_LEVEL`.
#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub base: u64,
    pub lanes: Lanes,
}

impl Flow for Level {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        let v = self.lanes.rd(b, self.base + hip(host_gfifo_level::OFFSET));
        FIFO_WORDS.saturating_sub(host_gfifo_level::level::get(v))
    }
}
