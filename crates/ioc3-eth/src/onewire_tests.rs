extern crate std;
use std::vec;
use std::vec::Vec;

use mmio::Io;

use crate::onewire::*;
use crate::{reg, Bus};

const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x0a, 0xbc, 0xde];

/// An Ethernet-address page as the part holds it: the marker, the address reversed at 5 to 10 and
/// the inverted CRC-16 of the first 11 bytes, low byte first.
fn page(mac: [u8; 6]) -> [u8; 32] {
    let mut p = [0u8; 32];
    p[0] = 0x0a;
    for i in 0..6 {
        p[10 - i] = mac[i];
    }
    let c = !crc16(0, &p[..11]);
    p[11] = c as u8;
    p[12] = (c >> 8) as u8;
    p
}

/// A ROM id with the family byte, a serial and the CRC-8 the part carries.
fn rom(family: u8, serial: u8) -> [u8; 8] {
    let mut r = [family, serial, 0xa5, 0, 0, 0, 0x11, 0];
    r[7] = crc8(&r[..7]);
    r
}

struct Dev {
    rom: [u8; 8],
    page: [u8; 32],
    active: bool,
}

#[derive(PartialEq, Debug)]
enum Mode {
    /// After a reset: the ROM command byte is coming.
    RomCmd,
    /// Search ROM: the bit number and its phase (0 the id bit, 1 its complement, 2 the master's choice).
    Search(usize, u8),
    Match,
    FnCmd,
    Addr,
    Out,
    Idle,
}

/// A MicroLAN master and the parts on its bus, driven bit by bit from the timing fields of each slot as Linux's `sgi_w1` writes them.
/// Every read slot answers the wired-AND of the parts still selected, so Skip ROM with several parts reads as garbage, and Search ROM
/// and Match ROM narrow the selection as the real bus does.
struct Fake {
    enabled: bool,
    devs: Vec<Dev>,
    /// What the master read last, for the done bit and data.
    mcr: u32,
    mode: Mode,
    shifted: u8,
    nbits: u8,
    /// The bytes the master has written in the current phase.
    got: Vec<u8>,
    out: Vec<Vec<u8>>,
    out_bit: usize,
    corrupt_crc: bool,
    /// Every ROM and function command byte the parts decoded, in order.
    commands: Vec<u8>,
    /// The ROM ids Match ROM named, in order.
    matched: Vec<[u8; 8]>,
    slots: u32,
    stalls: u32,
    max_stall: u32,
    never_done: bool,
}

impl Fake {
    fn new(page: [u8; 32]) -> Self {
        Fake::with(vec![Dev { rom: rom(0x91, 1), page, active: true }])
    }

    fn with(devs: Vec<Dev>) -> Self {
        Fake {
            enabled: false,
            devs,
            mcr: 0,
            mode: Mode::Idle,
            shifted: 0,
            nbits: 0,
            got: Vec::new(),
            out: Vec::new(),
            out_bit: 0,
            corrupt_crc: false,
            commands: Vec::new(),
            matched: Vec::new(),
            slots: 0,
            stalls: 0,
            max_stall: 0,
            never_done: false,
        }
    }

    fn slot(&mut self, v: u32) {
        let (pulse, sample) = (v >> 10, v >> 2 & 0xff);
        self.slots += 1;
        let level = if pulse >= 480 {
            // reset: every part holds the line low during presence
            self.mode = Mode::RomCmd;
            self.shifted = 0;
            self.nbits = 0;
            self.got.clear();
            for d in &mut self.devs {
                d.active = true;
            }
            self.devs.is_empty()
        } else if self.devs.iter().all(|d| !d.active) {
            true
        } else if pulse >= 60 {
            assert_eq!(sample, 30, "a zero slot is 80 low and 30 more");
            self.write_bit(false);
            false
        } else {
            assert_eq!((pulse, sample), (6, 13), "a one or read slot is 6 low and 13 more");
            match self.mode {
                Mode::Out => {
                    let at = self.out_bit;
                    self.out_bit += 1;
                    let mut level = true;
                    for (d, o) in self.devs.iter().zip(&self.out) {
                        if d.active {
                            level &= o[at / 8] >> (at % 8) & 1 != 0;
                        }
                    }
                    level
                }
                Mode::Search(n, phase @ (0 | 1)) => {
                    let mut level = true;
                    for d in self.devs.iter().filter(|d| d.active) {
                        let b = d.rom[n / 8] >> (n % 8) & 1 != 0;
                        level &= if phase == 0 { b } else { !b };
                    }
                    self.mode = Mode::Search(n, phase + 1);
                    level
                }
                _ => {
                    self.write_bit(true);
                    true
                }
            }
        };
        self.mcr = 2 | level as u32;
    }

