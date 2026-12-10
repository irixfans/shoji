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

use std::cell::Cell;

const SRC: IrqSource = IrqSource { interface: 5, bus: 1, level: 2, vector: 3 };

#[test]
fn a_chip_has_no_interrupt_unless_it_names_one() {
    unsafe {
        assert_eq!(Fake::irq_source(), None);
        assert!(!Fake::isr());
    }
}

#[test]
fn an_interrupt_with_no_vector_is_never_connected() {
    let mut connects = 0;
    let r = connect_irq(&SRC, |_| None, |_| { connects += 1; Ok(()) });
    assert_eq!(r, Err(IrqFail::NoVector));
    assert_eq!(connects, 0);
}

#[test]
fn a_failed_connect_reports_its_status() {
    let v = Vector { vector: 9, irql: 4, affinity: 1 };
    let r = connect_irq(&SRC, |_| Some(v), |_| Err(UNSUCCESSFUL));
    assert_eq!(r, Err(IrqFail::Connect(UNSUCCESSFUL)));
}

#[test]
fn the_connect_gets_the_vector_the_hal_gave_for_the_chips_source() {
    let v = Vector { vector: 9, irql: 4, affinity: 1 };
    let mut asked = None;
    let mut got = None;
    let r = connect_irq(&SRC, |s| { asked = Some(*s); Some(v) }, |v| { got = Some(*v); Ok(()) });
    assert_eq!(r, Ok(()));
    assert_eq!((asked, got), (Some(SRC), Some(v)));
}

std::thread_local! {
    static RAISED: Cell<bool> = const { Cell::new(false) };
    static ENABLED: Cell<u32> = const { Cell::new(0) };
}

/// A chip with an interrupt that is raised until the interrupt routine masks it.
struct Irq;

impl Chip for Irq {
    const NAME: &'static str = "irq";
    const SERVICE: &'static str = "irqkbd";
    unsafe fn map() -> NtStatus {
        SUCCESS
    }
    unsafe fn irq_source() -> Option<IrqSource> {
        Some(SRC)
    }
    unsafe fn isr() -> bool {
        RAISED.with(|r| r.replace(false))
    }
    unsafe fn irq_enable() {
        ENABLED.with(|e| e.set(e.get() + 1));
    }
}

#[test]
fn a_claimed_interrupt_stays_masked_until_the_deferred_pass_rearms_it() {
    let mut masked = false;
    RAISED.with(|r| r.set(true));
    unsafe {
        assert!(irq_service::<Irq>(&mut masked));
        assert!(masked);
        assert_eq!(ENABLED.with(|e| e.get()), 0);
        irq_rearm::<Irq>(&mut masked);
    }
    assert!(!masked);
    assert_eq!(ENABLED.with(|e| e.get()), 1);
}

#[test]
fn an_interrupt_the_chip_did_not_raise_is_not_claimed_and_nothing_is_rearmed() {
    let mut masked = false;
    unsafe {
        assert!(!irq_service::<Irq>(&mut masked));
        irq_rearm::<Irq>(&mut masked);
    }
    assert!(!masked);
    assert_eq!(ENABLED.with(|e| e.get()), 0);
}

#[derive(Default)]
struct Steps(Vec<&'static str>);

impl Teardown for Steps {
    fn stop_polling(&mut self) {
        self.0.push("stop polling");
    }
    fn wait_chip_idle(&mut self) {
        self.0.push("wait for the chip's work");
    }
    fn stop_chip(&mut self) {
        self.0.push("stop the chip");
    }
    fn disconnect_interrupt(&mut self) {
        self.0.push("disconnect the interrupt");
    }
    fn release_chip(&mut self) {
        self.0.push("release the chip");
    }
    fn delete_devices(&mut self) {
        self.0.push("delete the devices");
    }
}

#[test]
fn an_unload_stops_what_can_call_into_the_chip_before_it_stops_the_chip_and_frees_it() {
    let mut s = Steps::default();
    unload(&mut s);
    assert_eq!(
        s.0,
        ["stop polling", "wait for the chip's work", "stop the chip", "disconnect the interrupt", "release the chip", "delete the devices"]
    );
}

#[test]
fn a_chip_is_not_unloadable_unless_it_says_so() {
    assert!(!Fake::UNLOAD);
    assert!(!Irq::UNLOAD);
}

#[test]
fn an_indicator_request_gives_its_lock_flags() {
    assert_eq!(parse_indicators(&[0, 0, 6, 0]), Ok(6), "num and caps");
    assert_eq!(parse_indicators(&[0, 0, 1, 0, 9, 9]), Ok(1), "scroll lock, extra bytes ignored");
}

#[test]
fn a_short_indicator_request_is_refused() {
    assert_eq!(parse_indicators(&[0, 0, 6]), Err(INVALID_PARAMETER));
    assert_eq!(parse_indicators(&[]), Err(INVALID_PARAMETER));
}

#[test]
fn a_typematic_request_inside_the_reported_limits_is_taken() {
    assert_eq!(parse_typematic(&[0, 0, 30, 0, 250, 0]), Ok((30, 250)));
    assert_eq!(parse_typematic(&[0, 0, 2, 0, 0xe8, 3]), Ok((2, 1000)));
}

#[test]
fn a_typematic_request_outside_the_limits_or_too_short_is_refused() {
    for (rate, delay) in [(1u16, 500u16), (31, 500), (10, 249), (10, 1001), (0, 0)] {
        let mut b = [0u8; 6];
        b[2..4].copy_from_slice(&rate.to_le_bytes());
        b[4..6].copy_from_slice(&delay.to_le_bytes());
        assert_eq!(parse_typematic(&b), Err(INVALID_PARAMETER), "{rate} {delay}");
    }
    assert_eq!(parse_typematic(&[0, 0, 10, 0, 250]), Err(INVALID_PARAMETER));
}

#[test]
fn the_queried_defaults_are_the_limits_the_attributes_report() {
    assert_eq!((indicators(), typematic()), (0, (30, 250)));
}
