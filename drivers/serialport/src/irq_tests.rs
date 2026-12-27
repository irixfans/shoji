//! Host tests of interrupt mode: the node's Interrupt descriptor, the connection, the interrupt routine and the
//! synchronisation of register access with it.
extern crate std;

use super::ports::*;
use super::tests::{Mock, ASKING, CONNECTED, ECHO, IRQ_LOG, SENT, SYNC};
use super::*;
use std::boxed::Box;
use std::cell::{Cell, RefCell};
use std::vec::Vec;

/// What the HAL and the kernel were asked, and what they answer.
#[derive(Clone, Copy, Default)]
struct Hal {
    /// The vector the HAL gives; 0 is its refusal.
    vector: u32,
    connect: NtStatus,
}

std::thread_local! {
    static HAL: Cell<Hal> = const { Cell::new(Hal { vector: 0, connect: 0 }) };
    /// `HalGetInterruptVector`'s arguments: interface, bus, level, vector.
    static VECTORS: RefCell<Vec<[u32; 4]>> = const { RefCell::new(Vec::new()) };
    /// `IoConnectInterrupt`'s vector, irql, synchronise irql, mode, share and affinity.
    static CONNECTS: RefCell<Vec<[u32; 6]>> = const { RefCell::new(Vec::new()) };
    static QUEUED: Cell<u32> = const { Cell::new(0) };
    static SYNCS: Cell<u32> = const { Cell::new(0) };
    pub(crate) static PERIODS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

const IRQL: u8 = 21;
const AFFINITY: u32 = 1;
static OBJECT: u8 = 0;

#[no_mangle]
extern "C" fn HalGetInterruptVector(iface: u32, bus: u32, level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    VECTORS.with_borrow_mut(|v| v.push([iface, bus, level, vector]));
    unsafe {
        *irql = IRQL;
        *affinity = AFFINITY;
    }
    HAL.get().vector
}

#[no_mangle]
extern "C" fn IoConnectInterrupt(
    object: *mut *mut c_void,
    _isr: Isr,
    ctx: *mut c_void,
    lock: *mut c_void,
    vector: u32,
    irql: u8,
    sync_irql: u8,
    mode: u32,
    share: u8,
    affinity: u32,
    floating: u8,
) -> NtStatus {
    assert!(!ctx.is_null() && lock.is_null() && floating == 0);
    CONNECTS.with_borrow_mut(|c| c.push([vector, irql as u32, sync_irql as u32, mode, share as u32, affinity]));
    let st = HAL.get().connect;
    if st == SUCCESS {
        unsafe { *object = (&raw const OBJECT).cast_mut().cast() };
        CONNECTED.set(true);
    }
    st
}

#[no_mangle]
extern "C" fn KeInsertQueueDpc(_dpc: *mut c_void, _a: *mut c_void, _b: *mut c_void) -> u8 {
    QUEUED.set(QUEUED.get() + 1);
    1
}

#[no_mangle]
extern "C" fn KeSynchronizeExecution(interrupt: *mut c_void, routine: unsafe extern "C" fn(*mut c_void) -> u8, ctx: *mut c_void) -> u8 {
    assert_eq!(interrupt.cast_const(), (&raw const OBJECT).cast(), "the interrupt object the connection returned");
    assert!(!SYNC.replace(true), "synchronised twice");
    SYNCS.set(SYNCS.get() + 1);
    let r = unsafe { routine(ctx) };
    SYNC.set(false);
    r
}

fn reset_world(hal: Hal) {
    HAL.set(hal);
    VECTORS.take();
    CONNECTS.take();
    PERIODS.take();
    QUEUED.set(0);
    SYNCS.set(0);
    SYNC.set(false);
    CONNECTED.set(false);
    ASKING.set(false);
    IRQ_LOG.take();
}

pub(crate) const LEVEL: Irq = Irq { level: 4, vector: 0x19, latched: false };

fn node_with(irq: Option<Irq>) -> PortNode {
    PortNode { irq, ..unsafe { Mock::locate(0) }.unwrap() }
}

pub(crate) fn new_ext() -> Box<PortExt> {
    let e: Box<PortExt> = Box::new(unsafe { core::mem::zeroed() });
    super::tests::EXT.set(&*e);
    e
}

/// A port armed with the HAL giving `vector`.
pub(crate) fn armed(irq: Option<Irq>, vector: u32) -> (Box<PortExt>, bool) {
    reset_world(Hal { vector, connect: SUCCESS });
    let mut e = new_ext();
    let on = unsafe { arm_port::<Mock>(&mut e, &node_with(irq)) };
    (e, on)
}

/// A Port descriptor then an Interrupt descriptor with `flags`, as a node's data.
fn data(flags: u32, interrupt_first: bool) -> Vec<u8> {
    let port = [1 | 1 << 8, 0x1f39_8000, 0, 8];
    let irq = [2 | 3 << 8 | flags << 16, 4, 0x19, 0xff];
    let descs = if interrupt_first { [irq, port] } else { [port, irq] };
    let mut w = std::vec![0xffff_ffff, 0, 0x0001_0001, 2];
    w.extend(descs.iter().flatten());
    w.iter().flat_map(|v| v.to_le_bytes()).collect()
}

#[test]
fn parse_node_reads_the_interrupt_descriptor_before_or_after_the_port() {
    for first in [false, true] {
        let n = parse_node(5, 1, &data(0, first)).unwrap();
        assert_eq!(n.irq, Some(LEVEL), "interrupt first: {first}");
        assert_eq!(n.start, 0x1f39_8000);
    }
}

#[test]
fn parse_node_reads_the_latched_flag() {
    assert_eq!(parse_node(5, 1, &data(1, false)).unwrap().irq, Some(Irq { latched: true, ..LEVEL }));
}

#[test]
fn parse_node_without_an_interrupt_descriptor_gives_none() {
    let mut d = data(0, false);
    d.truncate(16 + 16);
    d[12] = 1;
    assert_eq!(parse_node(5, 1, &d).unwrap().irq, None);
}

#[test]
fn isr_masks_the_source_and_queues_the_dpc_when_the_port_asks() {
    reset_world(Hal::default());
    let e = new_ext();
    ASKING.set(true);
    assert_eq!(unsafe { isr::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast()) }, 1);
    assert_eq!(IRQ_LOG.take(), ["mask"]);
    assert_eq!(QUEUED.get(), 1);
}

