//! The serial port driver core behind `ioc3ser.sys`, `ioc4ser.sys` and `maceser.sys`: one 16550 as a COM port.
//! Polled, no interrupts; the other port stays the HAL's console and debugger port. A chip supplies its mapping and
//! register access through [`Chip`].
#![no_std]
#![no_builtins]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::{null_mut, read_volatile, write_volatile};
use core::sync::atomic::{AtomicU32, Ordering};
use mmio::Io;
use ntglue::*;

mod ports;
pub use ports::{PortNode, INTERNAL, PCI_BUS};
use ports::{first_free, numbered, unicode, Claim, Pick, NAME_CAP};

const RING: usize = 4096;
const POLL_MS: i32 = 10;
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

/// The state of the one port, in the device extension (allocated zeroed by `IoCreateDevice`).
#[repr(C)]
struct PortExt {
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
    ring: UnsafeCell<[u8; RING]>,
}

#[repr(C, align(8))]
struct Timer([u8; 40]);
#[repr(C, align(8))]
struct Dpc([u8; 32]);

/// In one static with a non-zero first word, so it lands in `.data`: the image check refuses `.bss`.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    regs: *mut u8,
    timer: Timer,
    dpc: Dpc,
}

static mut G: Globals = Globals { magic: 0x5345_5231, regs: null_mut(), timer: Timer([0; 40]), dpc: Dpc([0; 32]) };

fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
}

extern "C" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IoDeleteDevice(dev: *mut c_void);
    fn IoCreateSymbolicLink(link: *const UnicodeString, target: *const UnicodeString) -> NtStatus;
    fn RtlWriteRegistryValue(rel: u32, path: *const u16, name: *const u16, ty: u32, data: *const c_void, len: u32) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void), ctx: *mut c_void);
    fn KeInitializeSpinLock(lock: *mut u32);
    fn KeInitializeTimerEx(t: *mut c_void, ty: u32);
    fn KeSetTimerEx(t: *mut c_void, due: i64, period: i32, dpc: *mut c_void) -> u8;
    fn KeDelayExecutionThread(mode: i8, alertable: u8, interval: *const i64) -> NtStatus;
}

/// Byte registers of the mapped window; a physical address handed to the chip code is an offset into it.
pub struct Mapped;

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        if bytes != 1 {
            return 0;
        }
        unsafe { read_volatile(g().regs.add(pa as usize)) as u64 }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if bytes == 1 {
            unsafe { write_volatile(g().regs.add(pa as usize), v as u8) }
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
    /// The HAL reports the port's range itself, so our claim of it overrides that conflict.
    const HAL_REPORTED: bool = false;
    /// The last line `driver_entry` prints.
    const BANNER: &'static str;
    /// Print on the HAL's text console (true) or through `DbgPrint` (false). A driver that loads after Win32 must not use
    /// the console: the HAL takes the screen back from the video driver on the first line.
    const SCREEN: bool;
    /// Where the port is, without touching a register: used when no node lists it, and to find the node that does.
    unsafe fn locate() -> Result<PortNode, NtStatus>;
    /// Finds the chip and maps the window the register functions index into; says why on failure.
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
}

