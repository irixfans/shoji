//! The serial port driver core behind `ioc3ser.sys`, `ioc4ser.sys` and `maceser.sys`: one 16550 as a COM port.
//! Polled by default; a port whose firmware node gives an interrupt, on a chip that supports it, takes the receiver's
//! interrupt too. The other port stays the HAL's console and debugger port. A chip supplies its mapping and register
//! access through [`Chip`].
#![no_std]
#![no_builtins]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::{null_mut, read_volatile, write_volatile};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use mmio::Io;
use ntglue::*;

mod ports;
mod record;
pub use ports::{Irq, PortNode, INTERNAL, MAX_PORTS, PCI_BUS};
use ports::{first_free, numbered, unicode, Chosen, Chosens, Claim, Pick, NAME_CAP};

const RING: usize = 4096;
const POLL_MS: i32 = 10;
/// The timer's period once the interrupt is connected: it only catches a receiver the interrupt missed.
const BACKSTOP_MS: i32 = 100;
/// Backstop ticks in a row that drained input no interrupt had announced: the port's interrupt is taken to be wired
/// somewhere else, and the port is polled from then on.
const MISSED_LIMIT: u32 = 3;
/// Sleeps the receive proof waits for its byte: three backstop periods.
const PROOF_NAPS: u32 = 3 * BACKSTOP_MS as u32 / POLL_MS as u32;
const TX_SPIN_US: u32 = 100;
/// How long a write may make no progress before it fails.
const WRITE_STALL_US: u32 = 30_000_000;
const FILE_DEVICE_SERIAL_PORT: u32 = 0x1b;
pub const FIFO_DEPTH: usize = 16;
pub const LSR_DATA_READY: u8 = 0x01;
pub const LSR_OVERRUN: u8 = 0x02;
pub const LSR_PARITY: u8 = 0x04;
pub const LSR_FRAMING: u8 = 0x08;
pub const LSR_BREAK: u8 = 0x10;
pub const LSR_THR_EMPTY: u8 = 0x20;
pub const LSR_TX_EMPTY: u8 = 0x40;
pub const MCR_DTR: u8 = 0x01;
pub const MCR_RTS: u8 = 0x02;
pub const MCR_OUT2: u8 = 0x08;
pub const MCR_LOOP: u8 = 0x10;
const MAX: u32 = u32::MAX;

const fn ctl(func: u32) -> u32 {
    0x1b << 16 | func << 2
}
const SET_BAUD_RATE: u32 = ctl(1);
const SET_QUEUE_SIZE: u32 = ctl(2);
const SET_LINE_CONTROL: u32 = ctl(3);
const SET_BREAK_ON: u32 = ctl(4);
const SET_BREAK_OFF: u32 = ctl(5);
const SET_TIMEOUTS: u32 = ctl(7);
const GET_TIMEOUTS: u32 = ctl(8);
const SET_DTR: u32 = ctl(9);
const CLR_DTR: u32 = ctl(10);
const RESET_DEVICE: u32 = ctl(11);
const SET_RTS: u32 = ctl(12);
const CLR_RTS: u32 = ctl(13);
const SET_XOFF: u32 = ctl(14);
const SET_XON: u32 = ctl(15);
const GET_WAIT_MASK: u32 = ctl(16);
const SET_WAIT_MASK: u32 = ctl(17);
const PURGE: u32 = ctl(19);
const GET_BAUD_RATE: u32 = ctl(20);
const GET_LINE_CONTROL: u32 = ctl(21);
const GET_CHARS: u32 = ctl(22);
const SET_CHARS: u32 = ctl(23);
const GET_HANDFLOW: u32 = ctl(24);
const SET_HANDFLOW: u32 = ctl(25);
const GET_MODEMSTATUS: u32 = ctl(26);
const GET_COMMSTATUS: u32 = ctl(27);
const GET_PROPERTIES: u32 = ctl(29);
const GET_DTRRTS: u32 = ctl(30);

const PURGE_RXCLEAR: u32 = 8;

/// The state of one port, in its device extension (allocated zeroed by `IoCreateDevice`).
#[repr(C)]
struct PortExt {
    /// The chip's window and this port's index in it, which `Mapped` hands the register functions.
    regs: *mut u8,
    index: usize,
    timer: Timer,
    dpc: Dpc,
    /// The connected interrupt object; null while the port is polled.
    interrupt: *mut c_void,
    /// Set by the interrupt routine, taken by the deferred routine: this drain was asked for by an interrupt.
    irq_seen: AtomicU32,
    /// Backstop ticks in a row that found input no interrupt had announced.
    missed: AtomicU32,
    /// Non-zero once the interrupt has been given up on and the port is polled.
    irq_dead: AtomicU32,
    /// Non-zero from the give-up until the next passive-level call writes it to the registry (a deferred routine cannot).
    mode_stale: AtomicU32,
    /// Bytes the receiver's interrupt announced before they were drained, and bytes drained without one (the timer, a read).
    by_irq: AtomicU32,
    by_poll: AtomicU32,
    baud: u32,
    lcr: u8,
    mcr: u8,
    stop: u8,
    parity: u8,
    word: u8,
    chars: [u8; 6],
    timeouts: [u32; 5],
    handflow: [u32; 4],
    wait_mask: u32,
    errors: AtomicU32,
    head: AtomicU32,
    tail: AtomicU32,
    /// Held by whoever is between reading the receiver and pushing the byte.
    rx_lock: UnsafeCell<u32>,
    /// The pending read's buffer (null when none), its size and how much of it is filled; all under `rx_lock`.
    rd_buf: AtomicUsize,
    rd_len: AtomicU32,
    rd_got: AtomicU32,
    ring: UnsafeCell<[u8; RING]>,
}

#[repr(C, align(8))]
struct Timer([u8; 40]);
#[repr(C, align(8))]
struct Dpc([u8; 32]);

