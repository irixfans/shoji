//! What a firmware run left on the board, read and never written: the driver decides from this what it must set up.
use crate::ident::{read_identity_on, Identity};
use crate::layout::Host;
use mmio::{Io, Lane};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardState {
    pub identity: Identity,
    /// The command FIFO level, the low bits of its status word.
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
        self.is_impact() && self.fifo_level == 0 && self.status & self.identity.host.layout().status_idle != 0
    }
}

/// Three reads: the identity word, the FIFO level and the host status. Does not assume a PROM ran and writes nothing.
pub fn check_state<B: Io>(b: &mut B, lane: Lane, base: u64) -> BoardState {
    check_state_on(b, Host::Xio, lane, base)
}

pub fn check_state_on<B: Io>(b: &mut B, host: Host, lane: Lane, base: u64) -> BoardState {
    let l = host.layout();
    let identity = read_identity_on(b, host, lane, base);
    let fifo_level = lane.read32(b, base + l.fifo_status as u64) & l.fifo_level_mask;
    let status = lane.read32(b, base + l.status as u64);
    BoardState { identity, fifo_level, status }
}
