//! The command FIFO writer: `cmd-core`'s poll-then-burst writer with VPro's flow status, framing and lane rule. Status0
//! bit 17 ("below low water") gates each burst; the board then holds over 8,000 words of room, so a burst of
//! [`BURST_WORDS`] cannot overrun it.
use crate::Window;
use cmd_core::{Accounting, Error, Flow, Framer, LaneRule, Stall, SyncPolicy, Wait, Writer};
use mmio::{Io, Lane};
use odsy_defs::board::{BOARD_CMD_FIFO_PORT, BOARD_STATUS0};

/// Command FIFO below low water.
pub const STATUS0_LOW_WATER: u32 = 1 << 17;
/// Command FIFO empty.
pub const STATUS0_EMPTY: u32 = 1 << 16;
/// Words in one burst: the first value of the design, a measurement target and not a derived limit.
pub const BURST_WORDS: u32 = 1024;
/// A poll bound of one second at one microsecond a poll, as the public driver's wait is.
pub const WAIT: Wait = Wait { polls: 1_000_000, stall_us: 1 };

/// Reads status0 and offers a whole burst while the low-water bit is set.
pub struct Status {
    win: Window,
}

impl Flow for Status {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        if self.win.rd(b, BOARD_STATUS0) & STATUS0_LOW_WATER != 0 {
            BURST_WORDS
        } else {
            0
        }
    }
}

/// A command is its first word and the operands that word counts: bits 13:10, in both classes, where 15 is 16 (the transform
/// tables' 16-word loads). A zero word starts none.
pub struct Frame;

impl Framer for Frame {
    fn len(&self, first: u32) -> u32 {
        if first == 0 {
            0
        } else {
            match (first >> 10) & 0xf {
                15 => 17,
                n => 1 + n,
            }
        }
    }
}

/// `mmio`'s lane rule as `cmd-core`'s store hook.
#[derive(Clone, Copy, Debug)]
pub struct Store(pub Lane);

impl LaneRule for Store {
    fn store32<B: Io>(&self, b: &mut B, pa: u64, v: u32) {
        self.0.write32(b, pa, v)
    }
}

pub struct Fifo {
    writer: Writer<Status, Frame, Store>,
    pub acct: Accounting,
}

impl Fifo {
    /// The one `sync` per burst form is [`SyncPolicy::PerBurst`]; the shipped drivers sync after every word.
    pub fn new(win: Window, sync: SyncPolicy, wait: Wait) -> Self {
        let writer = Writer {
            flow: Status { win },
            framer: Frame,
            lane: Store(win.lane),
            port: win.base + BOARD_CMD_FIFO_PORT as u64,
            burst_limit: BURST_WORDS,
            wait,
            bound_us: 0,
            sync,
        };
        Fifo { writer, acct: Accounting::new() }
    }

    /// The writer a driver starts with: one `sync` per burst and the one-second poll bound.
    pub fn standard(win: Window) -> Self {
        Fifo::new(win, SyncPolicy::PerBurst, WAIT)
    }

    /// Stores a command's first words and leaves it open, as a bug check would.
    pub fn send_cut<B: Io + Stall>(&mut self, b: &mut B, words: &[u32]) -> Result<(), Error> {
        self.writer.send_cut(b, &mut self.acct, words)
    }

    /// Sends a closed run of whole commands. A run that fails its framing check touches nothing.
    pub fn send<B: Io + Stall>(&mut self, b: &mut B, words: &[u32]) -> Result<(), Error> {
        self.writer.send(b, &mut self.acct, words)
    }
}

/// Words go to the FIFO a burst at a time: commands collect in `buf`, which is sent when the next chunk would not fit.
/// A failure is kept and later chunks are dropped, so the encoders need no error path.
pub struct Stage<'a, B> {
    pub fifo: &'a mut Fifo,
    pub bus: &'a mut B,
    pub buf: &'a mut [u32],
    n: usize,
    err: Option<Error>,
}

impl<'a, B: Io + Stall> Stage<'a, B> {
    pub fn new(fifo: &'a mut Fifo, bus: &'a mut B, buf: &'a mut [u32]) -> Self {
        Stage { fifo, bus, buf, n: 0, err: None }
    }

    fn flush(&mut self) {
        if self.err.is_none() && self.n != 0 {
            self.err = self.fifo.send(self.bus, &self.buf[..self.n]).err();
        }
        self.n = 0;
    }

    /// Sends what is collected and says whether every send worked.
    pub fn finish(mut self) -> Result<(), Error> {
        self.flush();
        self.err.map_or(Ok(()), Err)
    }
}

impl<B: Io + Stall> crate::words::Sink for Stage<'_, B> {
    fn put(&mut self, w: &[u32]) {
        if self.n + w.len() > self.buf.len() {
            self.flush();
        }
        if self.err.is_none() {
            // a chunk longer than the buffer is the encoder's bug, and the length check of `send` would not catch it
            assert!(w.len() <= self.buf.len());
            self.buf[self.n..self.n + w.len()].copy_from_slice(w);
            self.n += w.len();
        }
    }
}
