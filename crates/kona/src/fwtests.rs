use crate::fw::{self, plan, File, Files, Options, ReadFault};
use crate::fw::{Error, LoadError};
use crate::lanes::Lanes;
use crate::xg::hip;
use crate::Pipe;
use kona_defs::hip::{host_arm_address, host_arm_ctrl, host_arm_data, host_arm_data_incr, host_arm_unstall, host_reset, host_tfifo_hi};
use mmio::{Io, Lane};
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

const BASE: u64 = 0x2000_b000_000;
const AIF_BASE: u32 = 0x0c00_0000;
const DATA_BASE: u32 = 0x0404_0260;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev {
    Reset(u32),
    Ctrl(u32),
    Addr(u32),
    Data(u32),
    Tfifo(u32),
    Unstall(u32),
}

/// The pipe's ARM port: an address register, a data port that stores at it, and the data port that stores and advances.
struct Port {
    lane: Lane,
    ev: Vec<Ev>,
    ptr: u32,
    mem: BTreeMap<u32, u32>,
    writes: usize,
}

impl Port {
    fn new(lane: Lane) -> Self {
        Port { lane, ev: Vec::new(), ptr: 0, mem: BTreeMap::new(), writes: 0 }
    }
}

impl Io for Port {
    fn io_read(&mut self, _pa: u64, _bytes: u8) -> u64 {
        0
    }

    fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
        self.writes += 1;
        let off = (if self.lane == Lane::Xor4 { (pa - BASE) ^ 4 } else { pa - BASE }) - crate::xg::HIP;
        let v = self.lane.wire32(v as u32);
        match off {
            host_reset::OFFSET => self.ev.push(Ev::Reset(v)),
            host_arm_ctrl::OFFSET => self.ev.push(Ev::Ctrl(v)),
            host_arm_address::OFFSET => {
                self.ptr = v;
                self.ev.push(Ev::Addr(v));
            }
            host_arm_data::OFFSET => self.ev.push(Ev::Data(v)),
            host_arm_data_incr::OFFSET => {
                self.mem.insert(self.ptr, v);
                self.ptr += 4;
            }
            host_tfifo_hi::OFFSET => self.ev.push(Ev::Tfifo(v)),
            host_arm_unstall::OFFSET => self.ev.push(Ev::Unstall(v)),
            _ => panic!("unexpected register {off:#x}"),
        }
    }

    fn sync(&mut self) {}
}

fn pipe(lane: Lane) -> Pipe {
    Pipe { base: BASE, lanes: Lanes { lane, sys_end: true }, revision: 0, map_entries: 0 }
}

fn pattern(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed)).collect()
}

fn put32(v: &mut [u8], at: usize, w: u32) {
    v[at..at + 4].copy_from_slice(&w.to_be_bytes());
}

/// An AIF-shaped image of made-up bytes: header, read-only part, read-write part, then a debug tail that is not loaded.
fn arm1(ro: u32, rw: u32, zi: u32) -> Vec<u8> {
    let mut v = vec![0u8; 0x80];
    // the reset code's bytes, which the size and base words overwrite
    for (i, b) in v[..0x2c].iter_mut().enumerate() {
        *b = 0xa0 + i as u8;
    }
    put32(&mut v, 12, 0x2c);
    put32(&mut v, 20, ro);
    put32(&mut v, 24, rw);
    put32(&mut v, 28, 0x40);
    put32(&mut v, 32, zi);
    put32(&mut v, 40, AIF_BASE);
    put32(&mut v, 52, DATA_BASE);
    v.extend(pattern((ro + rw) as usize, 1));
    v.extend(pattern(0x40, 2));
    v
}

/// An engine file: a 44-byte header, filler, then chunks {word, length, bytes} and a zero-length terminator, then a table.
fn engine(magic: u32, chunks: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let start = 0x31;
    let mut body = Vec::new();
    for (a, bytes) in chunks {
        body.extend(a.to_be_bytes());
        body.extend((bytes.len() as u32).to_be_bytes());
        body.extend(bytes);
    }
    body.extend([0u8; 8]);
    let mut v = vec![0u8; start];
    put32(&mut v, 0, magic);
    put32(&mut v, 12, start as u32);
    put32(&mut v, 16, body.len() as u32);
    v.extend(&body);
    v.extend(pattern(0x30, 3));
    v
}

