use super::*;
use std::vec::Vec;
use usb::sim::{Logical, Node, Topology};

fn slot(kind: Kind) -> Slot {
    let ctl = Target { addr: 1, speed: usb::Speed::Low, endpoint: 0, max_packet: 8, tt: None };
    Slot { addr: 1, itf: 0, ctl, pipe: PipeId(0), kind, mods: 0, keys: [0; 6], buttons: 0, repeat: None, leds: 0, led_failures: 0 }
}

fn keys(s: &mut Slot, r: [u8; 8]) -> Vec<(u8, bool, bool)> {
    let mut out = Vec::new();
    keyboard_report(s, &r, 0, 250, &mut |e| out.push((e.code, e.extended, e.released)));
    out
}

#[test]
fn letters_digits_and_whitespace_map_to_set_1() {
    assert_eq!(usage_to_set1(0x04), Some((0x1e, false)), "a");
    assert_eq!(usage_to_set1(0x1d), Some((0x2c, false)), "z");
    assert_eq!(usage_to_set1(0x1e), Some((0x02, false)), "1");
    assert_eq!(usage_to_set1(0x27), Some((0x0b, false)), "0");
    assert_eq!(usage_to_set1(0x28), Some((0x1c, false)), "enter");
    assert_eq!(usage_to_set1(0x2c), Some((0x39, false)), "space");
    assert_eq!(usage_to_set1(0x45), Some((0x58, false)), "f12");
}

#[test]
fn the_navigation_block_and_keypad_enter_take_the_e0_prefix() {
    assert_eq!(usage_to_set1(0x4c), Some((0x53, true)), "delete");
    assert_eq!(usage_to_set1(0x52), Some((0x48, true)), "up");
    assert_eq!(usage_to_set1(0x58), Some((0x1c, true)), "keypad enter");
    assert_eq!(usage_to_set1(0x59), Some((0x4f, false)), "keypad 1");
    assert_eq!(usage_to_set1(0xe4), Some((0x1d, true)), "right control");
    assert_eq!(usage_to_set1(0xe0), Some((0x1d, false)), "left control");
}

#[test]
fn usages_without_a_key_give_nothing() {
    for u in [0x00, 0x01, 0x03, 0x48, 0x66, 0xe8, 0xff] {
        assert_eq!(usage_to_set1(u), None, "{u:#x}");
    }
}

#[test]
fn every_mapped_usage_has_a_distinct_code_apart_from_the_known_aliases() {
    let mut seen = Vec::new();
    for u in 0x04..=0x65u8 {
        if let Some(k) = usage_to_set1(u) {
            // non-US # shares the backslash's code, keypad * shares print screen's with a prefix
            if !matches!(u, 0x32) {
                assert!(!seen.contains(&k), "usage {u:#x} repeats {k:?}");
            }
            seen.push(k);
        }
    }
}

#[test]
fn a_press_and_a_release_give_a_make_and_a_break() {
    let mut s = slot(Kind::Keyboard);
    assert_eq!(keys(&mut s, [0, 0, 4, 0, 0, 0, 0, 0]), [(0x1e, false, false)]);
    assert_eq!(keys(&mut s, [0; 8]), [(0x1e, false, true)]);
}

