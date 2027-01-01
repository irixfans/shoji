//! The Octane reset's bank sizing over a model of banks whose missing address bits alias while they are probed.

#[path = "../../../recomp/rt/src/heartinit.rs"]
mod heartinit;

use heartinit::Hw;
use std::collections::BTreeMap;

const VALID: u32 = 0x8000_0000;

/// Every geometry that can occur: its index, HEART's bank word for it and its size in units of 32 MiB.
const GEOMETRIES: [(usize, u32, u32); 12] = [
    (0, 0x0000_0040, 1),
    (1, 0x0001_0040, 2),
    (2, 0x0043_0040, 4),
    (3, 0x0047_0040, 8),
    (4, 0x008f_0040, 16),
    (5, 0x009f_0040, 32),
    (8, 0x0101_0040, 2),
    (9, 0x0103_0040, 4),
    (10, 0x0147_0040, 8),
    (11, 0x014f_0040, 16),
    (12, 0x019f_0040, 32),
    (13, 0x01bf_0040, 64),
];

#[derive(Clone, Copy, Default)]
struct Bank {
    /// The geometry index of the DIMM at each doubleword offset, None for an empty slot.
    dimms: [Option<usize>; 2],
    /// An address bit that aliases once the bank has its own word.
    alias: u64,
    /// A DIMM and data bit that read back as 0 when no other bit is set.
    stuck: Option<(usize, u32)>,
}

fn pair(index: usize) -> Option<Bank> {
    Some(Bank { dimms: [Some(index); 2], ..Bank::default() })
}

/// The address bits a DIMM of geometry `index` does not decode, among those the four tests probe.
fn lacks(index: usize, revision: u32) -> u64 {
    let mut lacks = 0;
    if index & 8 == 0 {
        lacks |= 0x100;
    }
    if index & 4 == 0 {
        lacks |= 0x800_0000;
        if index & 2 == 0 {
            lacks |= 0x200_0000;
        }
    }
    if index & 1 == 0 {
        lacks |= if revision >= 6 && index & 4 == 0 { 0x400_0000 } else { 0x4000_0000 };
    }
    lacks
}

struct Machine {
    revision: u32,
    words: [u32; 4],
    banks: [Option<Bank>; 4],
    /// Set by the probe word and cleared by the next one, which may have the same value.
    probing: [bool; 4],
    ram: BTreeMap<(usize, u64), u64>,
}

impl Machine {
    fn new(revision: u32, banks: [Option<Bank>; 4]) -> Machine {
        Machine { revision, words: [7; 4], banks, probing: [false; 4], ram: BTreeMap::new() }
    }

    /// The bank that decodes the probe address, the DIMM and the cell `offset` reaches in it.
    fn cell(&self, offset: u64) -> Option<(usize, usize, u64)> {
        let pa = 0xa000_0000u64 + offset;
        (0..4).find_map(|n| {
            let w = self.words[n];
            // the base field counts from RAM's own base
            let base = 0x2000_0000 + (u64::from(w & 0x1ff) << 25);
            let len = u64::from((w >> 16 & 0x3f) + 1) << 25;
            let bank = self.banks[n]?;
            let dimm = (offset >> 3 & 1) as usize;
            let index = bank.dimms[dimm]?;
            // with its own word a good bank decodes every address in it
            let gone = if self.probing[n] { lacks(index, self.revision) } else { bank.alias };
            let cell = (pa - base.min(pa)) & !gone;
            (w >> 31 == 1 && (base..base + len).contains(&pa)).then_some((n, dimm, cell))
        })
    }
}

impl Hw for Machine {
    fn bank(&mut self, n: u32) -> u32 {
        self.words[n as usize]
    }
    fn set_bank(&mut self, n: u32, word: u32) {
        let n = n as usize;
        self.probing[n] = word == heartinit::PROBE && !self.probing[n];
        self.words[n] = word;
    }
    fn revision(&mut self) -> u32 {
        self.revision
    }
    fn load(&mut self, offset: u64) -> u64 {
        let Some((n, dimm, cell)) = self.cell(offset) else { return 0 };
        let value = self.ram.get(&(n, cell)).copied().unwrap_or(0);
        match self.banks[n].and_then(|b| b.stuck) {
            Some((d, bit)) if d == dimm && value == 1 << bit => 0,
            _ => value,
        }
    }
    fn store(&mut self, offset: u64, value: u64) {
        if let Some((n, _, cell)) = self.cell(offset) {
            self.ram.insert((n, cell), value);
        }
    }
}

