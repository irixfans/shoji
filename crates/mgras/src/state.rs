//! What a firmware run left on the board, read and never written: the driver decides from this what it must set up.
use crate::ident::{read_identity, Identity};
use mgras_defs::mgras::{HQ_FIFO_STATUS_OFFSET, HQ_GL_STATUS_OFFSET, HQ_GL_STATUS_PIPE_IDLE};
use mmio::{Io, Lane};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardState {
    pub identity: Identity,
    /// The command FIFO level, the low byte of its status word.
    pub fifo_level: u32,
    /// The host status word.
    pub status: u32,
}

impl BoardState {
    pub const fn is_impact(&self) -> bool {
        self.identity.is_impact()
    }

    /// An IMPACT board with an empty FIFO and the idle bit set: nothing is in flight and a driver may start.
    pub const fn quiescent(&self) -> bool {
        self.is_impact() && self.fifo_level == 0 && self.status & HQ_GL_STATUS_PIPE_IDLE != 0
    }
}

/// Three reads: the identity word, the FIFO level and the host status. Does not assume a PROM ran and writes nothing.
pub fn check_state<B: Io>(b: &mut B, lane: Lane, base: u64) -> BoardState {
    let identity = read_identity(b, lane, base);
    let fifo_level = lane.read32(b, base + HQ_FIFO_STATUS_OFFSET as u64) & 0xff;
    let status = lane.read32(b, base + HQ_GL_STATUS_OFFSET as u64);
    BoardState { identity, fifo_level, status }
}