#[test]
fn a_held_key_is_not_repeated_and_a_second_key_adds_only_itself() {
    let mut s = slot(Kind::Keyboard);
    keys(&mut s, [0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(keys(&mut s, [0, 0, 4, 5, 0, 0, 0, 0]), [(0x30, false, false)]);
    assert_eq!(keys(&mut s, [0, 0, 4, 5, 0, 0, 0, 0]), []);
}

#[test]
fn a_shifted_key_presses_the_modifier_first_and_releases_it_last() {
    let mut s = slot(Kind::Keyboard);
    assert_eq!(keys(&mut s, [2, 0, 0, 0, 0, 0, 0, 0]), [(0x2a, false, false)]);
    assert_eq!(keys(&mut s, [2, 0, 4, 0, 0, 0, 0, 0]), [(0x1e, false, false)]);
    assert_eq!(keys(&mut s, [0, 0, 0, 0, 0, 0, 0, 0]), [(0x1e, false, true), (0x2a, false, true)]);
}

#[test]
fn a_rollover_error_report_changes_nothing() {
    let mut s = slot(Kind::Keyboard);
    keys(&mut s, [0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(keys(&mut s, [0, 0, 1, 1, 1, 1, 1, 1]), []);
    assert_eq!(keys(&mut s, [0; 8]), [(0x1e, false, true)], "the held key is still known");
}

#[test]
fn a_short_report_is_ignored() {
    let mut s = slot(Kind::Keyboard);
    let mut n = 0;
    keyboard_report(&mut s, &[0, 0, 4], 0, 250, &mut |_| n += 1);
    assert_eq!(n, 0);
}

fn mouse(s: &mut Slot, r: &[u8]) -> Vec<MouseEvent> {
    let mut out = Vec::new();
    mouse_report(s, r, &mut |e| out.push(e));
    out
}

#[test]
fn a_mouse_report_gives_signed_movement_and_the_buttons() {
    let mut s = slot(Kind::Mouse);
    assert_eq!(mouse(&mut s, &[1, 40, 0xef]), [MouseEvent { buttons: 1, dx: 40, dy: -17, wheel: 0 }]);
}

#[test]
fn a_button_change_without_movement_is_still_reported() {
    let mut s = slot(Kind::Mouse);
    mouse(&mut s, &[1, 0, 0]);
    assert_eq!(mouse(&mut s, &[0, 0, 0]), [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: 0 }]);
    assert_eq!(mouse(&mut s, &[0, 0, 0]), [], "nothing changed");
}

#[test]
fn a_fourth_byte_is_the_wheel_and_is_signed() {
    let mut s = slot(Kind::Mouse);
    assert_eq!(mouse(&mut s, &[0, 1, 2, 0x01]), [MouseEvent { buttons: 0, dx: 1, dy: 2, wheel: 1 }]);
    assert_eq!(mouse(&mut s, &[0, 0, 0, 0xff]), [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: -1 }]);
    assert_eq!(mouse(&mut s, &[0, 0, 0, 0x80]), [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: -128 }]);
}

#[test]
fn a_wheel_turn_alone_is_reported_and_a_still_wheel_is_not() {
    let mut s = slot(Kind::Mouse);
    assert_eq!(mouse(&mut s, &[0, 0, 0, 3]), [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: 3 }]);
    assert_eq!(mouse(&mut s, &[0, 0, 0, 0]), []);
}

#[test]
fn a_three_byte_report_has_no_wheel() {
    let mut s = slot(Kind::Mouse);
    assert_eq!(mouse(&mut s, &[0, 1, 2]), [MouseEvent { buttons: 0, dx: 1, dy: 2, wheel: 0 }]);
}

fn bus_with(nodes: Vec<Node>) -> (Logical, Bus) {
    let mut topo = Topology::new(nodes.len());
    for (i, n) in nodes.into_iter().enumerate() {
        topo.plug(i, n);
    }
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    (hc, bus)
}

fn drain(hid: &mut Hid, hc: &mut Logical) -> (Vec<(u8, bool, bool)>, Vec<MouseEvent>) {
    let (mut k, mut m) = (Vec::new(), Vec::new());
    hid.poll(hc, &mut |e| k.push((e.code, e.extended, e.released)), &mut |e| m.push(e));
    (k, m)
}

fn push(hc: &mut Logical, port: usize, r: &[u8]) {
    hc.topo.root[port].node.as_mut().unwrap().push_report(r);
}

#[test]
fn binding_again_after_a_rescan_does_not_open_a_second_pipe() {
    let (mut hc, bus) = bus_with(std::vec![Node::keyboard(), Node::mouse()]);
    let mut hid = Hid::new();
    assert_eq!(hid.bind(&mut hc, &bus), 2);
    assert_eq!(hid.bind(&mut hc, &bus), 2);
    assert_eq!((hc.pipes.len(), hid.keyboards(), hid.mice()), (2, 1, 1));
}