extern "C" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IoDeleteDevice(dev: *mut c_void);
    fn IoCreateSymbolicLink(link: *const UnicodeString, target: *const UnicodeString) -> NtStatus;
    fn RtlWriteRegistryValue(rel: u32, path: *const u16, name: *const u16, ty: u32, data: *const c_void, len: u32) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void), ctx: *mut c_void);
    fn KeInitializeSpinLock(lock: *mut u32);
    fn KeInitializeTimerEx(t: *mut c_void, ty: u32);
    fn KeSetTimerEx(t: *mut c_void, due: i64, period: i32, dpc: *mut c_void) -> u8;
    fn KeInsertQueueDpc(dpc: *mut c_void, a: *mut c_void, b: *mut c_void) -> u8;
    fn IoConnectInterrupt(
        object: *mut *mut c_void, isr: Isr, ctx: *mut c_void, lock: *mut c_void, vector: u32, irql: u8, sync_irql: u8, mode: u32, share: u8,
        affinity: u32, floating: u8,
    ) -> NtStatus;
    fn KeSynchronizeExecution(interrupt: *mut c_void, routine: unsafe extern "C" fn(*mut c_void) -> u8, ctx: *mut c_void) -> u8;
    fn HalGetInterruptVector(iface: u32, bus: u32, level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32;
    fn KeDelayExecutionThread(mode: i8, alertable: u8, interval: *const i64) -> NtStatus;
}

type Isr = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u8;

/// Byte registers of the mapped window, for one of the chip's ports; a physical address handed to the chip code is an
/// offset into the window.
pub struct Mapped {
    regs: *mut u8,
    port: usize,
}

impl Mapped {
    fn of(e: &PortExt) -> Mapped {
        Mapped { regs: e.regs, port: e.index }
    }

    /// Which of the chip's ports the access is for, from 0.
    pub fn port(&self) -> usize {
        self.port
    }
}

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        unsafe {
            match bytes {
                1 => read_volatile(self.regs.add(pa as usize)) as u64,
                4 => read_volatile(self.regs.add(pa as usize).cast::<u32>()) as u64,
                _ => 0,
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        unsafe {
            match bytes {
                1 => write_volatile(self.regs.add(pa as usize), v as u8),
                4 => write_volatile(self.regs.add(pa as usize).cast::<u32>(), v as u32),
                _ => {}
            }
        }
    }
    fn sync(&mut self) {}
}

/// One chip's 16550 as a COM port: where it is mapped and how its registers are reached. The register functions are the
/// chip crate's, whose byte lanes and clocks differ.
pub trait Chip {
    const NAME: &'static str;
    /// The device is `\Device\<DEVICE_BASE><m>`, for the first `m` free.
    const DEVICE_BASE: &'static str;
    /// How many ports the chip offers, at most [`MAX_PORTS`]; each is a COM port of its own.
    const PORTS: usize = 1;
    /// The most characters the chip takes between two looks at its transmit-empty flag: a 16550's FIFO, or one for a chip
    /// with a single transmit buffer. A shallow chip is paced by spinning briefly, not by the 10 ms poll.
    const TX_DEPTH: usize = FIFO_DEPTH;
    /// The chip implements `interrupt_pending`, `mask_interrupt` and `enable_interrupt`, so a port with a vector may use it.
    /// Without it the port stays polled whatever the node says.
    const INTERRUPTS: bool = false;
    /// A chip with one port leaves its loopback result and delivery mode under `Services\<NAME>` (see [`record`]), for the
    /// facts file: a driver that loads after Win32 has no console to say them on.
    const RECORD: bool = false;
    /// Loops bytes back through the chip at load, to test it and to prove its receive path. A chip whose own system
    /// software runs no such test turns it off.
    const SELF_TEST: bool = true;
    /// The last line `driver_entry` prints.
    const BANNER: &'static str;
    /// Print on the HAL's text console (true) or through `DbgPrint` (false). A driver that loads after Win32 must not use
    /// the console: the HAL takes the screen back from the video driver on the first line.
    const SCREEN: bool;
    /// Where port `port` is, without touching a register: used when no node lists it, and to find the node that does.
    unsafe fn locate(port: usize) -> Result<PortNode, NtStatus>;
    /// Finds the chip and maps the window the register functions of every port index into; says why on failure.
    unsafe fn map() -> Result<*mut u8, NtStatus>;
    fn divisor(baud: u32) -> Option<u16>;
    fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8>;
    fn set_baud(io: &mut Mapped, divisor: u16, lcr: u8);
    fn reset(io: &mut Mapped, mcr: u8);
    fn set_modem_control(io: &mut Mapped, mcr: u8);
    fn modem_status(io: &mut Mapped) -> u8;
    fn line_status(io: &mut Mapped) -> u8;
    fn put(io: &mut Mapped, c: u8);
    fn get(io: &mut Mapped) -> u8;
    /// Whether this port is asking for service, read without clearing it; the interrupt routine's "is it mine". Unknown for
    /// every chip so far, so the default is never.
    fn interrupt_pending(_io: &mut Mapped) -> bool {
        false
    }
    /// The interface and bus `HalGetInterruptVector` takes the node's interrupt level on. A node is filed under the adapter the
    /// firmware names it by, which need not be the bus its level counts on.
    fn interrupt_route(node: &PortNode) -> (u32, u32) {
        (node.interface, node.bus)
    }
    /// Silences the port's receive interrupt so its level drops until `enable_interrupt`. The interrupt routine calls it.
    fn mask_interrupt(_io: &mut Mapped) {}
    /// Turns the receive interrupt on, after the deferred routine has drained the receiver.
    fn enable_interrupt(_io: &mut Mapped) {}
}

/// Sleeps one poll period; returns false when the wait itself failed.
unsafe fn nap() {
    let t: i64 = -(POLL_MS as i64) * 10_000;
    KeDelayExecutionThread(0, 0, &t);
}

