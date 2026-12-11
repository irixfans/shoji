use super::*;
use crate::sim::Scc as Sim;
use mmio::rec::{Op, Recorder};

fn writes(r: &Recorder) -> std::vec::Vec<(u64, u64)> {
    r.ops
        .iter()
        .filter_map(|o| match *o {
            Op::IoWrite { pa, bytes: 1, v } => Some((pa, v)),
            _ => None,
        })
        .collect()
}

const PCLK: u32 = RTXC_INDIGO_HZ;

fn cfg(baud: u32) -> Config {
    Config { baud, data_bits: 8, parity: Parity::None, stop: Stop::One }
}

fn near(got: u32, want: u32, pct: u32) -> bool {
    (got as i64 - want as i64).unsigned_abs() * 100 <= want as u64 * pct as u64
}

#[test]
fn time_constants_match_the_ones_the_prom_and_irix_compute() {
    // chips devices/z85c30/registers.toml wr12: 10 for 9600, 189 for 600, 22 for 4800, 94 for 1200.
    assert_eq!(time_constant(PCLK, 9600), Ok(10));
    assert_eq!(time_constant(PCLK, 600), Ok(189));
    assert_eq!(time_constant(PCLK, 4800), Ok(22));
    assert_eq!(time_constant(PCLK, 1200), Ok(94));
    assert_eq!(baud_for(PCLK, 10), 9562);
    assert_eq!(time_constant(PCLK_IOC2_INTERNAL_HZ, 9600), Ok(31));
}

#[test]
fn unreachable_rates_are_refused() {
    assert_eq!(time_constant(PCLK, 0), Err(Error::BadBaud));
    // 115200 at 3.672 MHz would need a negative constant.
    assert_eq!(time_constant(PCLK, 115_200), Err(Error::BadBaud));
    // 1 baud at 10 MHz does not fit 16 bits.
    assert_eq!(time_constant(PCLK_IOC2_INTERNAL_HZ, 1), Err(Error::BadBaud));
}

#[test]
fn the_clock_select_field_names_the_pclk() {
    assert_eq!(ioc2_pclk_hz(0x00), Some(10_000_000));
    assert_eq!(ioc2_pclk_hz(0x10), Some(6_670_000));
    assert_eq!(ioc2_pclk_hz(0x20), None);
    assert_eq!(ioc2_pclk_hz(0x30), None);
    // other bits of DMA_SEL do not matter
    assert_eq!(ioc2_pclk_hz(0x07), Some(10_000_000));
}

#[test]
fn a_register_above_zero_takes_a_pointer_write_then_the_value() {
    let ch = Scc::IOC2.b;
    let mut r = Recorder::new();
    ch.write_reg(&mut r, wr::TC_LO, 10);
    ch.write_reg(&mut r, wr::CMD, cmd::RESET_IUS);
    assert_eq!(writes(&r), [(IOC2_B_CMD, 12), (IOC2_B_CMD, 10), (IOC2_B_CMD, 0x38)]);
}

#[test]
fn reading_a_register_writes_its_number_and_reads_the_command_port() {
    let mut s = Sim::ioc2(PCLK);
    let ch = Scc::IOC2.b;
    ch.write_reg(&mut s, wr::TC_LO, 10);
    assert_eq!(ch.read_reg(&mut s, rr::TC_LO), 10);
    // the pointer cleared, so the next read is RR0 again
    assert_eq!(s.read8(IOC2_B_CMD), RR0_TX_EMPTY);
}

#[test]
fn registers_8_to_15_go_through_point_high() {
    let mut s = Sim::ioc2(PCLK);
    let ch = Scc::IOC2.a;
    ch.write_reg(&mut s, wr::EXT_INT, 0x28);
    ch.write_reg(&mut s, wr::TC_HI, 0x01);
    assert_eq!(s.wr(true, 15), 0x28);
    assert_eq!(s.wr(true, 13), 0x01);
    assert_eq!(s.wr(false, 15), 0);
}