#[test]
fn unbinding_a_device_closes_its_pipe_and_leaves_the_others_reading() {
    let (mut hc, bus) = bus_with(std::vec![Node::keyboard(), Node::mouse()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    assert_eq!(hid.unbind(&mut hc, 1 << 1), 1, "the mouse is address 2");
    assert_eq!((hid.keyboards(), hid.mice()), (1, 0));
    assert_eq!(hc.pipes.iter().filter(|p| p.is_none()).count(), 1);
    assert!(hc.pipes[1].is_none() && hc.pipes[0].is_some());
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, false)]);
    assert_eq!(hid.unbind(&mut hc, 1 << 1), 0, "nothing is left to close");
}

#[test]
fn a_removed_keyboard_releases_what_it_held_on_the_next_poll_only() {
    let (mut hc, bus) = bus_with(std::vec![Node::keyboard()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    push(&mut hc, 0, &[2, 0, 4, 5, 0, 0, 0, 0]);
    assert_eq!(drain(&mut hid, &mut hc).0.len(), 3, "shift, a and b go down");
    hid.unbind(&mut hc, 1);
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, true), (0x30, false, true), (0x2a, false, true)]);
    assert_eq!(drain(&mut hid, &mut hc).0, []);
}

#[test]
fn a_removed_mouse_releases_its_buttons() {
    let (mut hc, bus) = bus_with(std::vec![Node::mouse()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    push(&mut hc, 0, &[5, 0, 0]);
    drain(&mut hid, &mut hc);
    hid.unbind(&mut hc, 1);
    assert_eq!(drain(&mut hid, &mut hc).1, [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: 0 }]);
    let (mut hc, bus) = bus_with(std::vec![Node::mouse()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    hid.unbind(&mut hc, 1);
    assert_eq!(drain(&mut hid, &mut hc).1, [], "no button was down, so nothing to release");
}

#[test]
fn a_keyboard_swapped_on_its_port_binds_afresh_with_no_key_remembered() {
    let (mut hc, mut bus) = bus_with(std::vec![Node::keyboard()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    drain(&mut hid, &mut hc);
    hc.topo.unplug(0);
    hc.topo.plug(0, Node::keyboard());
    let r = hid.rescan(&mut hc, &mut bus);
    assert_eq!((r.removed, r.added), (1, 1), "the same address came back");
    assert_eq!(hid.keyboards(), 1);
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    // the old keyboard's release comes first, then the new keyboard's own press of the same key
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, true), (0x1e, false, false)]);
}

#[test]
fn a_keyboard_pulled_out_while_a_key_is_down_gets_its_break_and_stops_being_read() {
    let (mut hc, mut bus) = bus_with(std::vec![Node::keyboard()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, false)]);
    hc.topo.unplug(0);
    let r = hid.rescan(&mut hc, &mut bus);
    assert_eq!((r.removed, r.added), (1, 0));
    assert_eq!(hid.keyboards(), 0);
    assert!(hc.pipes[0].is_none(), "its pipe is closed");
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, true)]);
}