#[derive(Clone)]
struct Set {
    f: [Vec<u8>; 4],
    reads: u32,
    fail_from: u32,
}

impl Set {
    fn new(arm: Vec<u8>, geif: Vec<u8>, ged: Vec<u8>, ge: Vec<u8>) -> Self {
        Set { f: [arm, geif, ged, ge], reads: 0, fail_from: u32::MAX }
    }

    fn small() -> Self {
        Set::new(
            arm1(0x48, 0x1c, 0x20),
            pattern(2048, 4),
            engine(0x4591_0003, &[(0, pattern(0x20, 5)), (0x1000, pattern(0x10, 6))]),
            engine(0x4593_0003, &[(0, pattern(0x28, 7)), (0x24000, pattern(0x14, 8))]),
        )
    }

    fn idx(f: File) -> usize {
        File::ALL.iter().position(|&x| x == f).unwrap()
    }
}

impl Files for Set {
    fn len(&mut self, f: File) -> u32 {
        self.f[Set::idx(f)].len() as u32
    }

    fn read_at(&mut self, f: File, off: u32, buf: &mut [u8]) -> Result<(), ReadFault> {
        self.reads += 1;
        if self.reads > self.fail_from {
            return Err(ReadFault);
        }
        let v = &self.f[Set::idx(f)];
        let end = off as usize + buf.len();
        buf.copy_from_slice(v.get(off as usize..end).ok_or(ReadFault)?);
        Ok(())
    }
}

fn mem_bytes(p: &Port, arm: u32, len: usize) -> Vec<u8> {
    (0..len / 4).flat_map(|i| p.mem[&(arm + 4 * i as u32)].to_be_bytes()).collect()
}

#[test]
fn layout_of_the_shipped_sizes_matches_the_documented_addresses() {
    // sizes of IRIX 6.5.30m's files, made-up contents (kona devices/hip "Firmware load into the pipe's memories")
    let mut set = Set::new(
        arm1(0x40248, 0x27c7c, 0x2d4fc),
        pattern(2048, 1),
        engine(0x4591_0003, &[(0, pattern(0xe8c, 2)), (0x1000, pattern(0x840, 3))]),
        engine(0x4593_0003, &[(0, pattern(0x22ad0, 4)), (0x24000, pattern(0x947dc, 5))]),
    );
    let p = plan(&mut set, Options::default()).unwrap();
    let got: Vec<(u32, u32)> = p.sections().iter().map(|s| (s.arm, s.len)).collect();
    assert_eq!(
        got,
        [
            (0x400_0000, 0x40248),
            (0x404_0260, 0x27c7c),
            (0x406_7edc, 0x2d4fc),
            (0, 0x2c),
            (0x409_54b8, 2048),
            (0x409_5cb8, 0xe8c),
            (0x409_6b44, 0x840),
            (0x409_7384, 0x22ad0),
            (0x40b_9e54, 0x947dc),
        ]
    );
    assert_eq!(p.directory_arm, 0x409_53d8);
}

#[test]
fn directory_words() {
    let mut set = Set::small();
    let p = plan(&mut set, Options::default()).unwrap();
    let d = &p.directory;
    assert_eq!(d.len(), 56);
    assert_eq!(&d[..4], &[0, 15, 5, 0x82]);
    assert!(d[4..16].iter().all(|&w| w == 0));
    let at = p.directory_arm + 4 * 56;
    // geif, then the distributor's two chunks, then the engines' two: tag, ARM address, value, length
    assert_eq!(&d[16..20], &[0x4592, at, 0, 2048]);
    assert_eq!(&d[20..24], &[0x4591, at + 2048, 0, 0x20]);
    assert_eq!(&d[24..28], &[0x4591, at + 2048 + 0x20, 0x1000, 0x10]);
    assert_eq!(&d[28..32], &[0x4593, at + 2048 + 0x30, 0, 0x28]);
    assert_eq!(&d[32..36], &[0x4593, at + 2048 + 0x58, 0x24000 / 3, 0x14]);
    assert!(d[36..].iter().all(|&w| w == 0));
}

#[test]
fn options_reach_the_directory_header() {
    let mut set = Set::small();
    let p = plan(&mut set, Options { occmask: 3, flags: 0x22 }).unwrap();
    assert_eq!((p.directory[1], p.directory[3]), (3, 0x22));
}