/// Waits for the transmitter, and says for how many microseconds. A chip that takes one character at a time frees its
/// buffer within a character time, far inside a poll period, so it is waited on by stalling.
unsafe fn pause<C: Chip>() -> u32 {
    if C::TX_DEPTH < FIFO_DEPTH {
        KeStallExecutionProcessor(TX_SPIN_US);
        TX_SPIN_US
    } else {
        nap();
        POLL_MS as u32 * 1000
    }
}

unsafe fn ext_of(dev: *mut c_void) -> &'static mut PortExt {
    &mut *(*(dev as *mut u8).add(DEV_EXTENSION).cast::<*mut PortExt>())
}

/// Atomics are plain accesses on the NT target: the ring is one producer (the drain, under `rx_lock`) and one consumer, ordered by `sync`.
fn barrier() {
    #[cfg(target_arch = "mips")]
    unsafe {
        core::arch::asm!(".set push", ".set mips2", "sync", ".set pop", options(nostack))
    }
    #[cfg(not(target_arch = "mips"))]
    core::sync::atomic::fence(Ordering::SeqCst);
}

fn ring_slot(e: &PortExt, i: u32) -> *mut u8 {
    unsafe { (e.ring.get() as *mut u8).add(i as usize % RING) }
}

fn ring_push(e: &PortExt, b: u8) -> bool {
    let h = e.head.load(Ordering::Relaxed);
    let t = e.tail.load(Ordering::Relaxed);
    if h.wrapping_sub(t) as usize >= RING {
        return false;
    }
    unsafe { write_volatile(ring_slot(e, h), b) };
    barrier();
    e.head.store(h.wrapping_add(1), Ordering::Relaxed);
    true
}

fn ring_pop(e: &PortExt) -> Option<u8> {
    let t = e.tail.load(Ordering::Relaxed);
    if e.head.load(Ordering::Relaxed) == t {
        return None;
    }
    barrier();
    let b = unsafe { read_volatile(ring_slot(e, t)) };
    e.tail.store(t.wrapping_add(1), Ordering::Relaxed);
    Some(b)
}

fn ring_len(e: &PortExt) -> u32 {
    e.head.load(Ordering::Relaxed).wrapping_sub(e.tail.load(Ordering::Relaxed))
}

/// Delivers a received byte: into the pending read's buffer when the ring is empty, so a burst is not capped by the ring, else
/// into the ring. Under `rx_lock`.
fn rx_push(e: &PortExt, b: u8) -> bool {
    let (buf, got) = (e.rd_buf.load(Ordering::Relaxed), e.rd_got.load(Ordering::Relaxed));
    if buf != 0 && got < e.rd_len.load(Ordering::Relaxed) && ring_len(e) == 0 {
        unsafe { write_volatile((buf as *mut u8).add(got as usize), b) };
        e.rd_got.store(got + 1, Ordering::Relaxed);
        return true;
    }
    ring_push(e, b)
}

/// Moves whatever the receiver holds into the ring, counting line errors and overruns. From a thread, at DISPATCH_LEVEL so the
/// timer's `poll` cannot slip in between a register read and the push.
unsafe fn drain<C: Chip>(e: &PortExt) {
    let got = locked(e, |_| drain_held::<C>(e));
    e.by_poll.fetch_add(got, Ordering::Relaxed);
}

/// Runs `f` with `rx_lock` held at DISPATCH_LEVEL. Every thread-side register access goes through here: the timer's DPC
/// reads RBR and LSR, which a DLAB window, a FIFO clear or the read-to-clear LSR would corrupt.
unsafe fn locked<R>(e: &PortExt, f: impl FnOnce(&mut Mapped) -> R) -> R {
    let old = lock::acquire(&mut *e.rx_lock.get());
    let r = synchronized(e, || f(&mut Mapped::of(e)));
    lock::release(&mut *e.rx_lock.get(), old);
    r
}

/// Runs `f` with the port's interrupt routine held off when the port has one: it masks the same registers, and a
/// DLAB window or an indexed chip's pointer write must not be split by it. A polled port just runs `f`.
unsafe fn synchronized<F: FnOnce() -> R, R>(e: &PortExt, f: F) -> R {
    struct Call<F, R> {
        f: Option<F>,
        r: Option<R>,
    }
    unsafe extern "C" fn run<F: FnOnce() -> R, R>(c: *mut c_void) -> u8 {
        let c = &mut *c.cast::<Call<F, R>>();
        if let Some(f) = c.f.take() {
            c.r = Some(f());
        }
        1
    }
    if e.interrupt.is_null() {
        return f();
    }
    let mut call = Call { f: Some(f), r: None };
    KeSynchronizeExecution(e.interrupt, run::<F, R>, (&mut call as *mut Call<F, R>).cast());
    call.r.unwrap_unchecked()
}

/// Keeps the error bits of a line status for GET_COMMSTATUS. Every LSR read clears them in the chip, so each read must come here.
fn note_line_errors(e: &PortExt, lsr: u8) {
    let mut bits = 0;
    if lsr & LSR_BREAK != 0 {
        bits |= 1;
    }
    if lsr & LSR_FRAMING != 0 {
        bits |= 2;
    }
    if lsr & LSR_OVERRUN != 0 {
        bits |= 4;
    }
    if lsr & LSR_PARITY != 0 {
        bits |= 0x10;
    }
    if bits != 0 {
        e.errors.fetch_or(bits, Ordering::Relaxed);
    }
}

/// Whether the port is taking its receiver's interrupt: connected, and not given up on.
fn irq_live(e: &PortExt) -> bool {
    !e.interrupt.is_null() && e.irq_dead.load(Ordering::Relaxed) == 0
}