#[test]
fn a_rescan_binds_a_keyboard_plugged_in_later() {
    let mut topo = Topology::new(2);
    topo.plug(0, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    assert!(hid.rescan(&mut hc, &mut bus).is_empty());
    hc.topo.plug(1, Node::keyboard());
    assert_eq!(hid.rescan(&mut hc, &mut bus).added, 1 << 1);
    assert_eq!((hid.keyboards(), hid.mice()), (1, 1));
}

#[test]
fn a_rescan_finds_a_keyboard_hot_plugged_into_a_hub_with_no_root_port_changing() {
    let mut topo = Topology::new(1);
    topo.plug(0, Node::hub(2));
    let (mut hc, mut bus) = {
        let mut hc = Logical::new(topo);
        let mut bus = Bus::new();
        bus.scan_root(&mut hc);
        (hc, bus)
    };
    let mut hid = Hid::new();
    assert!(!usb::root_changed(&mut hc), "only the hub's port moves");
    let Some(Node { dev: usb::sim::Dev::Hub(ports), .. }) = hc.topo.root[0].node.as_mut() else { unreachable!() };
    ports[0].plug(Node::keyboard());
    hid.rescan(&mut hc, &mut bus);
    assert_eq!(hid.keyboards(), 1);
    let Some(Node { dev: usb::sim::Dev::Hub(ports), .. }) = hc.topo.root[0].node.as_mut() else { unreachable!() };
    ports[0].unplug();
    assert_eq!(hid.rescan(&mut hc, &mut bus).removed, 1 << 1);
    assert_eq!(hid.keyboards(), 0);
}

fn ms(hc: &mut Logical, n: u32) {
    hc.stall_us(n * 1000);
}

/// Polls once a millisecond for `n` milliseconds and returns the make and break codes with the
/// millisecond each came at.
fn run(hid: &mut Hid, hc: &mut Logical, n: u32) -> Vec<(u32, u8, bool)> {
    let mut out = Vec::new();
    for t in 1..=n {
        ms(hc, 1);
        hid.poll(hc, &mut |e| out.push((t, e.code, e.released)), &mut |_| {});
    }
    out
}

fn keyboard_bound() -> (Logical, Bus, Hid) {
    let (mut hc, bus) = bus_with(std::vec![Node::keyboard()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    (hc, bus, hid)
}

fn set_reports(hc: &mut Logical, port: usize) -> Vec<Vec<u8>> {
    match &hc.topo.root[port].node.as_ref().unwrap().dev {
        usb::sim::Dev::Keyboard(r) => r.set_reports.clone(),
        _ => unreachable!(),
    }
}

#[test]
fn a_held_key_repeats_after_the_delay_at_the_rate() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    let got = run(&mut hid, &mut hc, 1000);
    // the make, then repeats from 250 ms on every 33 ms (30 per second)
    let times: Vec<u32> = got.iter().map(|e| e.0).collect();
    let want: Vec<u32> = [1].into_iter().chain((0..).map(|k| 1 + 250 + 33 * k).take_while(|&t| t <= 1000)).collect();
    assert_eq!(times, want);
    assert!(got.iter().all(|e| e.1 == 0x1e && !e.2), "only makes of a");
}

#[test]
fn releasing_the_key_stops_the_repeat() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(run(&mut hid, &mut hc, 260).len(), 2, "make and the first repeat");
    push(&mut hc, 0, &[0; 8]);
    assert_eq!(run(&mut hid, &mut hc, 1), [(1, 0x1e, true)]);
    assert_eq!(run(&mut hid, &mut hc, 1000), []);
}

#[test]
fn the_newest_key_repeats_and_its_release_ends_the_repeat_even_with_the_older_key_down() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    run(&mut hid, &mut hc, 200);
    push(&mut hc, 0, &[0, 0, 4, 5, 0, 0, 0, 0]);
    // b's own delay starts when b goes down, not a's
    let got = run(&mut hid, &mut hc, 400);
    assert_eq!(got.iter().filter(|e| e.1 == 0x1e).count(), 0, "a stops repeating");
    assert_eq!(got.iter().map(|e| (e.0, e.1)).take(3).collect::<Vec<_>>(), [(1, 0x30), (251, 0x30), (284, 0x30)]);
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(run(&mut hid, &mut hc, 1000), [(1, 0x30, true)], "a stays down but does not take the repeat back");
}