    fn write_bit(&mut self, b: bool) {
        if let Mode::Search(n, 2) = self.mode {
            for d in &mut self.devs {
                d.active &= (d.rom[n / 8] >> (n % 8) & 1 != 0) == b;
            }
            self.mode = if n == 63 { Mode::Idle } else { Mode::Search(n + 1, 0) };
            return;
        }
        self.shifted |= (b as u8) << self.nbits;
        self.nbits += 1;
        if self.nbits < 8 {
            return;
        }
        let byte = self.shifted;
        self.shifted = 0;
        self.nbits = 0;
        match self.mode {
            Mode::RomCmd => {
                self.commands.push(byte);
                self.mode = match byte {
                    0xf0 => Mode::Search(0, 0),
                    0x55 => Mode::Match,
                    // Skip ROM selects every part
                    0xcc => Mode::FnCmd,
                    _ => Mode::Idle,
                };
            }
            Mode::Match => {
                self.got.push(byte);
                if self.got.len() == 8 {
                    let id: [u8; 8] = self.got[..].try_into().unwrap();
                    self.matched.push(id);
                    for d in &mut self.devs {
                        d.active &= d.rom == id;
                    }
                    self.got.clear();
                    self.mode = Mode::FnCmd;
                }
            }
            Mode::FnCmd => {
                self.commands.push(byte);
                self.mode = if byte == 0xc3 { Mode::Addr } else { Mode::Idle };
            }
            Mode::Addr => {
                self.got.push(byte);
                if self.got.len() == 2 {
                    let cmd = [0xc3, self.got[0], self.got[1]];
                    self.out = self
                        .devs
                        .iter()
                        .map(|d| {
                            let mut o = vec![crc8(&cmd)];
                            o.extend_from_slice(&d.page);
                            o.push(crc8(&d.page) ^ self.corrupt_crc as u8);
                            o
                        })
                        .collect();
                    self.out_bit = 0;
                    self.mode = Mode::Out;
                }
            }
            _ => {}
        }
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
        assert_eq!(pa, reg::MLAN, "only the MicroLAN register is read");
        if self.never_done {
            0
        } else {
            self.mcr as u64
        }
    }
    fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
        match pa {
            p if p == reg::GPCR_S => self.enabled |= v & 0x20_0000 != 0,
            p if p == reg::MLAN => {
                assert!(self.enabled, "a slot was started before the pin control routed the MicroLAN");
                self.slot(v as u32)
            }
            _ => panic!("unexpected write at {pa:#x}"),
        }
    }
    fn sync(&mut self) {}
}

impl Bus for Fake {
    fn stall_us(&mut self, us: u32) {
        self.stalls += us;
        self.max_stall = self.max_stall.max(us);
    }
}

#[test]
fn crc8_matches_the_dallas_check_value() {
    // the ROM code in the Maxim application note's CRC example, family 02
    assert_eq!(crc8(&[0x02, 0x1c, 0xb8, 0x01, 0x00, 0x00, 0x00]), 0xa2);
    // the command CRC the stock firmware requires after a plain read of address 0
    assert_eq!(crc8(&[0xf0, 0x00, 0x00]), 0x8d);
}

#[test]
fn page_check_accepts_the_layout_and_reverses_the_address() {
    assert_eq!(station_address(&page(MAC)), Ok(MAC));
}

#[test]
fn page_check_refuses_a_wrong_marker_or_embedded_crc() {
    let mut p = page(MAC);
    p[0] = 0x0b;
    assert_eq!(station_address(&p), Err(Error::NotAddressPage));
    let mut p = page(MAC);
    p[7] ^= 1;
    assert_eq!(station_address(&p), Err(Error::NotAddressPage));
    assert_eq!(station_address(&[0; 32]), Err(Error::NotAddressPage));
}

