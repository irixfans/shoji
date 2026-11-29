//! A model of the part for host tests: the AMD command state machine over a byte array, programming
//! that can only clear bits, sector erase, busy status, and two faults (a part that never finishes,
//! and a power loss after N write cycles that leaves the cycle in progress half done).
use alloc::vec;
use alloc::vec::Vec;

use crate::driver::{Bus, Part, Unit, Window};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Read,
    Unlock1,
    Unlock2,
    Command(u16),
    CmdUnlock1(u16),
    CmdUnlock2(u16),
    AutoSelect,
    Cfi,
    Program,
}

#[derive(Clone, Copy, Debug)]
enum Busy {
    Program { addr: u32, want: u16 },
    Erase { sector: u32 },
}

/// One write cycle as the part saw it, for tests that need to know where in a sequence a fault falls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cycle {
    Command(u32, u16),
    ProgramData(u32, u16),
    EraseStart(u32),
}

#[derive(Clone)]
pub struct Model {
    pub part: Part,
    pub mem: Vec<u8>,
    state: State,
    busy: Option<Busy>,
    busy_reads: u32,
    reads_left: u32,
    /// Reads a program or erase stays busy for.
    pub program_reads: u32,
    pub erase_reads: u32,
    pub ids: (u16, u16),
    /// Every write cycle so far.
    pub cycles: Vec<Cycle>,
    /// Power fails when this many write cycles have been accepted; later cycles are ignored.
    pub power_loss_after: Option<usize>,
    pub dead: bool,
    /// The program of this address never finishes.
    pub stuck_at: Option<u32>,
    pub elapsed_us: u64,
}

impl Model {
    /// A fully erased part.
    pub fn blank(part: Part) -> Self {
        Self::with_contents(part, vec![0xff; part.size() as usize])
    }

    pub fn with_contents(part: Part, mem: Vec<u8>) -> Self {
        assert_eq!(mem.len() as u32, part.size());
        Self {
            part,
            mem,
            state: State::Read,
            busy: None,
            busy_reads: 0,
            reads_left: 0,
            program_reads: 3,
            erase_reads: 50,
            ids: (0x01, 0xd5),
            cycles: Vec::new(),
            power_loss_after: None,
            dead: false,
            stuck_at: None,
            elapsed_us: 0,
        }
    }

    fn unit_byte(&self, addr: u32) -> usize {
        (addr * self.part.unit.bytes()) as usize
    }

    fn data(&self, addr: u32) -> u16 {
        let i = self.unit_byte(addr);
        match self.part.unit {
            Unit::Byte => self.mem[i] as u16,
            Unit::Word16 => u16::from_be_bytes([self.mem[i], self.mem[i + 1]]),
        }
    }

    fn sector_range(&self, sector: u32) -> core::ops::Range<usize> {
        let s = (sector * self.part.sector_bytes) as usize;
        s..s + self.part.sector_bytes as usize
    }

    fn finish(&mut self) {
        match self.busy.take() {
            Some(Busy::Program { addr, want }) => {
                let i = self.unit_byte(addr);
                match self.part.unit {
                    Unit::Byte => self.mem[i] &= want as u8,
                    Unit::Word16 => {
                        let b = want.to_be_bytes();
                        self.mem[i] &= b[0];
                        self.mem[i + 1] &= b[1];
                    }
                }
            }
            Some(Busy::Erase { sector }) => {
                let r = self.sector_range(sector);
                self.mem[r].fill(0xff);
            }
            None => {}
        }
    }

    /// What an interrupted cycle leaves behind: a sector half erased reads as garbage, a byte half
    /// programmed as the AND of old and new with its top bit still the old one.
    fn lose_power(&mut self) {
        self.dead = true;
        match self.busy.take() {
            Some(Busy::Erase { sector }) => {
                let r = self.sector_range(sector);
                for (i, b) in self.mem[r].iter_mut().enumerate() {
                    *b = if i % 3 == 0 { 0x00 } else { *b & 0xa5 };
                }
            }
            Some(Busy::Program { addr, want }) => {
                let i = self.unit_byte(addr);
                self.mem[i] &= want as u8 | 0x80;
            }
            None => {}
        }
    }

    fn start_busy(&mut self, busy: Busy) {
        self.busy_reads = match busy {
            Busy::Program { .. } => self.program_reads,
            Busy::Erase { .. } => self.erase_reads,
        };
        self.reads_left = self.busy_reads;
        self.busy = Some(busy);
        self.state = State::Read;
    }

    /// Power comes back after a loss: the part answers again with whatever the interrupted cycle left, and the
    /// command state starts over. The write-cycle count and the faults are the caller's to set.
    pub fn power_on(&mut self) {
        self.dead = false;
        self.power_loss_after = None;
        self.state = State::Read;
        self.busy = None;
    }

