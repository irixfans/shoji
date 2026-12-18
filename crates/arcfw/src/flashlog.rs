//! NT's boot variables in a log of their own in two node-flash sectors, in the layout of the node PROM's variable log (chips
//! `platforms/ip27/prom-environment.md`) under the magic `NTVL`, so SGI's log is never read or written.
use crate::env::{Env, Store};

pub const MAGIC: u32 = u32::from_be_bytes(*b"NTVL");
pub const VERSION: u32 = 1;
/// The first entry; the header's words sit at `0x10` (magic), `0x14` (version) and `0x18` (sequence), the rest erased.
pub const FIRST: u32 = 0x100;
pub const MAX_KEY: usize = 15;
pub const MAX_VALUE: usize = 127;
/// The variables NT sets that the Origin 300's stage keeps from one boot to the next. The stage derives the boot paths from the disk
/// at every start and sets `LASTKNOWNGOOD` and `LOADIDENTIFIER` itself, so a kept copy of those would never be read.
pub const LOGGED: [&[u8]; 2] = [b"COUNTDOWN", b"FWSEARCHPATH"];

pub fn is_logged(name: &[u8]) -> bool {
    LOGGED.iter().any(|n| n.eq_ignore_ascii_case(name))
}

const ERASED: u8 = 0xff;
const VALID: u8 = 0x80;

/// The part's bytes as the log needs them. `program` only clears bits; both return false when the part did not take it.
pub trait LogFlash {
    fn rd(&mut self, off: u32) -> u8;
    fn program(&mut self, off: u32, data: &[u8]) -> bool;
    /// Erase the sector that starts at `off`.
    fn erase(&mut self, off: u32) -> bool;
}

/// The two sectors' flash offsets and their size. The log starts only in a pair that reads erased.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub sectors: [u32; 2],
    pub size: u32,
}

pub struct FlashLog<F: LogFlash> {
    pub f: F,
    pub g: Geometry,
}

struct Entry {
    at: u32,
    size: u32,
    live: bool,
    key: u32,
    val: u32,
}

fn size_of(key: usize, val: usize) -> u32 {
    ((2 + key + val + 3) & !3) as u32
}

impl<F: LogFlash> FlashLog<F> {
    pub fn new(f: F, g: Geometry) -> Self {
        FlashLog { f, g }
    }

    fn rd32(&mut self, off: u32) -> u32 {
        u32::from_be_bytes([self.f.rd(off), self.f.rd(off + 1), self.f.rd(off + 2), self.f.rd(off + 3)])
    }

    /// The sequence of sector `i` when its header is whole.
    fn seq(&mut self, i: usize) -> Option<u32> {
        let b = self.g.sectors[i];
        (self.rd32(b + 0x10) == MAGIC && self.rd32(b + 0x14) == VERSION).then(|| self.rd32(b + 0x18))
    }

    /// The sector holding the log: the one with a header, the later one when both have.
    fn active(&mut self) -> Option<usize> {
        match (self.seq(0), self.seq(1)) {
            (None, None) => None,
            (Some(_), None) => Some(0),
            (None, Some(_)) => Some(1),
            (Some(a), Some(b)) => Some(if b.wrapping_sub(a) as i32 > 0 { 1 } else { 0 }),
        }
    }

    /// The entry at `at` in the sector based at `base`; `None` at the end of the log or at bytes that are not an entry.
    fn entry(&mut self, base: u32, at: u32) -> Option<Entry> {
        let b0 = self.f.rd(base + at);
        if b0 == ERASED || (b0 >> 5) & 3 != 0 || b0 & 15 == 0 {
            return None;
        }
        let (key, val) = (u32::from(b0 & 15), u32::from(self.f.rd(base + at + 1)));
        let size = size_of(key as usize, val as usize);
        (val as usize <= MAX_VALUE && at + size <= self.g.size).then_some(Entry { at, size, live: b0 & VALID != 0, key, val })
    }

    fn name_is(&mut self, base: u32, e: &Entry, name: &[u8]) -> bool {
        e.key as usize == name.len() && name.iter().enumerate().all(|(i, &c)| self.f.rd(base + e.at + 2 + i as u32).eq_ignore_ascii_case(&c))
    }

    fn value_is(&mut self, base: u32, e: &Entry, value: &[u8]) -> bool {
        e.val as usize == value.len() && value.iter().enumerate().all(|(i, &c)| self.f.rd(base + e.at + 2 + e.key + i as u32) == c)
    }