#[test]
fn a_modifier_does_not_repeat_and_a_key_pressed_under_it_does() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[2, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(run(&mut hid, &mut hc, 2000), [(1, 0x2a, false)]);
    push(&mut hc, 0, &[2, 0, 4, 0, 0, 0, 0, 0]);
    let got = run(&mut hid, &mut hc, 260);
    assert_eq!(got.iter().map(|e| (e.0, e.1, e.2)).collect::<Vec<_>>(), [(1, 0x1e, false), (251, 0x1e, false)]);
}

#[test]
fn a_repeating_extended_key_keeps_its_prefix() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[0, 0, 0x52, 0, 0, 0, 0, 0]);
    let (mut seen, mut n) = (Vec::new(), 0);
    for _ in 0..260 {
        ms(&mut hc, 1);
        hid.poll(&mut hc, &mut |e| { seen.push((e.code, e.extended)); n += 1 }, &mut |_| {});
    }
    assert_eq!(seen, [(0x48, true), (0x48, true)]);
}

#[test]
fn a_poll_that_fell_far_behind_repeats_once_and_does_not_catch_up() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    drain(&mut hid, &mut hc);
    ms(&mut hc, 5000);
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, false)]);
    assert_eq!(drain(&mut hid, &mut hc).0, [], "the next is an interval away");
    ms(&mut hc, 33);
    assert_eq!(drain(&mut hid, &mut hc).0, [(0x1e, false, false)]);
}

#[test]
fn polls_every_fifteen_milliseconds_still_keep_to_the_rate() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    drain(&mut hid, &mut hc);
    let mut n = 0;
    for _ in 0..200 {
        ms(&mut hc, 15);
        n += drain(&mut hid, &mut hc).0.len();
    }
    // 3000 ms: 250 ms of delay, then 33 ms apart, each as late as the next poll allows
    assert!((82..=84).contains(&n), "{n} repeats");
}

#[test]
fn the_frame_counter_wrapping_does_not_stop_a_repeat() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    ms(&mut hc, 65_400);
    drain(&mut hid, &mut hc);
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    let got = run(&mut hid, &mut hc, 400);
    assert_eq!(got.iter().filter(|e| !e.2).count(), 1 + 5, "the make, then 250 ms and four more across the wrap at 65536");
}

#[test]
fn typematic_settings_apply_to_the_next_repeat_and_out_of_range_ones_are_refused() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    for (rate, delay) in [(1, 500), (31, 500), (10, 249), (10, 1001), (0, 500)] {
        assert!(!hid.set_typematic(rate, delay), "{rate} {delay}");
    }
    assert!(hid.set_typematic(2, 1000));
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    let times: Vec<u32> = run(&mut hid, &mut hc, 2100).iter().map(|e| e.0).collect();
    assert_eq!(times, [1, 1001, 1501, 2001]);
    assert!(!hid.set_typematic(40, 500));
    assert!(hid.set_typematic(30, 250));
}

#[test]
fn a_refused_typematic_setting_leaves_the_old_one() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    assert!(hid.set_typematic(2, 1000));
    assert!(!hid.set_typematic(30, 100));
    push(&mut hc, 0, &[0, 0, 4, 0, 0, 0, 0, 0]);
    let times: Vec<u32> = run(&mut hid, &mut hc, 1100).iter().map(|e| e.0).collect();
    assert_eq!(times, [1, 1001]);
}

#[test]
fn nt_lock_flags_become_the_boot_keyboard_led_byte() {
    assert_eq!(hid_leds(0), 0);
    assert_eq!(hid_leds(LED_NUM_LOCK), 0b001, "num lock is bit 0");
    assert_eq!(hid_leds(LED_CAPS_LOCK), 0b010, "caps lock is bit 1");
    assert_eq!(hid_leds(LED_SCROLL_LOCK), 0b100, "scroll lock is bit 2");
    assert_eq!(hid_leds(7), 0b111);
    assert_eq!(hid_leds(0x8), 0, "kana is not driven");
}

