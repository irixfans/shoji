//! The numeric packet writer: poll the FIFO level, then store at most that many 64-bit packets, with every wait
//! bounded and the command left open on a cut counted exactly as `cmd-core` counts it. A packet is the unit
//! the accounting counts (the board takes one 64-bit store per command), so `owed` is packets, not 32-bit words.
use cmd_core::{Accounting, Error, Flow, Stall, SyncPolicy, Timeout, Wait};
use mmio::{Io, Lane};

use crate::layout::{Host, Layout};

/// The command FIFO's high threshold the public driver programs: the writer sends while the level is below it
/// (software expectation; the FIFO's depth is not known).
pub const FLOW_HIGH: u32 = 0x47;
/// Packets in one burst before the level is read again; not measured.
pub const BURST: u32 = 16;
/// Reads before a wait gives up, and the stall between them; not measured. About 10 ms.
pub const WAIT: Wait = Wait { polls: 1000, stall_us: 10 };
/// A GIO board's waits have no deadline, as the PROM's have none (gr4 `indigo2-raster-cold-start.md`).
const NO_DEADLINE: Wait = Wait { polls: u32::MAX, stall_us: 10 };

/// Free FIFO entries from the level in the low byte of the FIFO status word.
pub struct LevelFlow {
    pub lane: Lane,
    pub status: u64,
    pub layout: Layout,
}

impl Flow for LevelFlow {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        self.layout.fifo_high.saturating_sub(self.lane.read32(b, self.status) & self.layout.fifo_level_mask) / self.layout.packet_words
    }
}

/// Which wait of [`Fifo::wait_idle`] ran out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotIdle {
    /// The FIFO level never reached zero.
    Fifo,
    /// The status word's idle bit never set.
    Status,
    /// The busy word's bits never cleared.
    Busy,
}

#[derive(Clone, Copy, Debug)]
pub struct Fifo {
    /// The board window's physical address.
    pub base: u64,
    pub lane: Lane,
    pub wait: Wait,
    pub burst: u32,
    pub sync: SyncPolicy,
    pub host: Host,
}

impl Fifo {
    /// A board on an XIO widget, the Octane's and the Origin's.
    pub const fn new(base: u64, lane: Lane) -> Fifo {
        Fifo::for_host(Host::Xio, base, lane)
    }

    pub const fn for_host(host: Host, base: u64, lane: Lane) -> Fifo {
        let wait = if matches!(host, Host::Gio) { NO_DEADLINE } else { WAIT };
        Fifo { base, lane, wait, burst: BURST, sync: SyncPolicy::PerBurst, host }
    }

    pub const fn layout(&self) -> Layout {
        self.host.layout()
    }

    /// Sends one command: its staged packets, then the one that executes. Refuses on a dead board or while an
    /// earlier command is open. A poll that runs out marks the board dead and leaves `acct` counting what was sent.
    pub fn send<B: Io + Stall>(&self, b: &mut B, acct: &mut Accounting, cmd: &[u64]) -> Result<(), Error> {
        if acct.is_dead() {
            return Err(Error::Dead);
        }
        if acct.is_open() {
            return Err(Error::Open);
        }
        let port = self.base + self.layout().fifo_port as u64;
        let mut at = 0;
        while at < cmd.len() {
            let room = (self.poll(b, acct)? as usize).min(self.burst.max(1) as usize).min(cmd.len() - at);
            for &p in &cmd[at..at + room] {
                self.store(b, port, p);
                // counted after the store, so a cut before it leaves the accounting exact
                acct.sent += 1;
                if at == 0 {
                    acct.first = (p >> 32) as u32;
                }
                at += 1;
                acct.owed = (cmd.len() - at) as u32;
                acct.burst_open = 1;
                if self.sync == SyncPolicy::PerWord {
                    b.sync();
                }
            }
            if self.sync == SyncPolicy::PerBurst {
                b.sync();
            }
            acct.burst_open = 0;
        }
        Ok(())
    }

    /// One packet: a doubleword to an XIO board; to a GIO one the header and the payload as two words, as its PROM sends them, so
    /// neither the half the board decodes nor the memory controller's treatment of a doubleword matters.
    fn store<B: Io>(&self, b: &mut B, port: u64, p: u64) {
        match self.host {
            Host::Xio => self.lane.write64(b, port, p),
            Host::Gio => {
                self.lane.write32(b, port, (p >> 32) as u32);
                self.lane.write32(b, port + 4, p as u32);
            }
        }
    }

    pub(crate) fn poll<B: Io + Stall>(&self, b: &mut B, acct: &mut Accounting) -> Result<u32, Error> {
        let l = self.layout();
        let mut flow = LevelFlow { lane: self.lane, status: self.base + l.fifo_status as u64, layout: l };
        self.wait.run(b, |b| Some(flow.free(b)).filter(|&f| f != 0)).map_err(|Timeout| {
            acct.dead = 1;
            Error::Timeout
        })
    }

    /// Waits, each stage bounded, for the FIFO to read empty, then the status word's idle bit, then the busy
    /// word to clear. A FIFO that reads empty is not a finished primitive, which is why the last two follow.
    pub fn wait_idle<B: Io + Stall>(&self, b: &mut B) -> Result<(), NotIdle> {
        let (lane, l) = (self.lane, self.layout());
        let at = |off: u32| self.base + off as u64;
        self.wait.run(b, |b| (lane.read32(b, at(l.fifo_status)) & l.fifo_level_mask == 0).then_some(())).map_err(|_| NotIdle::Fifo)?;
        self.wait.run(b, |b| (lane.read32(b, at(l.status)) & l.status_idle != 0).then_some(())).map_err(|_| NotIdle::Status)?;
        self.wait.run(b, |b| (lane.read32(b, at(l.dma_status)) & l.dma_wait_mask == 0).then_some(())).map_err(|_| NotIdle::Busy)
    }
}