#[test]
fn isr_declines_an_interrupt_that_is_not_the_ports() {
    reset_world(Hal::default());
    let e = new_ext();
    assert_eq!(unsafe { isr::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast()) }, 0);
    assert!(IRQ_LOG.take().is_empty(), "a shared vector's other device is left alone");
    assert_eq!(QUEUED.get(), 0);
}

#[test]
fn a_level_interrupt_is_connected_shareable_at_the_hals_irql_with_the_nodes_level_and_vector() {
    let (e, on) = armed(Some(LEVEL), 0x61);
    assert!(on && !e.interrupt.is_null());
    assert_eq!(VECTORS.take(), [[5, 0, 4, 0x19]], "the node's bus type, bus, level and vector");
    assert_eq!(CONNECTS.take(), [[0x61, IRQL as u32, IRQL as u32, 0, 1, AFFINITY]]);
}

#[test]
fn a_chip_can_ask_the_hal_about_a_different_bus_than_the_node_is_filed_under() {
    super::tests::ROUTE.set(Some((5, 1)));
    armed(Some(LEVEL), 0x61);
    super::tests::ROUTE.set(None);
    assert_eq!(VECTORS.take(), [[5, 1, 4, 0x19]], "the chip's interface and bus, the node's level and vector");
}

#[test]
fn a_latched_interrupt_is_connected_latched_and_not_shared() {
    armed(Some(Irq { latched: true, ..LEVEL }), 0x61);
    assert_eq!(CONNECTS.take(), [[0x61, IRQL as u32, IRQL as u32, 1, 0, AFFINITY]]);
}