#[test]
fn a_control_write_to_register_8_transmits() {
    let mut s = Sim::ioc2(PCLK);
    let mut p = Port::new(Scc::IOC2.b, PCLK);
    p.configure(&mut s, &cfg(9600)).unwrap();
    s.write8(IOC2_B_CMD, 8);
    s.write8(IOC2_B_CMD, b'q');
    assert_eq!(s.sent(false), b"q");
}

#[test]
fn eight_n_one_programs_what_the_prom_programs() {
    let mut s = Sim::ioc2(PCLK);
    let mut p = Port::new(Scc::IOC2.b, PCLK);
    p.configure(&mut s, &cfg(9600)).unwrap();
    // chips devices/z85c30/README.md: WR4 0x44, WR3 0xc1, WR5 0x68, WR11 0x50, time constant 10, WR14 1.
    assert_eq!(s.wr(false, 4), 0x44);
    assert_eq!(s.wr(false, 3), 0xc1);
    assert_eq!(s.wr(false, 5), 0x68);
    assert_eq!(s.wr(false, 11), 0x50);
    assert_eq!((s.wr(false, 12), s.wr(false, 13)), (10, 0));
    assert_eq!(s.wr(false, 14), 1);
    assert_eq!(s.wr(false, 1), 0);
    assert!(near(s.baud(false).unwrap(), 9600, 1));
    // channel A was not touched
    assert_eq!(s.wr(true, 4), 0);
}

#[test]
fn the_baud_generator_stays_on_rtxc_through_every_wr14_write() {
    let mut s = Sim::ioc2(PCLK);
    let mut p = Port::new(Scc::IOC2.b, PCLK);
    p.configure(&mut s, &cfg(9600)).unwrap();
    assert_eq!(s.wr(false, 14) & regs::WR14_BRG_PCLK, 0);
    p.set_baud(&mut s, 19_200).unwrap();
    assert_eq!(s.wr(false, 14) & regs::WR14_BRG_PCLK, 0);
    p.set_loopback(&mut s, true);
    assert_eq!(s.wr(false, 14), regs::WR14_BRG_ENABLE | regs::WR14_LOOPBACK);
}

#[test]
fn character_format_reaches_the_mode_and_size_fields() {
    let mut s = Sim::ioc2(PCLK);
    let mut p = Port::new(Scc::IOC2.a, PCLK);
    let c = Config { baud: 4800, data_bits: 7, parity: Parity::Even, stop: Stop::Two };
    p.configure(&mut s, &c).unwrap();
    assert_eq!(s.wr(true, 4), 0x40 | 0x0c | 0x03);
    assert_eq!(s.wr(true, 3), 0x40 | 0x01);
    assert_eq!(s.wr(true, 5), 0x20 | 0x08);
    let c = Config { baud: 4800, data_bits: 5, parity: Parity::Odd, stop: Stop::OneAndHalf };
    p.configure(&mut s, &c).unwrap();
    assert_eq!(s.wr(true, 4), 0x40 | 0x08 | 0x01);
    assert_eq!(s.wr(true, 3), 0x01);
    assert_eq!(s.wr(true, 5), 0x08);
}

#[test]
fn a_bad_format_or_rate_writes_nothing() {
    let mut r = Recorder::new();
    let mut p = Port::new(Scc::IOC2.b, PCLK);
    let c = Config { data_bits: 9, ..cfg(9600) };
    assert_eq!(p.configure(&mut r, &c), Err(Error::BadFormat));
    assert_eq!(p.configure(&mut r, &cfg(0)), Err(Error::BadBaud));
    assert_eq!(p.set_baud(&mut r, 115_200), Err(Error::BadBaud));
    assert!(r.ops.is_empty());
}

#[test]
fn the_rate_follows_the_pclk_the_port_was_given() {
    for pclk in [RTXC_INDIGO_HZ, PCLK_IOC2_INTERNAL_HZ, PCLK_IOC2_INTERNAL_ALT_HZ] {
        for baud in [1200, 9600, 19_200] {
            let mut s = Sim::ioc2(pclk);
            let mut p = Port::new(Scc::IOC2.b, pclk);
            p.configure(&mut s, &cfg(baud)).unwrap();
            let got = s.baud(false).unwrap();
            assert!(near(got, baud, 3), "{pclk} Hz {baud} baud gave {got}");
            assert_eq!(got, baud_for(pclk, time_constant(pclk, baud).unwrap()));
        }
    }
}