    /// The end of the log, and the last live entry that has `name`.
    fn scan(&mut self, base: u32, name: &[u8]) -> (u32, Option<Entry>) {
        let (mut at, mut found) = (FIRST, None);
        while let Some(e) = self.entry(base, at) {
            at += e.size;
            if e.live && self.name_is(base, &e, name) {
                found = Some(e);
            }
        }
        (at, found)
    }

    fn erased(&mut self, from: u32, n: u32) -> bool {
        (0..n).all(|i| self.f.rd(from + i) == ERASED)
    }

    /// Program an entry at `to`: everything after its first byte, then the first, so a cut leaves what reads as the end of the log.
    fn put(&mut self, to: u32, key: &[u8], value: &[u8]) -> bool {
        let mut b = [0u8; 2 + MAX_KEY + MAX_VALUE];
        b[0] = VALID | key.len() as u8;
        b[1] = value.len() as u8;
        b[2..2 + key.len()].copy_from_slice(key);
        b[2 + key.len()..2 + key.len() + value.len()].copy_from_slice(value);
        let n = 2 + key.len() + value.len();
        self.f.program(to + 1, &b[1..n]) && self.f.program(to, &b[..1])
    }

    fn header(&mut self, base: u32, seq: u32) -> bool {
        let mut w = [0u8; 8];
        w[..4].copy_from_slice(&VERSION.to_be_bytes());
        w[4..].copy_from_slice(&seq.to_be_bytes());
        self.f.program(base + 0x14, &w) && self.f.program(base + 0x10, &MAGIC.to_be_bytes())
    }

    /// Sector `from` into the other one, without `name`'s entries and with `name`=`value` last; the header goes on last.
    fn compact(&mut self, from: usize, name: &[u8], value: &[u8]) -> bool {
        let (src, dst) = (self.g.sectors[from], self.g.sectors[1 - from]);
        let seq = self.seq(from).unwrap_or(0);
        let mut need = size_of(name.len(), value.len());
        let mut at = FIRST;
        while let Some(e) = self.entry(src, at) {
            at += e.size;
            if e.live && !self.name_is(src, &e, name) {
                need += e.size;
            }
        }
        if FIRST + need > self.g.size || !self.f.erase(dst) {
            return false;
        }
        let (mut at, mut to) = (FIRST, FIRST);
        while let Some(e) = self.entry(src, at) {
            at += e.size;
            if !e.live || self.name_is(src, &e, name) {
                continue;
            }
            let (mut k, mut v) = ([0u8; MAX_KEY], [0u8; MAX_VALUE]);
            for i in 0..e.key as usize {
                k[i] = self.f.rd(src + e.at + 2 + i as u32);
            }
            for i in 0..e.val as usize {
                v[i] = self.f.rd(src + e.at + 2 + e.key + i as u32);
            }
            if !self.put(dst + to, &k[..e.key as usize], &v[..e.val as usize]) {
                return false;
            }
            to += e.size;
        }
        self.put(dst + to, name, value) && self.header(dst, seq.wrapping_add(1))
    }

    /// Both sectors hold nothing: a pair with other bytes in it is not ours to erase.
    fn blank(&mut self) -> bool {
        let ([a, b], n) = (self.g.sectors, self.g.size);
        self.erased(a, n) && self.erased(b, n)
    }

    /// A blank log (neither header there) gets a first header in sector 0.
    fn format(&mut self) -> bool {
        let [a, b] = self.g.sectors;
        self.f.erase(a) && self.f.erase(b) && self.header(a, 1)
    }

    /// Set `name` to `value`. False when the name or value cannot be kept (too long, not ASCII, empty name) or the part failed.
    pub fn set(&mut self, name: &[u8], value: &[u8]) -> bool {
        let ok = |s: &[u8]| s.iter().all(|&c| (1..128).contains(&c));
        if name.is_empty() || name.len() > MAX_KEY || value.len() > MAX_VALUE || !ok(name) || !ok(value) {
            return false;
        }
        let i = match self.active() {
            Some(i) => i,
            None if self.blank() && self.format() => 0,
            None => return false,
        };
        let base = self.g.sectors[i];
        let (end, old) = self.scan(base, name);
        if let Some(e) = &old {
            if self.value_is(base, e, value) {
                return true;
            }
        }
        let n = size_of(name.len(), value.len());
        // a torn append left bytes past the end of the log: the next compaction drops them
        if end + n > self.g.size || !self.erased(base + end, n) {
            return self.compact(i, name, value);
        }
        if !self.put(base + end, name, value) {
            return false;
        }
        match old {
            Some(e) => {
                let b0 = self.f.rd(base + e.at) & !VALID;
                self.f.program(base + e.at, &[b0])
            }
            None => true,
        }
    }
}

