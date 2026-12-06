use mmio::Io;

/// A stall the host clock or the board's clock counts; the same call in a test and on a board.
pub trait Stall {
    fn stall_us(&mut self, us: u32);

    /// A free-running microsecond clock, for a wait that a poll count cannot bound; `None` when the caller has none.
    fn now_us(&mut self) -> Option<u64> {
        None
    }
}

/// A poll ran out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeout;

/// A poll bound: at most `polls` reads, `stall_us` apart, so a wait takes at most
/// `polls` reads plus `polls - 1` stalls. Zero polls times out without reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait {
    pub polls: u32,
    pub stall_us: u32,
}

impl Wait {
    /// Runs `read` until it returns `Some`, or gives up after `polls` reads.
    pub fn run<B: Stall, T>(&self, b: &mut B, mut read: impl FnMut(&mut B) -> Option<T>) -> Result<T, Timeout> {
        for i in 0..self.polls {
            if i != 0 {
                b.stall_us(self.stall_us);
            }
            if let Some(v) = read(b) {
                return Ok(v);
            }
        }
        Err(Timeout)
    }

    /// [`Wait::run`], then keeps polling `stall_us` apart until `bound_us` have passed since the first poll ran out, then polls once more.
    /// Time is the caller's clock, or the stalls' own length when it has none.
    pub fn run_for<B: Stall, T>(&self, b: &mut B, bound_us: u64, mut read: impl FnMut(&mut B) -> Option<T>) -> Result<T, Timeout> {
        let first = self.run(b, &mut read);
        if first.is_ok() || bound_us == 0 {
            return first;
        }
        let start = b.now_us();
        let mut stalled = 0u64;
        loop {
            b.stall_us(self.stall_us);
            if let Some(v) = read(b) {
                return Ok(v);
            }
            stalled += u64::from(self.stall_us.max(1));
            let spent = match (start, b.now_us()) {
                (Some(t0), Some(t)) => t.wrapping_sub(t0),
                _ => stalled,
            };
            if spent >= bound_us {
                // the clock may have jumped past the bound while the board had room
                return read(b).ok_or(Timeout);
            }
        }
    }
}

/// Waits for `read(pa, bytes) & mask == want`; returns the value read.
pub fn wait_reg<B: Io + Stall>(b: &mut B, pa: u64, bytes: u8, mask: u64, want: u64, wait: Wait) -> Result<u64, Timeout> {
    wait.run(b, |b| {
        let v = b.io_read(pa, bytes);
        (v & mask == want).then_some(v)
    })
}
