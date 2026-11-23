//! Small shared helpers: a doubleword as two words, the CRIME revision, the
//! lamps, the error blinkers and the delays counted on CRIME's timer.

#[cfg(target_arch = "mips")]
use crate::hw::{r64, w64};
use crate::hw_primitives_regs::*;
#[cfg(target_arch = "mips")]
use crate::regs::*;

/// SGI's `delay_ms` asks `delay_us` for 10000 microseconds per millisecond.
pub const fn ms_to_us(ms: u32) -> u32 {
    ms.wrapping_mul(10_000)
}

/// The timer count `delay_us(us)` waits for, as a signed word.
pub const fn delay_ticks(us: u32) -> i32 {
    (us as i32).wrapping_mul(TIMER_TICKS_PER_US as i32)
}

/// Whether the wait is over: the target no longer lies ahead of the timer's low word.
pub const fn delay_over(target: i32, timer_low: u32) -> bool {
    target.wrapping_sub(timer_low as i32) <= 0
}

/// Read the doubleword at `addr`: the high word is the upper half of the result.
#[cfg(target_arch = "mips")]
pub fn read64_split(addr: u32) -> u64 {
    r64(addr)
}

/// Store the doubleword `hi:lo` at `addr`.
#[cfg(target_arch = "mips")]
pub fn write64_join(hi: u32, lo: u32, addr: u32) {
    w64(addr, (u64::from(hi) << 32) | u64::from(lo));
}

/// CRIME's revision: the low nibble of its ID register.
#[cfg(target_arch = "mips")]
pub fn crime_revision() -> u32 {
    (r64(CRIME_ID) & 0xf) as u32
}

/// Called after RTC and ISA accesses: reads the registers that push earlier writes out.
#[cfg(target_arch = "mips")]
pub fn io_sync_stub() {
    crate::start::sync_bus();
}

/// Set both lamps, then clear those named in `clear`.
#[cfg(target_arch = "mips")]
pub fn set_leds(clear: u32) {
    crate::start::lamps(clear);
}

/// Flip both lamps and spin; SGI's count is 2^51, so this does not return in practice.
#[cfg(target_arch = "mips")]
pub fn toggle_leds_delay() {
    w64(MACE_ISA_MISC, r64(MACE_ISA_MISC) ^ u64::from(ISA_MISC_LAMPS));
    let mut n: i64 = 1 << 51;
    while n > 0 {
        n = core::hint::black_box(n) - 1;
    }
}

/// Fatal-error blinker: error code 0x400 in CRIME's control word, lamps flipping for ever.
#[cfg(target_arch = "mips")]
pub fn blink_error_forever_a() -> ! {
    loop {
        w64(CRIME_CONTROL, 0x400);
        toggle_leds_delay();
    }
}

/// As `blink_error_forever_a` with code 0x800.
#[cfg(target_arch = "mips")]
pub fn blink_error_forever_b() -> ! {
    loop {
        w64(CRIME_CONTROL, 0x800);
        toggle_leds_delay();
    }
}

/// Zero CRIME's timer and spin until it passes `us` * 66 ticks.
#[cfg(target_arch = "mips")]
pub fn delay_us(us: u32) {
    let target = delay_ticks(us);
    w64(CRIME_TIMER, 0);
    while !delay_over(target, r64(CRIME_TIMER) as u32) {}
}

/// The copy of `delay_us` the one-wire and ethernet code calls.
#[cfg(target_arch = "mips")]
pub fn delay_us_second_copy(us: u32) {
    delay_us(us);
}

#[cfg(target_arch = "mips")]
pub fn delay_ms(ms: u32) {
    delay_us(ms_to_us(ms));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn millisecond_is_ten_thousand_microseconds() {
        assert_eq!(ms_to_us(1), 10_000);
        assert_eq!(ms_to_us(250), 2_500_000);
    }

    #[test]
    fn delay_waits_66_ticks_per_unit_and_ends_at_the_target() {
        assert_eq!(delay_ticks(1), 66);
        assert!(!delay_over(delay_ticks(1), 65));
        assert!(delay_over(delay_ticks(1), 66));
        assert!(delay_over(delay_ticks(1), 5000));
        // The compare is on the signed low word.
        assert_eq!(delay_ticks(0x2000_0000), 0x2000_0000i32.wrapping_mul(66));
    }
}
