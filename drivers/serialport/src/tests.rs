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
}

std::thread_local! {
    static FIFO: RefCell<VecDeque<u8>> = const { RefCell::new(VecDeque::new()) };
    static HOOK: Cell<Hook> = const { Cell::new(Hook::Off) };
    static EXT: Cell<*const PortExt> = const { Cell::new(null_mut()) };
    static DISPATCH: Cell<bool> = const { Cell::new(false) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
    static HELD: Cell<bool> = const { Cell::new(false) };
    /// What the kernel stubs and the mock chip saw of `take_port`, in order.
    pub(crate) static EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    pub(crate) static MAP_OK: Cell<bool> = const { Cell::new(true) };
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

/// A 16550 that reads 0x00 from an empty receive buffer.
pub(crate) struct Mock;

impl Chip for Mock {
    const NAME: &'static str = "mock";
    const DEVICE_BASE: &'static str = "Serial";
    const BANNER: &'static str = "";
    const SCREEN: bool = false;
    unsafe fn locate() -> Result<PortNode, NtStatus> {
        Ok(PortNode { interface: 5, bus: 0, start: 0x1f39_8000, len: 8, memory: true })
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        EVENTS.with_borrow_mut(|e| e.push("map"));
        if MAP_OK.get() { Ok(core::ptr::NonNull::dangling().as_ptr()) } else { Err(UNSUCCESSFUL) }
    }
    fn divisor(_: u32) -> Option<u16> {
        None
    }
    fn line_control(_: u8, _: u8, _: u8) -> Option<u8> {
        None
    }
    fn set_baud(_: &mut Mapped, _: u16, _: u8) {}
    fn reset(_: &mut Mapped, _: u8) {}
    fn set_modem_control(_: &mut Mapped, _: u8) {}
    fn modem_status(_: &mut Mapped) -> u8 {
        0
    }
    fn line_status(_: &mut Mapped) -> u8 {
        assert!(HELD.get(), "LSR read without rx_lock");
        let lsr = LSR_THR_EMPTY | LSR_TX_EMPTY | FIFO.with_borrow(|f| !f.is_empty() as u8 * LSR_DATA_READY);
        hit(Hook::AfterLsr);
        lsr
    }
    fn put(_: &mut Mapped, _: u8) {}
    fn get(_: &mut Mapped) -> u8 {
        assert!(HELD.get(), "RBR read without rx_lock");
        let b = FIFO.with_borrow_mut(|f| f.pop_front().unwrap_or(0));
        hit(Hook::AfterGet);
        b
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
