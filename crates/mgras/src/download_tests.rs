//! A model of the XIO board's host-interface group and the GE ports, driven through every byte-lane rule. The images are synthetic.
use crate::download::*;
use crate::loader::*;
use crate::ucode::*;
use cmd_core::Stall;
use mmio::{Io, Lane};
use std::vec;
use std::vec::Vec;

const BASE: u64 = 0x1_0000_0000;
const CONFIG: u32 = 0x11000;
const GIO: u32 = 0x11008;
const SYNC: u32 = 0x20200;
const RAM: u32 = 0x50000;
const GE_PORTS: [(u32, u32); 2] = [(0x58040, 0x58044), (0x58048, 0x5804c)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev {
    Config(u32),
    Gio(u32),
    Ram(usize, u32),
    /// Engine, data (false) or address (true) port, value, and the engine-select field of the configuration word at the time.
    Port(u32, bool, u32, u32),
    Stall(u32),
    /// A read of the probe's first or second answer word.
    Answer(u32),
}

struct Board {
    lane: Lane,
    config: u32,
    gio: u32,
    ram: Vec<u32>,
    log: Vec<Ev>,
    busy: u32,
    busy_polls: u32,
    stuck: bool,
    corrupt: Option<usize>,
    reads_of_other: Vec<u32>,
    bdvers2: u32,
    /// What the probe's answer word reads.
    answer: u32,
}

impl Board {
    fn new(lane: Lane, config: u32) -> Board {
        Board { lane, config, gio: 0x765b_900f, ram: vec![0; 6144], log: Vec::new(), busy: 0, busy_polls: 2, stuck: false, corrupt: None, reads_of_other: Vec::new(), bdvers2: 3 << 29 | 2 << 24, answer: 0 }
    }

    fn off(&self, pa: u64, bytes: u8) -> u32 {
        assert_eq!(bytes, 4, "every register here is a 32-bit access");
        (self.lane.addr(pa, 4) - BASE) as u32
    }

    fn port(off: u32) -> Option<(u32, bool)> {
        GE_PORTS.iter().enumerate().find_map(|(e, &(d, a))| if off == d { Some((e as u32, false)) } else if off == a { Some((e as u32, true)) } else { None })
    }
}

impl Io for Board {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let off = self.off(pa, bytes);
        let v = match off {
            CONFIG => self.config,
            GIO => self.gio,
            0x72488 => self.bdvers2,
            0x28000 => {
                self.log.push(Ev::Answer(0));
                0
            }
            0x28004 => {
                self.log.push(Ev::Answer(1));
                self.answer
            }
            SYNC => {
                if self.stuck || self.busy > 0 {
                    self.busy = self.busy.saturating_sub(1);
                    1
                } else {
                    0
                }
            }
            o if (RAM..RAM + 4 * 6144).contains(&o) => {
                let i = ((o - RAM) / 4) as usize;
                self.ram[i] ^ if self.corrupt == Some(i) { 1 } else { 0 }
            }
            o => {
                self.reads_of_other.push(o);
                0
            }
        };
        self.lane.wire32(v) as u64
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let off = self.off(pa, bytes);
        let v = self.lane.wire32(v as u32);
        match off {
            CONFIG => {
                self.config = v;
                self.log.push(Ev::Config(v));
            }
            GIO => {
                self.gio = v;
                self.log.push(Ev::Gio(v));
            }
            o if (RAM..RAM + 4 * 6144).contains(&o) => {
                let i = ((o - RAM) / 4) as usize;
                // the RAM keeps 24 bits
                self.ram[i] = v & 0x00ff_ffff;
                self.log.push(Ev::Ram(i, v));
            }
            o => {
                let (e, addr) = Board::port(o).unwrap_or_else(|| panic!("a store to {o:#x} is not part of the load"));
                self.busy = self.busy_polls;
                self.log.push(Ev::Port(e, addr, v, (self.config >> 4) & 3));
            }
        }
    }

    fn sync(&mut self) {}
}

impl Stall for Board {
    fn stall_us(&mut self, us: u32) {
        self.log.push(Ev::Stall(us));
    }
}

const LANES: [Lane; 3] = [Lane::Through, Lane::Xor4, Lane::Reversed];

fn hq_file() -> Vec<u8> {
    (0..HQ_IMAGE_BYTES / 4).flat_map(|i| (0xab00_0000u32 | (i as u32 * 7 + 1)).to_be_bytes()).collect()
}

