use super::ioc2;
use super::regs::*;
use crate::sim::Scc as Sim;
use std::sync::Mutex;

/// The state is the module's own statics, so the tests that set it run one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
const PCLK: u32 = crate::PCLK_IOC2_INTERNAL_HZ;

/// A simulated SCC at offset 0, the way a driver's window holds it, with the state set for `pclk`.
fn chip(pclk: u32) -> (std::sync::MutexGuard<'static, ()>, Sim) {
    let g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    ioc2::init(pclk);
    (g, Sim::new(0, pclk))
}

fn eight_n_one() -> u8 {
    ioc2::line_control(0, 0, 8).unwrap()
}

#[test]
fn the_ports_are_the_two_channels_each_with_its_own_range() {
    assert_eq!((ioc2::port_start(0), ioc2::port_start(1)), (0x1fbd_9830, 0x1fbd_9838));
    assert!(ioc2::port_start(0) + ioc2::PORT_LEN as u64 <= ioc2::port_start(1), "ranges do not overlap");
    assert_eq!(ioc2::PORTS, 2);
}

#[test]
fn the_window_holds_both_channels_and_the_clock_select() {
    assert_eq!(ioc2::DMA_SEL_AT, 0x38);
    assert!(ioc2::DMA_SEL_AT < ioc2::WINDOW_LEN as usize);
    assert_eq!(ioc2::WINDOW + ioc2::DMA_SEL_AT as u64, crate::IOC2_DMA_SEL);
}

#[test]
fn the_clock_comes_from_the_select_and_an_external_clock_is_refused() {
    assert_eq!(ioc2::pclk_for(0x00), Some(10_000_000));
    assert_eq!(ioc2::pclk_for(0x10), Some(6_670_000));
    assert_eq!(ioc2::pclk_for(0x20), None);
    assert_eq!(ioc2::pclk_for(0x30), None);
}

#[test]
fn the_divisor_follows_the_clock_and_refuses_what_it_cannot_make() {
    let (_g, _s) = chip(PCLK);
    assert_eq!(ioc2::divisor(9600), Some(31));
    assert_eq!(ioc2::divisor(115_200), None);
}

#[test]
fn each_port_programs_its_own_channel() {
    let (_g, mut s) = chip(PCLK);
    ioc2::set_baud(&mut s, 0, 31, eight_n_one());
    assert_eq!((s.wr(false, 12), s.wr(false, 14)), (31, 1));
    assert_eq!((s.wr(true, 12), s.wr(true, 14)), (0, 0), "channel A untouched by port 0");
    ioc2::set_baud(&mut s, 1, 6, eight_n_one());
    assert_eq!((s.wr(true, 12), s.wr(false, 12)), (6, 31));
}

#[test]
fn a_ports_modem_lines_and_status_are_its_own() {
    let (_g, mut s) = chip(PCLK);
    ioc2::set_baud(&mut s, 0, 31, eight_n_one());
    ioc2::set_baud(&mut s, 1, 31, eight_n_one());
    ioc2::set_modem_control(&mut s, 1, 0x01);
    assert_eq!(s.wr(true, 5) & WR5_DTR, WR5_DTR);
    assert_eq!(s.wr(false, 5) & WR5_DTR, 0);
    s.set_modem(true, true, false);
    assert_eq!(ioc2::modem_status(&mut s, 1), 0x80);
    assert_eq!(ioc2::modem_status(&mut s, 0), 0);
}

#[test]
fn bytes_go_out_and_come_in_on_the_ports_own_channel() {
    let (_g, mut s) = chip(PCLK);
    ioc2::set_baud(&mut s, 0, 31, eight_n_one());
    ioc2::set_baud(&mut s, 1, 31, eight_n_one());
    ioc2::put(&mut s, 1, b'a');
    ioc2::put(&mut s, 0, b'b');
    assert_eq!((s.sent(true), s.sent(false)), (&b"a"[..], &b"b"[..]));
    s.inject_rx(true, b'z', 0);
    assert_eq!(ioc2::line_status(&mut s, 0) & 1, 0);
    assert_eq!(ioc2::line_status(&mut s, 1) & 1, 1);
    assert_eq!(ioc2::get(&mut s, 1), b'z');
}

#[test]
fn a_port_that_does_not_exist_does_nothing() {
    let (_g, mut s) = chip(PCLK);
    ioc2::put(&mut s, 2, b'x');
    assert_eq!((ioc2::line_status(&mut s, 2), ioc2::get(&mut s, 2), ioc2::modem_status(&mut s, 2)), (0, 0, 0));
    assert!(s.sent(false).is_empty() && s.sent(true).is_empty());
}
