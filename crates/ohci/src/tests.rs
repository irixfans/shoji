use crate::sim::{Mem, Sim, BUS_BASE};
use crate::*;
use std::vec::Vec;
use usb::sim::{Dev, Node, Topology};
use std::string::String;
use usb::{Bus, Poll};
use usbhid::{Hid, KeyEvent, MouseEvent};

struct Rig {
    hc: Ohci<Sim, Mem>,
    sim: Sim,
}

fn rig(topo: Topology) -> Rig {
    let mem = Mem::new();
    let sim = Sim::new(mem.clone(), topo);
    let mut hc = Ohci::new(sim.clone(), mem);
    hc.init().unwrap();
    Rig { hc, sim }
}

fn clean(r: &Rig) {
    assert_eq!(r.sim.0.borrow().problems, Vec::<String>::new());
}

fn keyboard_and_mouse() -> Topology {
    let mut t = Topology::new(2);
    t.plug(0, Node::keyboard());
    t.plug(1, Node::mouse());
    t
}

#[test]
fn init_resets_and_programs_the_controller_the_way_the_specification_says() {
    let r = rig(Topology::new(2));
    let s = r.sim.0.borrow();
    assert_eq!(s.reset_count, 1);
    assert_eq!(s.control & CTRL_HCFS_MASK, CTRL_HCFS_OPERATIONAL);
    assert_eq!(s.control & (CTRL_CLE | CTRL_PLE), CTRL_CLE | CTRL_PLE);
    assert_eq!(s.hcca, BUS_BASE);
    assert_eq!(s.control_head, BUS_BASE + ED_CONTROL);
    // FrameInterval 0x2edf, FSLargestDataPacket (11999 - 210) * 6 / 7 = 10104, toggled from the reset state
    assert_eq!(s.fm_interval, 1 << 31 | 0x2778 << 16 | 0x2edf);
    assert_eq!(s.periodic_start, 0x2edf * 9 / 10);
    assert_eq!(s.ls_threshold, 0x628);
    drop(s);
    assert_eq!(r.hc.ports, 2);
}

#[test]
fn a_controller_the_firmware_still_owns_is_asked_for_and_taken() {
    let mem = Mem::new();
    let sim = Sim::new(mem.clone(), Topology::new(2));
    sim.0.borrow_mut().smm_owned = true;
    let mut hc = Ohci::new(sim.clone(), mem.clone());
    hc.init().unwrap();
    assert!(!sim.0.borrow().smm_owned);

    let sim = Sim::new(mem.clone(), Topology::new(2));
    sim.0.borrow_mut().smm_owned = true;
    sim.0.borrow_mut().smm_releases = false;
    assert_eq!(Ohci::new(sim, mem).init(), Err(InitError::Ownership));
}

#[test]
fn a_keyboard_and_a_mouse_enumerate_through_the_descriptor_lists() {
    let mut r = rig(keyboard_and_mouse());
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut r.hc), 2);
    clean(&r);
    let d: Vec<_> = bus.devices().map(|d| (d.addr, d.port, d.config.interfaces()[0].protocol)).collect();
    assert_eq!(d, [(1, 1, 1), (2, 2, 2)]);
    let s = r.sim.0.borrow();
    assert_eq!(s.topo.root[0].node.as_ref().unwrap().config, 1);
    assert_eq!(s.topo.root[1].node.as_ref().unwrap().addr, 2);
}

#[test]
fn every_transfer_leaves_the_control_list_skipped_and_the_done_queue_acknowledged() {
    let mut r = rig(keyboard_and_mouse());
    Bus::new().scan_root(&mut r.hc);
    let s = r.sim.0.borrow();
    assert_ne!(r.hc.pool.read32(ED_CONTROL) & (1 << 14), 0, "the control ED is skipped when idle");
    assert_eq!(s.int_status & INT_WDH, 0);
}

#[test]
fn an_address_nothing_answers_to_times_out_and_the_next_transfer_still_works() {
    let mut r = rig(keyboard_and_mouse());
    let mut bus = Bus::new();
    bus.scan_root(&mut r.hc);
    let t = Target { addr: 99, speed: Speed::Full, endpoint: 0, max_packet: 8, tt: None };
    let mut b = [0u8; 18];
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 18), &mut b), Err(Error::Timeout));
    let t = Target { addr: 1, speed: Speed::Low, endpoint: 0, max_packet: 8, tt: None };
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 18), &mut b), Ok(18));
    assert_eq!(b[1], 1);
}