#[test]
fn a_node_with_no_interrupt_is_polled_every_poll_period() {
    let (e, on) = armed(None, 0x61);
    assert!(!on && e.interrupt.is_null());
    assert!(VECTORS.take().is_empty() && CONNECTS.take().is_empty(), "the HAL is not asked");
    assert_eq!(PERIODS.take(), [POLL_MS]);
    assert!(IRQ_LOG.take().is_empty(), "no source is enabled");
}

#[test]
fn a_vector_the_hal_refuses_leaves_the_port_polled() {
    let (e, on) = armed(Some(LEVEL), 0);
    assert!(!on && e.interrupt.is_null());
    assert!(CONNECTS.take().is_empty());
    assert_eq!(PERIODS.take(), [POLL_MS]);
}

#[test]
fn a_refused_connection_leaves_the_port_polled() {
    reset_world(Hal { vector: 0x61, connect: UNSUCCESSFUL });
    let mut e = new_ext();
    e.interrupt = 8 as *mut c_void;
    assert!(!unsafe { arm_port::<Mock>(&mut e, &node_with(Some(LEVEL))) });
    assert!(e.interrupt.is_null(), "no half-connected object is left for the synchronisation");
    assert_eq!(PERIODS.take(), [POLL_MS]);
    assert!(IRQ_LOG.take().is_empty());
}

#[test]
fn a_chip_that_cannot_interrupt_stays_polled_whatever_the_node_says() {
    reset_world(Hal { vector: 0x61, connect: SUCCESS });
    let mut e = new_ext();
    assert!(!unsafe { arm_port::<super::port_tests::Single>(&mut e, &node_with(Some(LEVEL))) });
    assert!(VECTORS.take().is_empty() && CONNECTS.take().is_empty());
    assert_eq!(PERIODS.take(), [POLL_MS]);
}

#[test]
fn with_the_interrupt_the_timer_is_a_slower_backstop_and_the_source_is_enabled() {
    let (_e, on) = armed(Some(LEVEL), 0x61);
    assert!(on);
    assert_eq!(PERIODS.take(), [BACKSTOP_MS]);
    assert!(BACKSTOP_MS > POLL_MS);
    assert_eq!(IRQ_LOG.take(), ["enable"]);
}

#[test]
fn the_dpc_drains_then_enables_the_source_the_isr_masked() {
    let (e, _) = armed(Some(LEVEL), 0x61);
    IRQ_LOG.take();
    ASKING.set(true);
    super::tests::FIFO.with_borrow_mut(|f| f.extend([1, 2]));
    assert_eq!(unsafe { isr::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast()) }, 1);
    assert!(ring_len(&e) == 0, "the interrupt routine reads no byte");
    unsafe { poll::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast(), null_mut(), null_mut()) };
    assert_eq!(core::iter::from_fn(|| ring_pop(&e)).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(IRQ_LOG.take(), ["mask", "enable"]);
}

#[test]
fn the_poll_of_an_unconnected_port_enables_nothing() {
    let (e, _) = armed(None, 0);
    unsafe { poll::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast(), null_mut(), null_mut()) };
    assert!(IRQ_LOG.take().is_empty());
    assert_eq!(SYNCS.get(), 0, "a polled port needs no synchronisation");
}

#[test]
fn a_connected_ports_register_access_runs_synchronised_with_its_interrupt() {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    SYNCS.set(0);
    e.baud = 9600;
    // the mock chip asserts every access of a connected port is inside the synchronisation
    unsafe {
        assert!(apply_line::<Mock>(&mut e));
        write_mcr::<Mock>(&e);
        assert_eq!(modem_status::<Mock>(&e), 0x30);
        drain::<Mock>(&e);
        open_port::<Mock>(&e);
        assert_eq!(send_burst::<Mock>(&e, &[1, 2, 3]), Some(3));
    }
    assert_eq!(SYNCS.get(), 6);
}