impl<F: LogFlash> Store for FlashLog<F> {
    fn load(&mut self, env: &mut Env) {
        let Some(i) = self.active() else { return };
        let base = self.g.sectors[i];
        let mut at = FIRST;
        while let Some(e) = self.entry(base, at) {
            at += e.size;
            if !e.live {
                continue;
            }
            let (mut k, mut v) = ([0u8; MAX_KEY], [0u8; MAX_VALUE]);
            for j in 0..e.key as usize {
                k[j] = self.f.rd(base + e.at + 2 + j as u32);
            }
            for j in 0..e.val as usize {
                v[j] = self.f.rd(base + e.at + 2 + e.key + j as u32);
            }
            // a later live entry of the same name is the newer: an append whose old entry was not yet cancelled
            env.set(&k[..e.key as usize], &v[..e.val as usize]);
        }
    }

    fn save(&mut self, _env: &Env, name: &[u8], value: &[u8]) -> bool {
        self.set(name, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    const SIZE: u32 = 0x400;

    /// Four sectors: SGI's pair first, then ours. The power goes after `cut` more operations (a programmed byte or an erase); the
    /// erase it interrupts has cleared the first half of its sector.
    #[derive(Clone)]
    struct Sim {
        mem: Vec<u8>,
        cut: Option<usize>,
        ops: usize,
        erases: usize,
    }

    impl Sim {
        fn new() -> Sim {
            let mut mem = vec![ERASED; 4 * SIZE as usize];
            // SGI's active log sector: a header and an entry
            mem[0x10..0x14].copy_from_slice(b"PLOG");
            mem[0x14..0x18].copy_from_slice(&1u32.to_be_bytes());
            mem[0x100..0x10f].copy_from_slice(b"\x8c\x01ForceConsole1");
            Sim { mem, cut: None, ops: 0, erases: 0 }
        }

        fn spend(&mut self) -> bool {
            match &mut self.cut {
                Some(0) => false,
                c => {
                    if let Some(c) = c {
                        *c -= 1;
                    }
                    self.ops += 1;
                    true
                }
            }
        }
    }

    impl LogFlash for Sim {
        fn rd(&mut self, off: u32) -> u8 {
            self.mem[off as usize]
        }
        fn program(&mut self, off: u32, data: &[u8]) -> bool {
            for (i, &d) in data.iter().enumerate() {
                if !self.spend() {
                    return false;
                }
                let m = &mut self.mem[off as usize + i];
                assert_eq!(*m & d, d, "a bit would go from 0 to 1 at {:#x}", off as usize + i);
                *m &= d;
            }
            true
        }
        fn erase(&mut self, off: u32) -> bool {
            if !self.spend() {
                self.mem[off as usize..(off + SIZE / 2) as usize].fill(ERASED);
                return false;
            }
            self.mem[off as usize..(off + SIZE) as usize].fill(ERASED);
            self.erases += 1;
            true
        }
    }

    const G: Geometry = Geometry { sectors: [2 * SIZE, 3 * SIZE], size: SIZE };

    fn log(sim: Sim) -> FlashLog<Sim> {
        FlashLog::new(sim, G)
    }

    fn all(l: &mut FlashLog<Sim>) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut env = Env::new();
        l.load(&mut env);
        let mut v: Vec<_> = env.iter().map(|(n, v)| (n.to_vec(), v.to_vec())).collect();
        v.sort();
        v
    }

    fn pair(n: &str, v: &str) -> (Vec<u8>, Vec<u8>) {
        (n.as_bytes().to_vec(), v.as_bytes().to_vec())
    }

    const PATH: &str = "scsi(0)disk(0)rdisk(0)partition(1)\\WINNT40\\osloader.exe";

    #[test]
    fn a_variable_set_is_there_after_a_restart_under_any_spelling() {
        let mut l = log(Sim::new());
        assert!(l.set(b"OSLOADER", PATH.as_bytes()));
        let mut again = log(l.f.clone());
        let mut env = Env::new();
        again.load(&mut env);
        assert_eq!(env.get(b"osloader"), Some(PATH.as_bytes()));
    }

    #[test]
    fn a_blank_log_loads_nothing_and_the_first_set_starts_it() {
        let mut l = log(Sim::new());
        assert_eq!(all(&mut l), vec![]);
        assert!(l.set(b"COUNTDOWN", b"10"));
        assert_eq!(&l.f.mem[(2 * SIZE) as usize + 0x10..][..4], b"NTVL");
        assert_eq!(all(&mut l), vec![pair("COUNTDOWN", "10")]);
    }

    #[test]
    fn only_the_names_the_stage_keeps_are_logged_under_any_spelling() {
        assert!(is_logged(b"countdown") && is_logged(b"FWSEARCHPATH"));
        assert!(!is_logged(b"OSMODE") && !is_logged(b"LASTKNOWNGOOD") && !is_logged(b"OSLOADER"));
    }

    #[test]
    fn a_pair_that_holds_other_bytes_is_never_erased() {
        let mut sim = Sim::new();
        sim.mem[(3 * SIZE) as usize + 0x200] = 0x42;
        let mut l = log(sim);
        assert!(!l.set(b"COUNTDOWN", b"10"));
        assert_eq!(l.f.erases, 0);
        assert_eq!(l.f.mem[(3 * SIZE) as usize + 0x200], 0x42);
    }

    #[test]
    fn a_new_value_replaces_the_old_and_an_equal_one_writes_nothing() {
        let mut l = log(Sim::new());
        assert!(l.set(b"AUTOLOAD", b"YES") && l.set(b"LOADIDENTIFIER", b"Windows NT"));
        assert!(l.set(b"autoload", b"NO"));
        let mut env = Env::new();
        l.load(&mut env);
        assert_eq!(env.iter().count(), 2);
        assert_eq!((env.get(b"AutoLoad"), env.get(b"LoadIdentifier")), (Some(&b"NO"[..]), Some(&b"Windows NT"[..])));
        let before = l.f.ops;
        assert!(l.set(b"LOADIDENTIFIER", b"Windows NT"));
        assert_eq!(l.f.ops, before);
    }

    #[test]
    fn a_full_sector_moves_the_live_entries_to_the_other_and_the_header_makes_it_active() {
        let mut l = log(Sim::new());
        for i in 0..90 {
            assert!(l.set(b"COUNTDOWN", format!("{i}").as_bytes()), "{i}");
        }
        assert!(l.set(b"AUTOLOAD", b"YES"));
        assert!(l.f.erases > 2, "it never had to compact");
        assert_eq!(all(&mut l), vec![pair("AUTOLOAD", "YES"), pair("COUNTDOWN", "89")]);
        let now = l.active().unwrap();
        assert!(l.seq(now).unwrap() > 1);
        assert_eq!(all(&mut log(l.f.clone())), vec![pair("AUTOLOAD", "YES"), pair("COUNTDOWN", "89")]);
    }

    #[test]
    fn nothing_outside_the_two_sectors_is_ever_touched() {
        let mut l = log(Sim::new());
        let sgi = l.f.mem[..(2 * SIZE) as usize].to_vec();
        for name in ["OSLOADER", "OSLOADPARTITION", "OSLOADFILENAME", "OSLOADOPTIONS", "SYSTEMPARTITION", "AUTOLOAD", "COUNTDOWN",
                     "LASTKNOWNGOOD", "LOADIDENTIFIER"] {
            for round in 0..6 {
                assert!(l.set(name.as_bytes(), format!("multi(0)disk(0)rdisk(0)partition({round})").as_bytes()));
            }
        }
        assert_eq!(&l.f.mem[..(2 * SIZE) as usize], &sgi[..]);
    }

    #[test]
    fn what_cannot_be_kept_is_refused_and_changes_nothing() {
        let mut l = log(Sim::new());
        let before = l.f.mem.clone();
        assert!(!l.set(b"", b"x"));
        assert!(!l.set(b"SIXTEENCHARSNAME", b"x"));
        assert!(!l.set(b"A", &[b'x'; 128]));
        assert!(!l.set(b"A", b"caf\xc3\xa9"));
        assert!(!l.set(b"A", b"a\0b"));
        assert_eq!(l.f.mem, before);
        assert!(l.set(b"FIFTEENCHARSNAM", &[b'x'; 127]));
    }

    #[test]
    fn a_log_that_cannot_hold_the_new_entry_even_when_compacted_is_left_as_it_was() {
        let mut l = log(Sim::new());
        for n in [b"A".as_slice(), b"B", b"C", b"D", b"E"] {
            assert!(l.set(n, &[b'v'; 127]));
        }
        let before = all(&mut l);
        assert!(!l.set(b"F", &[b'w'; 127]));
        assert_eq!(all(&mut l), before);
    }

    /// Too little room left for any set below: each one compacts.
    fn about_to_compact() -> Sim {
        let mut l = log(Sim::new());
        assert!(l.set(b"OSLOADER", PATH.as_bytes()));
        let mut i = 0;
        loop {
            let base = l.g.sectors[l.active().unwrap()];
            if SIZE - l.scan(base, b"").0 < 20 {
                return l.f;
            }
            assert!(l.set(b"COUNTDOWN", format!("{i}").as_bytes()));
            i += 1;
        }
    }

    /// Power cut after every operation of a set, compaction included: what is read back is the state before the set or the state
    /// after it, never a mixture, a set that reported success is there, and the log takes the next set.
    #[test]
    fn a_power_cut_at_any_operation_leaves_the_old_value_or_the_new() {
        let mut fresh = log(Sim::new());
        for i in 0..6 {
            assert!(fresh.set(b"COUNTDOWN", format!("{i}").as_bytes()));
        }
        assert!(fresh.set(b"OSLOADER", PATH.as_bytes()));
        for (what, base) in [("fresh", fresh.f.clone()), ("full", about_to_compact())] {
            let before = all(&mut log(base.clone()));
            for name in [&b"COUNTDOWN"[..], b"OSLOADER", b"LASTKNOWNGOOD"] {
                let mut ran = log(Sim { ops: 0, ..base.clone() });
                assert!(ran.set(name, b"changed"));
                let (after, total) = (all(&mut ran), ran.f.ops);
                assert!(what != "full" || ran.f.erases > base.erases, "the full log did not compact");
                for cut in 0..=total {
                    let mut l = log(Sim { cut: Some(cut), ..base.clone() });
                    let done = l.set(name, b"changed");
                    let mut back = log(Sim { cut: None, ..l.f.clone() });
                    let got = all(&mut back);
                    assert!(got == before || got == after, "{what} {name:?} cut {cut} of {total}: {got:?}");
                    assert!(!done || got == after, "{what} {name:?} cut {cut}: reported done, not there");
                    assert!(back.set(name, b"again"), "{what} {name:?} cut {cut}: next set");
                    assert!(all(&mut back).contains(&(name.to_vec(), b"again".to_vec())));
                }
            }
        }
    }

    #[test]
    fn a_torn_append_is_skipped_and_dropped_by_the_next_compaction() {
        let mut l = log(Sim::new());
        assert!(l.set(b"AUTOLOAD", b"YES"));
        // an entry's key and value programmed, its first byte not: it reads as the end of the log
        let at = (2 * SIZE + FIRST) as usize + 16;
        l.f.mem[at + 1..at + 12].copy_from_slice(b"\x03COUNTDOWN\x00".get(..11).unwrap());
        assert_eq!(all(&mut l), vec![pair("AUTOLOAD", "YES")]);
        assert!(l.set(b"COUNTDOWN", b"10"));
        assert_eq!(all(&mut l), vec![pair("AUTOLOAD", "YES"), pair("COUNTDOWN", "10")]);
        assert_eq!(l.active(), Some(1), "the torn bytes were compacted away, not written over");
    }

    #[test]
    fn two_live_entries_of_a_name_read_as_the_newer() {
        let mut l = log(Sim::new());
        assert!(l.set(b"AUTOLOAD", b"YES"));
        // a cut between the append and the cancel of the old entry
        let base = (2 * SIZE) as usize;
        let at = base + FIRST as usize + 16;
        l.f.mem[at] = VALID | 8;
        l.f.mem[at + 1] = 2;
        l.f.mem[at + 2..at + 12].copy_from_slice(b"AUTOLOADNO");
        assert_eq!(all(&mut l), vec![pair("AUTOLOAD", "NO")]);
        assert!(l.set(b"AUTOLOAD", b"YES"));
        assert_eq!(all(&mut l), vec![pair("AUTOLOAD", "YES")]);
    }
}