/// Moves the receiver's bytes into the ring, and says how many.
unsafe fn drain_held<C: Chip>(e: &PortExt) -> u32 {
    let mut io = Mapped::of(e);
    let mut got = 0;
    for _ in 0..1024 {
        let lsr = C::line_status(&mut io);
        note_line_errors(e, lsr);
        if lsr & LSR_DATA_READY == 0 {
            break;
        }
        let b = C::get(&mut io);
        got += 1;
        if !rx_push(e, b) {
            e.errors.fetch_or(8, Ordering::Relaxed);
        }
    }
    got
}

unsafe extern "C" fn poll<C: Chip>(_dpc: *mut c_void, ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    if !ctx.is_null() {
        let e = &*(ctx as *const PortExt);
        lock::acquire_at_dpc(&mut *e.rx_lock.get());
        let announced = e.irq_seen.swap(0, Ordering::Relaxed) != 0;
        // the interrupt routine left the source masked; the drain is what lets it fire again
        let mut give_up = false;
        synchronized(e, || {
            let got = drain_held::<C>(e);
            (if announced { &e.by_irq } else { &e.by_poll }).fetch_add(got, Ordering::Relaxed);
            if irq_live(e) {
                give_up = !announced && got > 0 && e.missed.fetch_add(1, Ordering::Relaxed) + 1 >= MISSED_LIMIT;
                if announced {
                    e.missed.store(0, Ordering::Relaxed);
                }
                let mut io = Mapped::of(e);
                if give_up {
                    C::mask_interrupt(&mut io);
                } else {
                    C::enable_interrupt(&mut io);
                }
            }
        });
        lock::release_at_dpc(&mut *e.rx_lock.get());
        if give_up {
            abandon_interrupt::<C>(e);
        }
    }
}

/// The port's interrupt has not once announced input the backstop found, so it is not wired where the tree said: the source
/// stays masked and the timer goes back to the poll period.
unsafe fn abandon_interrupt<C: Chip>(e: &PortExt) {
    e.irq_dead.store(1, Ordering::Relaxed);
    e.mode_stale.store(1, Ordering::Relaxed);
    let (t, d) = (e.timer.0.as_ptr().cast_mut().cast::<c_void>(), e.dpc.0.as_ptr().cast_mut().cast::<c_void>());
    KeSetTimerEx(t, -(POLL_MS as i64) * 10_000, POLL_MS, d);
    dbg_hex(C::NAME, "no interrupt arrived for received input, polling port ", Some(e.index as u32));
}

/// The interrupt routine: if the port is asking, silences it and leaves the draining to the deferred routine.
unsafe extern "C" fn isr<C: Chip>(_interrupt: *mut c_void, ctx: *mut c_void) -> u8 {
    let e = &*(ctx as *const PortExt);
    if e.irq_dead.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    let mut io = Mapped::of(e);
    if !C::interrupt_pending(&mut io) {
        return 0;
    }
    C::mask_interrupt(&mut io);
    e.irq_seen.store(1, Ordering::Relaxed);
    KeInsertQueueDpc(e.dpc.0.as_ptr().cast_mut().cast(), null_mut(), null_mut());
    1
}

unsafe fn apply_line<C: Chip>(e: &mut PortExt) -> bool {
    let (Some(d), Some(l)) = (C::divisor(e.baud), C::line_control(e.stop, e.parity, e.word)) else {
        return false;
    };
    e.lcr = l;
    locked(e, |io| C::set_baud(io, d, l));
    true
}

/// The modem lines of a chip whose status registers share an index with the receiver's, so a read must not split the DPC's.
unsafe fn modem_status<C: Chip>(e: &PortExt) -> u32 {
    locked(e, |io| C::modem_status(io)) as u32
}

unsafe fn write_mcr<C: Chip>(e: &PortExt) {
    locked(e, |io| C::set_modem_control(io, e.mcr));
}

unsafe fn dispatch_open_close(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    complete(irp, SUCCESS, 0)
}

unsafe extern "C" fn dispatch_close(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    dispatch_open_close(dev, irp)
}

/// An opener gets no input from before it: the timer keeps draining the receiver while the port is closed.
unsafe extern "C" fn dispatch_create<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    open_port::<C>(ext_of(dev));
    complete(irp, SUCCESS, 0)
}

/// Flushes the ring and clears the chip under one hold, so the DPC cannot push a byte that the clear then discards.
unsafe fn open_port<C: Chip>(e: &PortExt) {
    locked(e, |io| {
        while ring_pop(e).is_some() {}
        C::reset(io, e.mcr);
        // a reset may have cleared the interrupt enable
        if irq_live(e) {
            C::enable_interrupt(io);
        }
    });
}

unsafe extern "C" fn dispatch_cleanup<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e = ext_of(dev);
    // passive level, which the registry write needs and the deferred routine that gave up the interrupt did not have
    if C::RECORD && e.mode_stale.swap(0, Ordering::Relaxed) != 0 {
        record::mode(C::NAME, record::POLLING_AFTER_GIVE_UP);
    }
    // with no load-time loopback, traffic is what shows receive is interrupt-driven
    let (irq, polled) = (e.by_irq.load(Ordering::Relaxed), e.by_poll.load(Ordering::Relaxed));
    if !C::SELF_TEST && irq + polled != 0 {
        record::received(C::NAME, irq, polled);
    }
    // a closed port keeps no input for the next opener
    while ring_pop(e).is_some() {}
    complete(irp, SUCCESS, 0)
}

unsafe fn stack(irp: *mut c_void) -> *mut u8 {
    *(irp as *mut u8).add(IRP_STACK).cast::<*mut u8>()
}

unsafe fn sysbuf(irp: *mut c_void) -> *mut u8 {
    *(irp as *mut u8).add(IRP_SYSTEM_BUFFER).cast::<*mut u8>()
}

