//! The FIFO writer: waits on the HQ2 status word's count, then bursts whole commands in what fits.
//! It is `cmd-core`'s poll-then-burst with each command's own address, since a token's address is its slot.
use crate::token::{Cmd, DATA_PORT};
use cmd_core::{Accounting, Error, Flow, LaneRule, Stall, Wait};
use gr2_defs::hq2::{self, status};
use mmio::{Io, Lane};

/// Word stores through the rule the lane probe found. Whether word stores follow the narrow ports' rule is
/// open (request GR2-9): the design reads them as the same in both byte orders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule(pub Lane);

impl LaneRule for Rule {
    fn store32<B: Io>(&self, b: &mut B, pa: u64, v: u32) {
        self.0.write32(b, pa, v)
    }
}

/// Room left in the FIFO from the status word's count (inferred to read at any time). A set overflow bit
/// is fatal and only a graphics reset clears it, so it reads as no room and the wait times out.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    pub base: u64,
    pub lane: Lane,
    /// Status reads so far.
    pub reads: u32,
}

impl Flow for Space {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        self.reads = self.reads.wrapping_add(1);
        let st = self.lane.read32(b, self.base + status::OFFSET);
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
    /// Words stored and the open command, for a STOP block to embed; `dead` once a wait ran out.
    pub acct: Accounting,
}

impl Fifo {
    pub const fn new(base: u64, lane: Lane) -> Self {
        Fifo { space: Space { base, lane, reads: 0 }, wait: WAIT, acct: Accounting::new() }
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
            let need = cmds[at].len() as u32;
            let space = &mut self.space;
            let room = match self.wait.run(b, |b| Some(space.free(b)).filter(|&f| f >= need)) {
                Ok(f) => f as usize,
                Err(_) => {
                    self.acct.dead = 1;
                    return Err(Error::Timeout);
                }
            };
            let mut left = room;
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

    fn store<B: Io>(&mut self, b: &mut B, c: &Cmd) {
        let rule = Rule(self.space.lane);
        let n = c.len();
        for (i, &w) in c.words().iter().enumerate() {
            let pa = self.space.base + if i == 0 { c.addr() } else { DATA_PORT };
            rule.store32(b, pa, w);
            self.acct.sent += 1;
            if i == 0 {
                self.acct.first = w;
            }
            self.acct.owed = (n - 1 - i) as u32;
            self.acct.burst_open = 1;
        }
    }
}