#[test]
fn changing_the_rate_leaves_the_format_alone() {
    let mut s = Sim::ioc2(PCLK);
    let mut p = Port::new(Scc::IOC2.b, PCLK);
    p.configure(&mut s, &cfg(9600)).unwrap();
    p.set_baud(&mut s, 4800).unwrap();
    assert_eq!(s.wr(false, 12), 22);
    assert_eq!(s.wr(false, 14), 1);
    assert_eq!((s.wr(false, 3), s.wr(false, 4), s.wr(false, 5)), (0xc1, 0x44, 0x68));
}

#[test]
fn transmit_waits_for_the_buffer_and_uses_the_channel_s_data_port() {
    let mut s = Sim::ioc2(PCLK);
    s.tx_polls = 2;
    let mut b = Port::new(Scc::IOC2.b, PCLK);
    let mut a = Port::new(Scc::IOC2.a, PCLK);
    b.configure(&mut s, &cfg(9600)).unwrap();
    a.configure(&mut s, &cfg(9600)).unwrap();
    assert!(b.ch.try_put(&mut s, b'x'));
    assert!(!b.ch.try_put(&mut s, b'y'));
    assert!(!b.ch.try_put(&mut s, b'y'));
    assert!(b.ch.try_put(&mut s, b'y'));
    assert!(a.ch.try_put(&mut s, b'z'));
    assert_eq!(s.sent(false), b"xy");
    assert_eq!(s.sent(true), b"z");
}

#[test]
fn receive_returns_bytes_in_order_and_none_when_empty() {
    let mut s = Sim::ioc2(PCLK);
    let ch = Scc::IOC2.b;
    assert_eq!(ch.try_get(&mut s), None);
    s.inject_rx(false, b'a', 0);
    s.inject_rx(false, b'b', 0);
    s.inject_rx(true, b'c', 0);
    assert_eq!(ch.try_get(&mut s), Some((b'a', 0)));
    assert_eq!(ch.try_get(&mut s), Some((b'b', 0)));
    assert_eq!(ch.try_get(&mut s), None);
    assert_eq!(Scc::IOC2.a.try_get(&mut s), Some((b'c', 0)));
    assert_eq!(s.error_resets, 0);
}

#[test]
fn a_receive_error_is_reported_with_its_byte_and_reset() {
    let mut s = Sim::ioc2(PCLK);
    let ch = Scc::IOC2.b;
    s.inject_rx(false, 0xff, RR1_FRAMING);
    s.inject_rx(false, b'k', RR1_PARITY);
    assert_eq!(ch.try_get(&mut s), Some((0xff, RR1_FRAMING)));
    assert_eq!(ch.try_get(&mut s), Some((b'k', RR1_PARITY)));
    assert_eq!(s.error_resets, 2);
}

#[test]
fn hardware_reset_returns_both_channels_to_unconfigured() {
    let mut s = Sim::ioc2(PCLK);
    let mut a = Port::new(Scc::IOC2.a, PCLK);
    let mut b = Port::new(Scc::IOC2.b, PCLK);
    a.configure(&mut s, &cfg(9600)).unwrap();
    b.configure(&mut s, &cfg(9600)).unwrap();
    Scc::IOC2.hardware_reset(&mut s);
    assert_eq!(s.baud(true), None);
    assert_eq!(s.baud(false), None);
    assert_eq!(s.wr(true, 3), 0);
}

#[test]
fn the_interrupt_line_needs_a_source_a_cause_and_the_master_enable() {
    let mut s = Sim::ioc2(PCLK);
    let scc = Scc::IOC2;
    let mut b = Port::new(scc.b, PCLK);
    b.configure(&mut s, &cfg(9600)).unwrap();
    s.inject_rx(false, b'a', 0);
    assert!(!scc.pending(&mut s).any(), "receive interrupts are off after configure");
    b.set_interrupts(&mut s, true, false, 0);
    assert!(scc.pending(&mut s).b_rx());
    assert!(!scc.pending(&mut s).a_rx());
    assert!(!s.irq(), "master enable still clear");
    scc.set_master_interrupt(&mut s, true);
    assert!(s.irq());
    assert_eq!(b.ch.try_get(&mut s), Some((b'a', 0)));
    assert!(!s.irq());
    scc.set_master_interrupt(&mut s, false);
    s.inject_rx(false, b'b', 0);
    assert!(!s.irq());
}

