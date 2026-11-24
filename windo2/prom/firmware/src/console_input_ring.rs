//! A 1 KiB input ring per serial port. The receive handler stores bytes in it after XON/XOFF
//! flow control and the interrupt-character check; the serial read path drains it.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

pub const RING_BYTES: usize = 1024;

// `InputRing::flags` bits.
/// Control characters other than flow control reach the ring untouched.
pub const RING_PASS_CONTROL: u32 = 1;
/// XOFF has been seen: the transmit side waits.
pub const RING_OUTPUT_HELD: u32 = 2;
/// Every byte goes straight into the ring.
pub const RING_RAW: u32 = 4;

const XON: u8 = 0x11;
const XOFF: u8 = 0x13;
const CTRL_A: u8 = 0x01;
const CTRL_D: u8 = 0x04;
const ESC: u8 = 0x1b;
/// An interrupt character raises the second signal; ESC raises the first before it.
const SIGNAL_ESCAPE: i32 = 1;
const SIGNAL_INTERRUPT: i32 = 2;

// 0x8104c954, 0x8104c95c, 0x8104c970, 0x8104c950
pub const GETC_ERROR: &[u8] = b"console getc error\0";
pub const DROPPED_CHAR: &[u8] = b"\ndropped char\n\0";
/// The characters that interrupt the firmware: ^C.
static DEFAULT_INTERRUPT_CHARS: [u8; 2] = [0x03, 0];

/// One port's ring: the flag bits, the write and read cursors, and the 1 KiB of bytes.
#[repr(C)]
pub struct InputRing {
    pub flags: u32,
    write: *mut u8,
    read: *mut u8,
    data: [u8; RING_BYTES],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(core::mem::size_of::<InputRing>() == 0x40c);

impl InputRing {
    pub const fn new() -> Self {
        Self { flags: 0, write: core::ptr::null_mut(), read: core::ptr::null_mut(), data: [0; RING_BYTES] }
    }

    fn start(&mut self) -> *mut u8 {
        self.data.as_mut_ptr()
    }

    fn wrap(&mut self, p: *mut u8) -> *mut u8 {
        let end = unsafe { self.start().add(RING_BYTES) };
        if p >= end { self.start() } else { p }
    }

    /// Empty the ring: both cursors back to the start.
    pub fn reset(&mut self) {
        self.write = self.start();
        self.read = self.start();
    }

    pub fn is_empty(&self) -> bool {
        self.read == self.write
    }

    /// Bytes waiting.
    pub fn count(&self) -> u32 {
        let n = self.write as isize - self.read as isize;
        (if n < 0 { n + RING_BYTES as isize } else { n }) as u32
    }

    /// Store `c`; false when the ring is full (one slot always stays free).
    pub fn try_put(&mut self, c: u8) -> bool {
        let next = self.wrap(unsafe { self.write.add(1) });
        if next == self.read {
            return false;
        }
        unsafe { *self.write = c };
        self.write = next;
        true
    }