#[test]
fn reads_the_address_with_search_rom_match_rom_and_read_memory_with_crc() {
    let mut io = Fake::new(page(MAC));
    assert_eq!(read_station_address(&mut io, 0), Ok(MAC));
    assert_eq!(io.commands, [0xf0, 0x55, 0xc3]);
    assert_eq!(io.matched, [rom(0x91, 1)]);
    assert!(io.enabled, "the MicroLAN route is enabled first");
    assert!(io.max_stall <= 50, "no single stall over the 50 microseconds NT allows");
}

/// The Octane's IOC3 bus: the frontplane and power-supply parts answer beside the Ethernet-address part.
#[test]
fn finds_the_ethernet_part_among_three_on_the_bus_and_never_sends_skip_rom() {
    let board = |n| {
        let mut p = [0xff; 32];
        p[0] = 0x0b;
        p[1] = n;
        p
    };
    for order in [[0usize, 1, 2], [1, 0, 2], [2, 1, 0]] {
        let all = [
            Dev { rom: rom(0x91, 7), page: page(MAC), active: true },
            Dev { rom: rom(0x09, 2), page: board(2), active: true },
            Dev { rom: rom(0x09, 200), page: board(3), active: true },
        ];
        let mut all: Vec<Option<Dev>> = all.into_iter().map(Some).collect();
        let mut io = Fake::with(order.iter().map(|&i| all[i].take().unwrap()).collect());
        assert_eq!(read_station_address(&mut io, 0), Ok(MAC), "{order:?}");
        assert!(!io.commands.contains(&0xcc), "Skip ROM would be answered by all three");
        assert_eq!(io.matched.last(), Some(&rom(0x91, 7)), "the part it read is the one Match ROM named last");
    }
}

#[test]
fn skips_a_part_whose_page_is_not_an_address_and_one_of_another_family() {
    let mut other = [0xff; 32];
    other[0] = 0x0b;
    let mut io = Fake::with(vec![
        Dev { rom: rom(0x2d, 1), page: page(MAC), active: true },
        Dev { rom: rom(0x09, 2), page: other, active: true },
        Dev { rom: rom(0x89, 3), page: page(MAC), active: true },
    ]);
    assert_eq!(read_station_address(&mut io, 0), Ok(MAC));
    assert_eq!(io.matched, [rom(0x09, 2), rom(0x89, 3)], "the family 0x2d part was never selected");
}

#[test]
fn a_part_whose_rom_crc_fails_is_not_selected() {
    let mut bad = rom(0x91, 1);
    bad[7] ^= 0x40;
    let mut io = Fake::with(vec![Dev { rom: bad, page: page(MAC), active: true }]);
    assert_eq!(read_station_address(&mut io, 0), Err(Error::Crc));
    assert!(io.matched.is_empty());
}

#[test]
fn a_master_that_never_finishes_a_slot_times_out() {
    let mut io = Fake::new(page(MAC));
    io.never_done = true;
    assert_eq!(read_station_address(&mut io, 0), Err(Error::Timeout));
    assert_eq!(io.slots, 1);
}

#[test]
fn no_part_is_reported_not_guessed() {
    let mut io = Fake::with(Vec::new());
    assert_eq!(read_station_address(&mut io, 0), Err(Error::NoPart));
    assert_eq!(io.slots, 1, "nothing is sent after a reset with no presence");
}

#[test]
fn a_bad_trailing_crc_is_refused() {
    let mut io = Fake::new(page(MAC));
    io.corrupt_crc = true;
    assert_eq!(read_station_address(&mut io, 0), Err(Error::Crc));
}

#[test]
fn a_part_that_is_not_an_address_page_is_refused() {
    let mut p = page(MAC);
    p[0] = 0;
    let mut io = Fake::new(p);
    assert_eq!(read_station_address(&mut io, 0), Err(Error::NotAddressPage));
}

#[test]
fn registers_are_reached_at_the_block_offset() {
    struct Offset(Fake);
    impl Io for Offset {
        fn io_read(&mut self, pa: u64, b: u8) -> u64 {
            self.0.io_read(pa - 0x1000, b)
        }
        fn io_write(&mut self, pa: u64, b: u8, v: u64) {
            self.0.io_write(pa - 0x1000, b, v)
        }
        fn sync(&mut self) {}
    }
    impl Bus for Offset {
        fn stall_us(&mut self, us: u32) {
            self.0.stall_us(us)
        }
    }
    let mut io = Offset(Fake::new(page(MAC)));
    assert_eq!(read_station_address(&mut io, 0x1000), Ok(MAC));
}
