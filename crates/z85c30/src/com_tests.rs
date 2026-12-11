use super::com::*;
use super::*;
use crate::sim::Scc as Sim;

const PCLK: u32 = PCLK_IOC2_INTERNAL_HZ;

fn up(a: bool, baud: u32) -> (Sim, Com) {
    let mut s = Sim::ioc2(PCLK);
    let ch = if a { Scc::IOC2.a } else { Scc::IOC2.b };
    let mut c = Com::new(ch, PCLK);
    c.set_baud(&mut s, divisor(PCLK, baud).unwrap(), line_control(0, 0, 8).unwrap());
    (s, c)
}

#[test]
fn the_divisor_is_the_time_constant_where_the_generator_can_make_the_rate() {
    assert_eq!(divisor(PCLK, 9600), Some(31));
    assert_eq!(divisor(PCLK, 38_400), Some(6));
    assert_eq!(divisor(PCLK, 0), None);
}

#[test]
fn a_rate_the_generator_misses_by_more_than_the_budget_is_refused() {
    // 10 MHz makes 104167 baud for 115200 (9.6% low) and 62500 for 57600 (8.5% high)
    assert_eq!(time_constant(PCLK, 115_200), Ok(1));
    assert_eq!(divisor(PCLK, 115_200), None);
    assert_eq!(divisor(PCLK, 57_600), None);
    // 3.672 MHz cannot make 115200 at all
    assert_eq!(divisor(RTXC_INDIGO_HZ, 115_200), None);
    assert_eq!(divisor(RTXC_INDIGO_HZ, 9600), Some(10));
}

#[test]
fn line_control_takes_what_the_scc_has_modes_for() {
    assert_eq!(line_control(0, 0, 8), Some(3));
    assert_eq!(line_control(2, 2, 7), Some(2 | 8 | 0x20));
    assert_eq!(line_control(1, 1, 5), Some(4 | 0x10));
    // mark and space parity, a short or long word, three stop codes
    assert_eq!(line_control(0, 3, 8), None);
    assert_eq!(line_control(0, 4, 8), None);
    assert_eq!(line_control(0, 0, 4), None);
    assert_eq!(line_control(0, 0, 9), None);
    assert_eq!(line_control(3, 0, 8), None);
}

#[test]
fn set_baud_programs_format_and_constant_into_the_channel() {
    let mut s = Sim::ioc2(PCLK);
    let mut c = Com::new(Scc::IOC2.a, PCLK);
    c.set_baud(&mut s, 31, line_control(2, 2, 7).unwrap());
    assert_eq!(s.wr(true, 4), 0x40 | 0x0c | 0x03);
    assert_eq!(s.wr(true, 3), 0x40 | 0x01);
    assert_eq!(s.wr(true, 5), 0x20 | 0x08);
    assert_eq!(s.wr(true, 12), 31);
    assert_eq!(s.wr(true, 14), 1);
    assert_eq!(s.wr(true, 1), 0);
    // channel B is the PROM's console and is not touched
    assert_eq!((s.wr(false, 3), s.wr(false, 4), s.wr(false, 5), s.wr(false, 14)), (0, 0, 0, 0));
}

#[test]
fn line_status_shows_data_and_transmitter_state() {
    let (mut s, mut c) = up(true, 9600);
    assert_eq!(c.line_status(&mut s), LSR_THR_EMPTY | LSR_TX_EMPTY);
    s.inject_rx(true, b'a', 0);
    assert_eq!(c.line_status(&mut s), LSR_DATA_READY | LSR_THR_EMPTY | LSR_TX_EMPTY);
    s.tx_polls = 2;
    c.put(&mut s, b'x');
    // RR0 and RR1 are each read once per call: the buffer is full for the first
    assert_eq!(c.line_status(&mut s) & (LSR_THR_EMPTY | LSR_TX_EMPTY), 0);
}

#[test]
fn a_received_byte_comes_with_its_errors_and_clears_them() {
    let (mut s, mut c) = up(false, 9600);
    s.inject_rx(false, b'p', RR1_PARITY);
    s.inject_rx(false, b'f', RR1_FRAMING);
    s.inject_rx(false, b'o', RR1_OVERRUN);
    s.inject_rx(false, b'k', 0);
    let mut seen = std::vec::Vec::new();
    while c.line_status(&mut s) & LSR_DATA_READY != 0 {
        let lsr = c.line_status(&mut s);
        seen.push((c.get(&mut s), lsr & (LSR_PARITY | LSR_FRAMING | LSR_OVERRUN)));
    }
    assert_eq!(seen, [(b'p', LSR_PARITY), (b'f', LSR_FRAMING), (b'o', LSR_OVERRUN), (b'k', 0)]);
    // one error reset per bad character, none for the good one
    assert_eq!(s.error_resets, 3);
}

#[test]
fn an_overrun_with_no_character_is_reported_once_and_reset() {
    let (mut s, mut c) = up(false, 9600);
    s.inject_overrun(false);
    assert_eq!(c.line_status(&mut s) & (LSR_OVERRUN | LSR_DATA_READY), LSR_OVERRUN);
    assert_eq!(s.error_resets, 1);
    assert_eq!(c.line_status(&mut s) & LSR_OVERRUN, 0);
}