/// If the transmitter can take a burst, puts up to a FIFO's worth of `buf` into it and says how many; the LSR check and the
/// puts share one hold.
unsafe fn send_burst<C: Chip>(e: &PortExt, buf: &[u8]) -> Option<usize> {
    locked(e, |io| {
        let lsr = C::line_status(io);
        note_line_errors(e, lsr);
        if lsr & LSR_THR_EMPTY == 0 {
            return None;
        }
        let n = buf.len().min(C::TX_DEPTH);
        for &b in &buf[..n] {
            C::put(io, b);
        }
        Some(n)
    })
}

unsafe fn tx_empty<C: Chip>(e: &PortExt) -> bool {
    locked(e, |io| {
        let lsr = C::line_status(io);
        note_line_errors(e, lsr);
        lsr & LSR_TX_EMPTY != 0
    })
}

/// Sends the buffer, sleeping while the transmitter is full; gives up after 30 s of no progress.
unsafe extern "C" fn dispatch_write<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e: &PortExt = ext_of(dev);
    let len = *stack(irp).add(SL_LENGTH).cast::<u32>() as usize;
    let buf: &[u8] = if len == 0 { &[] } else { core::slice::from_raw_parts(sysbuf(irp), len) };
    let mut sent = 0;
    let mut stalled = 0;
    while sent < len {
        if let Some(n) = send_burst::<C>(e, &buf[sent..]) {
            stalled = 0;
            sent += n;
        } else {
            stalled += pause::<C>();
            if stalled > WRITE_STALL_US {
                return complete(irp, IO_TIMEOUT, sent as u32);
            }
        }
    }
    // the write completes when the last character has left, as serial.sys's does
    let mut wait = 0;
    while !tx_empty::<C>(e) && wait < WRITE_STALL_US {
        wait += pause::<C>();
    }
    complete(irp, SUCCESS, sent as u32)
}

/// Reads under the port's timeouts: with none set it waits for the whole buffer, as NT's serial.sys does.
unsafe extern "C" fn dispatch_read<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let len = *stack(irp).add(SL_LENGTH).cast::<u32>() as usize;
    let got = read_into::<C>(ext_of(dev), sysbuf(irp), len);
    complete(irp, SUCCESS, got as u32)
}

/// Registers `buf` as the port's pending read, unless another read holds the slot (serial.sys queues its reads the same way).
fn claim_read(e: &PortExt, buf: *mut u8, len: usize) -> bool {
    if e.rd_buf.load(Ordering::Relaxed) != 0 {
        return false;
    }
    e.rd_len.store(len as u32, Ordering::Relaxed);
    e.rd_got.store(0, Ordering::Relaxed);
    e.rd_buf.store(buf as usize, Ordering::Relaxed);
    true
}

/// Drains the receiver and tops the pending read's buffer up from the ring; says how much of it is filled.
unsafe fn fill_read<C: Chip>(e: &PortExt) -> usize {
    locked(e, |_| {
        let n = drain_held::<C>(e);
        e.by_poll.fetch_add(n, Ordering::Relaxed);
        let (buf, len) = (e.rd_buf.load(Ordering::Relaxed) as *mut u8, e.rd_len.load(Ordering::Relaxed));
        let mut got = e.rd_got.load(Ordering::Relaxed);
        while got < len {
            let Some(b) = ring_pop(e) else { break };
            *buf.add(got as usize) = b;
            got += 1;
        }
        e.rd_got.store(got, Ordering::Relaxed);
        got as usize
    })
}

unsafe fn read_into<C: Chip>(e: &PortExt, buf: *mut u8, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    while !locked(e, |_| claim_read(e, buf, len)) {
        nap();
    }
    let [interval, mult, constant, _, _] = e.timeouts;
    let immediate = interval == MAX && mult == 0 && constant == 0;
    let total_ms = if mult == 0 && constant == 0 || immediate { None } else { Some(mult as u64 * len as u64 + constant as u64) };
    let mut got = 0;
    let mut elapsed = 0u64;
    let mut quiet = 0u64;
    loop {
        let before = got;
        got = fill_read::<C>(e);
        if got > before {
            quiet = 0;
        }
        if got == len || immediate {
            break;
        }
        if matches!(total_ms, Some(t) if elapsed >= t) {
            break;
        }
        if interval != 0 && interval != MAX && got > 0 && quiet >= interval as u64 {
            break;
        }
        nap();
        elapsed += POLL_MS as u64;
        quiet += POLL_MS as u64;
    }
    // bytes the deferred routine delivered since the last pass are part of the answer
    locked(e, |_| {
        e.rd_buf.store(0, Ordering::Relaxed);
        e.rd_got.load(Ordering::Relaxed) as usize
    })
}

unsafe fn put<T>(irp: *mut c_void, out_len: u32, v: T) -> NtStatus {
    if (out_len as usize) < size_of::<T>() {
        return complete(irp, BUFFER_TOO_SMALL, 0);
    }
    *sysbuf(irp).cast::<T>() = v;
    complete(irp, SUCCESS, size_of::<T>() as u32)
}

unsafe fn take<T: Copy>(irp: *mut c_void, in_len: u32) -> Option<T> {
    ((in_len as usize) >= size_of::<T>()).then(|| *sysbuf(irp).cast::<T>())
}

/// SERIAL_COMMPROP, with the fields NT 4.0's Win32 layer reads for `GetCommProperties`.
#[repr(C)]
struct CommProp {
    packet_length: u16,
    packet_version: u16,
    service_mask: u32,
    reserved1: u32,
    max_tx: u32,
    max_rx: u32,
    max_baud: u32,
    prov_sub_type: u32,
    prov_caps: u32,
    settable_params: u32,
    settable_baud: u32,
    settable_data: u16,
    settable_stop_parity: u16,
    current_tx: u32,
    current_rx: u32,
    prov_spec1: u32,
    prov_spec2: u32,
    prov_char: u16,
}

