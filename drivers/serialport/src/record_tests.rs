//! Host tests of what a recording chip leaves in the registry: the loopback result at load, and how the port takes input.
extern crate std;

use super::irq_tests::*;
use super::port_tests::REGISTRY;
use super::tests::{Mock, ECHO, FIFO};
use super::*;
use std::string::String;
use std::vec::Vec;

/// The values written since the last call: service, value name and text, all under Services.
fn written() -> Vec<(String, String, String)> {
    REGISTRY
        .take()
        .into_iter()
        .map(|(rel, ty, path, name, value)| {
            assert_eq!((rel, ty), (1, 1), "a REG_SZ under Services");
            (path, name, value)
        })
        .collect()
}

fn entry(name: &str, value: &str) -> (String, String, String) {
    ("mock".into(), name.into(), value.into())
}

#[test]
fn the_load_time_loopback_is_written_for_the_facts_file() {
    let mut e = new_ext();
    ECHO.set(true);
    REGISTRY.take();
    unsafe { self_test::<Mock>(&mut e) };
    ECHO.set(false);
    assert_eq!(written(), [entry("Loopback", "9600 ok 256 bad 0, 115200 ok 256 bad 0")]);
}

#[test]
fn a_loopback_that_loses_bytes_or_has_no_such_rate_says_so() {
    record::loopback("mock", &[(9600, Some((250, 6))), (115_200, None)]);
    assert_eq!(written(), [entry("Loopback", "9600 ok 250 bad 6, 115200 skipped")]);
}

#[test]
fn a_connected_port_is_written_as_interrupt_driven() {
    REGISTRY.take();
    let (_e, on) = armed(Some(LEVEL), 0x61);
    assert!(on);
    assert_eq!(written(), [entry("Delivery", "interrupt")]);
}

#[test]
fn a_port_left_polled_is_written_as_polling() {
    REGISTRY.take();
    armed(None, 0x61);
    armed(Some(LEVEL), 0);
    assert_eq!(written(), [entry("Delivery", "polling"), entry("Delivery", "polling")]);
}

/// The cleanup dispatch of a device whose extension is `e`.
fn cleanup(e: &mut PortExt) {
    cleanup_of::<Mock>(e)
}

fn cleanup_of<C: Chip>(e: &mut PortExt) {
    let mut object = [0usize; 16];
    let mut irp = [0u8; 256];
    unsafe {
        *object.as_mut_ptr().cast::<u8>().add(DEV_EXTENSION).cast::<*mut PortExt>() = e;
        dispatch_cleanup::<C>(object.as_mut_ptr().cast(), irp.as_mut_ptr().cast());
    }
}

#[test]
fn giving_up_the_interrupt_is_written_at_the_next_cleanup_not_in_the_deferred_routine() {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    REGISTRY.take();
    for n in 1..=3 {
        FIFO.with_borrow_mut(|f| f.push_back(n));
        timer_tick(&e);
    }
    assert_eq!(e.irq_dead.load(Ordering::Relaxed), 1);
    assert!(written().is_empty(), "the deferred routine runs above passive level");
    cleanup(&mut e);
    assert_eq!(written(), [entry("Delivery", "polling after the interrupt gave up")]);
    cleanup(&mut e);
    assert!(written().is_empty(), "once");
}

#[test]
fn a_cleanup_with_the_interrupt_still_in_use_writes_nothing() {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    REGISTRY.take();
    cleanup(&mut e);
    assert!(written().is_empty());
}

#[test]
fn a_chip_with_no_loopback_writes_what_its_interrupt_delivered_at_cleanup() {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    e.by_irq.store(4096, Ordering::Relaxed);
    e.by_poll.store(12, Ordering::Relaxed);
    REGISTRY.take();
    cleanup_of::<Quiet>(&mut e);
    assert_eq!(written(), [("quiet".into(), "Received".into(), "4096 by interrupt, 12 by poll".into())]);
}

#[test]
fn a_cleanup_with_nothing_received_writes_no_count() {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    REGISTRY.take();
    cleanup_of::<Quiet>(&mut e);
    assert!(written().is_empty());
}