fn ge_file() -> Vec<u8> {
    (0..GE_IMAGE_BYTES).map(|i| (i * 31 + 5) as u8).collect()
}

fn run(lane: Lane, config: u32, ge_count: u32, trim: u32, tweak: impl FnOnce(&mut Board)) -> (Board, Result<Loaded, Failure>) {
    let (hq, ge) = (hq_file(), ge_file());
    let d = Download { hq: HqImage::parse(&hq).unwrap(), ge: GeImage::parse(&ge).unwrap(), ge_count, trim };
    let mut b = Board::new(lane, config);
    tweak(&mut b);
    let r = download(&mut b, lane, BASE, &d);
    (b, r)
}

fn ports_of(b: &Board, engine: u32) -> Vec<(bool, u32)> {
    b.log.iter().filter_map(|e| if let Ev::Port(en, a, v, _) = *e { (en == engine).then_some((a, v)) } else { None }).collect()
}

#[test]
fn the_host_interface_program_goes_to_the_ram_in_file_order_and_reads_back() {
    for lane in LANES {
        let (b, r) = run(lane, 0x108c, 1, 0x9b61, |_| {});
        let r = r.unwrap();
        assert_eq!((r.hq_words, r.ge_lines, r.engines, r.ge_verified), (5120, 0xE800, 1, false));
        let stores: Vec<(usize, u32)> = b.log.iter().filter_map(|e| if let Ev::Ram(i, v) = *e { Some((i, v)) } else { None }).collect();
        assert_eq!(stores.len(), 5120);
        let words: Vec<u32> = (0..5120u32).map(|i| 0xab00_0000 | (i * 7 + 1)).collect();
        assert!(stores.iter().enumerate().all(|(n, &(i, v))| i == n && v == words[n]), "{lane:?}");
        assert_eq!(b.ram[0], 1, "the RAM keeps 24 bits");
    }
}

#[test]
fn the_stall_bit_is_on_before_the_first_ram_word_and_start_clears_it_with_the_engine_count_ored_in() {
    let (mut b, r) = run(Lane::Through, 0x0084, 2, 0x9b61, |_| {});
    r.unwrap();
    let first_ram = b.log.iter().position(|e| matches!(e, Ev::Ram(..))).unwrap();
    assert_eq!(b.log[0], Ev::Config(0x008c));
    assert!(first_ram > 0);
    assert_eq!(b.config, 0x008c, "the engine select and the stall are put back as found");
    start(&mut b, Lane::Through, BASE, 2);
    assert_eq!(b.config, (0x008c | 2) & !8);
    assert_eq!(b.log.last(), Some(&Ev::Config(0x0086)));
}

#[test]
fn a_board_already_stalled_is_not_rewritten_before_the_load() {
    let (b, r) = run(Lane::Through, 0x108c, 1, 0x9b61, |_| {});
    r.unwrap();
    let before_ram = &b.log[..b.log.iter().position(|e| matches!(e, Ev::Ram(..))).unwrap()];
    assert!(before_ram.is_empty());
}

#[test]
fn each_engine_is_selected_then_bypassed_then_given_the_program_through_its_own_ports() {
    let (b, r) = run(Lane::Through, 0x108c, 2, 0x493, |_| {});
    r.unwrap();
    let line0 = &ge_file()[..12];
    let w = |i: usize| u32::from_be_bytes([line0[i], line0[i + 1], line0[i + 2], line0[i + 3]]);
    for engine in 0..2 {
        let p = ports_of(&b, engine);
        // address 0x200000, then every line's three words, line 0 again after its own address write, then the three start pairs
        let mut want = vec![(true, 0x20_0000u32)];
        for l in ge_file().chunks_exact(12) {
            for i in [0, 4, 8] {
                want.push((false, u32::from_be_bytes([l[i], l[i + 1], l[i + 2], l[i + 3]])));
            }
        }
        want.extend([(true, 0x20_0000), (false, w(0)), (false, w(4)), (false, w(8))]);
        want.extend([(true, 0x4_0010), (false, 0x100), (true, 0x4_0018), (false, 0x493), (true, 0x4_0000), (false, 1)]);
        assert_eq!(p.len(), want.len(), "engine {engine}");
        assert!(p == want, "engine {engine}'s stream differs");
    }
    // the engine-select field was 2 for engine 0's stores and 3 for engine 1's
    for e in &b.log {
        if let Ev::Port(engine, _, _, sel) = *e {
            assert_eq!(sel, 2 + engine);
        }
    }
}