unsafe extern "C" fn dispatch_control<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e = ext_of(dev);
    let sp = stack(irp);
    let code = *sp.add(SL_CODE).cast::<u32>();
    let out_len = *sp.add(SL_LENGTH).cast::<u32>();
    let in_len = *sp.add(SL_IN_LEN).cast::<u32>();
    match code {
        SET_BAUD_RATE => {
            let Some(b) = take::<u32>(irp, in_len) else { return complete(irp, BUFFER_TOO_SMALL, 0) };
            let old = e.baud;
            e.baud = b;
            if apply_line::<C>(e) {
                complete(irp, SUCCESS, 0)
            } else {
                e.baud = old;
                complete(irp, INVALID_PARAMETER, 0)
            }
        }
        GET_BAUD_RATE => put(irp, out_len, e.baud),
        SET_LINE_CONTROL => {
            let Some([s, p, w]) = take::<[u8; 3]>(irp, in_len) else { return complete(irp, BUFFER_TOO_SMALL, 0) };
            let (os, op, ow) = (e.stop, e.parity, e.word);
            (e.stop, e.parity, e.word) = (s, p, w);
            if apply_line::<C>(e) {
                complete(irp, SUCCESS, 0)
            } else {
                (e.stop, e.parity, e.word) = (os, op, ow);
                complete(irp, INVALID_PARAMETER, 0)
            }
        }
        GET_LINE_CONTROL => put(irp, out_len, [e.stop, e.parity, e.word]),
        SET_TIMEOUTS => match take::<[u32; 5]>(irp, in_len) {
            Some(t) => {
                e.timeouts = t;
                complete(irp, SUCCESS, 0)
            }
            None => complete(irp, BUFFER_TOO_SMALL, 0),
        },
        GET_TIMEOUTS => put(irp, out_len, e.timeouts),
        SET_CHARS => match take::<[u8; 6]>(irp, in_len) {
            Some(c) => {
                e.chars = c;
                complete(irp, SUCCESS, 0)
            }
            None => complete(irp, BUFFER_TOO_SMALL, 0),
        },
        GET_CHARS => put(irp, out_len, e.chars),
        SET_HANDFLOW => match take::<[u32; 4]>(irp, in_len) {
            Some(h) => {
                e.handflow = h;
                complete(irp, SUCCESS, 0)
            }
            None => complete(irp, BUFFER_TOO_SMALL, 0),
        },
        GET_HANDFLOW => put(irp, out_len, e.handflow),
        SET_DTR | CLR_DTR | SET_RTS | CLR_RTS => {
            let bit = if code == SET_DTR || code == CLR_DTR { MCR_DTR } else { MCR_RTS };
            if code == SET_DTR || code == SET_RTS {
                e.mcr |= bit;
            } else {
                e.mcr &= !bit;
            }
            write_mcr::<C>(e);
            complete(irp, SUCCESS, 0)
        }
        GET_DTRRTS => put(irp, out_len, (e.mcr & 3) as u32),
        GET_MODEMSTATUS => put(irp, out_len, modem_status::<C>(e)),
        GET_WAIT_MASK => put(irp, out_len, e.wait_mask),
        SET_WAIT_MASK => match take::<u32>(irp, in_len) {
            Some(m) => {
                e.wait_mask = m;
                complete(irp, SUCCESS, 0)
            }
            None => complete(irp, BUFFER_TOO_SMALL, 0),
        },
        PURGE => {
            if take::<u32>(irp, in_len).unwrap_or(0) & PURGE_RXCLEAR != 0 {
                while ring_pop(e).is_some() {}
            }
            complete(irp, SUCCESS, 0)
        }
        GET_COMMSTATUS => {
            // SERIAL_STATUS: Errors, HoldReasons, AmountInInQueue, AmountInOutQueue, EofReceived, WaitForImmediate
            let errors = e.errors.swap(0, Ordering::Relaxed);
            put(irp, out_len, [errors, 0, ring_len(e), 0, 0, 0u32])
        }
        GET_PROPERTIES => put(
            irp,
            out_len,
            CommProp {
                packet_length: size_of::<CommProp>() as u16,
                packet_version: 2,
                service_mask: 1,
                reserved1: 0,
                max_tx: 0,
                max_rx: RING as u32,
                max_baud: 0x1000_0000,
                prov_sub_type: 1,
                prov_caps: 0x7f,
                settable_params: 0x7f,
                settable_baud: 0x0003_ffff,
                settable_data: 0x0f,
                settable_stop_parity: 0x1f0f,
                current_tx: 0,
                current_rx: RING as u32,
                prov_spec1: 0,
                prov_spec2: 0,
                prov_char: 0,
            },
        ),
        SET_QUEUE_SIZE | SET_BREAK_ON | SET_BREAK_OFF | SET_XOFF | SET_XON | RESET_DEVICE => complete(irp, SUCCESS, 0),
        _ => complete(irp, INVALID_DEVICE_REQUEST, 0),
    }
}

unsafe fn make_port<C: Chip>(driver: *mut c_void, regs: *mut u8, index: usize) -> Result<*mut c_void, NtStatus> {
    let mut name = [0u16; NAME_CAP];
    let mut name_len = 0;
    let mut dev: *mut c_void = null_mut();
    first_free(0, |m| {
        name_len = numbered(&["\\Device\\", C::DEVICE_BASE], m, &mut name);
        IoCreateDevice(driver, size_of::<PortExt>() as u32, &unicode(&name, name_len), FILE_DEVICE_SERIAL_PORT, 0, 1, &mut dev)
    })?;
    let p = dev as *mut u8;
    *p.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
    let mut link = [0u16; NAME_CAP];
    let linked = first_free(1, |n| {
        let len = numbered(&["\\DosDevices\\COM"], n, &mut link);
        IoCreateSymbolicLink(&unicode(&link, len), &unicode(&name, name_len))
    });
    let Ok(com) = linked else {
        IoDeleteDevice(dev);
        return Err(linked.unwrap_err());
    };
    // Win32 finds ports through this map
    let len = numbered(&["COM"], com, &mut link);
    RtlWriteRegistryValue(4, wstr!("SERIALCOMM"), name.as_ptr(), 1, link.as_ptr().cast(), 2 * (len as u32 + 1));
    let e = ext_of(dev);
    e.regs = regs;
    e.index = index;
    KeInitializeSpinLock(e.rx_lock.get());
    e.baud = 9600;
    e.stop = 0;
    e.parity = 0;
    e.word = 8;
    e.mcr = MCR_DTR | MCR_RTS | MCR_OUT2;
    e.chars = [0x1a, 0, 0, 0, 0x11, 0x13];
    e.handflow = [0, 0, 0, 0];
    *p.add(DEV_FLAGS).cast::<u32>() &= !DO_DEVICE_INITIALIZING;
    Ok(dev)
}