#[test]
fn opening_a_connected_port_enables_the_source_again_after_the_fifo_clear() {
    let (e, _) = armed(Some(LEVEL), 0x61);
    IRQ_LOG.take();
    unsafe { open_port::<Mock>(&e) };
    assert_eq!(IRQ_LOG.take(), ["enable"]);
}

pub(crate) fn timer_tick(e: &PortExt) {
    unsafe { poll::<Mock>(null_mut(), (e as *const PortExt).cast_mut().cast(), null_mut(), null_mut()) };
}

#[test]
fn a_port_whose_interrupt_never_announces_input_is_polled_after_three_ticks() {
    let (e, _) = armed(Some(LEVEL), 0x61);
    IRQ_LOG.take();
    PERIODS.take();
    for n in 1..=3 {
        super::tests::FIFO.with_borrow_mut(|f| f.push_back(n));
        timer_tick(&e);
    }
    assert_eq!(IRQ_LOG.take(), ["enable", "enable", "mask"], "the third tick leaves the source masked");
    assert_eq!(PERIODS.take(), [POLL_MS], "back to the poll period");
    assert_eq!(core::iter::from_fn(|| ring_pop(&e)).collect::<Vec<_>>(), [1, 2, 3], "no byte is lost");
    ASKING.set(true);
    assert_eq!(unsafe { isr::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast()) }, 0, "it no longer takes the interrupt");
    timer_tick(&e);
    assert!(IRQ_LOG.take().is_empty(), "and the source stays off");
}

