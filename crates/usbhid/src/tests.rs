use super::*;
use std::vec::Vec;

fn slot(kind: Kind) -> Slot {
    Slot { pipe: PipeId(0), kind, mods: 0, keys: [0; 6], buttons: 0 }
}

fn keys(s: &mut Slot, r: [u8; 8]) -> Vec<(u8, bool, bool)> {
    let mut out = Vec::new();
    keyboard_report(s, &r, &mut |e| out.push((e.code, e.extended, e.released)));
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
    keyboard_report(&mut s, &[0, 0, 4], &mut |_| n += 1);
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
    assert_eq!(mouse(&mut s, &[1, 40, 0xef]), [MouseEvent { buttons: 1, dx: 40, dy: -17 }]);
}

#[test]
fn a_button_change_without_movement_is_still_reported() {
    let mut s = slot(Kind::Mouse);
    mouse(&mut s, &[1, 0, 0]);
    assert_eq!(mouse(&mut s, &[0, 0, 0]), [MouseEvent { buttons: 0, dx: 0, dy: 0 }]);
    assert_eq!(mouse(&mut s, &[0, 0, 0]), [], "nothing changed");
}

#[test]
fn a_wheel_byte_is_ignored() {
    let mut s = slot(Kind::Mouse);
    assert_eq!(mouse(&mut s, &[0, 1, 2, 0x7f]), [MouseEvent { buttons: 0, dx: 1, dy: 2 }]);
}