#[test]
fn a_request_the_device_refuses_comes_back_as_a_stall_and_the_ed_recovers() {
    let mut r = rig(keyboard_and_mouse());
    Bus::new().scan_root(&mut r.hc);
    let t = Target { addr: 1, speed: Speed::Low, endpoint: 0, max_packet: 8, tt: None };
    let mut b = [0u8; 8];
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(3, 0, 8), &mut b), Err(Error::Stall));
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 8), &mut b), Ok(8));
    clean(&r);
}

#[test]
fn a_low_speed_device_addressed_as_full_speed_does_not_answer() {
    let mut r = rig(keyboard_and_mouse());
    Bus::new().scan_root(&mut r.hc);
    let t = Target { addr: 1, speed: Speed::Full, endpoint: 0, max_packet: 8, tt: None };
    let mut b = [0u8; 8];
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 8), &mut b), Err(Error::Timeout));
}

#[test]
fn resetting_an_empty_port_reports_the_disconnect() {
    let mut r = rig(Topology::new(2));
    r.hc.root_port_power(1, true);
    assert!(matches!(r.hc.root_port_reset(1), Err(Error::Disconnected | Error::Timeout)));
}

#[test]
fn devices_behind_a_hub_enumerate_over_the_controller() {
    let mut hub = Node::hub(4);
    let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
    ports[1].node = Some(Node::keyboard());
    ports[3].node = Some(Node::mouse());
    let mut t = Topology::new(2);
    t.plug(0, hub);
    let mut r = rig(t);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut r.hc), 3);
    clean(&r);
}

fn report_keys(hid: &mut Hid, hc: &mut Ohci<Sim, Mem>) -> (Vec<KeyEvent>, Vec<MouseEvent>) {
    let (mut k, mut m) = (Vec::new(), Vec::new());
    hid.poll(hc, &mut |e| k.push(e), &mut |e| m.push(e));
    (k, m)
}

fn bound(topo: Topology) -> (Rig, Hid) {
    let mut r = rig(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut r.hc);
    let mut hid = Hid::new();
    assert_eq!(hid.bind(&mut r.hc, &bus), 2);
    (r, hid)
}

fn press(r: &Rig, port: usize, report: &[u8]) {
    r.sim.0.borrow_mut().topo.root[port].node.as_mut().unwrap().push_report(report);
}

fn frames(r: &mut Rig, n: u32) {
    r.hc.stall_us(n * 1000);
}

#[test]
fn binding_selects_the_boot_protocol_and_idle_zero_on_both_devices() {
    let (r, hid) = bound(keyboard_and_mouse());
    assert_eq!((hid.keyboards(), hid.mice()), (1, 1));
    let s = r.sim.0.borrow();
    for p in 0..2 {
        let n = s.topo.root[p].node.as_ref().unwrap();
        assert_eq!((n.boot_protocol, n.idle), (Some(0), Some(0)));
    }
}

#[test]
fn a_key_typed_on_the_usb_keyboard_arrives_as_a_make_and_a_break() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    assert_eq!(report_keys(&mut hid, &mut r.hc), (vec![], vec![]));
    press(&r, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    let (k, _) = report_keys(&mut hid, &mut r.hc);
    assert_eq!(k, [KeyEvent { code: 0x1e, extended: false, released: false }]);
    press(&r, 0, &[0; 8]);
    frames(&mut r, 20);
    let (k, _) = report_keys(&mut hid, &mut r.hc);
    assert_eq!(k, [KeyEvent { code: 0x1e, extended: false, released: true }]);
    clean(&r);
}

#[test]
fn mouse_movement_and_clicks_arrive_with_their_buttons() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    press(&r, 1, &[1, 40, 0xef, 0]);
    frames(&mut r, 20);
    let (_, m) = report_keys(&mut hid, &mut r.hc);
    assert_eq!(m, [MouseEvent { buttons: 1, dx: 40, dy: -17, wheel: 0 }]);
    press(&r, 1, &[0, 0, 0, 0]);
    frames(&mut r, 20);
    let (_, m) = report_keys(&mut hid, &mut r.hc);
    assert_eq!(m, [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: 0 }]);
}

#[test]
fn a_wheel_turn_on_the_usb_mouse_arrives_as_notches() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    press(&r, 1, &[0, 0, 0, 0xfe]);
    frames(&mut r, 20);
    let (_, m) = report_keys(&mut hid, &mut r.hc);
    assert_eq!(m, [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: -2 }]);
}

#[test]
fn a_hundred_reports_in_a_row_all_arrive_in_order() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    let mut got = Vec::new();
    for i in 0..100u8 {
        press(&r, 1, &[0, i.wrapping_add(1), 0, 0]);
        frames(&mut r, 9);
        let (_, m) = report_keys(&mut hid, &mut r.hc);
        got.extend(m.iter().map(|e| e.dx));
    }
    let want: Vec<i32> = (0..100u8).map(|i| i.wrapping_add(1) as i8 as i32).filter(|&d| d != 0).collect();
    assert_eq!(got, want);
    clean(&r);
}

