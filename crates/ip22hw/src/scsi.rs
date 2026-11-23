//! The controller state machine: one request at a time, started with a
//! Select-with-ATN-and-Transfer command and finished from the interrupt.
//!
//! No disconnect, reselection or synchronous transfers: the Identify message
//! the chip sends has the disconnect bit clear, so a target holds the bus for
//! the whole command.

use crate::backend::{Backend, Regs};
use crate::hpc3::{ctrl, Reg as Hpc};
use crate::wd33c93::{self as wd, aux, cmd, mci, own_id, reg, st};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dir {
    #[default]
    None,
    In,
    Out,
}

pub struct Request {
    pub target: u8,
    pub lun: u8,
    pub cdb: [u8; 12],
    pub cdb_len: u8,
    pub dir: Dir,
    pub len: u32,
}

#[derive(Clone, Copy)]
pub struct Config {
    pub host_id: u8,
    pub clock_mhz: u32,
    pub select_timeout_ms: u32,
}

impl Config {
    /// An Indy: the controller is clocked at 20 MHz and sits at id 7.
    pub const INDY: Config = Config { host_id: 7, clock_mhz: 20, select_timeout_ms: 250 };
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Failure {
    SelectionTimeout,
    /// The target dropped off the bus mid-command.
    BusFree,
    /// An information phase the driver does not handle; the bus was reset.
    Phase(u8),
    /// The request was thrown away by a reset.
    Reset,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Completion {
    pub result: Result<(), Failure>,
    pub scsi_status: u8,
    /// Bytes that went over the bus. Less than the request length is an underrun.
    pub transferred: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Irq {
    NotMine,
    Handled(Option<Completion>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    Busy,
    BusStuck,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    NoInterrupt,
    UnexpectedStatus(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    /// Select-and-Transfer running.
    Running,
    /// Short data phase; the status byte was read by hand, waiting for the
    /// chip to report the message-in phase.
    ManualStatus,
    /// Message byte read, waiting for the paused interrupt (or bus free).
    ManualMsg,
    /// Message accepted, waiting for bus free.
    ManualDisc,
}

#[derive(Default)]
struct Active {
    dir: Dir,
    len: u32,
    transferred: u32,
    status: u8,
}

pub struct Controller<B: Backend> {
    pub regs: Regs<B>,
    cfg: Config,
    state: State,
    /// The running request; meaningful unless the state is `Idle`.
    cur: Active,
}

const POLL_LIMIT: u32 = 100_000;

impl<B: Backend> Controller<B> {
    pub fn new(regs: Regs<B>, cfg: Config) -> Self {
        Controller { regs, cfg, state: State::Idle, cur: Active::default() }
    }

    pub fn busy(&self) -> bool {
        self.state != State::Idle
    }

    /// Reset the HPC3 channel (which resets the chip too) and the chip. The
    /// HAL has already set the descriptor-endian bit in GIO_MISC.
    pub fn init(&mut self) -> Result<(), InitError> {
        self.state = State::Idle;
        self.cur = Active::default();
        self.regs.hpc_write(Hpc::Ctrl, ctrl::RESET);
        self.regs.stall_us(50);
        self.regs.hpc_write(Hpc::Ctrl, 0);
        let id = self.cfg.host_id | own_id::FS_16_20 | own_id::EAF;
        self.regs.wd_write(reg::OWN_ID, id);
        self.regs.wd_write(reg::COMMAND, cmd::RESET);
        let mut n = 0;
        while self.regs.wd_aux() & aux::INT == 0 {
            n += 1;
            if n > POLL_LIMIT {
                return Err(InitError::NoInterrupt);
            }
            self.regs.stall_us(10);
        }
        let s = self.regs.wd_read(reg::SCSI_STATUS);
        match s {
            st::RESET | st::RESET_EAF => Ok(()),
            other => Err(InitError::UnexpectedStatus(other)),
        }
    }

    /// Throw away the running request, if any, and reinitialise. The SCSI bus
    /// itself is not reset: the WD33C93A has no command that drives RST.
    pub fn reset(&mut self) -> (Option<Completion>, Result<(), InitError>) {
        let lost = (self.state != State::Idle).then(|| Completion {
            result: Err(Failure::Reset),
            scsi_status: 0,
            transferred: self.cur.transferred,
        });
        let r = self.init();
        (lost, r)
    }

    pub fn start(&mut self, req: &Request, chain_phys: u32) -> Result<(), StartError> {
        if self.state != State::Idle {
            return Err(StartError::Busy);
        }
        // The bus-free interrupt of the previous command may still be pending,
        // and a Level II command must not be loaded while BSY is set.
        let mut n = 0;
        loop {
            let a = self.regs.wd_aux();
            if a & aux::INT != 0 {
                self.regs.wd_read(reg::SCSI_STATUS);
                continue;
            }
            if a & (aux::BSY | aux::CIP) == 0 {
                break;
            }
            n += 1;
            if n > POLL_LIMIT {
                return Err(StartError::BusStuck);
            }
            self.regs.stall_us(10);
        }
        let dpd = if req.dir == Dir::In { wd::DEST_DPD_IN } else { 0 };
        self.regs.wd_write(reg::DEST_ID, (req.target & 7) | dpd);
        self.regs.wd_write(reg::TARGET_LUN, req.lun & 7);
        self.regs.wd_write(reg::SOURCE_ID, 0);
        self.regs.wd_write(reg::CONTROL, wd::CONTROL_BURST);
        self.regs.wd_write(reg::SYNC, 0);
        self.regs.wd_write(reg::TIMEOUT, wd::timeout_value(self.cfg.select_timeout_ms, self.cfg.clock_mhz));
        for (i, &b) in req.cdb.iter().take(req.cdb_len as usize).enumerate() {
            self.regs.wd_write(reg::CDB1 + i as u8, b);
        }
        self.set_count(if req.dir == Dir::None { 0 } else { req.len });
        self.regs.wd_write(reg::COMMAND_PHASE, 0);
        if req.dir != Dir::None && req.len > 0 {
            // endian and direction with ch_reset clear and ch_active masked off,
            // then the chain, then active; the sync and the read order the
            // descriptor stores ahead of the start
            let dir = ctrl::ENDIAN_LITTLE | if req.dir == Dir::Out { ctrl::DIR_OUT } else { 0 };
            self.regs.hpc_write(Hpc::Ctrl, dir | ctrl::ACTIVE_MASK);
            self.regs.hpc_write(Hpc::Nbdp, chain_phys);
            self.regs.sync();
            self.regs.hpc_read(Hpc::Ctrl);
            self.regs.hpc_write(Hpc::Ctrl, dir | ctrl::ACTIVE);
        }
        self.regs.wd_write(reg::COMMAND, cmd::SEL_ATN_XFER);
        self.cur = Active { dir: req.dir, len: req.len, transferred: 0, status: 0 };
        self.state = State::Running;
        Ok(())
    }

    pub fn interrupt(&mut self) -> Irq {
        if self.regs.wd_aux() & aux::INT == 0 {
            return Irq::NotMine;
        }
        let s = self.regs.wd_read(reg::SCSI_STATUS);
        // reading the channel control register clears its interrupt and parity latch
        self.regs.hpc_read(Hpc::Ctrl);
        Irq::Handled(self.step(s))
    }

    fn step(&mut self, s: u8) -> Option<Completion> {
        match self.state {
            // Bus free after a finished command, or a stray interrupt.
            State::Idle => None,
            State::Running => self.running(s),
            State::ManualStatus => {
                if s & 0xf8 == st::XFER_DONE_BASE && s & 7 == mci::MSG_IN {
                    self.regs.wd_write(reg::COMMAND, cmd::TRANSFER_INFO | cmd::SBT);
                    // The message byte is read to move the transfer along; only
                    // Command Complete is expected and nothing acts on it.
                    self.read_byte();
                    self.state = State::ManualMsg;
                    None
                } else {
                    Some(self.abandon(Failure::Phase(s)))
                }
            }
            State::ManualMsg => match s {
                st::PAUSED_MSG_IN => {
                    self.regs.wd_write(reg::COMMAND, cmd::NEGATE_ACK);
                    self.state = State::ManualDisc;
                    None
                }
                st::DISCONNECT => Some(self.finish(Ok(()))),
                _ => Some(self.abandon(Failure::Phase(s))),
            },
            State::ManualDisc => {
                if s == st::DISCONNECT {
                    Some(self.finish(Ok(())))
                } else {
                    Some(self.abandon(Failure::Phase(s)))
                }
            }
        }
    }

    fn running(&mut self, s: u8) -> Option<Completion> {
        match s {
            st::SEL_XFER_DONE => {
                let status = self.regs.wd_read(reg::TARGET_LUN);
                self.cur.status = status;
                self.account();
                self.stop_dma();
                // The bus-free interrupt that follows arrives with the
                // controller idle and is ignored there.
                Some(self.finish(Ok(())))
            }
            st::SEL_TIMEOUT => {
                self.stop_dma();
                Some(self.finish(Err(Failure::SelectionTimeout)))
            }
            st::UNEXPECTED_DISC => {
                self.account();
                self.stop_dma();
                Some(self.finish(Err(Failure::BusFree)))
            }
            x if x == st::UNEXPECTED_BASE | mci::STATUS => {
                // The target went to Status before the count ran out: short
                // data. Stop the DMA and take status and message by hand.
                self.account();
                self.stop_dma();
                self.regs.wd_write(reg::COMMAND, cmd::TRANSFER_INFO | cmd::SBT);
                let b = self.read_byte();
                self.cur.status = b;
                self.state = State::ManualStatus;
                None
            }
            other => Some(self.abandon(Failure::Phase(other))),
        }
    }

    /// Bytes moved so far: the request length less the chip's residual count.
    fn account(&mut self) {
        let rem = self.get_count();
        self.cur.transferred = self.cur.len.saturating_sub(rem);
    }

    fn finish(&mut self, result: Result<(), Failure>) -> Completion {
        self.state = State::Idle;
        Completion { result, scsi_status: self.cur.status, transferred: self.cur.transferred }
    }

    /// An unhandled phase leaves the target holding the bus: reset the channel
    /// and chip and fail the request.
    fn abandon(&mut self, f: Failure) -> Completion {
        self.stop_dma();
        let (status, transferred) = (self.cur.status, self.cur.transferred);
        let _ = self.init();
        Completion { result: Err(f), scsi_status: status, transferred }
    }

    /// End the HPC3 channel: a receive is flushed so the last bytes reach memory.
    fn stop_dma(&mut self) {
        let dir = self.cur.dir;
        if dir == Dir::In {
            // ch_active is masked: the channel may have finished already, and
            // writing it back would start it again
            self.regs.hpc_write(Hpc::Ctrl, ctrl::ENDIAN_LITTLE | ctrl::FLUSH | ctrl::ACTIVE_MASK);
            let mut n = 0;
            while self.regs.hpc_read(Hpc::Ctrl) & ctrl::ACTIVE != 0 && n < POLL_LIMIT {
                self.regs.stall_us(1);
                n += 1;
            }
        }
        if dir != Dir::None {
            self.regs.hpc_write(Hpc::Ctrl, 0);
        }
    }

    fn read_byte(&mut self) -> u8 {
        let mut n = 0;
        while self.regs.wd_aux() & aux::DBR == 0 && n < POLL_LIMIT {
            self.regs.stall_us(1);
            n += 1;
        }
        self.regs.wd_read(reg::DATA)
    }

    fn set_count(&mut self, n: u32) {
        self.regs.wd_write(reg::COUNT_HI, (n >> 16) as u8);
        self.regs.wd_write(reg::COUNT_HI + 1, (n >> 8) as u8);
        self.regs.wd_write(reg::COUNT_HI + 2, n as u8);
    }

    fn get_count(&mut self) -> u32 {
        let h = self.regs.wd_read(reg::COUNT_HI) as u32;
        let m = self.regs.wd_read(reg::COUNT_HI + 1) as u32;
        let l = self.regs.wd_read(reg::COUNT_HI + 2) as u32;
        h << 16 | m << 8 | l
    }
}