/// Sleeps one poll period; returns false when the wait itself failed.
unsafe fn nap() {
    let t: i64 = -(POLL_MS as i64) * 10_000;
    KeDelayExecutionThread(0, 0, &t);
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

/// Moves whatever the receiver holds into the ring, counting line errors and overruns. From a thread, at DISPATCH_LEVEL so the
/// timer's `poll` cannot slip in between a register read and the push.
unsafe fn drain<C: Chip>(e: &PortExt) {
    let old = lock::acquire(&mut *e.rx_lock.get());
    drain_held::<C>(e);
    lock::release(&mut *e.rx_lock.get(), old);
}

unsafe fn drain_held<C: Chip>(e: &PortExt) {
    let mut io = Mapped;
    for _ in 0..1024 {
        let lsr = C::line_status(&mut io);
        if lsr & (LSR_OVERRUN | LSR_PARITY | LSR_FRAMING | LSR_BREAK) != 0 {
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
            e.errors.fetch_or(bits, Ordering::Relaxed);
        }
        if lsr & LSR_DATA_READY == 0 {
            break;
        }
        let b = C::get(&mut io);
        if !ring_push(e, b) {
            e.errors.fetch_or(8, Ordering::Relaxed);
        }
    }
}

unsafe extern "C" fn poll<C: Chip>(_dpc: *mut c_void, ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    if !ctx.is_null() {
        let e = &*(ctx as *const PortExt);
        lock::acquire_at_dpc(&mut *e.rx_lock.get());
        drain_held::<C>(e);
        lock::release_at_dpc(&mut *e.rx_lock.get());
    }
}

unsafe fn apply_line<C: Chip>(e: &mut PortExt) -> bool {
    let (Some(d), Some(l)) = (C::divisor(e.baud), C::line_control(e.stop, e.parity, e.word)) else {
        return false;
    };
    e.lcr = l;
    C::set_baud(&mut Mapped, d, l);
    true
}

unsafe fn dispatch_open_close(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    complete(irp, SUCCESS, 0)
}

unsafe extern "C" fn dispatch_close(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    dispatch_open_close(dev, irp)
}

/// An opener gets no input from before it: the timer keeps draining the receiver while the port is closed.
unsafe extern "C" fn dispatch_create<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e = ext_of(dev);
    while ring_pop(e).is_some() {}
    C::reset(&mut Mapped, e.mcr);
    complete(irp, SUCCESS, 0)
}

