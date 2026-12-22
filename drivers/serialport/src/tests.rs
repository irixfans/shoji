//! Host tests of the receive drain. A mock 16550 lets the timer DPC run at a chosen point inside the thread-side drain,
//! the way NT would preempt it at passive level; a raised IRQL defers the DPC until the lock is released.
extern crate std;

use super::*;
use std::boxed::Box;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::vec::Vec;

#[derive(Clone, Copy, PartialEq)]
enum Hook {
    Off,
    AfterLsr,
    AfterGet,
    /// Inside whichever thread-side register sequence runs next: the DLAB window, the FIFO clear, an MCR or THR write.
    InOp,
}

std::thread_local! {
    pub(crate) static FIFO: RefCell<VecDeque<u8>> = const { RefCell::new(VecDeque::new()) };
    /// The second port's receiver; `FIFO` is the first's.
    static FIFO1: RefCell<VecDeque<u8>> = const { RefCell::new(VecDeque::new()) };
    /// The port index each register access of the mock carried, in order.
    static ACCESSED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static HOOK: Cell<Hook> = const { Cell::new(Hook::Off) };
    pub(crate) static EXT: Cell<*const PortExt> = const { Cell::new(null_mut()) };
    static DISPATCH: Cell<bool> = const { Cell::new(false) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
    static HELD: Cell<bool> = const { Cell::new(false) };
    static DLAB: Cell<bool> = const { Cell::new(false) };
    pub(crate) static SENT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// Loops every byte put back into the first port's receiver, as a UART in loopback does.
    pub(crate) static ECHO: Cell<bool> = const { Cell::new(false) };
    /// The most bytes put between two LSR reads, and the run in progress.
    static MAX_RUN: Cell<usize> = const { Cell::new(0) };
    static RUN: Cell<usize> = const { Cell::new(0) };
    /// How often a thread waited by sleeping and by stalling.
    pub(crate) static NAPS: Cell<u32> = const { Cell::new(0) };
    pub(crate) static STALLS: Cell<u32> = const { Cell::new(0) };
    /// What the kernel stubs and the mock chip saw of `take_port`, in order.
    pub(crate) static EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    pub(crate) static MAP_OK: Cell<bool> = const { Cell::new(true) };
    /// Inside `KeSynchronizeExecution`, and whether an interrupt is connected, which makes every register access need it.
    pub(crate) static SYNC: Cell<bool> = const { Cell::new(false) };
    pub(crate) static CONNECTED: Cell<bool> = const { Cell::new(false) };
    /// Whether the mock port is asking for service, and what the interrupt hooks were called for, in order.
    pub(crate) static ASKING: Cell<bool> = const { Cell::new(false) };
    pub(crate) static IRQ_LOG: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    /// The interface and bus the mock chip asks `HalGetInterruptVector` about instead of its node's own.
    pub(crate) static ROUTE: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
    /// What a sleeping thread lets happen meanwhile: the interrupt, the timer.
    pub(crate) static ON_NAP: Cell<Option<fn()>> = const { Cell::new(None) };
    /// Error bits the next LSR read returns, which clears them as the chip does.
    static LSR_ERRORS: Cell<u8> = const { Cell::new(0) };
}

/// A connected port's registers are only touched with its interrupt routine held off.
fn guard(what: &str) {
    assert!(!CONNECTED.get() || SYNC.get(), "{what} outside KeSynchronizeExecution");
}

/// The timer fires: the DPC runs now at passive level, or after the raised IRQL drops.
fn dpc_fires() {
    if DISPATCH.get() {
        PENDING.set(true);
    } else {
        run_dpc();
    }
}

fn run_dpc() {
    DISPATCH.set(true);
    unsafe { poll::<Mock>(null_mut(), EXT.get() as *mut c_void, null_mut(), null_mut()) };
    DISPATCH.set(false);
}

fn hit(at: Hook) {
    if HOOK.get() == at {
        HOOK.set(Hook::Off);
        dpc_fires();
    }
}

/// The stubs track ownership so the mock UART can assert that every register read happens under the lock.
fn take() {
    assert!(!HELD.replace(true), "rx_lock taken twice");
}
fn give() {
    assert!(HELD.replace(false), "rx_lock released without being held");
}

#[no_mangle]
extern "system" fn KeAcquireSpinLockRaiseToDpc(_lock: *mut u32) -> u8 {
    take();
    DISPATCH.set(true);
    0
}
#[no_mangle]
extern "system" fn KeReleaseSpinLock(_lock: *mut u32, _old: u8) {
    give();
    DISPATCH.set(false);
    if PENDING.replace(false) {
        run_dpc();
    }
}
#[no_mangle]
extern "system" fn KeAcquireSpinLockAtDpcLevel(_lock: *mut u32) {
    take();
}
#[no_mangle]
extern "system" fn KeReleaseSpinLockFromDpcLevel(_lock: *mut u32) {
    give();
}

fn fifo_of(io: &Mapped) -> &'static std::thread::LocalKey<RefCell<VecDeque<u8>>> {
    ACCESSED.with_borrow_mut(|a| a.push(io.port()));
    if io.port() == 0 { &FIFO } else { &FIFO1 }
}

