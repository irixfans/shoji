//! The byte-order rule of the pipe, chosen once at attach and used for every word of the host
//! window and the command page.
use cmd_core::LaneRule;
use mmio::{Io, Lane};

/// What the lane probe found: how a little-endian CPU's word reaches the widget and the value of
/// the widget's `SYS_END` bit that went with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lanes {
    pub lane: Lane,
    pub sys_end: bool,
}

impl Lanes {
    /// IRIX's setting with no byte reordering: the model's rule and a big-endian CPU's.
    pub const STRAIGHT: Lanes = Lanes { lane: Lane::Through, sys_end: true };

    pub fn rd<B: Io>(&self, b: &mut B, pa: u64) -> u32 {
        self.lane.read32(b, pa)
    }

    pub fn wr<B: Io>(&self, b: &mut B, pa: u64, v: u32) {
        self.lane.write32(b, pa, v)
    }

    pub const fn rule(&self) -> Rule {
        Rule(self.lane)
    }
}

/// `Lane` as the writer's store rule; the type is local because both traits are foreign to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule(pub Lane);

impl LaneRule for Rule {
    #[inline]
    fn store32<B: Io>(&self, b: &mut B, pa: u64, v: u32) {
        self.0.write32(b, pa, v)
    }
}
