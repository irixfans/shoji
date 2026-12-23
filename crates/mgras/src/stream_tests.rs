//! The stream writer against the recording bus: 32-bit stores at the GL port, the level polled before each burst, a command that spans
//! bursts, and a board that stops taking words.
use crate::token::{self, Emit};
use crate::*;
use cmd_core::{Accounting, Error, Stall, Wait};
use mmio::rec::Recorder;
use mmio::{Io, Lane};
use std::vec::Vec;

const BASE: u64 = 0x1_0000_0000;
const GIO: u64 = 0x1f00_0000;

struct Bus(Recorder);

impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

impl Stall for Bus {
    fn stall_us(&mut self, us: u32) {
        self.0.now_ns += us as u64 * 1000;
    }
}

fn bus(status: u64, level: u32) -> Bus {
    let mut r = Recorder::new();
    r.regs.insert(status, level as u64);
    Bus(r)
}

/// A bus whose FIFO fills with each store and never drains.
struct Filling(Bus, u64);

impl Io for Filling {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let level = self.0 .0.regs.get(&self.1).copied().unwrap_or(0);
        self.0 .0.regs.insert(self.1, level + 1);
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

impl Stall for Filling {
    fn stall_us(&mut self, us: u32) {
        self.0.stall_us(us)
    }
}

struct Words(Vec<u32>);

impl Emit for Words {
    fn word(&mut self, w: u32) {
        self.0.push(w);
    }
}

fn stores(b: &Bus) -> Vec<(u64, u8, u64)> {
    b.0.io_writes()
}

fn xio() -> Fifo {
    Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..Fifo::new(BASE, Lane::Through) }
}

fn run() -> Vec<u32> {
    let mut w = Words(Vec::new());
    token::matrix_mode(&mut w, token::MODELVIEW);
    token::load_matrix(&mut w, &[1.0; 16]);
    token::flush(&mut w);
    w.0
}

#[test]
fn an_octane_stream_goes_to_the_command_window_one_32_bit_store_a_word() {
    // level 0x37 is 16 free below the high mark: the 20 words go in two bursts of 16 and 4
    let mut b = bus(BASE + 0x20008, 0x37);
    let mut acct = Accounting::new();
    let w = run();
    xio().send_stream(&mut b, &mut acct, &w).unwrap();
    assert_eq!(stores(&b), w.iter().map(|&v| (BASE + 0x12_0400, 4, v as u64)).collect::<Vec<_>>());
    assert_eq!(b.0.io_reads(), [(BASE + 0x20008, 4); 2], "the level is read once per burst");
    assert_eq!((acct.sent, acct.owed, acct.burst_open, acct.first), (20, 0, 0, 0x3600));
}

#[test]
fn an_indigo2_stream_goes_to_its_user_port_and_reads_a_seven_bit_level() {
    // bit 7 is not part of the level: 0x9a reads 26, one two-word entry below the mark of 28, so each word needs its own poll
    let mut b = bus(GIO + 0x70004, 0x9a);
    let mut acct = Accounting::new();
    Fifo::for_host(Host::Gio, GIO, Lane::Through).send_stream(&mut b, &mut acct, &[0x3600, 0x3700]).unwrap();
    assert_eq!(stores(&b), [(GIO + 0x70080, 4, 0x3600), (GIO + 0x70080, 4, 0x3700)]);
    assert_eq!(b.0.io_reads().len(), 2);
}

#[test]
fn a_swapped_lane_moves_the_store_into_the_mirror_position() {
    let mut b = bus(BASE + 0x20008, 0);
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..Fifo::new(BASE, Lane::Xor4) };
    f.send_stream(&mut b, &mut Accounting::new(), &[0x3600]).unwrap();
    assert_eq!(stores(&b), [(BASE + 0x12_0400 ^ 4, 4, 0x3600)]);
}

#[test]
fn a_command_longer_than_the_fifo_spans_polls_and_the_accounting_follows_it() {
    // an inline table block of 133 words against 16 free entries
    let mut w = Words(Vec::new());
    token::table_load(&mut w, 0, &[7; 128]);
    let mut b = bus(BASE + 0x20008, 0x37);
    let mut acct = Accounting::new();
    xio().send_stream(&mut b, &mut acct, &w.0).unwrap();
    assert_eq!(stores(&b).len(), w.0.len());
    assert_eq!(stores(&b).iter().map(|s| s.2 as u32).collect::<Vec<_>>(), w.0);
    assert_eq!((acct.sent, acct.owed), (w.0.len() as u64, 0));
}

#[test]
fn a_board_that_stops_taking_words_leaves_the_command_owed_and_is_marked_dead() {
    // 7 free and no drain: the matrix command (17 words) is cut after 7
    let mut b = Filling(bus(BASE + 0x20008, 0x40), BASE + 0x20008);
    let mut acct = Accounting::new();
    let mut w = Words(Vec::new());
    token::load_matrix(&mut w, &[0.0; 16]);
    assert_eq!(xio().send_stream(&mut b, &mut acct, &w.0), Err(StreamError::Board(Error::Timeout)));
    assert_eq!((acct.sent, acct.owed, acct.first, acct.is_dead()), (7, 10, 0x2b40, true));
    assert_eq!(xio().send_stream(&mut b, &mut acct, &[0x3600]), Err(StreamError::Board(Error::Dead)));
    assert_eq!(stores(&b.0).len(), 7, "nothing more is stored once dead");
}

#[test]
fn a_stream_cut_inside_a_command_is_refused_before_the_first_store() {
    let mut b = bus(BASE + 0x20008, 0);
    let mut acct = Accounting::new();
    assert_eq!(xio().send_stream(&mut b, &mut acct, &[0x3600, 0x3310, 1, 2]), Err(StreamError::Truncated(1)));
    assert!(stores(&b).is_empty() && b.0.io_reads().is_empty());
    assert_eq!(acct, Accounting::new());
}

#[test]
fn a_stream_waits_for_an_open_packet_command_to_finish() {
    let mut b = bus(BASE + 0x20008, 0);
    let mut acct = Accounting { owed: 2, ..Accounting::new() };
    assert_eq!(xio().send_stream(&mut b, &mut acct, &[0x3600]), Err(StreamError::Board(Error::Open)));
    assert!(stores(&b).is_empty());
}

#[test]
fn the_layout_names_the_gl_port_by_host() {
    assert_eq!(Host::Xio.layout().gl_port, 0x12_0400);
    assert_eq!(Host::Gio.layout().gl_port, Host::Gio.layout().fifo_port);
}