#[test]
fn polling_with_nothing_pending_is_idle_and_does_not_disturb_the_pipe() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    for _ in 0..50 {
        frames(&mut r, 3);
        assert_eq!(report_keys(&mut hid, &mut r.hc), (vec![], vec![]));
    }
    press(&r, 0, &[0, 0, 5, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    assert_eq!(report_keys(&mut hid, &mut r.hc).0.len(), 1);
}

#[test]
fn a_closed_pipe_is_unlinked_and_the_slot_can_be_reused() {
    let mut r = rig(keyboard_and_mouse());
    let mut bus = Bus::new();
    bus.scan_root(&mut r.hc);
    let mut hid = Hid::new();
    hid.bind(&mut r.hc, &bus);
    hid.close(&mut r.hc);
    assert_eq!(r.hc.pool.read32(ED_PERIODIC_HEAD + 12), 0, "the chain is empty again");
    assert_eq!(hid.bind(&mut r.hc, &bus), 2);
    let mut buf = [0u8; 8];
    assert_eq!(r.hc.poll_interrupt(PipeId(0), &mut buf), Poll::Idle);
}

#[test]
fn stop_takes_the_controller_out_of_operation() {
    let mut r = rig(keyboard_and_mouse());
    r.hc.stop();
    let s = r.sim.0.borrow();
    assert_ne!(s.control & CTRL_HCFS_MASK, CTRL_HCFS_OPERATIONAL);
}

#[test]
fn the_root_hub_descriptors_are_written_as_irix_writes_them_and_the_power_good_time_is_kept() {
    let r = rig(keyboard_and_mouse());
    let s = r.sim.0.borrow();
    // PSM and OCPM set, the power-good time zeroed by the write; B marks every port power controlled
    assert_eq!(s.rha & !RHA_NDP, RHA_PSM | RHA_OCPM);
    assert_eq!(s.rhb, 0xffff_0000);
    drop(s);
    assert_eq!((r.hc.ports, r.hc.power_good_ms, r.hc.ganged), (2, 32, false));
}

#[test]
fn ports_go_off_for_ten_milliseconds_then_on_one_at_a_time() {
    let mut r = rig(keyboard_and_mouse());
    Bus::new().scan_root(&mut r.hc);
    let w = r.sim.0.borrow().power_writes.clone();
    let order: Vec<_> = w.iter().map(|&(p, on, _)| (p, on)).collect();
    assert_eq!(order, [(0, false), (1, false), (0, true), (1, true)]);
    assert!(w[2].2 - w[1].2 >= 10_000, "ten milliseconds between the last power off and the first power on");
}

#[test]
fn a_root_port_signals_reset_for_fifty_milliseconds_in_pulses_under_three_apart() {
    let mut r = rig(keyboard_and_mouse());
    Bus::new().scan_root(&mut r.hc);
    let p: Vec<_> = r.sim.0.borrow().pulses.iter().filter(|p| p.0 == 0).map(|&(_, a, b)| (a, b)).collect();
    assert!(p.iter().all(|&(a, b)| b - a >= 10_000), "each pulse at least TDRST");
    assert!(p.iter().map(|&(a, b)| b - a).sum::<u64>() >= 50_000, "TDRSTR in all");
    assert!(p.windows(2).all(|w| w[1].0 - w[0].1 < 3_000), "TRHRSI between pulses");
}

#[test]
fn an_interrupt_pipe_is_visited_every_frame_so_any_binterval_is_met() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    for i in 0..16 {
        press(&r, 1, &[0, 1, 0, 0]);
        frames(&mut r, 1);
        assert_eq!(report_keys(&mut hid, &mut r.hc).1.len(), 1, "report {i} within one frame");
    }
}

fn line(r: &Rig) -> bool {
    r.sim.0.borrow().irq_line()
}

#[test]
fn the_controller_starts_with_every_interrupt_off_and_the_frame_ticks_do_not_raise_one() {
    let (mut r, _hid) = bound(keyboard_and_mouse());
    assert_eq!(r.sim.0.borrow().int_enable, 0);
    frames(&mut r, 5);
    assert!(!line(&r));
    assert!(!r.hc.irq_claim(), "a controller that raised nothing is not claimed");
}

