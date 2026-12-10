//! The register layout the host picks: an Indigo2 GIO board (HQ3) against the Octane's XIO widget (HQ4), and the set-up's two-engine
//! and unsupported-host paths.
use crate::head::TextHead;
use crate::*;
use cmd_core::{Accounting, Stall, Wait};
use mmio::rec::{Op as BusOp, Recorder};
use mmio::{Io, Lane};
use std::vec::Vec;

const BASE: u64 = 0x1f00_0000;
const GIO_ID: u32 = 0x0005_0190;
const XIO: u64 = 0x1_0000_0000;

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

fn bus(regs: &[(u64, u32)]) -> Bus {
    let mut r = Recorder::new();
    r.regs.extend(regs.iter().map(|&(pa, v)| (pa, v as u64)));
    Bus(r)
}

fn gio_fifo() -> Fifo {
    Fifo::for_host(Host::Gio, BASE, Lane::Through)
}

#[test]
fn an_indigo2_board_takes_packets_at_its_user_port_and_reads_a_seven_bit_level() {
    // bit 7 is not part of the level here: 0xbf reads as 0x3f, one free entry, so each packet needs its own poll
    let mut b = bus(&[(BASE + 0x70004, 0xbf)]);
    let mut acct = Accounting::new();
    let cmd = [packet(0x45, 1, false), packet(0x46, 2, false), packet(0x47, 3, true)];
    gio_fifo().send(&mut b, &mut acct, &cmd).unwrap();
    assert_eq!(b.0.io_reads(), [(BASE + 0x70004, 4); 3]);
    assert_eq!(b.0.io_writes(), cmd.iter().map(|&p| (BASE + 0x70080, 8, p)).collect::<Vec<_>>());
    assert_eq!(acct.sent, 3);
}

#[test]
fn the_octane_layout_still_reads_the_whole_low_byte() {
    // the same 0xbf is a level of 0xbf there, above the high mark: nothing is sent and the wait runs out
    let mut b = bus(&[(BASE + 0x20008, 0xbf)]);
    let mut acct = Accounting::new();
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..Fifo::for_host(Host::Xio, BASE, Lane::Through) };
    assert!(f.send(&mut b, &mut acct, &[packet(0x45, 1, false)]).is_err());
    assert!(b.0.io_writes().is_empty());
}

#[test]
fn a_full_indigo2_fifo_is_a_timeout_not_a_hang() {
    let mut b = bus(&[(BASE + 0x70004, 0x40)]);
    let mut acct = Accounting::new();
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..gio_fifo() };
    assert!(f.send(&mut b, &mut acct, &[packet(0x45, 1, false)]).is_err());
    assert!(acct.is_dead() && b.0.io_writes().is_empty());
}

#[test]
fn indigo2_idle_is_the_fifo_then_the_status_then_the_busy_word() {
    let mut b = bus(&[(BASE + 0x70004, 0), (BASE + 0x70000, 0x2), (BASE + 0x70104, 0)]);
    assert_eq!(gio_fifo().wait_idle(&mut b), Ok(()));
    assert_eq!(b.0.io_reads(), [(BASE + 0x70004, 4), (BASE + 0x70000, 4), (BASE + 0x70104, 4)]);
    let mut b = bus(&[(BASE + 0x70004, 0), (BASE + 0x70000, 0x2), (BASE + 0x70104, 0x1)]);
    let f = Fifo { wait: Wait { polls: 3, stall_us: 1 }, ..gio_fifo() };
    assert_eq!(f.wait_idle(&mut b), Err(NotIdle::Busy));
}

#[test]
fn the_gio_product_word_is_the_probe_the_kernel_makes() {
    let id = |raw| Identity::decode_on(Host::Gio, raw);
    assert!(id(GIO_ID).is_impact());
    // each test of the probe, broken in turn: product bits, 64-bit bit, ROM bit, the upper field
    for bad in [GIO_ID ^ 1, GIO_ID & !(1 << 16), GIO_ID | 1 << 17, GIO_ID | 1 << 19, GIO_ID & !(1 << 18)] {
        assert!(!id(bad).is_impact(), "{bad:#x}");
    }
    // the XIO identity rule does not accept it, nor this one an XIO word
    assert!(!Identity::decode(GIO_ID).is_impact());
    assert!(!id(0x2c00_3555).is_impact());
}