#[test]
fn a_break_is_reported_and_the_status_latch_rearmed() {
    let (mut s, mut c) = up(false, 9600);
    assert_eq!(c.line_status(&mut s) & LSR_BREAK, 0);
    let before = s.ext_resets;
    s.set_break(false, true);
    assert_ne!(c.line_status(&mut s) & LSR_BREAK, 0);
    assert_eq!(s.ext_resets, before + 1);
}

#[test]
fn modem_status_maps_cts_and_dcd() {
    let (mut s, mut c) = up(true, 9600);
    assert_eq!(c.modem_status(&mut s), 0);
    s.set_modem(true, true, false);
    assert_eq!(c.modem_status(&mut s), MSR_DCD);
    s.set_modem(true, true, true);
    assert_eq!(c.modem_status(&mut s), MSR_DCD | MSR_CTS);
}

#[test]
fn modem_control_drives_dtr_rts_and_survives_a_rate_change() {
    let (mut s, mut c) = up(true, 9600);
    c.set_modem_control(&mut s, MCR_DTR | MCR_RTS);
    assert_eq!(s.wr(true, 5) & (WR5_DTR | WR5_RTS), WR5_DTR | WR5_RTS);
    c.set_modem_control(&mut s, MCR_RTS);
    assert_eq!(s.wr(true, 5) & (WR5_DTR | WR5_RTS), WR5_RTS);
    c.set_baud(&mut s, 6, line_control(0, 0, 8).unwrap());
    assert_eq!(s.wr(true, 5) & (WR5_DTR | WR5_RTS), WR5_RTS);
    assert_eq!(s.wr(true, 12), 6);
}

#[test]
fn reset_empties_the_receiver_turns_interrupts_off_and_applies_the_modem_lines() {
    let (mut s, mut c) = up(true, 9600);
    let mut p = Port::new(Scc::IOC2.a, PCLK);
    p.set_interrupts(&mut s, true, true, 0x08);
    for b in 0..3 {
        s.inject_rx(true, b, if b == 1 { RR1_FRAMING } else { 0 });
    }
    c.reset(&mut s, MCR_DTR);
    assert_eq!(s.wr(true, 1), 0);
    assert_eq!(s.wr(true, 15), 0);
    assert_eq!(c.line_status(&mut s) & LSR_DATA_READY, 0);
    assert_eq!(s.wr(true, 5) & (WR5_DTR | WR5_RTS), WR5_DTR);
}

#[test]
fn loopback_sends_the_transmitter_into_the_receiver_and_ends_with_the_mcr_bit() {
    let (mut s, mut c) = up(true, 9600);
    c.reset(&mut s, MCR_LOOP);
    assert_eq!(s.wr(true, 14), WR14_BRG_ENABLE | WR14_LOOPBACK);
    c.put(&mut s, 0xa5);
    assert_ne!(c.line_status(&mut s) & LSR_DATA_READY, 0);
    assert_eq!(c.get(&mut s), 0xa5);
    // a new rate keeps the loopback, and leaving it clears the bit
    c.set_baud(&mut s, 6, line_control(0, 0, 8).unwrap());
    assert_eq!(s.wr(true, 14), WR14_BRG_ENABLE | WR14_LOOPBACK);
    c.reset(&mut s, 0);
    assert_eq!(s.wr(true, 14), WR14_BRG_ENABLE);
}

#[test]
fn put_writes_the_channel_s_own_data_port_one_byte_at_a_time() {
    let (mut s, mut c) = up(false, 9600);
    c.put(&mut s, b'b');
    assert_eq!(s.sent(false), b"b");
    assert_eq!(s.sent(true), b"");
}

#[test]
fn the_receive_interrupt_follows_the_channels_own_character_and_drops_when_it_is_read() {
    let (mut s, mut c) = up(true, 9600);
    assert!(!c.interrupt_pending(&mut s));
    c.enable_rx_interrupt(&mut s);
    assert_eq!(s.wr(true, 9), 0x08, "master enable");
    assert_eq!(s.wr(true, 1), 0x10, "received characters, nothing else");
    assert!(!s.irq());
    s.inject_rx(true, b'q', 0);
    assert!(c.interrupt_pending(&mut s) && s.irq());
    // the other channel is not this one's business
    s.inject_rx(false, b'z', 0);
    let mut b = Com::new(Scc::IOC2.b, PCLK);
    assert!(b.interrupt_pending(&mut s), "channel B has its own character");
    c.disable_interrupts(&mut s);
    assert!(!s.irq(), "the channel's sources are off");
    assert_eq!(s.wr(true, 9), 0x08, "the master enable stays for the other channel");
    assert_eq!(c.get(&mut s), b'q');
    assert!(!c.interrupt_pending(&mut s));
}

#[test]
fn setting_the_rate_keeps_the_receive_interrupt_on() {
    let (mut s, mut c) = up(true, 9600);
    c.enable_rx_interrupt(&mut s);
    c.set_baud(&mut s, divisor(PCLK, 19_200).unwrap(), line_control(0, 0, 8).unwrap());
    assert_eq!(s.wr(true, 1), 0x10);
    assert!(s.baud(true).is_some());
}

#[test]
fn enabling_the_interrupt_ends_the_one_under_service() {
    let (mut s, mut c) = up(true, 9600);
    c.enable_rx_interrupt(&mut s);
    assert_eq!(s.ius_resets, 1);
}