/// With the transmitter looped back to the receiver, sends 256 bytes at each rate and checks them.
unsafe fn self_test<C: Chip>(e: &mut PortExt) {
    let mut results = [(0, None); 2];
    for (slot, baud) in results.iter_mut().zip([9600u32, 115_200]) {
        let result = loopback_at::<C>(e, baud);
        *slot = (baud, result);
        match result {
            Some((ok, bad)) => {
                report::<C>(if baud == 9600 { "loopback at 9600 bytes ok " } else { "loopback at 115200 bytes ok " }, Some(ok));
                if bad != 0 {
                    report::<C>("loopback bad bytes ", Some(bad));
                }
            }
            None => report::<C>("loopback skipped, rate not supported ", Some(baud)),
        }
    }
    if C::RECORD {
        record::loopback(C::NAME, &results);
    }
    locked(e, |io| C::reset(io, e.mcr));
    e.baud = 9600;
    apply_line::<C>(e);
}

/// One rate of the loopback test: the bytes that came back right and wrong, or `None` when the chip cannot make the rate.
/// The chip is sent `TX_DEPTH` bytes at a time and the test waits for them, so it never overruns a shallow chip.
unsafe fn loopback_at<C: Chip>(e: &mut PortExt, baud: u32) -> Option<(u32, u32)> {
    e.baud = baud;
    if !apply_line::<C>(e) {
        return None;
    }
    locked(e, |io| C::reset(io, MCR_LOOP | MCR_OUT2));
    while ring_pop(e).is_some() {}
    let (mut ok, mut bad) = (0u32, 0u32);
    let step = C::TX_DEPTH.clamp(1, FIFO_DEPTH);
    for block in 0..256 / step {
        let mut want = [0u8; FIFO_DEPTH];
        for (i, w) in want.iter_mut().take(step).enumerate() {
            *w = ((block * step + i) as u8) ^ 0xa5;
        }
        let want = &want[..step];
        locked(e, |io| want.iter().for_each(|&w| C::put(io, w)));
        let mut n = 0;
        for _ in 0..200 {
            drain::<C>(e);
            if ring_len(e) as usize >= want.len() {
                break;
            }
            pause::<C>();
        }
        while let Some(b) = ring_pop(e) {
            if want.get(n) == Some(&b) {
                ok += 1;
            } else {
                bad += 1;
            }
            n += 1;
        }
        bad += (want.len() - n.min(want.len())) as u32;
    }
    Some((ok, bad))
}

/// Loops one byte back and waits for the port's own receive path to take it, then says how many bytes the interrupt
/// announced and how many the timer found. Leaves the port as `self_test` left it.
unsafe fn prove_receive<C: Chip>(e: &mut PortExt) -> (u32, u32) {
    locked(e, |io| {
        C::reset(io, MCR_LOOP | MCR_OUT2);
        if irq_live(e) {
            C::enable_interrupt(io);
        }
    });
    while ring_pop(e).is_some() {}
    e.by_irq.store(0, Ordering::Relaxed);
    e.by_poll.store(0, Ordering::Relaxed);
    locked(e, |io| C::put(io, 0x5a));
    for _ in 0..PROOF_NAPS {
        if e.by_irq.load(Ordering::Relaxed) + e.by_poll.load(Ordering::Relaxed) != 0 {
            break;
        }
        nap();
    }
    let seen = (e.by_irq.load(Ordering::Relaxed), e.by_poll.load(Ordering::Relaxed));
    while ring_pop(e).is_some() {}
    e.missed.store(0, Ordering::Relaxed);
    locked(e, |io| {
        C::reset(io, e.mcr);
        if irq_live(e) {
            C::enable_interrupt(io);
        }
    });
    seen
}

fn report<C: Chip>(text: &str, v: Option<u32>) {
    if C::SCREEN {
        say_hex(C::NAME, text, v);
    } else {
        dbg_hex(C::NAME, text, v);
    }
}

/// A load that fails after the claim gives the range back.
unsafe fn unclaim(driver: *mut c_void, st: NtStatus) -> NtStatus {
    let _ = ports::release(driver);
    st
}

/// The chip's ports to create, in its order: each one's node, the debugger's own port left out.
unsafe fn choose_ports<C: Chip>(found: &[PortNode], debugger: Option<u32>) -> Result<Chosens, NtStatus> {
    const { assert!(C::PORTS >= 1 && C::PORTS <= MAX_PORTS) };
    let mut chosen = Chosens::new();
    for index in 0..C::PORTS {
        match ports::pick(found, C::locate(index)?, debugger) {
            Pick::Port(node) => chosen.push(Chosen { index, node }),
            Pick::Debugger => report::<C>("the kernel debugger has port ", Some(index as u32)),
        }
    }
    if chosen.as_slice().is_empty() {
        return Err(NO_SUCH_DEVICE);
    }
    Ok(chosen)
}

