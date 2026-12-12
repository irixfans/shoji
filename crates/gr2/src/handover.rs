//! Everything the HAL's text head needs before its first `reset`: the user's files checked, the board reached and probed,
//! and the timing set that matches its monitor. A refusal says which part failed, and nothing is written to the board
//! past the graphics reset until the probe word reads back.
use crate::bringup::{Bus, Data, Vc1Load, CLOCK_BELOW_4};
use crate::image::{Checker, Image, Known, CONSOLE_KNOWN};
use crate::probe::{probe, probe_lane, Board, ProbeError};
use crate::timing::{self, Rate, Timing};
use crate::Window;
use gr2_defs::hq2;
use crate::Lane;

/// The bytes of the files the stage staged, as slices of its memory.
#[derive(Clone, Copy, Debug)]
pub struct Staged<'a> {
    pub console_hq2: &'a [u8],
    pub console_ge7: &'a [u8],
    pub timing_60hz: &'a [u8],
    pub timing_72hz: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A console image or the timing file for the monitor is absent.
    NoFiles,
    /// The console pair is not a listed one, or is damaged.
    Console(crate::image::Error),
    /// The slot does not answer the probe word.
    NoBoard,
    /// No byte-lane rule, or more than one, settled.
    Lane,
    Probe(ProbeError),
    /// The timing file is not the set the monitor code takes.
    Timing(timing::Error),
    /// The monitor code has no built-in timing set.
    Monitor { code: u8 },
    /// The board's screen is not the one the stage described (only 1280 by 1024 is known).
    Screen { width: u16, height: u16 },
}

/// A board reached and ready for [`crate::text::TextHead`]: the window with its lane rule, what the probe found and the
/// checked data. It holds slices of the stage's memory, so the head built from it lives as long as they do.
pub struct Prepared<'a> {
    pub win: Window,
    pub board: Board,
    hq2: Image<'a>,
    ge7: Image<'a>,
    loads: [Vc1Load<'a>; 4],
    clock: [u8; 17],
    clock_len: usize,
}

impl<'a> Prepared<'a> {
    /// Resets the board, finds its lane rule and probes it, and checks the user's files against the listed console pairs.
    pub fn new<B: Bus>(bus: &mut B, base: u64, width: u32, height: u32, files: Staged<'a>) -> Result<Self, Refusal> {
        Self::with_known(&CONSOLE_KNOWN, bus, base, width, height, files)
    }

    /// As [`Prepared::new`] against `known` images; a refusal is also reported through [`Bus::note`], since the HAL has no
    /// other way to say why its screen stayed dark.
    pub fn with_known<B: Bus>(known: &[Known], bus: &mut B, base: u64, width: u32, height: u32, files: Staged<'a>) -> Result<Self, Refusal> {
        Self::check(known, bus, base, width, height, files).map_err(|r| {
            bus.note(format_args!("Express board refused: {r:?}"));
            r
        })
    }

    fn check<B: Bus>(known: &[Known], bus: &mut B, base: u64, width: u32, height: u32, files: Staged<'a>) -> Result<Self, Refusal> {
        if files.console_hq2.is_empty() || files.console_ge7.is_empty() {
            return Err(Refusal::NoFiles);
        }
        let (hq2_img, ge7_img, _) = Checker::new(known).pair(files.console_hq2, files.console_ge7).map_err(Refusal::Console)?;
        // The PROM resets the board and probes it straight after; the start resets it again.
        bus.graphics_reset();
        let word = Window { base, lane: Lane::Through };
        if word.rd(bus, hq2::probe_word::OFFSET) != hq2::PROBE_WORD {
            return Err(Refusal::NoBoard);
        }
        let lane = probe_lane(base, bus).ok_or(Refusal::Lane)?;
        let win = Window { base, lane };
        let board = probe(&win, bus).map_err(Refusal::Probe)?;
        if (u32::from(board.width), u32::from(board.height)) != (width, height) {
            return Err(Refusal::Screen { width: board.width, height: board.height });
        }
        let rate = Rate::for_monitor(board.monitor).ok_or(Refusal::Monitor { code: board.monitor })?;
        let file = match rate {
            Rate::Hz60 => files.timing_60hz,
            Rate::Hz72 => files.timing_72hz,
        };
        if file.is_empty() {
            return Err(Refusal::NoFiles);
        }
        let timing = Timing::parse(file, rate).map_err(Refusal::Timing)?;
        let mut clock = [0u8; 17];
        let clock_len = if board.revision >= 4 {
            clock[..7].copy_from_slice(&timing.clock7());
            7
        } else {
            clock = CLOCK_BELOW_4;
            17
        };
        Ok(Prepared { win, board, hq2: hq2_img, ge7: ge7_img, loads: timing.loads(), clock, clock_len })
    }

