//! Host tests of port discovery, the claim, the debugger-port skip and name allocation.
extern crate std;

use super::ports::*;
use super::*;
use core::sync::atomic::{AtomicU32, Ordering};
use std::cell::{Cell, RefCell};
use std::vec::Vec;

const NODE: PortNode = PortNode { interface: 5, bus: 1, start: 0x1f39_8000, len: 0x800, memory: true };

/// A CM_FULL_RESOURCE_DESCRIPTOR: interface, bus, version and revision, the count and the descriptors.
fn node_data(descs: &[[u32; 4]]) -> Vec<u8> {
    let mut w = std::vec![0xffff_ffff, 0, 0x0001_0001, descs.len() as u32];
    w.extend(descs.iter().flatten());
    w.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Type, share disposition and flags in one word, then the three words of the union.
const fn port(flags: u32, lo: u32, len: u32) -> [u32; 4] {
    [1 | 1 << 8 | flags << 16, lo, 0, len]
}

#[test]
fn parse_node_reads_a_memory_port() {
    let d = node_data(&[port(0, 0x1f39_8000, 0x800)]);
    assert_eq!(parse_node(5, 1, &d), Some(NODE));
}

#[test]
fn parse_node_reads_an_io_port_and_the_high_word() {
    let mut p = port(1, 0x178, 8);
    p[2] = 3;
    let d = node_data(&[[2 | 1 << 8, 4, 0x19, 0], p]);
    let n = parse_node(1, 0, &d).unwrap();
    assert_eq!((n.start, n.len, n.memory, n.interface, n.bus), (3 << 32 | 0x178, 8, false, 1, 0));
}

#[test]
fn parse_node_steps_over_device_specific_data() {
    // a DeviceSpecific descriptor is followed by its DataSize bytes
    let mut d = node_data(&[[5 | 1 << 8, 8, 0, 0], port(0, 0x100, 4)]);
    d.splice(16 + 16..16 + 16, [0xaa; 8]);
    assert_eq!(parse_node(0, 0, &d).map(|n| n.start), Some(0x100));
}

#[test]
fn parse_node_refuses_a_node_without_a_port_or_cut_short() {
    assert_eq!(parse_node(0, 0, &node_data(&[[2 | 1 << 8, 4, 0x19, 0]])), None);
    let d = node_data(&[port(0, 0x100, 4)]);
    assert_eq!(parse_node(0, 0, &d[..d.len() - 1]), None);
    assert_eq!(parse_node(0, 0, &[]), None);
}

#[test]
fn claim_lists_the_nodes_port_in_the_nodes_terms() {
    let c = Claim::new(&NODE, false);
    // one list; interface and bus; version 1 revision 1, one descriptor; Port, driver exclusive, memory; start, length
    assert_eq!(c.list, [1, 5, 1, 0x0001_0001, 1, 1 | 2 << 8, 0x1f39_8000, 0, 0x800]);
    assert!(!c.override_conflict);
}

#[test]
fn claim_marks_an_io_range_and_splits_the_start() {
    let n = PortNode { interface: 1, bus: 0, start: 0x1_0000_0178, len: 8, memory: false };
    assert_eq!(Claim::new(&n, false).list[5..], [1 | 2 << 8 | 1 << 16, 0x178, 1, 8]);
}

#[test]
fn claim_overrides_a_conflict_only_for_a_range_the_hal_reported() {
    assert!(Claim::new(&NODE, true).override_conflict);
    assert!(!Claim::new(&NODE, false).override_conflict);
}

/// A KEY_VALUE_FULL_INFORMATION: title index, type, the data's offset and length, the name length, then the data at 24.
fn kvfi(data: &[u8]) -> Vec<u8> {
    let head = [0u32, 3, 24, data.len() as u32, 0, 0];
    head.iter().flat_map(|v| v.to_le_bytes()).chain(data.iter().copied()).collect()
}

/// The three slots of ControllerInformation: the identifier, the configuration data, the component information.
fn slots<'a>(info: [Option<&'a Vec<u8>>; 3]) -> [*const u8; 3] {
    info.map(|v| v.map_or(core::ptr::null(), |v| v.as_ptr()))
}