#[test]
fn load_writes_the_irix_order_and_the_unstall_last() {
    let mut set = Set::small();
    let mut port = Port::new(Lane::Through);
    fw::load(&mut port, &pipe(Lane::Through), &mut set, Options::default()).unwrap();
    let p = plan(&mut Set::small(), Options::default()).unwrap();
    let mut want = vec![Ev::Reset(1), Ev::Reset(0), Ev::Ctrl(1), Ev::Addr(0x20_0050), Ev::Data(1)];
    want.extend(p.sections().iter().map(|s| Ev::Addr(s.arm)));
    want.push(Ev::Addr(p.directory_arm));
    want.extend([Ev::Tfifo(5), Ev::Addr(0x20_0050), Ev::Data(0), Ev::Ctrl(0), Ev::Unstall(1)]);
    assert_eq!(port.ev, want);
}

#[test]
fn load_stores_every_section_and_the_directory_word_for_word() {
    let mut set = Set::small();
    let want = set.clone();
    let mut port = Port::new(Lane::Through);
    fw::load(&mut port, &pipe(Lane::Through), &mut set, Options::default()).unwrap();
    let p = plan(&mut Set::small(), Options::default()).unwrap();
    for s in p.sections() {
        let expect = match s.fill {
            fw::Fill::Zero => vec![0u8; s.len as usize],
            fw::Fill::File => want.f[Set::idx(s.file)][s.src as usize..(s.src + s.len) as usize].to_vec(),
        };
        assert_eq!(mem_bytes(&port, s.arm, s.len as usize), expect, "{:?} at {:#x}", s.file, s.arm);
    }
    let dir: Vec<u32> = (0..56).map(|i| port.mem[&(p.directory_arm + 4 * i)]).collect();
    assert_eq!(dir, p.directory);
    // the header is not loaded: ARM 0 holds the file's first 0x2c bytes and nothing past them
    assert_eq!(mem_bytes(&port, 0, 0x2c), want.f[0][..0x2c]);
    assert!(!port.mem.contains_key(&0x2c));
}

#[test]
fn the_image_is_the_same_under_every_lane_rule() {
    let mut images = Vec::new();
    for lane in [Lane::Through, Lane::Xor4, Lane::Reversed] {
        let mut port = Port::new(lane);
        fw::load(&mut port, &pipe(lane), &mut Set::small(), Options::default()).unwrap();
        images.push((port.mem, port.ev));
    }
    assert_eq!(images[0], images[1]);
    assert_eq!(images[0], images[2]);
}

#[test]
fn the_loader_reads_the_header_of_a_little_endian_and_a_big_endian_word_alike() {
    // 0x12345678 in the file is stored as that number, not byte-swapped twice
    let mut set = Set::small();
    set.f[0][0x80..0x84].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
    let mut port = Port::new(Lane::Through);
    fw::load(&mut port, &pipe(Lane::Through), &mut set, Options::default()).unwrap();
    assert_eq!(port.mem[&0x400_0000], 0x1234_5678);
}

