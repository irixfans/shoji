//! A recording backend: host tests run HAL and chip code against it and assert what it did. It
//! enforces the byte rules of design section 3, so a violation fails the test that commits it.
use crate::hw::{BoardCache, Hw};
use mips_cpu::{Cache, Cp0, RamStore32};
use crate::map::{is_byte_device, MC};
use std::collections::{BTreeMap, VecDeque};
use std::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Read8(u32, u8),
    Read32(u32, u32),
    Write8(u32, u8),
    Write32(u32, u32),
    RamStore32(u32, u32),
    Sync,
    Cache(u8, u32),
    BoardCache(BoardCache),
    SetStatus(u32),
    SetWired(u32),
    Tlb { index: u32, hi: u32, lo0: u32, lo1: u32 },
    SetCompare(u32),
}

/// A 93C56-style EEPROM on the MC's EEROM register. While selected, the first rising clock edge
/// is the start, the next 11 take the command from DATO, and each later one shifts a bit out on
/// DATI, most significant first.
pub struct Eeprom {
    pub words: [u16; 128],
    pub reg: u32,
    pub edges: u32,
    /// The command bits clocked in, opcode then word number.
    pub cmd: Vec<bool>,
}

const EEROM: u32 = MC + 0x30;
const E_CSEL: u32 = 0x02;
const E_ECLK: u32 = 0x04;
const E_DATO: u32 = 0x08;
const E_DATI: u32 = 0x10;
const E_COMMAND_BITS: u32 = 11;

impl Eeprom {
    fn read(&self) -> u32 {
        let k = self.edges.saturating_sub(1 + E_COMMAND_BITS);
        let word = self.cmd.get(3..11).map_or(0, |a| a.iter().fold(0, |n, &b| n << 1 | b as usize));
        let dati = if self.edges > 1 + E_COMMAND_BITS && (1..=16).contains(&k) { (self.words[word] >> (16 - k) & 1) as u32 * E_DATI } else { 0 };
        self.reg | dati
    }

    fn write(&mut self, v: u32) {
        let rising = v & E_ECLK != 0 && self.reg & E_ECLK == 0;
        if v & E_CSEL != 0 && rising {
            if (1..=E_COMMAND_BITS).contains(&self.edges) {
                self.cmd.push(v & E_DATO != 0);
            }
            self.edges += 1;
        }
        // data-in is an input: a read-modify-write that carries it back does not latch it
        self.reg = v & !E_DATI;
    }

    pub fn selected(&self) -> bool {
        self.reg & E_CSEL != 0
    }
}

#[derive(Default)]
pub struct Recorder {
    pub eeprom: Option<Eeprom>,
    pub ops: Vec<Op>,
    pub status: u32,
    pub config: u32,
    pub prid: u32,
    pub wired: u32,
    pub entry_hi: u32,
    pub count: u32,
    /// Added to Count on every read.
    pub count_step: u32,
    counts: VecDeque<u32>,
    sticky: BTreeMap<(u8, u32), u32>,
    queued: BTreeMap<(u8, u32), VecDeque<u32>>,
}

impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// An EEPROM holding `words` behind the MC's EEROM register.
    pub fn set_eeprom(&mut self, words: &[(usize, u16)]) {
        let mut e = Eeprom { words: [0; 128], reg: 0, edges: 0, cmd: Vec::new() };
        for &(n, w) in words {
            e.words[n] = w;
        }
        self.eeprom = Some(e);
    }

    /// Loads of `width` bits at `addr` return `v` from now on.
    pub fn set(&mut self, width: u8, addr: u32, v: u32) {
        self.sticky.insert((width, addr), v);
    }

    /// The next load of `width` bits at `addr` returns `v`, then the sticky value.
    pub fn queue(&mut self, width: u8, addr: u32, v: u32) {
        self.queued.entry((width, addr)).or_default().push_back(v);
    }

    /// The next reads of Count return these, then count up by `count_step`.
    pub fn queue_count(&mut self, v: u32) {
        self.counts.push_back(v);
    }

    fn load(&mut self, width: u8, addr: u32) -> u32 {
        if let Some(v) = self.queued.get_mut(&(width, addr)).and_then(|q| q.pop_front()) {
            return v;
        }
        self.sticky.get(&(width, addr)).copied().unwrap_or(0)
    }

    pub fn cache_ops(&self) -> Vec<(u8, u32)> {
        self.ops.iter().filter_map(|o| if let Op::Cache(op, a) = o { Some((*op, *a)) } else { None }).collect()
    }

    pub fn writes8(&self) -> Vec<(u32, u8)> {
        self.ops.iter().filter_map(|o| if let Op::Write8(a, v) = o { Some((*a, *v)) } else { None }).collect()
    }

    pub fn writes32(&self) -> Vec<(u32, u32)> {
        self.ops.iter().filter_map(|o| if let Op::Write32(a, v) = o { Some((*a, *v)) } else { None }).collect()
    }
}

