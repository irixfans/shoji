//! The signal table: handler slots, the pending-bits word, and the routines that set a handler,
//! raise a signal and dispatch the lowest pending one.

use crate::rt::Global;

pub const SIGNAL_SLOTS: usize = 20;
/// Signal numbers `signal_set_handler` and `signal_raise` take run from 1 to 19.
const LAST_SIGNAL: i32 = 19;
/// SGI keeps the pending-bits word directly after slot 18, where slot 19 would be.
const PENDING_SLOT: usize = 19;
/// Returned for a signal number out of range.
pub const SIGNAL_RANGE_ERROR: u32 = 7;
/// `signal_set_handler` argument: 0 installs the default handler, 1 ignores the signal.
const HANDLER_DEFAULT: u32 = 0;
const HANDLER_IGNORE: u32 = 1;

pub type SignalHandler = extern "C" fn();

/// Slots 0 to 18 are handler addresses; slot 19 holds the pending bits (bit n-1 for signal n).
static TABLE: Global<[usize; SIGNAL_SLOTS]> = Global::new([0; SIGNAL_SLOTS]);

fn default_handler_addr() -> usize {
    signal_default_handler as SignalHandler as usize
}

fn ignore_handler_addr() -> usize {
    unlisted_return_stub_00e324 as SignalHandler as usize
}

/// Every slot gets the default handler except slot 1, which ignores; nothing is pending.
pub fn signals_init() {
    let table = TABLE.get();
    for slot in table.iter_mut().take(PENDING_SLOT) {
        *slot = default_handler_addr();
    }
    table[1] = ignore_handler_addr();
    table[PENDING_SLOT] = 0;
}

/// Private vector 7: install the default (0), the ignore stub (1) or `handler` for `signal`;
/// returns the previous handler, or 7 for a signal out of range.
pub extern "C" fn signal_set_handler(signal: i32, handler: u32) -> u32 {
    if !(1..=LAST_SIGNAL).contains(&signal) {
        return SIGNAL_RANGE_ERROR;
    }
    let new = match handler {
        HANDLER_DEFAULT => default_handler_addr(),
        HANDLER_IGNORE => ignore_handler_addr(),
        h => h as usize,
    };
    set_handler_addr(signal, new) as u32
}

/// `signal_set_handler` with a full-width handler address.
fn set_handler_addr(signal: i32, addr: usize) -> usize {
    core::mem::replace(&mut TABLE.get()[signal as usize], addr)
}

/// The default handler drops into interactive mode.
pub extern "C" fn signal_default_handler() {
    #[cfg(target_arch = "mips")]
    crate::arcs_entry_stubs::arcs_enter_interactive_stub();
}

/// Four bytes of return that Ghidra did not list as a function: the "ignore" handler.
pub extern "C" fn unlisted_return_stub_00e324() {}

/// Mark `signal` pending. 7 for a signal out of range.
pub fn signal_raise(signal: i32) -> u32 {
    if !(1..=LAST_SIGNAL).contains(&signal) {
        return SIGNAL_RANGE_ERROR;
    }
    TABLE.get()[PENDING_SLOT] |= 1usize << ((signal + 31) & 31);
    0
}

/// The lowest pending signal, or 0.
pub fn signal_next_pending() -> i32 {
    lowest_set_bit(TABLE.get()[PENDING_SLOT] as u32)
}

/// Clear `signal`'s pending bit, then run its handler.
pub fn signal_dispatch(signal: i32) {
    let table = TABLE.get();
    table[PENDING_SLOT] &= !(1usize << ((signal + 31) & 31));
    let handler = table[signal as usize];
    let handler: SignalHandler = unsafe { core::mem::transmute(handler) };
    handler();
}

/// 1 + the index of the lowest set bit of `word`; 0 when none is set.
pub fn lowest_set_bit(word: u32) -> i32 {
    if word == 0 { 0 } else { word.trailing_zeros() as i32 + 1 }
}

/// The signal table is process-wide, so tests that touch it take this lock.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicU32, Ordering};

    static RAN: AtomicU32 = AtomicU32::new(0);
    extern "C" fn note() {
        RAN.fetch_add(1, Ordering::SeqCst);
    }

    #[test]
    fn lowest_set_bit_is_one_based() {
        assert_eq!(lowest_set_bit(0), 0);
        assert_eq!(lowest_set_bit(1), 1);
        assert_eq!(lowest_set_bit(0b1000), 4);
        assert_eq!(lowest_set_bit(0x8000_0000), 32);
    }

    #[test]
    fn set_handler_returns_the_old_one_and_rejects_bad_numbers() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        signals_init();
        assert_eq!(signal_set_handler(0, 5), SIGNAL_RANGE_ERROR);
        assert_eq!(signal_set_handler(20, 5), SIGNAL_RANGE_ERROR);
        assert_eq!(signal_set_handler(-1, 5), SIGNAL_RANGE_ERROR);
        assert_eq!(signal_set_handler(2, 1), default_handler_addr() as u32);
        assert_eq!(signal_set_handler(2, 0), ignore_handler_addr() as u32);
        assert_eq!(set_handler_addr(2, 77), default_handler_addr());
        assert_eq!(signal_set_handler(2, 99), 77);
        // Slot 1 starts as the ignore stub; the others as the default.
        assert_eq!(signal_set_handler(1, 0), ignore_handler_addr() as u32);
    }

    #[test]
    fn raise_sets_bit_n_minus_one_and_dispatch_clears_it_and_calls() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        signals_init();
        set_handler_addr(14, note as SignalHandler as usize);
        set_handler_addr(3, note as SignalHandler as usize);
        assert_eq!(signal_next_pending(), 0);
        assert_eq!(signal_raise(14), 0);
        assert_eq!(signal_raise(3), 0);
        assert_eq!(signal_raise(0), SIGNAL_RANGE_ERROR);
        assert_eq!(signal_raise(20), SIGNAL_RANGE_ERROR);
        assert_eq!(TABLE.get()[PENDING_SLOT], (1 << 13) | (1 << 2));
        let before = RAN.load(Ordering::SeqCst);
        assert_eq!(signal_next_pending(), 3);
        signal_dispatch(3);
        assert_eq!(signal_next_pending(), 14);
        signal_dispatch(14);
        assert_eq!(signal_next_pending(), 0);
        assert_eq!(RAN.load(Ordering::SeqCst), before + 2);
    }
}