    /// The data [`crate::bringup::text_start`] takes.
    pub fn data(&self) -> Data<'_> {
        Data { clock: &self.clock[..self.clock_len], vc1: &self.loads, second_board: false, hq2: &self.hq2, ge7: &self.ge7 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{fixture::*, Kind, Release};
    use crate::timing::{fixture::build as timing_file, CLOCK7_60, CLOCK7_72};
    use cmd_core::Stall;
    use mmio::Io;
    use std::collections::BTreeMap;
    use std::vec::Vec;

    const BASE: u64 = 0x1f00_0000;

    /// A revision 4 board whose byte ports answer one lane rule, `hw`, and whose word registers are plain memory.
    struct Rig {
        hw: Lane,
        ports: BTreeMap<u64, u8>,
        mem: BTreeMap<u64, u32>,
        present: bool,
        resets: u32,
        stores: u32,
        notes: Vec<std::string::String>,
    }

    impl Rig {
        fn new(monitor: u8, hw: Lane) -> Self {
            // port 0: revision 4 (inverted) and the monitor code; port 1: back-end 1, 24 bit planes, Z
            let ports = BTreeMap::from([(0x6c000, !4u8 & 0xf | monitor << 4), (0x6c004, 0x31)]);
            Rig { hw, ports, mem: BTreeMap::new(), present: true, resets: 0, stores: 0, notes: Vec::new() }
        }

        fn port(&self, off: u64) -> bool {
            (0x6c000..0x6d000).contains(&off)
        }
    }

    impl Io for Rig {
        // word registers are the same in every lane rule; only the port page follows `hw`
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            let raw = pa - BASE;
            if raw == 0x6a07c {
                return if self.present { 0xdead_beef } else { 0 };
            }
            if self.port(raw) {
                return match self.hw.word() {
                    Some(w) => w.wire32(u32::from(self.ports.get(&(w.addr(pa, 4) - BASE)).copied().unwrap_or(0)) << 24) as u64,
                    // a byte at +3 of the port's word
                    None if bytes == 1 => u64::from(self.ports.get(&(raw - 3)).copied().unwrap_or(0)),
                    None => 0,
                };
            }
            u64::from(self.mem.get(&raw).copied().unwrap_or(0))
        }

        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.stores += 1;
            let raw = pa - BASE;
            if self.port(raw) {
                // only the lane probe's register takes a store; the rest of the port page is read-only or absent
                match self.hw.word() {
                    Some(w) if w.addr(pa, 4) - BASE == 0x6c110 => {
                        self.ports.insert(0x6c110, (w.wire32(v as u32) >> 24) as u8);
                    }
                    None if bytes == 1 && raw == 0x6c113 => {
                        self.ports.insert(0x6c110, v as u8);
                    }
                    _ => {}
                }
            } else {
                self.mem.insert(raw, v as u32);
            }
        }