    /// Cycles issued from the first erase command to the end of the last program cycle that follows
    /// it, which is how long an interrupted rewrite can leave the sector unusable. None without an erase.
    pub fn erase_window(&self) -> Option<(usize, usize)> {
        self.erase_window_from(0)
    }

    /// [`erase_window`](Self::erase_window) for the first erase issued at or after cycle `from`.
    pub fn erase_window_from(&self, from: usize) -> Option<(usize, usize)> {
        let first = from + self.cycles[from..].iter().position(|c| matches!(c, Cycle::EraseStart(_)))?;
        let last = self.cycles.iter().rposition(|c| matches!(c, Cycle::ProgramData(..))).unwrap_or(first);
        Some((first, last))
    }
}

impl Bus for Model {
    fn write(&mut self, addr: u32, value: u16) {
        if self.dead {
            return;
        }
        if self.power_loss_after == Some(self.cycles.len()) {
            self.lose_power();
            return;
        }
        let v = value & 0xff;
        if self.busy.is_some() {
            // Only reset gets through a busy part; the cycle in progress is abandoned.
            if v == 0xf0 {
                self.busy = None;
                self.state = State::Read;
            }
            return;
        }
        let (u0, u1) = (self.part.unlock0, self.part.unlock1);
        let next = match (self.state, addr, v) {
            (State::Read, 0x55, 0x98) if self.part.unit == Unit::Word16 => State::Cfi,
            (State::Read | State::AutoSelect, a, 0xaa) if a == u0 => State::Unlock1,
            (State::Unlock1, a, 0x55) if a == u1 => State::Unlock2,
            (State::Unlock2, a, 0x90) if a == u0 => State::AutoSelect,
            (State::Unlock2, a, 0xa0) if a == u0 => State::Program,
            (State::Unlock2, a, 0x80) if a == u0 => State::Command(0x80),
            (State::Command(c), a, 0xaa) if a == u0 => State::CmdUnlock1(c),
            (State::CmdUnlock1(c), a, 0x55) if a == u1 => State::CmdUnlock2(c),
            (State::CmdUnlock2(0x80), a, 0x30) => {
                let sector = a * self.part.unit.bytes() / self.part.sector_bytes;
                self.cycles.push(Cycle::EraseStart(sector));
                self.start_busy(Busy::Erase { sector });
                return;
            }
            (State::Program, a, _) => {
                self.cycles.push(Cycle::ProgramData(a, value));
                self.start_busy(Busy::Program { addr: a, want: value });
                return;
            }
            _ => State::Read,
        };
        self.cycles.push(Cycle::Command(addr, value));
        self.state = next;
    }

    fn read(&mut self, addr: u32) -> u16 {
        if self.dead {
            // no power: DQ5 reads set and no data is valid, so a poll gives up at once
            return 0x20;
        }
        if let Some(b) = self.busy {
            if self.stuck_at == Some(addr) || matches!(b, Busy::Program { addr: a, .. } if self.stuck_at == Some(a)) {
                // DQ5 set, data not yet valid.
                return 0x20;
            }
            if self.reads_left == 0 {
                self.finish();
                return self.data(addr);
            }
            self.reads_left -= 1;
            return match b {
                Busy::Program { want, .. } => (want & 0x80) ^ 0x80,
                Busy::Erase { .. } => 0x00,
            };
        }
        match self.state {
            State::Cfi => match addr {
                0x10 => 0x51,
                0x11 => 0x52,
                0x12 => 0x59,
                0x13 => 2,
                _ => 0,
            },
            State::AutoSelect => match addr {
                0 => self.ids.0,
                1 => self.ids.1,
                _ => 0,
            },
            _ => self.data(addr),
        }
    }

    fn delay_us(&mut self, us: u32) {
        self.elapsed_us += us as u64;
    }
}

/// QEMU's big-endian flash device as a little-endian CPU sees it: a store that is more than a word once reversed is refused
/// with no cycle, a read comes back reversed.
pub struct LeCpuWindow<'a> {
    pub model: &'a mut Model,
    pub refused: u32,
}

impl<'a> LeCpuWindow<'a> {
    pub fn new(model: &'a mut Model) -> Self {
        Self { model, refused: 0 }
    }
}

impl Window for LeCpuWindow<'_> {
    fn store64(&mut self, offset: u32, value: u64) {
        let v = value.swap_bytes();
        if v > 0xffff {
            self.refused += 1;
            return;
        }
        self.model.write(offset / 8, v as u16);
    }
    fn load16(&mut self, offset: u32) -> u16 {
        self.model.read(offset / 2).swap_bytes()
    }
    fn delay_us(&mut self, us: u32) {
        self.model.delay_us(us);
    }
}