#[test]
fn the_bypass_bit_goes_on_for_25_us_before_a_port_store_and_the_words_are_put_back_at_the_end() {
    let (b, r) = run(Lane::Through, 0x108c, 1, 0x9b61, |_| {});
    r.unwrap();
    let bypass = b.log.iter().position(|e| *e == Ev::Gio(0x765b_900f | 0x40)).unwrap();
    assert_eq!(b.log[bypass + 1], Ev::Stall(25));
    let first_port = b.log.iter().position(|e| matches!(e, Ev::Port(..))).unwrap();
    assert!(first_port > bypass + 1);
    let n = b.log.len();
    assert_eq!(b.log[n - 2..], [Ev::Config(0x108c), Ev::Gio(0x765b_900f)]);
    assert_eq!((b.config, b.gio), (0x108c, 0x765b_900f));
}

#[test]
fn a_one_engine_board_touches_only_engine_0() {
    let (b, r) = run(Lane::Through, 0x108c, 1, 0x9b61, |_| {});
    assert_eq!(r.unwrap().engines, 1);
    assert!(ports_of(&b, 1).is_empty());
    assert!(!ports_of(&b, 0).is_empty());
}

#[test]
fn every_store_to_a_ge_port_waits_for_the_sync_fifo_and_nothing_else_is_read() {
    let (b, r) = run(Lane::Through, 0x108c, 1, 0x9b61, |b| b.busy_polls = 3);
    r.unwrap();
    // each of the 3 * 0xE800 + 12 stores was followed by polls until the busy count ran out: nothing is left busy
    assert_eq!(b.busy, 0);
    assert!(b.reads_of_other.is_empty(), "{:?}", b.reads_of_other);
}

#[test]
fn a_ram_word_that_reads_back_wrong_stops_the_load_before_any_engine_and_leaves_the_stall_set() {
    for lane in LANES {
        let (b, r) = run(lane, 0x0084, 2, 0x9b61, |b| b.corrupt = Some(100));
        assert_eq!(r, Err(Failure { outcome: Outcome::HqVerify, detail: 1 }));
        assert!(b.log.iter().all(|e| !matches!(e, Ev::Port(..) | Ev::Gio(_))));
        assert_eq!(b.config, 0x008c);
    }
}

#[test]
fn a_sync_fifo_that_never_empties_gives_up_at_the_bound_restores_the_words_and_starts_nothing() {
    let (b, r) = run(Lane::Through, 0x108c, 2, 0x9b61, |b| b.stuck = true);
    assert_eq!(r, Err(Failure { outcome: Outcome::Timeout, detail: 0 }));
    assert_eq!(ports_of(&b, 0).len(), 1, "the first store was the last");
    assert!(ports_of(&b, 1).is_empty());
    assert_eq!((b.config, b.gio), (0x108c, 0x765b_900f));
    // the stall bit was never cleared
    assert!(b.log.iter().all(|e| !matches!(e, Ev::Config(c) if c & 8 == 0)));
}

/// Files by NT path, and the paths asked for in order.
struct Fs {
    files: Vec<(std::string::String, Vec<u8>)>,
    asked: Vec<std::string::String>,
}

impl Files for Fs {
    fn read(&mut self, path: &[u16], buf: &mut [u8]) -> Result<usize, u32> {
        let p = std::string::String::from_utf16(path).unwrap();
        self.asked.push(p.clone());
        let (_, data) = self.files.iter().find(|(n, _)| *n == p).ok_or(0xc000_0034u32)?;
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Ok(n)
    }
}

fn listing_file(base: u32, size: u32) -> Vec<u8> {
    let mut v = vec![0u8; 59_000];
    v[..4].copy_from_slice(&0x0003_0003u32.to_be_bytes());
    v[896..900].copy_from_slice(&base.to_be_bytes());
    v[900..904].copy_from_slice(&size.to_be_bytes());
    for (at, w) in [(820, 0x6c0u32), (824, 0x740), (1024, 0x943), (1028, 0x9df), (1032, 0xa7b)] {
        v[at..at + 4].copy_from_slice(&w.to_be_bytes());
    }
    v
}