    /// Remove and return the oldest byte. SGI's code reads one even when the ring is empty.
    pub fn take(&mut self) -> u8 {
        let c = unsafe { *self.read };
        let next = self.wrap(unsafe { self.read.add(1) });
        self.read = next;
        c
    }
}

/// The NUL-terminated list of interrupt characters (0x81061788).
pub static INTERRUPT_CHARS: Global<*const u8> = Global::new(core::ptr::null());
/// Replace the list's address, returning the old one: what the console ioctl 0x740a does, as stock
/// keeps the ioctl's word and the list pointer in one place.
pub fn swap_interrupt_chars(new: u32) -> u32 {
    let old = *INTERRUPT_CHARS.get() as usize as u32;
    *INTERRUPT_CHARS.get() = new as usize as *const u8;
    old
}
/// The routine that checks a character against that list; returns non-zero when it consumed it.
pub static INTERRUPT_CHECK: Global<Option<fn(u8) -> u32>> = Global::new(None);
/// Non-zero: XOFF does not hold output. Set through the console ioctl of the device layer.
pub static IGNORE_XOFF: Global<u32> = Global::new(0);
/// A flag word the receive handler reads for the debugger break; nothing sets it.
static DEBUGGER_BREAK_OFF: Global<u32> = Global::new(0);

/// Install the default interrupt list and its checker (the checker only when none is set).
pub fn console_ring_global_init() {
    *INTERRUPT_CHARS.get() = DEFAULT_INTERRUPT_CHARS.as_ptr();
    if INTERRUPT_CHECK.get().is_none() {
        *INTERRUPT_CHECK.get() = Some(console_interrupt_char);
    }
}

/// Whether `c` is in the NUL-terminated `list`.
pub fn in_list(list: *const u8, c: u8) -> bool {
    if list.is_null() {
        return false;
    }
    let mut p = list;
    while unsafe { *p } != 0 {
        if unsafe { *p } == c {
            return true;
        }
        p = unsafe { p.add(1) };
    }
    false
}

/// A character on the interrupt list is consumed and raises signal 2 (ESC raises 1 first).
pub fn console_interrupt_char(c: u8) -> u32 {
    if !in_list(*INTERRUPT_CHARS.get(), c) {
        return 0;
    }
    if c == ESC {
        crate::signals::signal_raise(SIGNAL_ESCAPE);
    }
    crate::signals::signal_raise(SIGNAL_INTERRUPT);
    1
}

/// XOFF holds output (unless ignored), XON releases it, and any character else is offered to the
/// interrupt check. True when the character was consumed.
fn flow_control_or_interrupt(ring: &mut InputRing, c: u8) -> bool {
    if c == XOFF {
        if *IGNORE_XOFF.get() == 0 {
            ring.flags |= RING_OUTPUT_HELD;
        }
        return true;
    }
    ring.flags &= !RING_OUTPUT_HELD;
    if c == XON {
        return true;
    }
    match *INTERRUPT_CHECK.get() {
        Some(check) => check(c) != 0,
        None => false,
    }
}

/// Handle one received byte.
#[cfg(target_arch = "mips")]
pub fn console_rx_handler(ring: &mut InputRing, c: u8) {
    let debugger_attached = crate::hw::r32(crate::console_input_ring_regs::SPB_DEBUG_BLOCK) != 0
        && *DEBUGGER_BREAK_OFF.get() == 0;
    if ring.flags & RING_RAW != 0 {
        return console_ring_put(ring, c);
    }
    if flow_control_or_interrupt(ring, c) {
        return;
    }
    if c == 0 || ring.flags & RING_PASS_CONTROL != 0 {
        return console_ring_put(ring, c);
    }
    if c == CTRL_D {
        crate::arcs_entry_stubs::arcs_enter_interactive_stub();
    }
    if debugger_attached && c == CTRL_A {
        crate::assert_panic::abort_trap();
        return;
    }
    if flow_control_or_interrupt(ring, c) {
        return;
    }
    console_ring_put(ring, c)
}

/// Remove the oldest byte; panics when the ring is empty and then reads one anyway.
#[cfg(target_arch = "mips")]
pub fn console_ring_get(ring: &mut InputRing) -> u8 {
    if ring.is_empty() {
        crate::panic_libsc_misc::panic(GETC_ERROR.as_ptr(), &[]);
    }
    ring.take()
}

/// Add a byte; when the ring is full the byte is dropped and VERBOSE says so.
#[cfg(target_arch = "mips")]
pub fn console_ring_put(ring: &mut InputRing, c: u8) {
    if !ring.try_put(c) && *crate::env_core::ENV_VERBOSE.get() != 0 {
        crate::console_raw_output::puts_raw_console(DROPPED_CHAR.as_ptr());
    }
}

/// Bytes waiting in the ring.
pub fn console_ring_count(ring: &InputRing) -> u32 {
    ring.count()
}

/// Private vector 11's target: returns, doing nothing.
pub extern "C" fn private_vector_11_return() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring() -> Box<InputRing> {
        let mut r = Box::new(InputRing::new());
        r.reset();
        r
    }