/// A 16550 whose receive FIFO the tests fill. While DLAB is set offset 0 is the divisor latch, so an RBR read is a bug;
/// reading an empty FIFO is one too. Every register access must hold `rx_lock`.
pub(crate) struct Mock;

impl Chip for Mock {
    const NAME: &'static str = "mock";
    const DEVICE_BASE: &'static str = "Serial";
    const PORTS: usize = 2;
    const INTERRUPTS: bool = true;
    const RECORD: bool = true;
    const BANNER: &'static str = "";
    const SCREEN: bool = false;
    unsafe fn locate(port: usize) -> Result<PortNode, NtStatus> {
        Ok(PortNode { interface: 5, bus: 0, start: 0x1f39_8000 + 8 * port as u64, len: 8, memory: true, irq: None })
    }
    fn interrupt_route(node: &PortNode) -> (u32, u32) {
        ROUTE.get().unwrap_or((node.interface, node.bus))
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        EVENTS.with_borrow_mut(|e| e.push("map"));
        if MAP_OK.get() { Ok(core::ptr::NonNull::dangling().as_ptr()) } else { Err(UNSUCCESSFUL) }
    }
    fn divisor(_: u32) -> Option<u16> {
        Some(12)
    }
    fn line_control(_: u8, _: u8, _: u8) -> Option<u8> {
        Some(3)
    }
    fn set_baud(_: &mut Mapped, _: u16, _: u8) {
        assert!(HELD.get(), "DLAB window without rx_lock");
        guard("DLAB window");
        DLAB.set(true);
        hit(Hook::InOp);
        DLAB.set(false);
    }
    fn reset(io: &mut Mapped, _: u8) {
        assert!(HELD.get(), "FIFO clear without rx_lock");
        guard("FIFO clear");
        hit(Hook::InOp);
        fifo_of(io).with_borrow_mut(|f| f.clear());
    }
    fn set_modem_control(_: &mut Mapped, _: u8) {
        assert!(HELD.get(), "MCR write without rx_lock");
        guard("MCR write");
        hit(Hook::InOp);
    }
    fn modem_status(_: &mut Mapped) -> u8 {
        assert!(HELD.get(), "MSR read without rx_lock");
        guard("MSR read");
        0x30
    }
    fn line_status(io: &mut Mapped) -> u8 {
        assert!(HELD.get(), "LSR read without rx_lock");
        guard("LSR read");
        RUN.set(0);
        let lsr = LSR_THR_EMPTY | LSR_TX_EMPTY | LSR_ERRORS.take() | fifo_of(io).with_borrow(|f| !f.is_empty() as u8 * LSR_DATA_READY);
        hit(Hook::AfterLsr);
        lsr
    }
    fn put(_: &mut Mapped, c: u8) {
        assert!(HELD.get(), "THR write without rx_lock");
        guard("THR write");
        SENT.with_borrow_mut(|s| s.push(c));
        RUN.set(RUN.get() + 1);
        MAX_RUN.set(MAX_RUN.get().max(RUN.get()));
        if ECHO.get() {
            FIFO.with_borrow_mut(|f| f.push_back(c));
        }
        hit(Hook::InOp);
    }
    fn get(io: &mut Mapped) -> u8 {
        assert!(HELD.get(), "RBR read without rx_lock");
        guard("RBR read");
        assert!(!DLAB.get(), "RBR read with DLAB set");
        let b = fifo_of(io).with_borrow_mut(|f| f.pop_front()).expect("RBR read of an empty FIFO");
        hit(Hook::AfterGet);
        b
    }
    fn interrupt_pending(_: &mut Mapped) -> bool {
        assert!(!HELD.get(), "the interrupt routine took rx_lock");
        ASKING.get()
    }
    fn mask_interrupt(_: &mut Mapped) {
        // the interrupt routine holds no lock; the deferred routine masks inside the synchronisation, under rx_lock
        assert!(SYNC.get() || !HELD.get(), "the interrupt routine took rx_lock");
        IRQ_LOG.with_borrow_mut(|l| l.push("mask"));
    }
    fn enable_interrupt(_: &mut Mapped) {
        assert!(SYNC.get(), "enable outside KeSynchronizeExecution");
        IRQ_LOG.with_borrow_mut(|l| l.push("enable"));
    }
}