fn fs(names: Names) -> Fs {
    let d = "\\SystemRoot\\ucode\\";
    let path = |n: &str| std::format!("{d}{}", n.replace('/', "\\"));
    Fs { files: vec![(path(names.hq), hq_file()), (path(names.ge11), ge_file()), (path(names.listing), listing_file(0xb27, 0x1833))], asked: Vec::new() }
}

fn request(rev: u32) -> Request {
    let dir: Vec<u16> = "\\SystemRoot\\ucode".encode_utf16().collect();
    let mut buf = [0u8; 600];
    let n = Request::encode(&dir, rev, &mut buf).unwrap();
    Request::parse(&buf[..n]).unwrap()
}

fn go(b: &mut Board, fs: &mut Fs, rev: u32) -> LoadReply {
    let (mut hq, mut ge, mut li, mut pr, mut bl) = (vec![0u8; HQ_BUFFER_BYTES], vec![0u8; GE_BUFFER_BYTES], vec![0u8; LISTING_BUFFER_BYTES], vec![0u8; PROBE_BUFFER_BYTES], vec![0u8; BLOCKS_BUFFER_BYTES]);
    let lane = b.lane;
    load_ucode(b, lane, BASE, fs, Buffers { hq: &mut hq, ge: &mut ge, listing: &mut li, probe: &mut pr, blocks: &mut bl }, &request(rev))
}

const HQ4: Names = Names { ge11: "ge11_revB_HQ4.bin", hq: "hq3_revB_HQ4.bin", listing: "MGRAS/hq3_revB_HQ4.u" };

#[test]
fn an_octane_board_loads_from_the_files_its_product_names_and_the_program_is_started() {
    for lane in LANES {
        let mut b = Board::new(lane, 0x108c);
        let mut f = fs(HQ4);
        let r = go(&mut b, &mut f, 2);
        assert_eq!(
            r,
            LoadReply { outcome: 0, hq_words: 5120, ge_lines: 0xE800, context_base: 0xb27, context_size: 0x1833, contexts: 7, tables: [0x6c0, 0x740, 0x943, 0x9df, 0xa7b], ge_revision: 2, engines: 2, ..LoadReply::default() },
            "{lane:?}"
        );
        assert_eq!(f.asked, ["\\SystemRoot\\ucode\\hq3_revB_HQ4.bin", "\\SystemRoot\\ucode\\ge11_revB_HQ4.bin", "\\SystemRoot\\ucode\\MGRAS\\hq3_revB_HQ4.u", "\\SystemRoot\\ucode\\gltable.bin"]);
        assert_eq!(b.config, (0x108c | 2) & !8, "started");
        assert_eq!(ports_of(&b, 1).len(), ports_of(&b, 0).len());
    }
}

#[test]
fn a_solid_impact_board_with_a_revision_2_engine_takes_the_rev_b_files() {
    let mut b = Board::new(Lane::Through, 0x108c);
    b.bdvers2 = 1 << 29 | 1 << 24;
    let names = Names { ge11: "ge11_revB.bin", hq: "hq3_revB.bin", listing: "MGRAS/hq3_revB.u" };
    let mut f = fs(names);
    assert_eq!(go(&mut b, &mut f, 2).outcome, 0);
    assert_eq!(f.asked.len(), 4, "the three files, then the optional table file");
    assert_eq!(ports_of(&b, 0)[ports_of(&b, 0).len() - 3], (false, 0x9b61));
}

#[test]
fn a_revision_above_2_sends_the_other_trim_word() {
    let mut b = Board::new(Lane::Through, 0x108c);
    let mut f = fs(HQ4);
    assert_eq!(go(&mut b, &mut f, 3).outcome, 0);
    let p = ports_of(&b, 0);
    assert_eq!(p[p.len() - 3], (false, 0x493));
}