#[test]
fn an_interrupt_that_announces_input_keeps_the_port_interrupt_driven() {
    let (e, _) = armed(Some(LEVEL), 0x61);
    let tick = |n| {
        super::tests::FIFO.with_borrow_mut(|f| f.push_back(n));
        timer_tick(&e);
    };
    tick(1);
    tick(2);
    ASKING.set(true);
    super::tests::FIFO.with_borrow_mut(|f| f.push_back(3));
    assert_eq!(unsafe { isr::<Mock>(null_mut(), (&*e as *const PortExt).cast_mut().cast()) }, 1);
    timer_tick(&e);
    tick(4);
    tick(5);
    assert_eq!(e.irq_dead.load(Ordering::Relaxed), 0, "the announced drain cleared the count");
    assert_eq!(core::iter::from_fn(|| ring_pop(&e)).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
}

#[test]
fn a_backstop_tick_with_nothing_to_read_is_not_a_miss() {
    let (e, _) = armed(Some(LEVEL), 0x61);
    for _ in 0..10 {
        timer_tick(&e);
    }
    assert_eq!(e.irq_dead.load(Ordering::Relaxed), 0);
}

fn interrupt_then_dpc() {
    ASKING.set(true);
    let ctx = super::tests::EXT.get() as *mut c_void;
    assert_eq!(unsafe { isr::<Mock>(null_mut(), ctx) }, 1);
    unsafe { poll::<Mock>(null_mut(), ctx, null_mut(), null_mut()) };
}

fn timer_only() {
    unsafe { poll::<Mock>(null_mut(), super::tests::EXT.get() as *mut c_void, null_mut(), null_mut()) };
}

/// Runs the receive proof on a port armed with an interrupt, with `nap` standing in for whatever the system does while it waits.
fn proved(nap: Option<fn()>) -> (u32, u32) {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    super::tests::ECHO.set(true);
    super::tests::ON_NAP.set(nap);
    let r = unsafe { prove_receive::<Mock>(&mut e) };
    super::tests::ON_NAP.set(None);
    super::tests::ECHO.set(false);
    r
}

#[test]
fn a_byte_the_interrupt_announced_is_counted_as_delivered_by_the_interrupt() {
    assert_eq!(proved(Some(interrupt_then_dpc)), (1, 0));
}

#[test]
fn a_byte_only_the_timer_found_is_counted_as_delivered_by_the_poll() {
    assert_eq!(proved(Some(timer_only)), (0, 1));
}

#[test]
fn a_byte_nothing_delivered_is_counted_by_neither() {
    assert_eq!(proved(None), (0, 0));
}

#[test]
fn the_receive_proof_leaves_the_port_as_it_found_it() {
    let (mut e, _) = armed(Some(LEVEL), 0x61);
    super::tests::ECHO.set(true);
    super::tests::ON_NAP.set(Some(timer_only));
    unsafe { prove_receive::<Mock>(&mut e) };
    super::tests::ON_NAP.set(None);
    super::tests::ECHO.set(false);
    assert_eq!(ring_len(&e), 0, "the test byte is not left for the reader");
    assert_eq!(e.missed.load(Ordering::Relaxed), 0, "one byte the timer found is not a miss");
    assert_eq!(e.irq_dead.load(Ordering::Relaxed), 0);
}

#[test]
fn a_thread_side_drain_counts_as_the_poll() {
    let (e, _) = armed(Some(LEVEL), 0x61);
    super::tests::FIFO.with_borrow_mut(|f| f.extend([1, 2, 3]));
    unsafe { drain::<Mock>(&e) };
    assert_eq!((e.by_irq.load(Ordering::Relaxed), e.by_poll.load(Ordering::Relaxed)), (0, 3));
}

/// The mock chip with its self-test turned off.
pub(crate) struct Quiet;

impl Chip for Quiet {
    const NAME: &'static str = "quiet";
    const DEVICE_BASE: &'static str = "Serial";
    const INTERRUPTS: bool = true;
    const SELF_TEST: bool = false;
    const BANNER: &'static str = "";
    const SCREEN: bool = false;
    unsafe fn locate(port: usize) -> Result<PortNode, NtStatus> {
        Mock::locate(port)
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        Mock::map()
    }
    fn divisor(baud: u32) -> Option<u16> {
        Mock::divisor(baud)
    }
    fn line_control(s: u8, p: u8, w: u8) -> Option<u8> {
        Mock::line_control(s, p, w)
    }
    fn set_baud(io: &mut Mapped, d: u16, l: u8) {
        Mock::set_baud(io, d, l)
    }
    fn reset(io: &mut Mapped, m: u8) {
        Mock::reset(io, m)
    }
    fn set_modem_control(io: &mut Mapped, m: u8) {
        Mock::set_modem_control(io, m)
    }
    fn modem_status(io: &mut Mapped) -> u8 {
        Mock::modem_status(io)
    }
    fn line_status(io: &mut Mapped) -> u8 {
        Mock::line_status(io)
    }
    fn put(io: &mut Mapped, c: u8) {
        Mock::put(io, c)
    }
    fn get(io: &mut Mapped) -> u8 {
        Mock::get(io)
    }
    fn interrupt_pending(io: &mut Mapped) -> bool {
        Mock::interrupt_pending(io)
    }
    fn mask_interrupt(io: &mut Mapped) {
        Mock::mask_interrupt(io)
    }
    fn enable_interrupt(io: &mut Mapped) {
        Mock::enable_interrupt(io)
    }
}

/// Bytes the chip was sent while a port of it was brought up with an interrupt.
fn sent_at_bring_up<C: Chip>() -> Vec<u8> {
    reset_world(Hal { vector: 0x61, connect: SUCCESS });
    let mut e = new_ext();
    ECHO.set(true);
    SENT.take();
    unsafe { bring_up::<C>(&mut e, &node_with(Some(LEVEL))) };
    ECHO.set(false);
    SENT.take()
}

#[test]
fn a_chip_without_the_self_test_is_sent_nothing_when_its_port_comes_up() {
    assert_ne!(sent_at_bring_up::<Mock>(), [], "the self-test sends");
    assert_eq!(sent_at_bring_up::<Quiet>(), []);
}