#[test]
fn the_gio_probe_finds_the_lane_from_the_product_word_and_only_reads() {
    let mut b = bus(&[(BASE, GIO_ID)]);
    assert_eq!(probe_lane_on(&mut b.0, Host::Gio, BASE).map(|(l, _)| l), Ok(Lane::Through));
    let mut b = bus(&[(BASE, GIO_ID.swap_bytes())]);
    assert_eq!(probe_lane_on(&mut b.0, Host::Gio, BASE).map(|(l, _)| l), Ok(Lane::Reversed));
    assert!(b.0.io_writes().is_empty());
    assert_eq!(probe_lane_on(&mut bus(&[]).0, Host::Gio, BASE), Err(ProbeError::NoMatch));
}

#[test]
fn the_gio_state_check_reads_the_three_hq3_words() {
    let mut b = bus(&[(BASE, GIO_ID), (BASE + 0x70004, 0x80), (BASE + 0x70000, 0x2)]);
    let s = check_state_on(&mut b, Host::Gio, Lane::Through, BASE);
    assert!(s.is_impact() && s.quiescent());
    assert_eq!(b.0.io_reads(), [(BASE, 4), (BASE + 0x70004, 4), (BASE + 0x70000, 4)]);
    assert!(b.0.io_writes().is_empty());
    let busy = check_state_on(&mut bus(&[(BASE, GIO_ID), (BASE + 0x70004, 5), (BASE + 0x70000, 0x2)]), Host::Gio, Lane::Through, BASE);
    assert!(busy.is_impact() && !busy.quiescent());
}

#[test]
fn the_text_head_draws_on_an_indigo2_through_the_gio_port() {
    use hal_display::{Head, BLUE, WHITE};
    let mut h = TextHead::for_host(bus(&[(BASE + 0x70004, 0)]), Host::Gio, BASE, Lane::Through, 1280, 1024);
    h.reset(BLUE, WHITE).unwrap();
    let w = h.bus().0.io_writes();
    assert!(!w.is_empty() && w.iter().all(|&(pa, bytes, _)| (pa, bytes) == (BASE + 0x70080, 8)));
}

/// The set-up on an XIO board whose waits are all satisfied.
fn xio_board() -> Bus {
    bus(&[(XIO + 0x20008, 0), (XIO + 0x11020, 0x1008_0000), (XIO + 0x8000, 0)])
}

fn writes_of(b: &Bus) -> Vec<BusOp> {
    b.0.ops.iter().filter(|o| matches!(o, BusOp::IoWrite { .. })).cloned().collect()
}

#[test]
fn the_set_up_refuses_a_gio_board_before_it_writes_anything() {
    let mut b = bus(&[]);
    let mut acct = Accounting::new();
    assert_eq!(start_desktop(&mut b, &gio_fifo(), &mut acct, 1), Err(StartError::Unsupported));
    assert!(b.0.ops.is_empty());
}

#[test]
fn the_set_up_refuses_an_engine_count_it_does_not_handle_before_it_writes_anything() {
    for re in [0, 3] {
        let mut b = bus(&[]);
        let mut acct = Accounting::new();
        assert_eq!(start_desktop(&mut b, &Fifo::new(0x1_0000_0000, Lane::Through), &mut acct, re), Err(StartError::Unsupported));
        assert!(b.0.ops.is_empty());
    }
}

#[test]
fn a_two_engine_board_selects_both_engines_first_and_tells_the_pixel_processors_the_count() {
    const X: u64 = XIO;
    let mut two = xio_board();
    let mut one = xio_board();
    start_desktop(&mut two, &Fifo::new(X, Lane::Through), &mut Accounting::new(), 2).unwrap();
    start_desktop(&mut one, &Fifo::new(X, Lane::Through), &mut Accounting::new(), 1).unwrap();
    let w = |pa: u64, bytes: u8, v: u64| BusOp::IoWrite { pa: X + pa, bytes, v };
    let (two, one) = (writes_of(&two), writes_of(&one));
    // the one-engine sequence with two extra stores: the select before the raster state, the count after the XMAP index
    let select = w(0x2c448, 4, 4);
    let config = w(0x71d00, 4, 0x0018_073f);
    let first_raster = one.iter().position(|o| matches!(o, BusOp::IoWrite { bytes: 8, .. })).unwrap();
    let index = one.iter().position(|o| *o == w(0x71c88, 1, 0)).unwrap();
    let mut want = one.clone();
    want.insert(index + 1, config);
    want.insert(first_raster, select);
    assert_eq!(two, want);
}
