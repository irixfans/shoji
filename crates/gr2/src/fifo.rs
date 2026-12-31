//! The FIFO writer: waits on the HQ2 status word's count, then bursts whole commands in what fits.
//! It is `cmd-core`'s poll-then-burst with each command's own address, since a token's address is its slot.
use crate::token::{Cmd, DATA_PORT};
use cmd_core::{Accounting, Error, Flow, Stall, Wait};
use gr2_defs::hq2::{self, status};
use mmio::Io;

/// Room left in the FIFO from the status word's count (inferred to read at any time). A set overflow bit
/// is fatal and only a graphics reset clears it, so it reads as no room and the wait times out. The FIFO and the
/// status word are word registers: the byte-lane rule the probe found is for the narrow ports only (request GR2-9
/// asks whether word accesses differ, and the design reads them as the same in both byte orders).
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub base: u64,
    /// Status reads so far.
    pub reads: u32,
}

impl Flow for Space {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        self.reads = self.reads.wrapping_add(1);
        let st = b.read32(self.base + status::OFFSET);
        if status::fifo_overflow::get(st) != 0 {
            return 0;
        }
        hq2::FIFO_DEPTH_LIMIT.saturating_sub(status::fifo_count::get(st))
    }
}

/// Every poll is bounded: the PROM-scale default is the finish-flag wait's 100,000 reads 1 us apart.
pub const WAIT: Wait = Wait { polls: 100_000, stall_us: 1 };

pub struct Fifo {
    pub space: Space,
    pub wait: Wait,
    /// Where a command's operands after the first go: the loaded pair's data port.
    pub port: u64,
    /// Words stored and the open command, for a STOP block to embed; `dead` once a wait ran out.
    pub acct: Accounting,
}

impl Fifo {
    pub const fn new(base: u64) -> Self {
        Fifo { space: Space { base, reads: 0 }, wait: WAIT, port: DATA_PORT, acct: Accounting::new() }
    }

    /// Sends closed commands. Each burst is at most the room the last poll saw, and a command is never split.
    /// A timeout marks the board dead and every later call returns `Dead` without touching it.
    pub fn send<B: Io + Stall>(&mut self, b: &mut B, cmds: &[Cmd]) -> Result<(), Error> {
        if self.acct.is_dead() {
            return Err(Error::Dead);
        }
        if self.acct.is_open() {
            return Err(Error::Open);
        }
        if let Some(i) = cmds.iter().position(|c| c.len() > hq2::FIFO_DEPTH_LIMIT as usize) {
            return Err(Error::TooLong(i));
        }
        let mut at = 0;
        while at < cmds.len() {
            let mut left = self.room(b, cmds[at].len())?;
            while at < cmds.len() && cmds[at].len() <= left {
                left -= cmds[at].len();
                self.store(b, &cmds[at]);
                at += 1;
            }
            b.sync();
            self.acct.burst_open = 0;
        }
        Ok(())
    }

    /// Stores a recorded run of at most the FIFO's depth, every word to `addr`, once there is room for all of it.
    pub fn send_run<B: Io + Stall>(&mut self, b: &mut B, addr: u64, words: &[u32]) -> Result<(), Error> {
        if self.acct.is_dead() {
            return Err(Error::Dead);
        }
        self.room(b, words.len())?;
        for &w in words {
            b.write32(self.space.base + addr, w);
            self.acct.sent += 1;
        }
        b.sync();
        Ok(())
    }

    fn room<B: Io + Stall>(&mut self, b: &mut B, need: usize) -> Result<usize, Error> {
        let space = &mut self.space;
        match self.wait.run(b, |b| Some(space.free(b)).filter(|&f| f >= need as u32)) {
            Ok(f) => Ok(f as usize),
            Err(_) => {
                self.acct.dead = 1;
                Err(Error::Timeout)
            }
        }
    }

    fn store<B: Io>(&mut self, b: &mut B, c: &Cmd) {
        let n = c.len();
        for (i, &w) in c.words().iter().enumerate() {
            let pa = self.space.base + if i == 0 { c.addr() } else { self.port };
            b.write32(pa, w);
            self.acct.sent += 1;
            if i == 0 {
                self.acct.first = w;
            }
            self.acct.owed = (n - 1 - i) as u32;
            self.acct.burst_open = 1;
        }
    }
}