#[test]
fn the_leds_go_to_the_keyboard_as_an_output_report_once() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    assert!(!hid.leds_pending());
    assert!(set_reports(&mut hc, 0).is_empty(), "bind sends nothing while the LEDs are off");
    hid.set_leds(LED_NUM_LOCK | LED_CAPS_LOCK);
    assert!(hid.leds_pending());
    hid.sync_leds(&mut hc);
    assert!(!hid.leds_pending());
    assert_eq!(set_reports(&mut hc, 0), [[0b011]]);
    hid.sync_leds(&mut hc);
    assert_eq!(set_reports(&mut hc, 0).len(), 1, "nothing changed, nothing sent");
    hid.set_leds(LED_SCROLL_LOCK);
    hid.sync_leds(&mut hc);
    hid.set_leds(0);
    hid.sync_leds(&mut hc);
    assert_eq!(set_reports(&mut hc, 0), [[0b011], [0b100], [0b000]]);
}

#[test]
fn a_mouse_is_not_sent_the_leds() {
    let (mut hc, bus) = bus_with(std::vec![Node::mouse()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    hid.set_leds(LED_CAPS_LOCK);
    assert!(!hid.leds_pending());
    let before = hc.controls;
    hid.sync_leds(&mut hc);
    assert_eq!(hc.controls, before);
}

#[test]
fn a_keyboard_that_stalls_the_report_is_not_asked_again() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    let Some(Node { dev: usb::sim::Dev::Keyboard(r), .. }) = hc.topo.root[0].node.as_mut() else { unreachable!() };
    r.stalls_set_report = true;
    hid.set_leds(LED_NUM_LOCK);
    hid.sync_leds(&mut hc);
    assert!(!hid.leds_pending());
    let before = hc.controls;
    hid.sync_leds(&mut hc);
    assert_eq!(hc.controls, before);
}

#[test]
fn a_report_that_did_not_get_through_is_sent_again() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    hid.set_leds(LED_CAPS_LOCK);
    hc.control_timeouts = 1;
    hid.sync_leds(&mut hc);
    assert!(hid.leds_pending(), "the keyboard never showed Caps Lock, so it is still owed");
    assert!(set_reports(&mut hc, 0).is_empty());
    hid.sync_leds(&mut hc);
    assert!(!hid.leds_pending());
    assert_eq!(set_reports(&mut hc, 0), [[0b010]]);
}

#[test]
fn a_keyboard_that_never_answers_is_given_up_on_after_three_tries() {
    let (mut hc, _bus, mut hid) = keyboard_bound();
    hid.set_leds(LED_CAPS_LOCK);
    hc.control_timeouts = u32::MAX;
    for _ in 0..3 {
        assert!(hid.leds_pending());
        hid.sync_leds(&mut hc);
    }
    assert!(!hid.leds_pending());
    let before = hc.controls;
    hid.sync_leds(&mut hc);
    assert_eq!(hc.controls, before);
    // the next change is tried afresh
    hc.control_timeouts = 0;
    hid.set_leds(0);
    hid.sync_leds(&mut hc);
    assert_eq!(set_reports(&mut hc, 0), [[0]]);
}

#[test]
fn a_keyboard_plugged_in_after_a_lock_went_on_gets_the_leds_when_it_binds() {
    let mut topo = Topology::new(2);
    topo.plug(0, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    hid.set_leds(LED_CAPS_LOCK);
    hc.topo.plug(1, Node::keyboard());
    hid.rescan(&mut hc, &mut bus);
    assert_eq!(set_reports(&mut hc, 1), [[0b010]]);
    assert!(!hid.leds_pending());
}

#[test]
fn two_keyboards_each_get_the_leds() {
    let (mut hc, bus) = bus_with(std::vec![Node::keyboard(), Node::keyboard()]);
    let mut hid = Hid::new();
    hid.bind(&mut hc, &bus);
    hid.set_leds(LED_SCROLL_LOCK);
    hid.sync_leds(&mut hc);
    assert_eq!((set_reports(&mut hc, 0), set_reports(&mut hc, 1)), (std::vec![std::vec![0b100]], std::vec![std::vec![0b100]]));
}