fn check8(addr: u32) {
    // EISA I/O ports are consecutive bytes, not one register per word
    if (ioc2::eisa::IO_BASE..ioc2::eisa::IO_BASE + 0x1_0000).contains(&addr) {
        return;
    }
    assert_eq!(addr & 3, 0, "8-bit register {addr:#x} must be accessed at word offset +0");
}

fn check32(addr: u32) {
    assert!(!is_byte_device(addr), "{addr:#x} is an 8-bit device: no word access");
    assert!(!(MC..MC + 0x1000).contains(&addr) || addr & 4 == 0, "MC register {addr:#x}: a little-endian CPU uses the even word");
}

impl mmio::Io for Recorder {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let phys = pa as u32;
        match bytes {
            1 => {
                check8(phys);
                let v = self.load(8, phys) as u8;
                self.ops.push(Op::Read8(phys, v));
                v as u64
            }
            4 => {
                check32(phys);
                let v = match &self.eeprom {
                    Some(e) if phys == EEROM => e.read(),
                    _ => self.load(32, phys),
                };
                self.ops.push(Op::Read32(phys, v));
                v as u64
            }
            _ => panic!("device access width {bytes}"),
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let phys = pa as u32;
        match bytes {
            1 => {
                check8(phys);
                self.ops.push(Op::Write8(phys, v as u8));
            }
            4 => {
                check32(phys);
                if let (Some(e), true) = (&mut self.eeprom, phys == EEROM) {
                    e.write(v as u32);
                }
                self.ops.push(Op::Write32(phys, v as u32));
            }
            _ => panic!("device access width {bytes}"),
        }
    }
    fn sync(&mut self) {
        self.ops.push(Op::Sync);
    }
}

impl Cache for Recorder {
    fn cache(&mut self, op: u8, va: u32) {
        self.ops.push(Op::Cache(op, va));
    }
}

impl Cp0 for Recorder {
    fn status(&mut self) -> u32 {
        self.status
    }
    fn set_status(&mut self, v: u32) {
        self.status = v;
        self.ops.push(Op::SetStatus(v));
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
        if let Some(v) = self.counts.pop_front() {
            self.count = v;
        }
        let c = self.count;
        self.count = self.count.wrapping_add(self.count_step);
        c
    }
    fn set_compare(&mut self, v: u32) {
        self.ops.push(Op::SetCompare(v));
    }
}

impl RamStore32 for Recorder {
    fn ram_store32(&mut self, va: u32, v: u32) {
        self.ops.push(Op::RamStore32(va, v));
    }
}

impl Hw for Recorder {
    fn board_cache(&mut self, op: BoardCache) {
        self.ops.push(Op::BoardCache(op));
    }
    fn config(&mut self) -> u32 {
        self.config
    }
    fn ram_load32(&mut self, addr: u32) -> u32 {
        self.load(32, addr)
    }
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32) {
        self.ops.push(Op::Tlb { index, hi, lo0, lo1 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{INT3, MC};
    use mmio::Io;

    #[test]
    #[should_panic(expected = "8-bit device")]
    fn a_word_read_of_int3_fails() {
        Recorder::new().read32(INT3);
    }

    #[test]
    #[should_panic(expected = "word offset +0")]
    fn a_byte_access_off_the_lane_fails() {
        Recorder::new().read8(INT3 + 3);
    }

    #[test]
    #[should_panic(expected = "even word")]
    fn an_odd_mc_word_fails() {
        Recorder::new().read32(MC + 0x1c);
    }
}
