//! The host-test double: logs every operation and answers device reads from a register file,
//! a queue of canned values or a virtual clock that drives the Hub real-time counter and CP0 Count.
use crate::{Backend, Io};
use mips_cpu::{Cache, Cp0, RamStore32, Tlb64};
use std::collections::{BTreeMap, VecDeque};
use std::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    IoRead { pa: u64, bytes: u8 },
    IoWrite { pa: u64, bytes: u8, v: u64 },
    Sync,
    RamStore64 { addr: u32, v: u64 },
    RamStore32 { addr: u32, v: u32 },
    Cache { op: u8, addr: u32 },
    Nops(u32),
    SetStatus(u32),
    SetWired(u32),
    SetFrameMask(u32),
    TlbWrite { index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64 },
    SetCount(u32),
    SetCompare(u32),
    PromCall { slot: u32, args: [u64; 6] },
}

/// A free-running counter register the recorder answers from its virtual clock: its address, its
/// rate and whether a little-endian CPU reads it byte-reversed.
#[derive(Clone, Copy, Debug)]
pub struct RtClock {
    pub pa: u64,
    pub hz: u64,
    pub swapped: bool,
}

pub struct Recorder {
    pub ops: Vec<Op>,
    pub status: u32,
    pub prid: u32,
    pub cause: u32,
    pub wired: u32,
    pub entry_hi: u32,
    /// Device registers by physical address and the raw value a load returns.
    pub regs: BTreeMap<u64, u64>,
    /// Registers whose stores keep only some bits: `(mask, fixed)` makes a store read back as
    /// `(v & mask) | fixed`, as a PCI BAR does while it is sized.
    pub masked: BTreeMap<u64, (u64, u64)>,
    queued: BTreeMap<u64, VecDeque<u64>>,
    /// Virtual time in nanoseconds; every device read and Count read advances it by `step_ns`.
    pub now_ns: u64,
    pub step_ns: u64,
    /// Extra virtual time added before the nth Count read (counted from 0) returns: a host
    /// that was descheduled between a device read and the Count read after it.
    pub hiccups: Vec<(u64, u64)>,
    count_reads: u64,
    /// Count ticks per second; zero disables the clock model and `count` returns `count_fixed`.
    pub count_hz: u64,
    count_zero: u64,
    pub count_fixed: u32,
    /// When set, a read of this register returns the virtual clock.
    pub rt_clock: Option<RtClock>,
    /// RAM words by address: what `ram_load32` returns, and what `ram_store64` writes.
    pub ram: BTreeMap<u32, u32>,
    /// What each `prom_call` returns, in order; 0 once they run out.
    pub prom_answers: VecDeque<u64>,
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Recorder {
    pub fn new() -> Self {
        Recorder {
            ops: Vec::new(),
            status: 0x2000_0001,
            prid: 0x0900,
            cause: 0,
            wired: 5,
            entry_hi: 0,
            regs: BTreeMap::new(),
            masked: BTreeMap::new(),
            queued: BTreeMap::new(),
            now_ns: 0,
            step_ns: 250,
            hiccups: Vec::new(),
            count_reads: 0,
            count_hz: 0,
            count_zero: 0,
            count_fixed: 0,
            rt_clock: None,
            ram: BTreeMap::new(),
            prom_answers: VecDeque::new(),
        }
    }

    /// A recorder whose real-time counter register and Count follow one clock, Count at `count_hz`.
    pub fn with_clock(count_hz: u64, rt: RtClock) -> Self {
        Recorder { count_hz, rt_clock: Some(rt), ..Self::new() }
    }

    pub fn queue(&mut self, pa: u64, raw: u64) {
        self.queued.entry(pa).or_default().push_back(raw);
    }

    pub fn io_reads(&self) -> Vec<(u64, u8)> {
        self.ops.iter().filter_map(|o| if let Op::IoRead { pa, bytes } = *o { Some((pa, bytes)) } else { None }).collect()
    }

    pub fn io_writes(&self) -> Vec<(u64, u8, u64)> {
        self.ops.iter().filter_map(|o| if let Op::IoWrite { pa, bytes, v } = *o { Some((pa, bytes, v)) } else { None }).collect()
    }

    pub fn cache_ops(&self) -> Vec<(u8, u32)> {
        self.ops.iter().filter_map(|o| if let Op::Cache { op, addr } = *o { Some((op, addr)) } else { None }).collect()
    }

    pub fn prom_calls(&self) -> Vec<(u32, [u64; 6])> {
        self.ops.iter().filter_map(|o| if let Op::PromCall { slot, args } = *o { Some((slot, args)) } else { None }).collect()
    }

    pub fn tlb_writes(&self) -> Vec<(u32, u32, u64, u64)> {
        self.ops.iter().filter_map(|o| if let Op::TlbWrite { index, hi, lo0, lo1, .. } = *o { Some((index, hi, lo0, lo1)) } else { None }).collect()
    }

    fn tick(&mut self) {
        self.now_ns += self.step_ns;
    }

    fn count_now(&self) -> u64 {
        (self.now_ns as u128 * self.count_hz as u128 / 1_000_000_000) as u64
    }
}

impl Io for Recorder {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.ops.push(Op::IoRead { pa, bytes });
        self.tick();