/// The steps in the reset entry's order.
fn size_banks(m: &mut Machine) -> u32 {
    use heartinit::*;
    let revision = m.revision();
    (0..4).for_each(|n| m.set_bank(n, 0));
    for n in 0..4 {
        let mut found = 0;
        if present(m, n) {
            let (first, second) = (geometry(m, 0, revision), geometry(m, 8, revision));
            found = word(m, n, first, second, revision);
            if !(walk(m, 0) && walk(m, 8)) {
                found = 0;
            }
        }
        park(m, n, found);
    }
    place(m)
}

/// A good bank's word where it ends up: valid, its base field back at RAM's own base.
fn placed(word: u32) -> u32 {
    word & !0x1ff | VALID
}

/// The size and bank 0's word with only bank 0 fitted.
fn alone(revision: u32, bank: Bank) -> (u32, u32) {
    let mut m = Machine::new(revision, [Some(bank), None, None, None]);
    let units = size_banks(&mut m);
    (units, m.words[0])
}

#[test]
fn every_geometry_gets_its_word() {
    for revision in [5, 6] {
        for (index, word, units) in GEOMETRIES {
            assert_eq!(alone(revision, pair(index).unwrap()), (units, placed(word)), "index {index}, revision {revision}");
        }
    }
}

#[test]
fn revision_6_halves_a_bank_that_reads_twice_its_size() {
    for (index, word, units) in &GEOMETRIES[1..] {
        let bank = Bank { alias: u64::from(*units) << 24, ..pair(*index).unwrap() };
        let field = (word >> 16 & 0x3f) >> 1;
        assert_eq!(alone(6, bank), (field + 1, placed(word & !0x003f_0000 | field << 16)), "index {index}");
        assert_eq!(alone(5, bank), (*units, placed(*word)), "index {index}");
    }
}

#[test]
fn four_bank_64_mbit_parts_are_refused_below_revision_6() {
    for (index, word, units) in GEOMETRIES.into_iter().filter(|(_, word, _)| word & 1 << 22 != 0) {
        let bank = Bank { alias: 0x200_0000, ..pair(index).unwrap() };
        assert_eq!(alone(5, bank), (0, 0), "index {index}");
        assert_eq!(alone(6, bank), (units, placed(word)), "index {index}");
    }
}

#[test]
fn mismatched_and_missing_dimms_leave_a_bank_out() {
    for dimms in [[Some(3), Some(4)], [Some(4), Some(3)], [Some(4), None], [None, Some(4)]] {
        assert_eq!(alone(6, Bank { dimms, ..Bank::default() }), (0, 0), "{dimms:?}");
        let mut m = Machine::new(6, [Some(Bank { dimms, ..Bank::default() }), None, None, None]);
        m.words = [0; 4];
        assert_eq!(heartinit::present(&mut m, 0), dimms.iter().all(Option::is_some), "{dimms:?}");
    }
}

#[test]
fn a_data_bit_that_fails_alone_leaves_a_bank_out() {
    for stuck in [(0, 0), (0, 63), (1, 0), (1, 63)] {
        assert_eq!(alone(6, Bank { stuck: Some(stuck), ..pair(4).unwrap() }), (0, 0), "{stuck:?}");
    }
}

#[test]
fn banks_are_sized_and_placed_largest_first_from_the_base_of_ram() {
    let mut m = Machine::new(6, [pair(0), None, pair(4), None]);
    assert_eq!(size_banks(&mut m), 16 + 1);
    assert_eq!(m.words, [0x8000_0010, 0, 0x808f_0000, 0]);
}

#[test]
fn a_machine_with_no_memory_sizes_to_nothing() {
    let mut m = Machine::new(6, [None; 4]);
    assert_eq!(size_banks(&mut m), 0);
    assert_eq!(m.words, [0; 4]);
}