#[test]
fn the_master_enable_does_not_reset_a_configured_channel() {
    let mut s = Sim::ioc2(PCLK);
    let mut b = Port::new(Scc::IOC2.b, PCLK);
    b.configure(&mut s, &cfg(9600)).unwrap();
    Scc::IOC2.set_master_interrupt(&mut s, true);
    assert!(s.baud(false).is_some());
    assert_eq!(s.wr(false, 9), 0x08);
}

#[test]
fn transmit_interrupts_latch_until_reset() {
    let mut s = Sim::ioc2(PCLK);
    let scc = Scc::IOC2;
    let mut a = Port::new(scc.a, PCLK);
    a.configure(&mut s, &cfg(9600)).unwrap();
    a.set_interrupts(&mut s, false, true, 0);
    scc.set_master_interrupt(&mut s, true);
    assert!(!scc.pending(&mut s).a_tx());
    assert!(a.ch.try_put(&mut s, b'x'));
    assert!(scc.pending(&mut s).a_tx());
    assert!(s.irq());
    a.ch.command(&mut s, cmd::RESET_TX_INT);
    scc.reset_ius(&mut s);
    assert!(!scc.pending(&mut s).any());
    assert_eq!(s.ius_resets, 1);
}

#[test]
fn modem_lines_survive_reconfiguration_and_show_inputs() {
    let mut s = Sim::ioc2(PCLK);
    let mut b = Port::new(Scc::IOC2.b, PCLK);
    b.configure(&mut s, &cfg(9600)).unwrap();
    b.set_dtr(&mut s, true);
    b.set_rts(&mut s, true);
    assert_eq!(s.wr(false, 5), 0x68 | 0x80 | 0x02);
    b.configure(&mut s, &cfg(19_200)).unwrap();
    assert_eq!(s.wr(false, 5), 0x68 | 0x80 | 0x02);
    b.set_dtr(&mut s, false);
    assert_eq!(s.wr(false, 5), 0x68 | 0x02);
    b.set_break(&mut s, true);
    assert_eq!(s.wr(false, 5) & WR5_BREAK, WR5_BREAK);
    assert_eq!(b.modem_in(&mut s), ModemIn { dcd: false, cts: false });
    s.set_modem(false, true, false);
    assert_eq!(b.modem_in(&mut s), ModemIn { dcd: true, cts: false });
}

#[test]
fn status_interrupt_sources_never_set_the_wr7_prime_select() {
    let mut s = Sim::ioc2(PCLK);
    let mut b = Port::new(Scc::IOC2.b, PCLK);
    b.configure(&mut s, &cfg(9600)).unwrap();
    b.set_interrupts(&mut s, false, false, 0x29);
    assert_eq!(s.wr(false, 15), 0x28);
    assert_eq!(s.wr(false, 1), WR1_EXT_INT);
    s.set_modem(false, true, false);
    assert!(Scc::IOC2.pending(&mut s).b_ext());
    b.ch.command(&mut s, cmd::RESET_EXT_STATUS);
    assert!(!Scc::IOC2.pending(&mut s).any());
}

#[test]
fn the_sim_decodes_the_four_ports_and_drops_the_low_address_bits() {
    let mut s = Sim::ioc2(PCLK);
    // +3 and +0 are the same register (windy design 5.4, 8)
    s.write8(IOC2_B_CMD + 3, 12);
    s.write8(IOC2_B_CMD, 77);
    assert_eq!(s.wr(false, 12), 77);
    s.write8(IOC2_A_CMD, 12);
    s.write8(IOC2_A_CMD + 3, 78);
    assert_eq!(s.wr(true, 12), 78);
}

#[test]
#[should_panic(expected = "byte accesses only")]
fn a_word_access_to_the_scc_is_a_bug() {
    let mut s = Sim::ioc2(PCLK);
    let _ = s.read32(IOC2_B_CMD);
}