    #[test]
    fn put_and_take_in_order_and_count() {
        let mut r = ring();
        assert!(r.is_empty());
        assert_eq!(r.count(), 0);
        for c in 1..=5u8 {
            assert!(r.try_put(c));
        }
        assert_eq!(r.count(), 5);
        assert_eq!(r.take(), 1);
        assert_eq!(r.take(), 2);
        assert_eq!(r.count(), 3);
    }

    #[test]
    fn one_slot_stays_free_so_1023_bytes_fit_and_the_next_is_dropped() {
        let mut r = ring();
        for i in 0..RING_BYTES - 1 {
            assert!(r.try_put(i as u8), "byte {i}");
        }
        assert_eq!(r.count(), 1023);
        assert!(!r.try_put(0xff));
        assert_eq!(r.take(), 0);
        assert!(r.try_put(0xff));
    }

    #[test]
    fn cursors_wrap_and_count_stays_right() {
        let mut r = ring();
        for round in 0..3 {
            for i in 0..700u32 {
                assert!(r.try_put((i + round) as u8));
            }
            assert_eq!(r.count(), 700);
            for i in 0..700u32 {
                assert_eq!(r.take(), (i + round) as u8);
            }
            assert!(r.is_empty());
        }
    }

    #[test]
    fn interrupt_list_matches_and_esc_raises_both_signals() {
        let _guard = crate::signals::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        console_ring_global_init();
        assert!(INTERRUPT_CHECK.get().is_some());
        crate::signals::signals_init();
        assert_eq!(console_interrupt_char(b'a'), 0);
        assert_eq!(crate::signals::signal_next_pending(), 0);
        assert_eq!(console_interrupt_char(0x03), 1);
        assert_eq!(crate::signals::signal_next_pending(), 2);
        // ESC is not on the default list; with it on the list both signals rise, 1 first.
        crate::signals::signals_init();
        static LIST: [u8; 3] = [0x1b, 0x03, 0];
        *INTERRUPT_CHARS.get() = LIST.as_ptr();
        assert_eq!(console_interrupt_char(0x1b), 1);
        assert_eq!(crate::signals::signal_next_pending(), 1);
        *INTERRUPT_CHARS.get() = core::ptr::null();
        assert_eq!(console_interrupt_char(0x03), 0);
    }

    #[test]
    fn the_ioctl_swaps_the_interrupt_list_address() {
        let _guard = crate::signals::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *INTERRUPT_CHARS.get() = core::ptr::null();
        assert_eq!(swap_interrupt_chars(0x1000), 0);
        assert_eq!(swap_interrupt_chars(0), 0x1000);
        assert!(INTERRUPT_CHARS.get().is_null());
    }

    #[test]
    fn xoff_holds_output_unless_ignored_and_xon_releases() {
        let _guard = crate::signals::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut r = ring();
        assert!(flow_control_or_interrupt(&mut r, XOFF));
        assert_eq!(r.flags & RING_OUTPUT_HELD, RING_OUTPUT_HELD);
        assert!(flow_control_or_interrupt(&mut r, XON));
        assert_eq!(r.flags & RING_OUTPUT_HELD, 0);
        *IGNORE_XOFF.get() = 1;
        assert!(flow_control_or_interrupt(&mut r, XOFF));
        assert_eq!(r.flags & RING_OUTPUT_HELD, 0);
        *IGNORE_XOFF.get() = 0;
        // A held output is released by any other character.
        r.flags |= RING_OUTPUT_HELD;
        assert!(!flow_control_or_interrupt(&mut r, b'x'));
        assert_eq!(r.flags & RING_OUTPUT_HELD, 0);
    }
}