        fn sync(&mut self) {}
    }

    impl Stall for Rig {
        fn stall_us(&mut self, _: u32) {}
    }

    impl Bus for Rig {
        fn graphics_reset(&mut self) {
            self.resets += 1;
        }
        fn retrace_latch_pulse(&mut self) {}
        fn note(&mut self, why: core::fmt::Arguments<'_>) {
            self.notes.push(std::format!("{why}"));
        }
    }

    struct Files {
        hq2: Vec<u8>,
        ge7: Vec<u8>,
        t60: Vec<u8>,
        t72: Vec<u8>,
        known: [Known; 2],
    }

    impl Files {
        fn new() -> Self {
            let (hq2, ge7) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
            let known = [known_for(Kind::Hq2, Release::PromConsole, &hq2), known_for(Kind::Ge7, Release::PromConsole, &ge7)];
            Files { hq2, ge7, t60: timing_file(Rate::Hz60), t72: timing_file(Rate::Hz72), known }
        }

        fn staged(&self) -> Staged<'_> {
            Staged { console_hq2: &self.hq2, console_ge7: &self.ge7, timing_60hz: &self.t60, timing_72hz: &self.t72 }
        }
    }

    fn prepare<'a>(f: &'a Files, rig: &mut Rig) -> Result<Prepared<'a>, Refusal> {
        Prepared::with_known(&f.known, rig, BASE, 1280, 1024, f.staged())
    }

    #[test]
    fn a_60_hz_monitor_gets_the_60_hz_set_and_its_clock_bytes() {
        let f = Files::new();
        let mut rig = Rig::new(0, Lane::Through);
        let p = prepare(&f, &mut rig).unwrap();
        assert_eq!((p.board.revision, p.board.monitor, p.win.lane, rig.resets), (4, 0, Lane::Through, 1));
        assert_eq!(p.data().clock, CLOCK7_60);
        assert_eq!(p.data().vc1.len(), 4);
        assert!(!p.data().second_board);
    }

    #[test]
    fn a_72_hz_monitor_takes_the_72_hz_file_and_needs_no_other() {
        let mut f = Files::new();
        f.t60.clear();
        let mut rig = Rig::new(1, Lane::Through);
        assert_eq!(prepare(&f, &mut rig).unwrap().data().clock, CLOCK7_72);
        let mut f = Files::new();
        f.t72.clear();
        assert_eq!(prepare(&f, &mut Rig::new(1, Lane::Through)).err(), Some(Refusal::NoFiles));
    }

    #[test]
    fn the_lane_the_board_answers_on_is_the_one_the_window_uses() {
        let f = Files::new();
        for hw in [Lane::Narrow, Lane::Through, Lane::Xor4, Lane::Reversed] {
            let p = prepare(&f, &mut Rig::new(0, hw)).unwrap();
            assert_eq!(p.win.lane, hw);
            assert_eq!(p.board.revision, 4, "the probe read its ports through {hw:?}");
        }
    }

    #[test]
    fn a_slot_with_no_board_is_refused_after_the_reset_and_before_any_store() {
        let f = Files::new();
        let mut rig = Rig::new(0, Lane::Through);
        rig.present = false;
        assert_eq!(prepare(&f, &mut rig).err(), Some(Refusal::NoBoard));
        assert_eq!((rig.resets, rig.stores), (1, 0));
        assert_eq!(rig.notes, ["Express board refused: NoBoard"]);
    }

    #[test]
    fn a_board_that_is_prepared_says_nothing() {
        let mut rig = Rig::new(0, Lane::Through);
        prepare(&Files::new(), &mut rig).unwrap();
        assert!(rig.notes.is_empty());
    }

    #[test]
    fn missing_or_unlisted_console_images_are_refused_before_the_board_is_touched() {
        let f = Files::new();
        let mut rig = Rig::new(0, Lane::Through);
        let none = Staged { console_hq2: &[], ..f.staged() };
        assert_eq!(Prepared::with_known(&f.known, &mut rig, BASE, 1280, 1024, none).err(), Some(Refusal::NoFiles));
        let unlisted = Prepared::with_known(&CONSOLE_KNOWN, &mut rig, BASE, 1280, 1024, f.staged());
        assert!(matches!(unlisted.err(), Some(Refusal::Console(crate::image::Error::NotListed { .. }))));
        assert_eq!((rig.resets, rig.stores), (0, 0));
    }

    #[test]
    fn the_monitor_the_screen_and_the_timing_file_must_each_fit() {
        let f = Files::new();
        assert_eq!(prepare(&f, &mut Rig::new(6, Lane::Through)).err(), Some(Refusal::Probe(ProbeError::MonitorRefused)));
        let r = Prepared::with_known(&f.known, &mut Rig::new(0, Lane::Through), BASE, 1024, 768, f.staged());
        assert_eq!(r.err(), Some(Refusal::Screen { width: 1280, height: 1024 }));
        let mut f = Files::new();
        f.t60[0x3bc + 3] ^= 1;
        assert!(matches!(prepare(&f, &mut Rig::new(0, Lane::Through)).err(), Some(Refusal::Timing(timing::Error::Block { index: 1, .. }))));
        // the 72 Hz file does not stand in for a 60 Hz monitor
        let mut f = Files::new();
        f.t60 = timing_file(Rate::Hz72);
        assert!(matches!(prepare(&f, &mut Rig::new(0, Lane::Through)).err(), Some(Refusal::Timing(_))));
    }
}