        if let Some(v) = self.queued.get_mut(&pa).and_then(|q| q.pop_front()) {
            return v;
        }
        if let Some(rt) = self.rt_clock.filter(|rt| rt.pa == pa) {
            let v = (self.now_ns as u128 * rt.hz as u128 / 1_000_000_000) as u64;
            return if rt.swapped { v.swap_bytes() } else { v };
        }
        let v = self.regs.get(&pa).copied().unwrap_or(0);
        match bytes {
            1 => v & 0xff,
            2 => v & 0xffff,
            4 => v & 0xffff_ffff,
            _ => v,
        }
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.ops.push(Op::IoWrite { pa, bytes, v });
        let kept = match self.masked.get(&pa) {
            Some(&(mask, fixed)) => (v & mask) | fixed,
            None => v,
        };
        self.regs.insert(pa, kept);
    }

    fn sync(&mut self) {
        self.ops.push(Op::Sync);
    }
}

impl Backend for Recorder {
    fn ram_store64(&mut self, addr: u32, v: u64) {
        self.ops.push(Op::RamStore64 { addr, v });
        self.ram.insert(addr, v as u32);
        self.ram.insert(addr + 4, (v >> 32) as u32);
    }

    fn ram_load32(&mut self, addr: u32) -> u32 {
        self.ram.get(&addr).copied().unwrap_or(0)
    }

    fn nops(&mut self, n: u32) {
        self.ops.push(Op::Nops(n));
    }

    fn cause(&mut self) -> u32 {
        self.cause
    }

    fn prom_call(&mut self, slot: u32, args: [u64; 6]) -> u64 {
        self.ops.push(Op::PromCall { slot, args });
        self.prom_answers.pop_front().unwrap_or(0)
    }

    fn set_count(&mut self, v: u32) {
        self.ops.push(Op::SetCount(v));
        self.count_zero = self.count_now().wrapping_sub(v as u64);
    }

    fn set_frame_mask(&mut self, v: u32) {
        self.ops.push(Op::SetFrameMask(v));
    }
}

impl Cache for Recorder {
    fn cache(&mut self, op: u8, addr: u32) {
        self.ops.push(Op::Cache { op, addr });
    }
}

impl Cp0 for Recorder {
    fn status(&mut self) -> u32 {
        self.status
    }

    fn set_status(&mut self, v: u32) {
        self.ops.push(Op::SetStatus(v));
        self.status = v;
    }

    fn prid(&mut self) -> u32 {
        self.prid
    }

    fn wired(&mut self) -> u32 {
        self.wired
    }

    fn set_wired(&mut self, v: u32) {
        self.ops.push(Op::SetWired(v));
        self.wired = v;
    }

    fn entry_hi(&mut self) -> u32 {
        self.entry_hi
    }

    fn count(&mut self) -> u32 {
        self.tick();
        let n = self.count_reads;
        self.count_reads += 1;
        if let Some(&(_, extra)) = self.hiccups.iter().find(|h| h.0 == n) {
            self.now_ns += extra;
        }
        if self.count_hz == 0 {
            return self.count_fixed;
        }
        self.count_now().wrapping_sub(self.count_zero) as u32
    }

    fn set_compare(&mut self, v: u32) {
        self.ops.push(Op::SetCompare(v));
    }
}

impl Tlb64 for Recorder {
    fn tlb_write_sized(&mut self, index: u32, hi: u32, mask: u32, lo0: u64, lo1: u64) {
        self.ops.push(Op::TlbWrite { index, hi, mask, lo0, lo1 });
    }
}

impl RamStore32 for Recorder {
    fn ram_store32(&mut self, addr: u32, v: u32) {
        self.ops.push(Op::RamStore32 { addr, v });
        self.ram.insert(addr, v);
    }
}
