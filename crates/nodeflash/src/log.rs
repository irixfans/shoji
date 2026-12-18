//! NT's boot-variable log ([`arcfw::flashlog`]) on the node flash: the AMD part behind arcfw's byte-wise `LogFlash`.
use arcfw::flashlog::{FlashLog, Geometry, LogFlash};

use crate::driver::{self, Bus, Part, Unit};
use crate::install::{identify, Layout};

/// Why a log was not opened.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The layout has no pair of sectors to give it.
    NoLog,
    /// The part did not answer as the stock PROM's probe accepts.
    UnknownPart,
}

/// The part as bytes: a read takes the unit holding the byte, a program is padded to whole units with what they already hold.
pub struct PartLog<'a, B: Bus> {
    b: &'a mut B,
    part: Part,
}

/// The log on `l`'s sector pair, after the part has been identified.
pub fn open<'a, B: Bus>(b: &'a mut B, l: &Layout) -> Result<FlashLog<PartLog<'a, B>>, Refused> {
    let sectors = l.log.ok_or(Refused::NoLog)?;
    identify(b, l).map_err(|_| Refused::UnknownPart)?;
    Ok(FlashLog::new(PartLog { b, part: l.part }, Geometry { sectors, size: l.part.sector_bytes }))
}

impl<B: Bus> PartLog<'_, B> {
    fn unit(&mut self, at: u32) -> u16 {
        self.b.read(at / self.part.unit.bytes())
    }

    /// The bytes of the unit that holds offset `at`.
    fn unit_bytes(&mut self, at: u32) -> [u8; 2] {
        let v = self.unit(at);
        match self.part.unit {
            Unit::Byte => [v as u8, 0],
            Unit::Word16 => v.to_be_bytes(),
        }
    }
}

