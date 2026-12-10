extern crate std;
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

#[derive(PartialEq, Debug)]
enum State {
    Idle,
    RomCmd,
    FnCmd,
    Addr,
    Out,
}

/// A MicroLAN master and one DS2502-class part, driven bit by bit from the timing fields of each
/// slot as Linux's `sgi_w1` writes them, and answering Skip ROM and Read Memory with CRC.
struct Fake {
    enabled: bool,
    part: bool,
    page: [u8; 32],
    /// What the master read last, for the done bit and data.
    mcr: u32,
    state: State,
    shifted: u8,
    nbits: u8,
    addr: Vec<u8>,
    out: Vec<u8>,
    out_bit: usize,
    corrupt_crc: bool,
    /// Every command byte the part decoded, in order.
    commands: Vec<u8>,
    slots: u32,
    stalls: u32,
    max_stall: u32,
    never_done: bool,
}

impl Fake {
    fn new(page: [u8; 32]) -> Self {
        Fake {
            enabled: false,
            part: true,
            page,
            mcr: 0,
            state: State::Idle,
            shifted: 0,
            nbits: 0,
            addr: Vec::new(),
            out: Vec::new(),
            out_bit: 0,
            corrupt_crc: false,
            commands: Vec::new(),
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
            // reset: a part holds the line low during presence
            self.state = State::RomCmd;
            self.shifted = 0;
            self.nbits = 0;
            self.addr.clear();
            !self.part
        } else if !self.part {
            true
        } else if pulse >= 60 {
            assert_eq!(sample, 30, "a zero slot is 80 low and 30 more");
            self.write_bit(false);
            false
        } else {
            assert_eq!((pulse, sample), (6, 13), "a one or read slot is 6 low and 13 more");
            if self.state == State::Out {
                let b = self.out[self.out_bit / 8] >> (self.out_bit % 8) & 1 != 0;
                self.out_bit += 1;
                b
            } else {
                self.write_bit(true);
                true
            }
        };
        self.mcr = 2 | level as u32;
    }

    fn write_bit(&mut self, b: bool) {
        self.shifted |= (b as u8) << self.nbits;
        self.nbits += 1;
        if self.nbits < 8 {
            return;
        }
        let byte = self.shifted;
        self.shifted = 0;
        self.nbits = 0;
        self.commands.push(byte);
        match self.state {
            State::RomCmd => self.state = if byte == 0xcc { State::FnCmd } else { State::Idle },
            State::FnCmd => self.state = if byte == 0xc3 { State::Addr } else { State::Idle },
            State::Addr => {
                self.addr.push(byte);
                if self.addr.len() == 2 {
                    let cmd = [0xc3, self.addr[0], self.addr[1]];
                    let mut o = Vec::new();
                    o.push(crc8(&cmd));
                    o.extend_from_slice(&self.page);
                    let tail = crc8(&self.page) ^ self.corrupt_crc as u8;
                    o.push(tail);
                    self.out = o;
                    self.out_bit = 0;
                    self.state = State::Out;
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
fn reads_the_address_with_skip_rom_and_read_memory_with_crc() {
    let mut io = Fake::new(page(MAC));
    assert_eq!(read_station_address(&mut io, 0), Ok(MAC));
    assert_eq!(io.commands, [0xcc, 0xc3, 0, 0]);
    assert!(io.enabled, "the MicroLAN route is enabled first");
    assert!(io.max_stall <= 50, "no single stall over the 50 microseconds NT allows");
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
    let mut io = Fake::new(page(MAC));
    io.part = false;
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