#[test]
fn enabling_sets_the_master_bit_and_the_done_queue_source_only() {
    let mut r = rig(keyboard_and_mouse());
    r.hc.irq_enable();
    assert_eq!(r.sim.0.borrow().int_enable, INT_MIE | INT_WDH);
    // the start of frame fires every millisecond and must not be an interrupt source
    frames(&mut r, 5);
    assert!(!line(&r));
    assert!(!r.hc.irq_claim());
}

#[test]
fn a_completed_report_raises_the_interrupt_and_the_claim_masks_it_without_acknowledging() {
    let (mut r, _hid) = bound(keyboard_and_mouse());
    r.hc.irq_enable();
    press(&r, 0, &[0, 0, 5, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    assert!(line(&r));
    assert!(r.hc.irq_claim());
    let s = r.sim.0.borrow();
    assert!(!s.irq_line(), "the line drops once the master enable is cleared");
    assert_eq!(s.int_enable, INT_WDH, "only the master enable was cleared");
    assert_ne!(s.int_status & INT_WDH, 0, "the done queue is left for the poll to acknowledge");
}

#[test]
fn the_poll_acknowledges_and_rearming_does_not_refire() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    r.hc.irq_enable();
    press(&r, 0, &[0, 0, 5, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    assert!(r.hc.irq_claim());
    r.hc.irq_ack();
    let (keys, _) = report_keys(&mut hid, &mut r.hc);
    assert_eq!(keys.len(), 1);
    r.hc.irq_enable();
    assert!(!line(&r), "the done queue was acknowledged before the unmask");
    // the next report interrupts again
    press(&r, 0, &[0, 0, 0, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    assert!(line(&r));
}

#[test]
fn a_claim_needs_the_master_enable_even_with_a_source_pending() {
    let (mut r, _hid) = bound(keyboard_and_mouse());
    r.hc.irq_enable();
    press(&r, 0, &[0, 0, 5, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    assert!(r.hc.irq_claim());
    assert!(!r.hc.irq_claim(), "already masked: a shared line's other device is not ours");
}

#[test]
fn acknowledging_clears_a_pending_done_queue_so_the_line_falls() {
    let (mut r, _hid) = bound(keyboard_and_mouse());
    r.hc.irq_enable();
    press(&r, 0, &[0, 0, 5, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    assert!(line(&r));
    r.hc.irq_ack();
    assert!(!line(&r));
}

#[test]
fn stop_turns_every_interrupt_off() {
    let mut r = rig(keyboard_and_mouse());
    r.hc.irq_enable();
    r.hc.stop();
    assert_eq!(r.sim.0.borrow().int_enable, 0);
}

#[test]
fn the_frame_number_follows_the_controllers_counter_and_wraps_at_65536() {
    let mut r = rig(keyboard_and_mouse());
    let start = r.hc.frame_number();
    frames(&mut r, 100);
    assert_eq!(r.hc.frame_number().wrapping_sub(start), 100, "one count per millisecond frame");
    frames(&mut r, 65_536);
    assert_eq!(r.hc.frame_number().wrapping_sub(start), 100, "a full turn is back where it was");
}

#[test]
fn a_keyboards_leds_cross_the_control_pipe_as_an_output_report_with_a_data_stage() {
    let (mut r, mut hid) = bound(keyboard_and_mouse());
    hid.set_leds(usbhid::LED_CAPS_LOCK | usbhid::LED_NUM_LOCK);
    hid.sync_leds(&mut r.hc);
    let s = r.sim.0.borrow();
    let Some(Dev::Keyboard(k)) = s.topo.root[0].node.as_ref().map(|n| &n.dev) else { unreachable!() };
    assert_eq!(k.set_reports, [[0b011]]);
    drop(s);
    clean(&r);
}

#[test]
fn a_high_speed_target_or_one_behind_a_translator_is_refused_untouched() {
    let mut r = rig(keyboard_and_mouse());
    Bus::new().scan_root(&mut r.hc);
    let mut b = [0u8; 8];
    let high = Target { addr: 1, speed: Speed::High, endpoint: 0, max_packet: 64, tt: None };
    let split = Target { addr: 1, speed: Speed::Low, endpoint: 0, max_packet: 8, tt: Some(usb::Tt { hub: 2, port: 1 }) };
    for t in [high, split] {
        assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 8), &mut b), Err(Error::Unsupported));
        assert_eq!(r.hc.open_interrupt(t, 10), Err(Error::Unsupported));
    }
    assert!(r.hc.pipes.iter().all(Option::is_none));
    let low = Target { addr: 1, speed: Speed::Low, endpoint: 0, max_packet: 8, tt: None };
    assert_eq!(r.hc.control(low, &Setup::get_descriptor(1, 0, 8), &mut b), Ok(8));
    clean(&r);
}
