/// The open command, in a layout the STOP block embeds and the HAL reads after a bug check.
/// Updated right after each store returns, so it is exact at every point the writer touches the bus.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accounting {
    /// Words stored since start-up.
    pub sent: u64,
    /// First word of the latest command started (zero before any).
    pub first: u32,
    /// Words of that command not yet stored; non-zero means a command is open.
    pub owed: u32,
    /// Non-zero while a burst is in progress.
    pub burst_open: u32,
    /// Non-zero once a poll ran out; the writer then refuses every call.
    pub dead: u32,
}

impl Accounting {
    pub const fn new() -> Self {
        Accounting { sent: 0, first: 0, owed: 0, burst_open: 0, dead: 0 }
    }

    pub const fn is_open(&self) -> bool {
        self.owed != 0
    }

    pub const fn is_dead(&self) -> bool {
        self.dead != 0
    }
}