impl<B: Bus> LogFlash for PartLog<'_, B> {
    fn rd(&mut self, off: u32) -> u8 {
        let v = self.unit_bytes(off);
        v[(off % self.part.unit.bytes()) as usize]
    }

    fn program(&mut self, off: u32, data: &[u8]) -> bool {
        let n = self.part.unit.bytes();
        let mut at = off;
        let end = off + data.len() as u32;
        while at < end {
            let start = at - at % n;
            // bytes outside `data` keep what the part holds, so programming them changes nothing
            let mut unit = self.unit_bytes(start);
            for i in 0..n {
                if (off..end).contains(&(start + i)) {
                    unit[i as usize] = data[(start + i - off) as usize];
                }
            }
            if driver::program(self.b, &self.part, start, &unit[..n as usize]).is_err() || driver::verify(self.b, &self.part, start, &unit[..n as usize]).is_err() {
                return false;
            }
            at = start + n;
        }
        true
    }

    fn erase(&mut self, off: u32) -> bool {
        let s = self.part.sector_bytes;
        off % s == 0 && driver::erase_sector(self.b, &self.part, off / s).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::Little;
    use crate::install::{IP27, IP35};
    use crate::model::{LeCpuWindow, Model};
    use alloc::vec::Vec;
    use arcfw::env::{Env, Store};

    /// The Origin 300's shape (16-bit units, CFI probe) with 1 KiB sectors, the log in the last two.
    fn small(unit: Unit) -> Layout {
        let part = match unit {
            Unit::Word16 => Part { unit, unlock0: 0x555, unlock1: 0x2aa, sector_bytes: 0x400, sectors: 16 },
            Unit::Byte => Part { unit, unlock0: 0x5555, unlock1: 0x2aaa, sector_bytes: 0x400, sectors: 16 },
        };
        Layout { part, log: Some([14 * 0x400, 15 * 0x400]), ..if unit == Unit::Word16 { IP35 } else { IP27 } }
    }

    fn all(m: &mut Model, l: &Layout) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut env = Env::new();
        open(m, l).unwrap().load(&mut env);
        let mut v: Vec<_> = env.iter().map(|(n, v)| (n.to_vec(), v.to_vec())).collect();
        v.sort();
        v
    }

    fn pair(n: &str, v: &str) -> (Vec<u8>, Vec<u8>) {
        (n.as_bytes().to_vec(), v.as_bytes().to_vec())
    }

    #[test]
    fn the_origin_300_has_a_pair_past_its_code_area_and_the_origin_200_none() {
        let [a, b] = IP35.log.unwrap();
        assert!(a >= IP35.code_sectors * IP35.part.sector_bytes && b + IP35.part.sector_bytes <= IP35.part.size() && b - a == IP35.part.sector_bytes);
        assert_eq!(open(&mut Model::blank(IP27.part), &IP27).err(), Some(Refused::NoLog));
    }

    #[test]
    fn a_part_the_stock_prom_would_not_accept_is_never_written() {
        let l = small(Unit::Byte);
        let mut m = Model::blank(l.part);
        m.ids = (0x99, 0x99);
        let Err(e) = open(&mut m, &Layout { log: Some([14 * 0x400, 15 * 0x400]), ..l }) else { panic!("opened") };
        assert_eq!(e, Refused::UnknownPart);
        assert!(m.cycles.iter().all(|c| matches!(c, crate::model::Cycle::Command(..))), "only the probe was issued");
    }

    #[test]
    fn a_variable_is_there_after_the_power_comes_back_on_both_part_shapes() {
        for unit in [Unit::Word16, Unit::Byte] {
            let l = small(unit);
            let mut m = Model::blank(l.part);
            let mut log = open(&mut m, &l).unwrap();
            assert!(log.set(b"COUNTDOWN", b"7") && log.set(b"FWSEARCHPATH", b"scsi(0)disk(1)rdisk(0)partition(1)") && log.set(b"COUNTDOWN", b"30"));
            // the part's bytes are all that is kept: a new model over them is the next boot
            let mut next = Model::with_contents(l.part, m.mem.clone());
            assert_eq!(all(&mut next, &l), [pair("COUNTDOWN", "30"), pair("FWSEARCHPATH", "scsi(0)disk(1)rdisk(0)partition(1)")], "{unit:?}");
        }
    }

    /// What a little-endian processor drives: a doubleword store at eight times the unit address, reversed.
    #[test]
    fn the_log_works_through_a_little_endian_cpus_window() {
        let l = small(Unit::Word16);
        let mut m = Model::blank(l.part);
        {
            let mut bus = Little(LeCpuWindow::new(&mut m));
            let mut log = open(&mut bus, &l).unwrap();
            assert!(log.set(b"COUNTDOWN", b"5") && log.set(b"LOADIDENTIFIER", b"Windows NT Workstation Version 4.00"));
            drop(log);
            assert_eq!(bus.0.refused, 0);
        }
        assert_eq!(all(&mut Model::with_contents(l.part, m.mem.clone()), &l), [pair("COUNTDOWN", "5"), pair("LOADIDENTIFIER", "Windows NT Workstation Version 4.00")]);
    }

    #[test]
    fn nothing_outside_the_pair_is_written() {
        let l = small(Unit::Word16);
        let mut m = Model::blank(l.part);
        m.mem[..0x400].fill(0x5a);
        let before = m.mem[..14 * 0x400].to_vec();
        let mut log = open(&mut m, &l).unwrap();
        for i in 0..40 {
            assert!(log.set(b"COUNTDOWN", alloc::format!("{i}").as_bytes()));
        }
        assert_eq!(m.mem[..14 * 0x400], before[..]);
    }

    /// Power cut at one write cycle in three through the first set of a value, a set that fills a sector and compacts into the
    /// other, and a set after it: the part reads as before the set or after it, a set that reported done is there, and the next set
    /// takes.
    #[test]
    fn a_power_cut_in_any_cycle_leaves_the_old_value_or_the_new() {
        for unit in [Unit::Word16, Unit::Byte] {
            let l = small(unit);
            let mut base = Model::blank(l.part);
            {
                let mut log = open(&mut base, &l).unwrap();
                assert!(log.set(b"FWSEARCHPATH", b"scsi(0)disk(1)rdisk(0)partition(1)"));
            }
            // the part as it was just before the set that has to compact
            let mut full = base.clone();
            for i in 0..100 {
                let snapshot = full.clone();
                let seen = full.cycles.len();
                assert!(open(&mut full, &l).unwrap().set(b"COUNTDOWN", alloc::format!("{i:03}").as_bytes()));
                if full.cycles[seen..].iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))) {
                    full = snapshot;
                    break;
                }
            }
            for (what, start) in [("fresh", base), ("filled", full)] {
                let before = all(&mut start.clone(), &l);
                let mut ran = start.clone();
                assert!(open(&mut ran, &l).unwrap().set(b"COUNTDOWN", b"changed"));
                let (after, total) = (all(&mut ran.clone(), &l), ran.cycles.len() - start.cycles.len());
                assert!(after.contains(&pair("COUNTDOWN", "changed")), "{what}");
                let erased = ran.cycles[start.cycles.len()..].iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_)));
                assert_eq!(erased, what == "filled", "{unit:?} {what}: the compaction is in the filled run only");
                for cut in (0..=total).step_by(3) {
                    let mut m = start.clone();
                    m.power_loss_after = Some(start.cycles.len() + cut);
                    let done = open(&mut m, &l).map(|mut g| g.set(b"COUNTDOWN", b"changed")).unwrap_or(false);
                    m.power_on();
                    let mut back = Model::with_contents(l.part, m.mem.clone());
                    let got = all(&mut back, &l);
                    assert!(got == before || got == after, "{unit:?} {what} cut {cut} of {total}: {got:?}");
                    assert!(!done || got == after, "{unit:?} {what} cut {cut}: reported done, not there");
                    assert!(open(&mut back, &l).unwrap().set(b"COUNTDOWN", b"again"), "{unit:?} {what} cut {cut}: next set");
                    assert!(all(&mut back, &l).contains(&pair("COUNTDOWN", "again")));
                }
            }
        }
    }
}