#[test]
fn nothing_is_written_when_the_board_the_revision_a_file_or_the_request_is_refused() {
    let none = |r: LoadReply, outcome: Outcome, b: &Board| {
        assert_eq!(r.outcome, outcome as u32);
        assert!(b.log.is_empty(), "{outcome:?} wrote {:?}", &b.log[..b.log.len().min(3)]);
    };
    let mut b = Board::new(Lane::Through, 0x108c);
    b.bdvers2 = 3 << 24;
    let r = go(&mut b, &mut fs(HQ4), 2);
    none(r, Outcome::GioBoard, &b);
    let mut b = Board::new(Lane::Through, 0x108c);
    b.bdvers2 = 3 << 29;
    let r = go(&mut b, &mut fs(HQ4), 2);
    none(r, Outcome::NoGeometryEngine, &b);
    for unknown in [0xff, u32::MAX] {
        let mut b = Board::new(Lane::Through, 0x108c);
        let mut f = fs(HQ4);
        let r = go(&mut b, &mut f, unknown);
        none(r, Outcome::GeRevisionUnknown, &b);
        assert_eq!(f.asked, ["\\SystemRoot\\ucode\\gevers.bin"], "only the probe program is asked for, and it is not there");
    }
}

#[test]
fn a_file_that_is_missing_or_wrong_is_refused_before_the_host_interface_program_is_written() {
    // the host-interface image is read first and would be written first: a bad GE file or listing must stop it
    let cases: [(usize, &str, u32, Outcome, u32); 6] = [
        (0, "missing", 1, Outcome::FileUnreadable, 0xc000_0034),
        (1, "missing", 2, Outcome::FileUnreadable, 0xc000_0034),
        (2, "missing", 3, Outcome::FileUnreadable, 0xc000_0034),
        (1, "short", 0, Outcome::GeImageSize, 0),
        (1, "blank", 0, Outcome::GeImageBlank, 0),
        (2, "tag", 0, Outcome::ListingTag, 0),
    ];
    for (which, what, file, outcome, detail) in cases {
        let mut f = fs(HQ4);
        match what {
            "missing" => {
                f.files.remove(which);
            }
            "short" => f.files[which].1.truncate(GE_IMAGE_BYTES - 12),
            "blank" => f.files[which].1.iter_mut().for_each(|x| *x = 0),
            _ => f.files[which].1[3] = 9,
        }
        let mut b = Board::new(Lane::Through, 0x108c);
        let r = go(&mut b, &mut f, 2);
        assert_eq!(r, LoadReply { outcome: outcome as u32, file, detail, ..LoadReply::default() }, "{what} {which}");
        assert!(b.log.is_empty(), "{what} {which} wrote to the board");
    }
}

#[test]
fn a_host_interface_image_of_the_wrong_size_is_refused_and_a_long_one_reads_as_long() {
    for len in [HQ_IMAGE_BYTES - 4, HQ_IMAGE_BYTES + 4] {
        let mut f = fs(HQ4);
        f.files[0].1.resize(len, 1);
        let mut b = Board::new(Lane::Through, 0x108c);
        assert_eq!(go(&mut b, &mut f, 2).outcome, Outcome::HqImageSize as u32);
        assert!(b.log.is_empty());
    }
}

#[test]
fn a_read_back_mismatch_is_reported_with_its_count_and_the_program_stays_stalled() {
    let mut b = Board::new(Lane::Through, 0x0084);
    b.corrupt = Some(7);
    let r = go(&mut b, &mut fs(HQ4), 2);
    assert_eq!((r.outcome, r.detail), (Outcome::HqVerify as u32, 1));
    assert_eq!(b.config & 8, 8);
}

