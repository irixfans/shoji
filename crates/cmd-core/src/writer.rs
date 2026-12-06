use crate::{Accounting, LaneRule, Stall, Wait};
use mmio::Io;

/// The board's flow status: how many words it will take right now.
pub trait Flow {
    fn free<B: Io>(&mut self, b: &mut B) -> u32;
}

/// The head's framing: the wire length of a command from its first word, 0 if that word starts none.
pub trait Framer {
    fn len(&self, first: u32) -> u32;
}

/// When the writer orders its stores before the board sees the next poll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncPolicy {
    PerWord,
    PerBurst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A flow poll ran out; the board is marked dead.
    Timeout,
    /// An earlier call timed out; nothing touches the board.
    Dead,
    /// A command is still open from an earlier call.
    Open,
    /// The framer found no command at this word index of the run.
    BadCommand(usize),
    /// The command at this word index runs past the end of the run.
    Truncated(usize),
    /// The command at this word index is longer than the burst limit.
    TooLong(usize),
}

/// Polls the flow status, then bursts whole commands in at most that many words. Every poll is bounded;
/// a timeout marks the board dead in the accounting, which the caller owns so a STOP block can embed it.
pub struct Writer<F, R, L> {
    pub flow: F,
    pub framer: R,
    pub lane: L,
    /// Address every word is stored to.
    pub port: u64,
    /// Most words in one burst; at least the longest command.
    pub burst_limit: u32,
    pub wait: Wait,
    /// How long a poll that outlasts `wait` keeps going, in microseconds; zero leaves `wait` the whole bound.
    pub bound_us: u64,
    pub sync: SyncPolicy,
}

impl<F: Flow, R: Framer, L: LaneRule> Writer<F, R, L> {
    /// Sends a closed run of commands. The run is checked whole before any store, so a bad run
    /// touches nothing. Never splits a command across bursts.
    pub fn send<B: Io + Stall>(&mut self, b: &mut B, acct: &mut Accounting, words: &[u32]) -> Result<(), Error> {
        self.ready(acct)?;
        if acct.is_open() {
            return Err(Error::Open);
        }
        let limit = self.burst_limit as usize;
        let mut at = 0;
        while at < words.len() {
            let n = self.framer.len(words[at]) as usize;
            if n == 0 {
                return Err(Error::BadCommand(at));
            }
            if n > limit {
                return Err(Error::TooLong(at));
            }
            if n > words.len() - at {
                return Err(Error::Truncated(at));
            }
            at += n;
        }

        at = 0;
        while at < words.len() {
            let room = self.poll(b, acct, self.framer.len(words[at]))?;
            let mut room = room as usize;
            while at < words.len() {
                let n = self.framer.len(words[at]) as usize;
                if n > room {
                    break;
                }
                room -= n;
                for (i, &w) in words[at..at + n].iter().enumerate() {
                    self.store(b, acct, w, i == 0, (n - 1 - i) as u32);
                }
                at += n;
            }
            self.end_burst(b, acct);
        }
        Ok(())
    }

    /// Writes the words an open command still owes as zeros, no more, so a cut command ends on its wire length, and closes a burst a cut left open.
    pub fn pad<B: Io + Stall>(&mut self, b: &mut B, acct: &mut Accounting) -> Result<(), Error> {
        self.ready(acct)?;
        while acct.owed != 0 {
            let room = self.poll(b, acct, 1)?.min(acct.owed);
            for _ in 0..room {
                self.store(b, acct, 0, false, acct.owed - 1);
            }
            self.end_burst(b, acct);
        }
        if acct.burst_open != 0 {
            self.end_burst(b, acct);
        }
        Ok(())
    }

    /// Stores the first `words.len()` words of one command and stops, leaving the rest owed: what a bug check finds when
    /// it stops a writer mid-command, for tests that need a board left that way.
    pub fn send_cut<B: Io + Stall>(&mut self, b: &mut B, acct: &mut Accounting, words: &[u32]) -> Result<(), Error> {
        self.ready(acct)?;
        if acct.is_open() {
            return Err(Error::Open);
        }
        let Some(&first) = words.first() else { return Err(Error::Truncated(0)) };
        let n = self.framer.len(first) as usize;
        if n <= words.len() {
            return Err(Error::BadCommand(0));
        }
        self.poll(b, acct, words.len() as u32)?;
        for (i, &w) in words.iter().enumerate() {
            self.store(b, acct, w, i == 0, (n - 1 - i) as u32);
        }
        self.end_burst(b, acct);
        Ok(())
    }

    fn ready(&self, acct: &Accounting) -> Result<(), Error> {
        if acct.is_dead() {
            return Err(Error::Dead);
        }
        Ok(())
    }

    /// Waits until the board takes `need` words; returns how many it takes, capped at the burst limit.
    pub fn poll<B: Io + Stall>(&mut self, b: &mut B, acct: &mut Accounting, need: u32) -> Result<u32, Error> {
        let flow = &mut self.flow;
        match self.wait.run_for(b, self.bound_us, |b| Some(flow.free(b)).filter(|&f| f >= need)) {
            Ok(f) => Ok(f.min(self.burst_limit)),
            Err(_) => {
                acct.dead = 1;
                Err(Error::Timeout)
            }
        }
    }

    // The count follows the store, so a cut before it leaves the accounting exact.
    fn store<B: Io>(&mut self, b: &mut B, acct: &mut Accounting, w: u32, starts: bool, owed: u32) {
        self.lane.store32(b, self.port, w);
        acct.sent += 1;
        if starts {
            acct.first = w;
        }
        acct.owed = owed;
        acct.burst_open = 1;
        if self.sync == SyncPolicy::PerWord {
            b.sync();
        }
    }

    fn end_burst<B: Io>(&mut self, b: &mut B, acct: &mut Accounting) {
        if self.sync == SyncPolicy::PerBurst {
            b.sync();
        }
        acct.burst_open = 0;
    }
}
