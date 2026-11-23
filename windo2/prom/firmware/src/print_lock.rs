//! The console print lock. A single-CPU build never takes it: the handle is
//! null for ever, so every routine here is a no-op or a constant.

use crate::rt::Global;

/// The lock handle the formatter and the raw console writer test; 0 means no lock.
pub static PRINT_LOCK: Global<u32> = Global::new(0);
/// What `call_with_lock` returned, handed back to `unlock_stub`.
pub static PRINT_LOCK_SAVED: Global<u32> = Global::new(0);

/// The call made with the SCSI operations table at start; SGI's does nothing.
pub fn scsi_layer_init_stub(_ops_table: u32) {}

pub fn lock_stub_b(_a: u32, _b: u32) {}

pub fn lock_stub_c(_a: u32) {}

/// Calls `release(lock)`: SGI takes no lock first.
pub fn call_with_lock(lock: u32, release: fn(u32) -> u32) -> u32 {
    release(lock)
}

/// Calls the empty release routine with the saved state.
pub fn unlock_stub(_lock: u32, saved: u32) {
    empty_lock_release(saved);
}

/// SGI's returns without setting a result; 0 stands in for the stale register.
pub fn empty_lock_release(_lock: u32) -> u32 {
    0
}

pub fn lock_stub_d() -> u32 {
    1
}

pub fn lock_stub_e() -> u32 {
    0
}
