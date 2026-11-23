//! Seconds since boot from CP0 Count, and a calendar derived from it.
use crate::board::COUNT_HZ;
use crate::cpu::{self, Global};

struct St {
    last: u32,
    ticks: u64,
}
static ST: Global<St> = Global::new(St { last: 0, ticks: 0 });

/// Call at least every few seconds so Count never wraps unseen; the loaders
/// poll it constantly.
pub fn ticks() -> u64 {
    let st = ST.m();
    let now = cpu::count();
    st.ticks += u64::from(now.wrapping_sub(st.last));
    st.last = now;
    st.ticks
}

pub fn seconds() -> u32 {
    (ticks() / u64::from(COUNT_HZ)) as u32
}

pub fn millis() -> u32 {
    ((ticks() / (u64::from(COUNT_HZ) / 1000)) % 1000) as u32
}
