//! Sends a GL command stream (`token`) to the board's command window: 32-bit stores, the FIFO level polled before each burst, every wait
//! bounded. A word is counted as one FIFO entry, which is the cautious reading: how many entries a 32-bit store takes is not measured.
use cmd_core::{Accounting, Error, Stall};
use mmio::Io;

use crate::fifo::Fifo;
use crate::token::{check, frame_len};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamError {
    /// The stream ends inside the command that starts at this word; nothing was stored.
    Truncated(usize),
    /// The board refused or stopped taking words. After a timeout the accounting holds the command left open.
    Board(Error),
}

impl Fifo {
    /// Sends whole commands' words to the GL port in bursts of at most the FIFO's room. A stream that ends inside a command is refused
    /// before the first store; a command may span bursts (an inline table block is longer than the FIFO), and `acct` counts what a cut
    /// leaves owed exactly as for a packet.
    pub fn send_stream<B: Io + Stall>(&self, b: &mut B, acct: &mut Accounting, words: &[u32]) -> Result<(), StreamError> {
        check(words).map_err(|t| StreamError::Truncated(t.at))?;
        if acct.is_dead() {
            return Err(StreamError::Board(Error::Dead));
        }
        if acct.is_open() {
            return Err(StreamError::Board(Error::Open));
        }
        let port = self.base + self.layout().gl_port as u64;
        let mut left = 0usize;
        let mut at = 0;
        while at < words.len() {
            let room = (self.poll(b, acct).map_err(StreamError::Board)? as usize).min(self.burst.max(1) as usize).min(words.len() - at);
            for &w in &words[at..at + room] {
                if left == 0 {
                    left = frame_len(w);
                    acct.first = w;
                }
                self.lane.write32(b, port, w);
                // counted after the store, so a cut before it leaves the accounting exact
                left -= 1;
                acct.sent += 1;
                acct.owed = left as u32;
                acct.burst_open = 1;
            }
            at += room;
            b.sync();
            acct.burst_open = 0;
        }
        Ok(())
    }

    /// Stores the first words of one command and stops, leaving the rest owed: what a bug check finds in a stream, for a test that needs
    /// the board left that way. Refused when `words` holds the whole command.
    pub fn send_cut<B: Io + Stall>(&self, b: &mut B, acct: &mut Accounting, words: &[u32]) -> Result<(), StreamError> {
        let Some(&first) = words.first() else { return Err(StreamError::Truncated(0)) };
        if frame_len(first) <= words.len() {
            return Err(StreamError::Board(Error::BadCommand(0)));
        }
        if acct.is_dead() {
            return Err(StreamError::Board(Error::Dead));
        }
        if acct.is_open() {
            return Err(StreamError::Board(Error::Open));
        }
        let port = self.base + self.layout().gl_port as u64;
        self.poll(b, acct).map_err(StreamError::Board)?;
        acct.first = first;
        for (i, &w) in words.iter().enumerate() {
            self.lane.write32(b, port, w);
            acct.sent += 1;
            acct.owed = (frame_len(first) - 1 - i) as u32;
            acct.burst_open = 1;
        }
        b.sync();
        acct.burst_open = 0;
        Ok(())
    }
}