/// Feeds `input`, arms `hook`, runs one thread-side drain and returns what the ring holds.
fn drain_with(hook: Hook, input: &[u8]) -> Vec<u8> {
    let e: Box<PortExt> = Box::new(unsafe { core::mem::zeroed() });
    EXT.set(&*e);
    FIFO.with_borrow_mut(|f| f.extend(input));
    HOOK.set(hook);
    unsafe { drain::<Mock>(&e) };
    let mut out = Vec::new();
    while let Some(b) = ring_pop(&e) {
        out.push(b);
    }
    out
}

#[test]
fn drain_keeps_order_without_preemption() {
    assert_eq!(drain_with(Hook::Off, &[1, 2, 3, 4]), [1, 2, 3, 4]);
}

#[test]
fn dpc_between_get_and_push_does_not_reorder() {
    assert_eq!(drain_with(Hook::AfterGet, &[1, 2, 3, 4, 5, 6, 7, 8]), [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn dpc_between_lsr_and_get_does_not_read_an_empty_fifo() {
    assert_eq!(drain_with(Hook::AfterLsr, &[0x21]), [0x21]);
}

fn new_ext() -> Box<PortExt> {
    let e: Box<PortExt> = Box::new(unsafe { core::mem::zeroed() });
    EXT.set(&*e);
    e
}

fn ring_bytes(e: &PortExt) -> Vec<u8> {
    core::iter::from_fn(|| ring_pop(e)).collect()
}

#[test]
fn apply_line_keeps_the_dpc_out_of_the_dlab_window() {
    let mut e = new_ext();
    e.baud = 9600;
    FIFO.with_borrow_mut(|f| f.push_back(0x55));
    HOOK.set(Hook::InOp);
    assert!(unsafe { apply_line::<Mock>(&mut e) });
    assert!(!DLAB.get());
    assert_eq!(ring_bytes(&e), [0x55], "drained after the window closed");
}

#[test]
fn open_does_not_let_the_dpc_refill_the_ring_before_the_fifo_clear() {
    let e = new_ext();
    ring_push(&e, 9);
    FIFO.with_borrow_mut(|f| f.extend([1, 2]));
    HOOK.set(Hook::InOp);
    unsafe { open_port::<Mock>(&e) };
    assert!(ring_bytes(&e).is_empty(), "an opener gets no input from before it");
    assert!(FIFO.with_borrow(|f| f.is_empty()));
}

#[test]
fn modem_control_write_is_serialised_with_the_dpc() {
    let e = new_ext();
    FIFO.with_borrow_mut(|f| f.push_back(7));
    HOOK.set(Hook::InOp);
    unsafe { write_mcr::<Mock>(&e) };
    assert_eq!(ring_bytes(&e), [7]);
}

#[test]
fn send_burst_checks_the_lsr_and_writes_the_burst_under_one_hold() {
    let e = new_ext();
    SENT.take();
    FIFO.with_borrow_mut(|f| f.push_back(3));
    HOOK.set(Hook::AfterLsr);
    let data: Vec<u8> = (0..20).collect();
    assert_eq!(unsafe { send_burst::<Mock>(&e, &data) }, Some(FIFO_DEPTH));
    assert_eq!(SENT.take(), data[..FIFO_DEPTH], "no receive read in the middle of the burst");
    assert_eq!(ring_bytes(&e), [3], "the deferred DPC ran after the release");
}

#[test]
fn send_burst_stops_at_the_end_of_the_buffer() {
    let e = new_ext();
    SENT.take();
    assert_eq!(unsafe { send_burst::<Mock>(&e, &[1, 2, 3]) }, Some(3));
    assert_eq!(SENT.take(), [1, 2, 3]);
}

/// An extension for port `index` whose window is `regs`.
fn ext_for(index: usize, regs: *mut u8) -> Box<PortExt> {
    let mut e: Box<PortExt> = Box::new(unsafe { core::mem::zeroed() });
    e.index = index;
    e.regs = regs;
    e
}

#[test]
fn two_ports_keep_their_own_receive_rings_and_registers() {
    let (a, b) = (ext_for(0, null_mut()), ext_for(1, null_mut()));
    FIFO.with_borrow_mut(|f| f.push_back(6));
    FIFO1.with_borrow_mut(|f| f.extend([5, 5]));
    ACCESSED.take();
    unsafe { drain::<Mock>(&a) };
    assert_eq!(ACCESSED.take().iter().copied().collect::<std::collections::BTreeSet<_>>(), [0].into(), "port 0 only");
    assert_eq!(ring_bytes(&a), [6]);
    assert!(ring_bytes(&b).is_empty(), "nothing leaked into the other port's ring");
    unsafe { drain::<Mock>(&b) };
    assert_eq!(ring_bytes(&b), [5, 5]);
}

#[test]
fn mapped_reads_the_window_of_its_own_port() {
    let (mut w0, mut w1) = ([0u8, 0x11], [0u8, 0x22]);
    let (a, b) = (ext_for(0, w0.as_mut_ptr()), ext_for(1, w1.as_mut_ptr()));
    let (mut ia, mut ib) = (Mapped::of(&a), Mapped::of(&b));
    assert_eq!((ia.port(), ib.port()), (0, 1));
    assert_eq!((ia.io_read(1, 1), ib.io_read(1, 1)), (0x11, 0x22));
    ib.io_write(0, 1, 0x7f);
    assert_eq!((w0[0], w1[0]), (0, 0x7f), "a write lands in the port's own window");
}

/// A chip with one transmit buffer that cannot make 115200 baud.
struct Shallow;

impl Chip for Shallow {
    const NAME: &'static str = "shallow";
    const DEVICE_BASE: &'static str = "Serial";
    const TX_DEPTH: usize = 1;
    const BANNER: &'static str = "";
    const SCREEN: bool = false;
    unsafe fn locate(port: usize) -> Result<PortNode, NtStatus> {
        Mock::locate(port)
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        Mock::map()
    }
    fn divisor(baud: u32) -> Option<u16> {
        (baud <= 57_600).then_some(12)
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
}

#[test]
fn modem_status_is_read_under_the_lock() {
    let e = new_ext();
    assert_eq!(unsafe { modem_status::<Mock>(&e) }, 0x30);
}

#[test]
fn a_one_character_transmitter_is_given_one_character_per_look() {
    let e = new_ext();
    SENT.take();
    assert_eq!(unsafe { send_burst::<Shallow>(&e, &[1, 2, 3]) }, Some(1));
    assert_eq!(SENT.take(), [1]);
}

#[test]
fn a_shallow_chip_is_waited_on_by_stalling_and_a_deep_one_by_sleeping() {
    NAPS.set(0);
    STALLS.set(0);
    assert_eq!(unsafe { pause::<Shallow>() }, TX_SPIN_US);
    assert_eq!((NAPS.get(), STALLS.get()), (0, 1));
    assert_eq!(unsafe { pause::<Mock>() }, POLL_MS as u32 * 1000);
    assert_eq!((NAPS.get(), STALLS.get()), (1, 1));
}

fn loopback<C: Chip>(baud: u32) -> (Option<(u32, u32)>, usize) {
    let mut e = new_ext();
    ECHO.set(true);
    MAX_RUN.set(0);
    let r = unsafe { loopback_at::<C>(&mut e, baud) };
    ECHO.set(false);
    (r, MAX_RUN.get())
}

#[test]
fn the_loopback_test_sends_a_fifo_at_a_time_to_a_16550() {
    assert_eq!(loopback::<Mock>(9600), (Some((256, 0)), FIFO_DEPTH));
}

#[test]
fn the_loopback_test_sends_one_byte_at_a_time_to_a_one_buffer_chip() {
    assert_eq!(loopback::<Shallow>(9600), (Some((256, 0)), 1));
}

#[test]
fn the_loopback_test_skips_a_rate_the_chip_refuses() {
    let (r, sent) = loopback::<Shallow>(115_200);
    assert_eq!((r, sent), (None, 0), "no byte is sent at a rate that was never set");
}

#[test]
fn the_write_path_keeps_the_line_errors_its_status_reads_clear() {
    let e = new_ext();
    LSR_ERRORS.set(LSR_OVERRUN | LSR_FRAMING);
    assert_eq!(unsafe { send_burst::<Mock>(&e, &[1]) }, Some(1));
    assert_eq!(e.errors.load(Ordering::Relaxed), 4 | 2);
    LSR_ERRORS.set(LSR_PARITY);
    assert!(unsafe { tx_empty::<Mock>(&e) });
    assert_eq!(e.errors.load(Ordering::Relaxed), 4 | 2 | 0x10, "kept beside the earlier ones");
    LSR_ERRORS.set(LSR_BREAK);
    unsafe { drain::<Mock>(&e) };
    assert_eq!(e.errors.swap(0, Ordering::Relaxed), 4 | 2 | 0x10 | 1);
}

#[test]
fn mapped_takes_32_bit_accesses_at_their_offsets() {
    let mut w = [0u32; 4];
    let e = ext_for(0, w.as_mut_ptr().cast());
    let mut io = Mapped::of(&e);
    io.io_write(8, 4, 0x8000_0040);
    assert_eq!(w, [0, 0, 0x8000_0040, 0]);
    assert_eq!(io.io_read(8, 4), 0x8000_0040);
    assert_eq!(io.io_read(8, 2), 0, "other widths are not register accesses");
}

/// The peer's burst lands while the reader sleeps: the deferred routine drains the whole FIFO, as fast interrupts would.
fn burst_during_nap() {
    if NAPS.get() == 1 {
        FIFO.with_borrow_mut(|f| f.extend((0..=RING).map(|i| i as u8)));
        while FIFO.with_borrow(|f| !f.is_empty()) {
            run_dpc();
        }
    }
}

/// A read of `len` bytes with a one second timeout on a fresh port, and what it returned.
fn read_with_burst(len: usize) -> (Vec<u8>, Box<PortExt>) {
    let mut e = new_ext();
    e.timeouts = [0, 0, 1000, 0, 0];
    NAPS.set(0);
    ON_NAP.set(Some(burst_during_nap));
    let mut buf = std::vec![0u8; len];
    let got = unsafe { read_into::<Mock>(&e, buf.as_mut_ptr(), len) };
    ON_NAP.set(None);
    buf.truncate(got);
    (buf, e)
}

#[test]
fn a_burst_longer_than_the_ring_reaches_a_pending_read() {
    let (got, e) = read_with_burst(RING + 1);
    let want: Vec<u8> = (0..=RING).map(|i| i as u8).collect();
    assert_eq!(got.len(), want.len(), "the last byte of the burst was dropped");
    assert_eq!(got, want);
    assert_eq!(e.errors.load(Ordering::Relaxed) & 8, 0, "no overrun while a read waits");
}

#[test]
fn a_read_gets_the_ringed_bytes_before_the_ones_that_arrive_while_it_waits() {
    let mut e = new_ext();
    e.timeouts = [0, 0, 100, 0, 0];
    ring_push(&e, 1);
    ring_push(&e, 2);
    FIFO.with_borrow_mut(|f| f.extend([3, 4]));
    let mut buf = [0u8; 4];
    assert_eq!(unsafe { read_into::<Mock>(&e, buf.as_mut_ptr(), 4) }, 4);
    assert_eq!(buf, [1, 2, 3, 4]);
    assert_eq!(e.rd_buf.load(Ordering::Relaxed), 0, "the slot is free for the next read");
}