/// Every refusal leaves the pipe untouched.
fn refused(mut set: Set) -> Error {
    let mut port = Port::new(Lane::Through);
    let e = fw::load(&mut port, &pipe(Lane::Through), &mut set, Options::default()).unwrap_err();
    assert_eq!(port.writes, 0, "a refused load wrote a register");
    match e {
        LoadError::Refused(e) => e,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_missing_or_short_file_is_refused_before_any_write() {
    for (i, f) in File::ALL.iter().enumerate() {
        let mut set = Set::small();
        set.f[i].truncate(8);
        assert_eq!(refused(set), Error::Short(*f), "{f:?}");
    }
    let mut set = Set::small();
    set.f[0].truncate(0x80 + 0x48);
    assert_eq!(refused(set), Error::Short(File::Arm1));
    let mut set = Set::small();
    set.f[1].truncate(2047);
    assert_eq!(refused(set), Error::Short(File::Geif));
}

#[test]
fn a_wrong_header_is_refused() {
    let mut set = Set::small();
    put32(&mut set.f[0], 40, 0x0800_0000);
    assert_eq!(refused(set), Error::Header(File::Arm1));
    let mut set = Set::small();
    set.f[2][0] ^= 1;
    assert_eq!(refused(set), Error::Header(File::Ged1b));
    let mut set = Set::small();
    // an engine file where the distributor's belongs
    set.f[2] = set.f[3].clone();
    assert_eq!(refused(set), Error::Header(File::Ged1b));
    let mut set = Set::small();
    set.f[1].push(0);
    assert_eq!(refused(set), Error::Header(File::Geif));
}

#[test]
fn a_malformed_chunk_list_is_refused() {
    // runs past the code area
    let mut set = Set::small();
    let at = 0x31 + 4;
    put32(&mut set.f[3], at, 0x1000_0000);
    assert_eq!(refused(set), Error::Chunk(File::Ge11));
    // not whole words
    let mut set = Set::small();
    put32(&mut set.f[2], 0x31 + 4, 0x1e);
    assert_eq!(refused(set), Error::Chunk(File::Ged1b));
    // an engine address that a third cannot give
    let mut set = Set::small();
    put32(&mut set.f[3], 0x31, 0x24001);
    assert_eq!(refused(set), Error::Chunk(File::Ge11));
    // no chunk at all
    let mut set = Set::small();
    set.f[3] = engine(0x4593_0003, &[]);
    assert_eq!(refused(set), Error::Chunk(File::Ge11));
    // no terminator before the code area ends
    let mut set = Set::small();
    let size = u32::from_be_bytes(set.f[2][16..20].try_into().unwrap());
    put32(&mut set.f[2], 16, size - 8);
    assert_eq!(refused(set), Error::Chunk(File::Ged1b));
    // a code area longer than the file
    let mut set = Set::small();
    put32(&mut set.f[2], 16, 0x10_0000);
    assert_eq!(refused(set), Error::Short(File::Ged1b));
}

#[test]
fn more_sections_than_the_directory_holds_are_refused() {
    let many: Vec<(u32, Vec<u8>)> = (0..5).map(|i| (i * 3, pattern(8, i as u8))).collect();
    let mut set = Set::small();
    set.f[2] = engine(0x4591_0003, &many);
    set.f[3] = engine(0x4593_0003, &many);
    assert_eq!(refused(set), Error::Layout);
}

#[test]
fn a_read_fault_found_while_checking_leaves_the_pipe_alone() {
    let mut set = Set::small();
    set.fail_from = 6;
    assert!(matches!(refused(set), Error::Read(_)));
}

#[test]
fn a_read_fault_mid_load_leaves_the_arm_stalled() {
    let mut set = Set::small();
    let mut probe = set.clone();
    plan(&mut probe, Options::default()).unwrap();
    // fail on the first read after the checks finish
    set.fail_from = probe.reads;
    let mut port = Port::new(Lane::Through);
    let e = fw::load(&mut port, &pipe(Lane::Through), &mut set, Options::default()).unwrap_err();
    assert!(matches!(e, LoadError::Aborted(Error::Read(_))), "{e:?}");
    assert!(port.ev.contains(&Ev::Ctrl(1)));
    assert!(!port.ev.iter().any(|e| matches!(e, Ev::Unstall(_) | Ev::Tfifo(_))));
}

#[test]
fn the_zero_area_is_stored_as_zeros_over_dirty_memory() {
    let mut port = Port::new(Lane::Through);
    for i in 0..8 {
        port.mem.insert(0x404_027c + 4 * i, 0xdead_beef);
    }
    fw::load(&mut port, &pipe(Lane::Through), &mut Set::small(), Options::default()).unwrap();
    assert!((0..8).all(|i| port.mem[&(0x404_027c + 4 * i)] == 0));
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn the_path_joins_directory_and_name_with_one_backslash() {
    let mut out = [0u16; 64];
    let n = fw::path(&utf16("\\SystemRoot\\System32"), File::Ged1b, &mut out).unwrap();
    assert_eq!(&out[..n], &utf16("\\SystemRoot\\System32\\ged1b.u")[..]);
    let n = fw::path(&utf16("\\SystemRoot\\System32\\"), File::Arm1, &mut out).unwrap();
    assert_eq!(&out[..n], &utf16("\\SystemRoot\\System32\\arm1.u")[..]);
    assert_eq!(fw::path(&utf16("\\SystemRoot\\System32"), File::Ge11, &mut out[..24]), None);
}

#[test]
fn the_registers_are_the_hip_ones() {
    // the offsets the load writes, against the window the XG layout puts them in
    assert_eq!(hip(host_arm_unstall::OFFSET), crate::xg::HIP + 0x328);
    assert_eq!(hip(host_arm_data_incr::OFFSET), crate::xg::HIP + 0x3f8);
}