#[test]
fn a_request_round_trips_and_a_bad_one_is_refused() {
    let r = request(5);
    assert_eq!((r.ge_revision, r.dir().len()), (5, "\\SystemRoot\\ucode".len()));
    let dir: Vec<u16> = "\\a".encode_utf16().collect();
    let mut buf = [0u8; 64];
    let n = Request::encode(&dir, 2, &mut buf).unwrap();
    let ok = &buf[..n];
    assert!(Request::parse(ok).is_ok());
    assert_eq!(Request::parse(&ok[..11]).unwrap_err(), Outcome::BadRequest);
    assert_eq!(Request::parse(&ok[..n - 2]).unwrap_err(), Outcome::BadRequest, "directory cut short");
    let mut v = ok.to_vec();
    v[0] = 2;
    assert_eq!(Request::parse(&v).unwrap_err(), Outcome::BadRequest);
    let mut v = ok.to_vec();
    v[8] = 3;
    assert_eq!(Request::parse(&v).unwrap_err(), Outcome::BadRequest, "odd byte count");
    let mut v = ok.to_vec();
    v[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(Request::parse(&v).unwrap_err(), Outcome::BadRequest, "no directory");
    let long = vec![0x41u16; MAX_DIR_CHARS + 1];
    assert_eq!(Request::encode(&long, 2, &mut [0u8; 1024]), None);
    let mut v = vec![0u8; 12 + 2 * (MAX_DIR_CHARS + 1)];
    v[0..4].copy_from_slice(&1u32.to_le_bytes());
    v[8..12].copy_from_slice(&(2 * (MAX_DIR_CHARS as u32 + 1)).to_le_bytes());
    assert_eq!(Request::parse(&v).unwrap_err(), Outcome::BadRequest, "directory too long");
}

fn probe_file() -> Vec<u8> {
    (0..PROBE_BYTES).map(|i| (i * 13 + 7) as u8).collect()
}

fn probe(lane: Lane, ge_count: u32, answer: u32, tweak: impl FnOnce(&mut Board)) -> (Board, Option<u32>) {
    let file = probe_file();
    let p = ProbeProgram::parse_with(&file, &file_core::sha256::sha256(&file)).unwrap();
    let mut b = Board::new(lane, 0x108c);
    b.answer = answer;
    tweak(&mut b);
    let r = probe_revision(&mut b, lane, BASE, ge_count, &p);
    (b, r)
}

#[test]
fn the_probe_runs_its_64_lines_with_the_first_trim_then_waits_13_us_and_reads_the_low_byte_of_the_second_word() {
    for lane in LANES {
        let (b, r) = probe(lane, 1, 0xabcd_0003, |_| {});
        assert_eq!(r, Some(3), "{lane:?}");
        let p = ports_of(&b, 0);
        // address, 64 lines of three words, line 0 again, the three start pairs
        assert_eq!(p.len(), 1 + 64 * 3 + 1 + 3 + 6);
        assert_eq!(p[p.len() - 4..p.len() - 2], [(true, 0x4_0018), (false, 0x9b61)]);
        let at = b.log.iter().position(|e| *e == Ev::Stall(13)).unwrap();
        assert_eq!(b.log[at + 1..at + 3], [Ev::Answer(0), Ev::Answer(1)]);
        assert!(b.log[..at].iter().all(|e| !matches!(e, Ev::Answer(_))));
        assert_eq!((b.config, b.gio), (0x108c, 0x765b_900f), "the words are put back");
    }
}

#[test]
fn a_failed_probe_leaves_the_revision_unknown() {
    // the 0xff IRIX stores, and a sync FIFO that never empties
    assert_eq!(probe(Lane::Through, 1, 0x0000_00ff, |_| {}).1, None);
    assert_eq!(probe(Lane::Through, 1, 0x0000_0002, |b| b.stuck = true).1, None);
}

#[test]
fn a_probe_on_a_two_engine_board_runs_on_both() {
    let (b, r) = probe(Lane::Through, 2, 2, |_| {});
    assert_eq!(r, Some(2));
    assert_eq!(ports_of(&b, 0).len(), ports_of(&b, 1).len());
}

#[test]
fn a_probe_file_of_the_wrong_size_or_digest_is_refused() {
    let file = probe_file();
    assert!(ProbeProgram::parse(&file).is_err(), "the real digest is SGI's file's");
    assert!(ProbeProgram::parse_with(&file[..PROBE_BYTES - 1], &file_core::sha256::sha256(&file)).is_err());
    let mut other = file.clone();
    other[5] ^= 1;
    assert!(ProbeProgram::parse_with(&other, &file_core::sha256::sha256(&file)).is_err());
}

fn go_with_probe(b: &mut Board, fs: &mut Fs, digest: &[u8; 32]) -> LoadReply {
    go_with(b, fs, Digests { probe: *digest, blocks: [0; 32] })
}

fn go_with(b: &mut Board, fs: &mut Fs, digests: Digests) -> LoadReply {
    let (mut hq, mut ge, mut li, mut pr, mut bl) = (vec![0u8; HQ_BUFFER_BYTES], vec![0u8; GE_BUFFER_BYTES], vec![0u8; LISTING_BUFFER_BYTES], vec![0u8; PROBE_BUFFER_BYTES], vec![0u8; BLOCKS_BUFFER_BYTES]);
    let lane = b.lane;
    load_ucode_with(b, lane, BASE, fs, Buffers { hq: &mut hq, ge: &mut ge, listing: &mut li, probe: &mut pr, blocks: &mut bl }, &request(u32::MAX), &digests)
}

#[test]
fn an_unknown_revision_is_probed_and_the_files_are_chosen_for_what_it_reads() {
    // a one-engine, one-raster-engine first-generation board: revision 2 picks the rev B files, revision 1 the first
    for (rev, names) in [(2u32, Names { ge11: "ge11_revB.bin", hq: "hq3_revB.bin", listing: "MGRAS/hq3_revB.u" }), (1, Names { ge11: "ge11.bin", hq: "hq3.bin", listing: "MGRAS/hq3.u" })] {
        let mut b = Board::new(Lane::Through, 0x108c);
        b.bdvers2 = 1 << 29 | 1 << 24;
        b.answer = rev;
        let mut f = fs(names);
        f.files.push(("\\SystemRoot\\ucode\\gevers.bin".into(), probe_file()));
        let r = go_with_probe(&mut b, &mut f, &file_core::sha256::sha256(&probe_file()));
        assert_eq!((r.outcome, r.ge_revision), (0, rev));
        assert_eq!(f.asked[0], "\\SystemRoot\\ucode\\gevers.bin");
        assert!(f.asked[1].ends_with(names.hq), "{:?}", f.asked);
    }
}

#[test]
fn a_probe_file_that_is_not_the_one_the_loader_knows_leaves_the_revision_unknown_and_the_board_untouched() {
    let mut b = Board::new(Lane::Through, 0x108c);
    let mut f = fs(HQ4);
    f.files.push(("\\SystemRoot\\ucode\\gevers.bin".into(), probe_file()));
    let r = go(&mut b, &mut f, u32::MAX);
    assert_eq!(r, LoadReply::refused(Outcome::GeRevisionUnknown));
    assert!(b.log.is_empty(), "nothing was stored to the board");
}

#[test]
fn the_librarys_table_file_is_read_after_the_checks_and_noted_in_the_reply_only_at_its_digest() {
    let table: Vec<u8> = (0..BLOCKS_BYTES).map(|i| (i * 5 + 3) as u8).collect();
    let probe = probe_file();
    for (digest, ok) in [(file_core::sha256::sha256(&table), 1u32), ([9; 32], 0)] {
        let mut b = Board::new(Lane::Through, 0x108c);
        b.answer = 2;
        let mut f = fs(HQ4);
        f.files.push(("\\SystemRoot\\ucode\\gevers.bin".into(), probe.clone()));
        f.files.push(("\\SystemRoot\\ucode\\gltable.bin".into(), table.clone()));
        let r = go_with(&mut b, &mut f, Digests { probe: file_core::sha256::sha256(&probe), blocks: digest });
        assert_eq!((r.outcome, r.blocks_ok), (0, ok));
    }
    // no table file: the load still happens
    let mut b = Board::new(Lane::Through, 0x108c);
    let mut f = fs(HQ4);
    let r = go(&mut b, &mut f, 2);
    assert_eq!((r.outcome, r.blocks_ok), (0, 0));
}

#[test]
fn a_loaded_state_answers_its_words_in_order_and_an_unloaded_one_says_nothing_is_running() {
    let reply = LoadReply { outcome: 0, engines: 2, ge_revision: 3, tables: [10, 11, 12, 13, 14], blocks_ok: 1, ..LoadReply::default() };
    let table: Vec<u8> = (0..BLOCKS_BYTES).map(|i| i as u8).collect();
    let st = UcodeState::after(&reply, &table);
    assert_eq!((0..7).map(|i| st.word(i).unwrap()).collect::<Vec<_>>(), [3, 2, 10, 11, 12, 13, 14]);
    assert_eq!(st.word(7), Some(0x0001_0203));
    assert_eq!(st.word(7 + 467), Some(u32::from_be_bytes([0x4c, 0x4d, 0x4e, 0x4f])));
    assert_eq!(st.word(7 + 468), None);
    // the table is kept only when the load found it whole
    let no_table = UcodeState::after(&LoadReply { blocks_ok: 0, ..reply }, &table);
    assert_eq!((no_table.word(0), no_table.blocks), (Some(1), [0; BLOCKS_BYTES]));
    assert_eq!(UcodeState::after(&LoadReply::refused(Outcome::Timeout), &table), UcodeState::NONE);
    assert_eq!(UcodeState::NONE.word(0), Some(0));
}