/// Finds, claims and maps the chip's ports. As stock Serial does, no register is touched before the ports are known not to be
/// the debugger's and are claimed, in one report. A map failure gives the claim back.
unsafe fn take_ports<C: Chip>(driver: *mut c_void) -> Result<(*mut u8, Chosens), NtStatus> {
    let chosen = choose_ports::<C>(ports::nodes().as_slice(), ports::debugger_port())?;
    let claim = Claim::new(chosen.as_slice().iter().map(|c| c.node));
    match ports::claim_ports(driver, &claim) {
        Ok(true) => report::<C>("the ports were claimed already, by the HAL", None),
        Ok(false) => {}
        Err(st) => {
            report::<C>("cannot claim the ports, status ", Some(st as u32));
            return Err(st);
        }
    }
    let regs = C::map().map_err(|st| unclaim(driver, st))?;
    Ok((regs, chosen))
}

/// Initialises the port's deferred routine and timer, connects its interrupt when the node gives one and the chip can use it,
/// and starts the timer: the poll itself, or with the interrupt only a backstop for a missed one. Says whether the port is
/// interrupt driven.
unsafe fn arm_port<C: Chip>(e: &mut PortExt, node: &PortNode) -> bool {
    let (t, d) = (e.timer.0.as_mut_ptr().cast::<c_void>(), e.dpc.0.as_mut_ptr().cast::<c_void>());
    KeInitializeDpc(d, poll::<C>, (e as *mut PortExt).cast());
    KeInitializeTimerEx(t, 0);
    let connected = C::INTERRUPTS && node.irq.is_some_and(|irq| connect_interrupt::<C>(e, node, irq));
    let period = if connected { BACKSTOP_MS } else { POLL_MS };
    KeSetTimerEx(t, -(period as i64) * 10_000, period, d);
    if connected {
        locked(e, |io| C::enable_interrupt(io));
    }
    if C::RECORD {
        record::mode(C::NAME, if connected { record::INTERRUPT } else { record::POLLING });
    }
    connected
}

/// Asks the HAL for the node's vector and connects the interrupt routine; any failure leaves the port polled.
unsafe fn connect_interrupt<C: Chip>(e: &mut PortExt, node: &PortNode, irq: Irq) -> bool {
    let (mut irql, mut affinity) = (0u8, 0u32);
    let (interface, bus) = C::interrupt_route(node);
    let vector = HalGetInterruptVector(interface, bus, irq.level, irq.vector, &mut irql, &mut affinity);
    if vector == 0 {
        report::<C>("no interrupt vector, polling port ", Some(e.index as u32));
        return false;
    }
    // a level-sensitive vector may be shared with the chip's other functions; a latched one may not
    let (mode, share) = if irq.latched { (1, 0) } else { (0, 1) };
    let ctx = (e as *mut PortExt).cast();
    let st = IoConnectInterrupt(&mut e.interrupt, isr::<C>, ctx, null_mut(), vector, irql, irql, mode, share, affinity, 0);
    if st != SUCCESS {
        e.interrupt = null_mut();
        report::<C>("cannot connect the interrupt, polling, status ", Some(st as u32));
        return false;
    }
    true
}

/// Brings one port up and starts its timer, and its interrupt where it has one.
unsafe fn start_port<C: Chip>(driver: *mut c_void, regs: *mut u8, index: usize, node: &PortNode) -> Result<(), NtStatus> {
    let dev = make_port::<C>(driver, regs, index)?;
    bring_up::<C>(ext_of(dev), node);
    Ok(())
}

/// Sets the line, opens and arms a made port, and runs the chip's self-test around arming it when it has one.
unsafe fn bring_up<C: Chip>(e: &mut PortExt, node: &PortNode) {
    apply_line::<C>(e);
    open_port::<C>(e);
    if C::SELF_TEST {
        self_test::<C>(e);
    }
    let connected = arm_port::<C>(e, node);
    if C::SELF_TEST {
        let (by_irq, by_poll) = prove_receive::<C>(e);
        report::<C>("received by interrupt ", Some(by_irq));
        report::<C>("received by poll ", Some(by_poll));
    } else {
        report::<C>(if connected { "interrupt connected, port " } else { "polled, port " }, Some(e.index as u32));
    }
}

/// The chip crate's `DriverEntry` calls this.
pub unsafe fn driver_entry<C: Chip>(driver: *mut c_void) -> NtStatus {
    let (regs, chosen) = match take_ports::<C>(driver) {
        Ok(t) => t,
        Err(st) => return st,
    };
    let mf = driver.cast::<u8>().add(DRV_MAJOR_FUNCTION).cast::<usize>();
    *mf.add(IRP_MJ_CREATE) = dispatch_create::<C> as *const () as usize;
    *mf.add(IRP_MJ_CLOSE) = dispatch_close as *const () as usize;
    *mf.add(IRP_MJ_CLEANUP) = dispatch_cleanup::<C> as *const () as usize;
    *mf.add(IRP_MJ_READ) = dispatch_read::<C> as *const () as usize;
    *mf.add(IRP_MJ_WRITE) = dispatch_write::<C> as *const () as usize;
    *mf.add(IRP_MJ_DEVICE_CONTROL) = dispatch_control::<C> as *const () as usize;
    let mut started = 0;
    let mut failed = SUCCESS;
    for c in chosen.as_slice() {
        match start_port::<C>(driver, regs, c.index, &c.node) {
            Ok(()) => started += 1,
            Err(st) => {
                report::<C>("cannot create the port, status ", Some(st as u32));
                failed = st;
            }
        }
    }
    // a port that failed keeps its claim while another one runs: the claim is one list for the driver
    if started == 0 {
        return unclaim(driver, failed);
    }
    report::<C>(C::BANNER, None);
    SUCCESS
}

#[cfg(test)]
mod infs;
#[cfg(test)]
mod record_tests;
#[cfg(test)]
mod irq_tests;
#[cfg(test)]
mod port_tests;
#[cfg(test)]
mod tests;
