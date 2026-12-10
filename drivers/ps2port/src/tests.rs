//! Host tests of the port device names and the device-map data, which name no hardware.
extern crate std;

use super::*;
use std::string::String;
use std::vec::Vec;

struct Fake;

impl Chip for Fake {
    const NAME: &'static str = "fake";
    const SERVICE: &'static str = "fakekbd";
    unsafe fn map() -> NtStatus {
        SUCCESS
    }
}

fn text(n: &WName) -> String {
    String::from_utf16(n.units()).unwrap()
}

/// Creates a name unless `taken` has it, and records the names tried.
fn create<'a>(taken: &'a [&'a str], tried: &'a mut Vec<String>) -> impl FnMut(&WName) -> Result<(), NtStatus> + 'a {
    move |n| {
        tried.push(text(n));
        if taken.contains(&text(n).as_str()) { Err(NAME_COLLISION) } else { Ok(()) }
    }
}

#[test]
fn a_free_name_gets_unit_zero() {
    let mut tried = Vec::new();
    let (_, n) = first_free("\\Device\\KeyboardPort", create(&[], &mut tried)).ok().unwrap();
    assert_eq!(text(&n), "\\Device\\KeyboardPort0");
}

#[test]
fn a_taken_name_moves_to_the_next_unit() {
    let mut tried = Vec::new();
    let taken = ["\\Device\\KeyboardPort0", "\\Device\\KeyboardPort1"];
    let (_, n) = first_free("\\Device\\KeyboardPort", create(&taken, &mut tried)).ok().unwrap();
    assert_eq!(text(&n), "\\Device\\KeyboardPort2");
    assert_eq!(tried.len(), 3);
}

#[test]
fn another_error_stops_the_search() {
    let mut calls = 0;
    let r = first_free("\\Device\\PointerPort", |_| -> Result<(), NtStatus> {
        calls += 1;
        Err(UNSUCCESSFUL)
    });
    assert_eq!(r.err(), Some(UNSUCCESSFUL));
    assert_eq!(calls, 1);
}

#[test]
fn every_unit_taken_is_a_collision() {
    let r = first_free("\\Device\\PointerPort", |_| -> Result<(), NtStatus> { Err(NAME_COLLISION) });
    assert_eq!(r.err(), Some(NAME_COLLISION));
}

#[test]
fn two_digit_units_are_spelled_out() {
    assert_eq!(text(&WName::unit("\\Device\\PointerPort", 12)), "\\Device\\PointerPort12");
}

#[test]
fn the_device_map_names_the_chips_service() {
    let want = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\fakekbd";
    assert_eq!(text(&device_map_data::<Fake>()), want);
}

#[test]
fn a_pointer_failure_deletes_the_keyboard_device() {
    let mut deleted = Vec::new();
    let r = make_ports(
        |prefix, mouse| if mouse { Err(UNSUCCESSFUL) } else { Ok((7u32, WName::unit(prefix, 0))) },
        |dev| deleted.push(dev),
    );
    assert_eq!(r.err(), Some(("cannot create the pointer port device, status ", UNSUCCESSFUL)));
    assert_eq!(deleted, [7]);
}

#[test]
fn a_keyboard_failure_deletes_nothing() {
    let mut deleted: Vec<u32> = Vec::new();
    let r = make_ports(|_, _| Err::<(u32, WName), _>(NO_SUCH_DEVICE), |dev| deleted.push(dev));
    assert_eq!(r.err(), Some(("cannot create the keyboard port device, status ", NO_SUCH_DEVICE)));
    assert!(deleted.is_empty());
}

#[test]
fn both_devices_are_kept_when_both_are_made() {
    let mut deleted: Vec<u32> = Vec::new();
    let r = make_ports(|prefix, mouse| Ok((mouse as u32, WName::unit(prefix, 0))), |dev| deleted.push(dev));
    let ((k, kn), (m, mn)) = r.ok().unwrap();
    assert_eq!((k, m), (0, 1));
    assert_eq!((text(&kn), text(&mn)), ("\\Device\\KeyboardPort0".into(), "\\Device\\PointerPort0".into()));
    assert!(deleted.is_empty());
}