fn call_collect(found: &mut Nodes, bus_type: u32, bus: u32, info: &[*const u8; 3]) {
    let ctx = (found as *mut Nodes).cast();
    let st = unsafe { collect(ctx, core::ptr::null(), bus_type, bus, core::ptr::null(), 17, 0, info.as_ptr(), 0, 0, core::ptr::null()) };
    assert_eq!(st, SUCCESS);
}

#[test]
fn collect_reads_the_configuration_data_slot_not_the_identifier() {
    // the identifier's text must not parse as a node, and a node in the component information is not ours
    let ident = kvfi(b"COM1\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
    let config = kvfi(&node_data(&[port(0, 0x1f39_8000, 0x800)]));
    let other = kvfi(&node_data(&[port(0, 0x100, 4)]));
    let mut found = Nodes::new();
    call_collect(&mut found, 5, 1, &slots([Some(&ident), Some(&config), Some(&other)]));
    assert_eq!(found.as_slice(), [NODE]);
}

#[test]
fn collect_skips_a_node_with_no_configuration_data() {
    let ident = kvfi(b"COM1");
    let mut found = Nodes::new();
    call_collect(&mut found, 5, 1, &slots([Some(&ident), None, None]));
    assert!(found.as_slice().is_empty());
}

#[test]
fn collect_keeps_at_most_eight_nodes() {
    let config = kvfi(&node_data(&[port(0, 0x1000, 8)]));
    let mut found = Nodes::new();
    for _ in 0..10 {
        call_collect(&mut found, 0, 0, &slots([None, Some(&config), None]));
    }
    assert_eq!(found.as_slice().len(), 8);
}

std::thread_local! {
    static QUERIED: RefCell<Vec<(u32, u32)>> = const { RefCell::new(Vec::new()) };
    static TREE: RefCell<Vec<(u32, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
}

/// The tree's nodes: for each bus type, the callout runs once per node found under it.
#[no_mangle]
extern "C" fn IoQueryDeviceDescription(
    bus_type: *const u32,
    bus: *const u32,
    ctl_type: *const u32,
    _ctl: *const u32,
    _periph_type: *const u32,
    _periph: *const u32,
    callout: ports::Callout,
    ctx: *mut c_void,
) -> NtStatus {
    let (bt, ct) = unsafe { (*bus_type, *ctl_type) };
    assert!(bus.is_null(), "every bus number");
    QUERIED.with_borrow_mut(|q| q.push((bt, ct)));
    for (_, info) in TREE.with_borrow(|t| t.iter().filter(|(b, _)| *b == bt).cloned().collect::<Vec<_>>()) {
        let ident = kvfi(b"");
        let slots = slots([Some(&ident), Some(&info), None]);
        unsafe { callout(ctx, core::ptr::null(), bt, 0, core::ptr::null(), ct, 0, slots.as_ptr(), 0, 0, core::ptr::null()) };
    }
    UNSUCCESSFUL
}

#[test]
fn nodes_asks_every_bus_type_for_serial_controllers() {
    let data = kvfi(&node_data(&[port(0, 0x1f39_8000, 0x800)]));
    TREE.set(std::vec![(5, data)]);
    QUERIED.take();
    let found = unsafe { nodes() };
    assert_eq!(found.as_slice(), [PortNode { bus: 0, ..NODE }]);
    let q = QUERIED.take();
    assert_eq!(q.iter().map(|q| q.0).collect::<Vec<_>>(), (0..16).collect::<Vec<_>>());
    assert!(q.iter().all(|q| q.1 == 17), "SerialController");
}

/// The HAL's variable, and the import slot that holds its address.
static FAKE_KD: AtomicU32 = AtomicU32::new(0);
#[allow(dead_code)]
struct Slot(*const u32);
unsafe impl Sync for Slot {}
#[no_mangle]
static __imp_KdComPortInUse: Slot = Slot(&FAKE_KD as *const AtomicU32 as *const u32);

/// One test: the variable is shared by every thread.
#[test]
fn debugger_port_is_the_hal_variables_value_and_none_while_it_names_no_port() {
    FAKE_KD.store(0x8000_6000, Ordering::Relaxed);
    assert_eq!(unsafe { debugger_port() }, Some(0x8000_6000));
    FAKE_KD.store(0, Ordering::Relaxed);
    assert_eq!(unsafe { debugger_port() }, None);
}

#[test]
fn release_reports_an_empty_resource_list() {
    assert_eq!(reported_release(), Ok(()));
    let (words, len, over) = SEEN.take().unwrap();
    assert_eq!((words, len, over), (std::vec![0], 4, 0));
}

fn reported_release() -> Result<(), NtStatus> {
    ANSWER.set((SUCCESS, 0));
    unsafe { release(core::ptr::null_mut()) }
}

std::thread_local! {
    static SEEN: RefCell<Option<(Vec<u32>, u32, u8)>> = const { RefCell::new(None) };
    static ANSWER: Cell<(NtStatus, u8)> = const { Cell::new((0, 0)) };
}

#[no_mangle]
extern "system" fn RtlInitUnicodeString(dst: *mut UnicodeString, src: *const u16) {
    let mut n = 0;
    while unsafe { *src.add(n) } != 0 {
        n += 1;
    }
    unsafe { *dst = UnicodeString { length: 2 * n as u16, max: 2 * n as u16 + 2, buffer: src } };
}

#[no_mangle]
extern "C" fn IoReportResourceUsage(
    class: *const UnicodeString,
    _driver: *mut c_void,
    list: *const u32,
    len: u32,
    device: *mut c_void,
    _device_list: *const u32,
    _device_len: u32,
    over: u8,
    conflict: *mut u8,
) -> NtStatus {
    assert!(!class.is_null() && unsafe { (*class).length } > 0, "a class name");
    assert!(device.is_null(), "a driver-level claim");
    let words = unsafe { core::slice::from_raw_parts(list, len as usize / 4) }.to_vec();
    let (st, c) = ANSWER.get();
    SEEN.set(Some((words, len, over)));
    crate::tests::EVENTS.with_borrow_mut(|e| e.push(if len == 4 { "release" } else { "claim" }));
    unsafe { *conflict = c };
    st
}

fn reported(claim: &Claim, answer: (NtStatus, u8)) -> Result<(), NtStatus> {
    ANSWER.set(answer);
    unsafe { claim_port(core::ptr::null_mut(), claim) }
}

/// The report path's two sinks, the HAL console and `DbgPrint`; the tests only note that a line went out.
#[no_mangle]
extern "system" fn HalDisplayString(_s: *const u8) {
    crate::tests::EVENTS.with_borrow_mut(|e| e.push("say"));
}
#[no_mangle]
extern "C" fn DbgPrint(_fmt: *const u8, _s: *const u8) -> u32 {
    crate::tests::EVENTS.with_borrow_mut(|e| e.push("say"));
    0
}

fn run_take(answer: (NtStatus, u8), map_ok: bool) -> (Result<(), NtStatus>, Vec<&'static str>) {
    ANSWER.set(answer);
    crate::tests::MAP_OK.set(map_ok);
    crate::tests::EVENTS.take();
    let r = unsafe { take_port::<crate::tests::Mock>(core::ptr::null_mut()) };
    (r, crate::tests::EVENTS.take())
}

#[test]
fn take_port_claims_before_it_maps() {
    assert_eq!(run_take((SUCCESS, 0), true), (Ok(()), std::vec!["claim", "map"]));
}

#[test]
fn take_port_does_not_map_a_port_whose_claim_is_refused() {
    let (r, events) = run_take((CONFLICTING_ADDRESSES, 1), true);
    assert_eq!(r, Err(CONFLICTING_ADDRESSES));
    assert_eq!(events, std::vec!["claim", "say"], "no map");
}

#[test]
fn take_port_gives_the_claim_back_when_the_map_fails() {
    let (r, events) = run_take((SUCCESS, 0), false);
    assert_eq!(r, Err(UNSUCCESSFUL));
    assert_eq!(events, std::vec!["claim", "map", "release"]);
    assert_eq!(SEEN.take().unwrap().0, std::vec![0], "an empty resource list");
}

#[test]
fn claim_port_passes_the_list_and_the_override_flag() {
    assert_eq!(reported(&Claim::new(&NODE, false), (SUCCESS, 0)), Ok(()));
    let (words, len, over) = SEEN.take().unwrap();
    assert_eq!((words, len, over), (Claim::new(&NODE, false).list.to_vec(), 36, 0));
    assert_eq!(reported(&Claim::new(&NODE, true), (SUCCESS, 0)), Ok(()));
    assert_eq!(SEEN.take().unwrap().2, 1);
}

#[test]
fn claim_port_refuses_a_port_whose_claim_conflicts() {
    assert_eq!(reported(&Claim::new(&NODE, false), (CONFLICTING_ADDRESSES, 1)), Err(CONFLICTING_ADDRESSES));
    // a success status with the conflict flag set is still a conflict when nothing is overridden
    assert_eq!(reported(&Claim::new(&NODE, false), (SUCCESS, 1)), Err(CONFLICTING_ADDRESSES));
    assert_eq!(reported(&Claim::new(&NODE, false), (UNSUCCESSFUL, 0)), Err(UNSUCCESSFUL));
}

#[test]
fn claim_port_accepts_an_overridden_conflict() {
    assert_eq!(reported(&Claim::new(&NODE, true), (SUCCESS, 1)), Ok(()));
}

#[test]
fn pick_uses_the_node_listed_for_the_chips_range() {
    let own = PortNode { interface: 0, bus: 0, start: 0x1f39_8000, len: 8, memory: true };
    let Pick::Port(p) = pick(&[PortNode { start: 0x1000, ..NODE }, NODE], own, None) else { panic!("skipped") };
    assert_eq!(p, NODE);
}

#[test]
fn pick_falls_back_to_the_chips_own_range_when_no_node_lists_it() {
    let Pick::Port(p) = pick(&[PortNode { start: 0x1000, ..NODE }], NODE, None) else { panic!("skipped") };
    assert_eq!(p, NODE);
    assert!(matches!(pick(&[], NODE, None), Pick::Port(_)));
}

#[test]
fn pick_compares_the_debuggers_port_with_the_nodes_low_word() {
    let high = PortNode { start: 0x1_8000_6000, ..NODE };
    assert!(matches!(pick(&[], high, Some(0x8000_6000)), Pick::Debugger));
}

#[test]
fn pick_skips_the_debuggers_port() {
    assert!(matches!(pick(&[NODE], NODE, Some(0x1f39_8000)), Pick::Debugger));
    assert!(matches!(pick(&[], NODE, Some(0x1f39_8000)), Pick::Debugger));
    assert!(matches!(pick(&[NODE], NODE, Some(0x1f39_0000)), Pick::Port(_)));
    assert!(matches!(pick(&[NODE], NODE, None), Pick::Port(_)));
}

#[test]
fn first_free_skips_the_taken_names() {
    let taken = [0, 1, 3];
    let mut tried = Vec::new();
    let got = first_free(0, |n| {
        tried.push(n);
        if taken.contains(&n) { NAME_COLLISION } else { SUCCESS }
    });
    assert_eq!((got, tried), (Ok(2), std::vec![0, 1, 2]));
    assert_eq!(first_free(1, |n| if n < 4 { NAME_COLLISION } else { SUCCESS }), Ok(4));
}

#[test]
fn first_free_stops_on_a_real_error_and_when_nothing_is_free() {
    assert_eq!(first_free(0, |n| if n == 2 { INVALID_PARAMETER } else { NAME_COLLISION }), Err(INVALID_PARAMETER));
    assert_eq!(first_free(0, |_| NAME_COLLISION), Err(NAME_COLLISION));
}

fn text(buf: &[u16; NAME_CAP], n: usize) -> std::string::String {
    assert_eq!(buf[n], 0, "NUL-terminated");
    std::string::String::from_utf16(&buf[..n]).unwrap()
}

#[test]
fn numbered_builds_the_device_and_dos_names() {
    let mut b = [0u16; NAME_CAP];
    let n = numbered(&["\\Device\\", "Serial"], 12, &mut b);
    assert_eq!(text(&b, n), "\\Device\\Serial12");
    let n = numbered(&["COM"], 0, &mut b);
    assert_eq!(text(&b, n), "COM0");
    let n = numbered(&["\\DosDevices\\", "COM"], 3, &mut b);
    assert_eq!(text(&b, n), "\\DosDevices\\COM3");
}