unsafe extern "C" fn dispatch_cleanup(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e = ext_of(dev);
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

/// Sends the buffer, sleeping while the transmitter is full; gives up after 30 s of no progress.
unsafe extern "C" fn dispatch_write<C: Chip>(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let len = *stack(irp).add(SL_LENGTH).cast::<u32>() as usize;
    let buf = sysbuf(irp);
    let mut io = Mapped;
    let mut sent = 0;
    let mut stalled = 0;
    while sent < len {
        if C::line_status(&mut io) & LSR_THR_EMPTY != 0 {
            stalled = 0;
            for _ in 0..FIFO_DEPTH {
                if sent == len {
                    break;
                }
                C::put(&mut io, *buf.add(sent));
                sent += 1;
            }
        } else {
            nap();
            stalled += 1;
            if stalled > 30_000 / POLL_MS {
                return complete(irp, IO_TIMEOUT, sent as u32);
            }
        }
    }
    // the write completes when the last character has left, as serial.sys's does
    let mut wait = 0;
    while C::line_status(&mut io) & LSR_TX_EMPTY == 0 && wait < 30_000 / POLL_MS {
        nap();
        wait += 1;
    }
    complete(irp, SUCCESS, sent as u32)
}

/// Reads under the port's timeouts: with none set it waits for the whole buffer, as NT's serial.sys does.
unsafe extern "C" fn dispatch_read<C: Chip>(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e = ext_of(dev);
    let len = *stack(irp).add(SL_LENGTH).cast::<u32>() as usize;
    let buf = sysbuf(irp);
    let [interval, mult, constant, _, _] = e.timeouts;
    let immediate = interval == MAX && mult == 0 && constant == 0;
    let total_ms = if mult == 0 && constant == 0 || immediate { None } else { Some(mult as u64 * len as u64 + constant as u64) };
    let mut got = 0;
    let mut elapsed = 0u64;
    let mut quiet = 0u64;
    loop {
        drain::<C>(e);
        let before = got;
        while got < len {
            let Some(b) = ring_pop(e) else { break };
            *buf.add(got) = b;
            got += 1;
        }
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
    complete(irp, SUCCESS, got as u32)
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
    let mut io = Mapped;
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
            C::set_modem_control(&mut io, e.mcr);
            complete(irp, SUCCESS, 0)
        }
        GET_DTRRTS => put(irp, out_len, (e.mcr & 3) as u32),
        GET_MODEMSTATUS => {
            let m = C::modem_status(&mut io) as u32;
            put(irp, out_len, m)
        }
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

unsafe fn make_port<C: Chip>(driver: *mut c_void) -> Result<*mut c_void, NtStatus> {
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
    let mut io = Mapped;
    for baud in [9600u32, 115_200] {
        e.baud = baud;
        apply_line::<C>(e);
        C::reset(&mut io, MCR_LOOP | MCR_OUT2);
        while ring_pop(e).is_some() {}
        let (mut ok, mut bad) = (0u32, 0u32);
        for block in 0..16u32 {
            let mut want = [0u8; FIFO_DEPTH];
            for (i, w) in want.iter_mut().enumerate() {
                *w = (block as u8).wrapping_mul(16).wrapping_add(i as u8) ^ 0xa5;
                C::put(&mut io, *w);
            }
            let mut n = 0;
            for _ in 0..200 {
                drain::<C>(e);
                if ring_len(e) as usize >= want.len() {
                    break;
                }
                nap();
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
        report::<C>(if baud == 9600 { "loopback at 9600 bytes ok " } else { "loopback at 115200 bytes ok " }, Some(ok));
        if bad != 0 {
            report::<C>("loopback bad bytes ", Some(bad));
        }
    }
    C::reset(&mut io, e.mcr);
    e.baud = 9600;
    apply_line::<C>(e);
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

/// Finds, claims and maps the port. As stock Serial does, no register is touched before the port is known not to be the
/// debugger's and is claimed; a map failure gives the claim back.
unsafe fn take_port<C: Chip>(driver: *mut c_void) -> Result<(), NtStatus> {
    let own = C::locate()?;
    let node = match ports::pick(ports::nodes().as_slice(), own, ports::debugger_port()) {
        Pick::Port(n) => n,
        Pick::Debugger => {
            report::<C>("the kernel debugger has the port", None);
            return Err(NO_SUCH_DEVICE);
        }
    };
    if let Err(st) = ports::claim_port(driver, &Claim::new(&node, C::HAL_REPORTED)) {
        report::<C>("cannot claim the port, status ", Some(st as u32));
        return Err(st);
    }
    g().regs = C::map().map_err(|st| unclaim(driver, st))?;
    Ok(())
}

/// The chip crate's `DriverEntry` calls this.
pub unsafe fn driver_entry<C: Chip>(driver: *mut c_void) -> NtStatus {
    if let Err(st) = take_port::<C>(driver) {
        return st;
    }
    let mf = driver.cast::<u8>().add(DRV_MAJOR_FUNCTION).cast::<usize>();
    *mf.add(IRP_MJ_CREATE) = dispatch_create::<C> as *const () as usize;
    *mf.add(IRP_MJ_CLOSE) = dispatch_close as *const () as usize;
    *mf.add(IRP_MJ_CLEANUP) = dispatch_cleanup as *const () as usize;
    *mf.add(IRP_MJ_READ) = dispatch_read::<C> as *const () as usize;
    *mf.add(IRP_MJ_WRITE) = dispatch_write::<C> as *const () as usize;
    *mf.add(IRP_MJ_DEVICE_CONTROL) = dispatch_control::<C> as *const () as usize;
    let dev = match make_port::<C>(driver) {
        Ok(d) => d,
        Err(st) => {
            report::<C>("cannot create the port, status ", Some(st as u32));
            return unclaim(driver, st);
        }
    };
    let e = ext_of(dev);
    apply_line::<C>(e);
    C::reset(&mut Mapped, e.mcr);
    self_test::<C>(e);
    let (t, d) = (g().timer.0.as_mut_ptr().cast::<c_void>(), g().dpc.0.as_mut_ptr().cast::<c_void>());
    KeInitializeDpc(d, poll::<C>, (e as *mut PortExt).cast());
    KeInitializeTimerEx(t, 0);
    KeSetTimerEx(t, -(POLL_MS as i64) * 10_000, POLL_MS, d);
    report::<C>(C::BANNER, None);
    SUCCESS
}

#[cfg(test)]
mod port_tests;
#[cfg(test)]
mod tests;
