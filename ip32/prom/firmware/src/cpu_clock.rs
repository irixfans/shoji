//! The CPU clock: Count's rate measured against the CRIME timer, rounded to a
//! known CPU clock, the cpufreq text, and the ARCS relative-time vector.

use crate::regs::CRIME_BASE;
use crate::rt::Global;

/// CRIME's free-running timer; it ticks at 66.6665 MHz.
const CRIME_TIMER: u32 = CRIME_BASE + 0x38;
/// Timer ticks one measurement run waits for, and how many runs are averaged.
const RUN_TICKS: u32 = 23496;
const RUNS: u32 = 4;
/// The timer's rate in Hz, truncated: scales Count per tick to Count per second.
const TIMER_HZ: u32 = 66_666_500;
/// A measured rate this far above the table's last entry is returned unrounded.
const BEYOND_TABLE: i32 = 3_999_745;

/// The Count rates of known CPU clocks, in Hz (0x81054e70).
const KNOWN_RATES: [i32; 58] = [
    1000000, 2000000, 4000000, 8000000, 12000000, 16000000, 20000000, 25000000, 30000000, 33000000,
    36000000, 40000000, 50000000, 66666000, 75000000, 87370000, 90000000, 97500000, 100000000,
    112500000, 120000000, 125000000, 127520000, 134998000, 135000000, 137500000, 142669000,
    148773000, 150000000, 157498000, 162500000, 166447000, 170026000, 175000000, 175396000,
    179998000, 180000000, 187500000, 190225000, 191280000, 192500000, 195000000, 200000000,
    200452000, 202497000, 212500000, 212533000, 214003000, 224997000, 225000000, 225509000,
    237781000, 250565000, 300678000, 350791000, 400904000, 451017000, 501130000,
];

// 0x810496f4
const FMT_INT: &[u8] = b"%d\0";

/// The text of cpufreq and the relative-time counters, laid out as SGI's are:
/// the text has room for three digits and the terminator.
#[repr(C)]
pub struct ClockState {
    pub cpufreq: [u8; 4],
    pub seconds: u32,
    pub residue: u32,
    pub last_count: u32,
    pub rate: u32,
}

pub static CLOCK: Global<ClockState> = Global::new(ClockState {
    cpufreq: [0; 4],
    seconds: 0,
    residue: 0,
    last_count: 0,
    rate: 0,
});

/// Four runs of: zero the timer and Count, wait until the timer passes
/// 23496 ticks, read Count. Stores the average timer reading in `ticks` and
/// returns the average Count.
pub fn measure_count_rate(ticks: *mut u32) -> u32 {
    let (mut timer_sum, mut count_sum) = (0u32, 0u32);
    ext::set_count(0);
    for _ in 0..RUNS {
        // Timer first, unlike SGI: a slow first write then costs QEMU no Count (it translates the code after it).
        ext::w64(CRIME_TIMER, 0);
        ext::set_count(0);
        let (timer, count) = loop {
            let timer = ext::r64(CRIME_TIMER) as u32;
            let count = ext::read_count();
            if timer >= RUN_TICKS {
                break (timer, count);
            }
        };
        timer_sum = timer_sum.wrapping_add(timer);
        count_sum = count_sum.wrapping_add(count);
    }
    unsafe { *ticks = timer_sum / RUNS };
    count_sum / RUNS
}

/// The entry of `KNOWN_RATES` nearest to `rate`, the first on a tie; `rate`
/// itself when it is far beyond the last entry.
pub fn nearest_known_rate(rate: i32) -> u32 {
    let (mut best, mut best_diff) = (0, -1i32);
    for (i, &known) in KNOWN_RATES.iter().enumerate() {
        let diff = if known < rate { rate.wrapping_sub(known) } else { known.wrapping_sub(rate) };
        if best_diff == -1 || diff < best_diff {
            best = i;
            best_diff = diff;
        }
    }
    let last = KNOWN_RATES[KNOWN_RATES.len() - 1];
    if last < rate && rate.wrapping_sub(last) >= BEYOND_TABLE {
        rate as u32
    } else {
        KNOWN_RATES[best] as u32
    }
}

/// The Count rate in Hz, measured and rounded to a known CPU clock.
pub fn cpu_hz_rounded() -> u32 {
    let mut ticks = 0u32;
    let count = measure_count_rate(&mut ticks);
    if ticks == 0 {
        ext::unreached("cpu_hz_rounded");
    }
    nearest_known_rate((TIMER_HZ / ticks).wrapping_mul(count) as i32)
}

/// Prints the CPU clock in MHz, twice the Count rate, into the cpufreq text
/// and returns it.
pub fn cpufreq_string() -> *const u8 {
    let mhz = cpu_hz_rounded() as i32 / 1_000_000;
    let text = CLOCK.get().cpufreq.as_mut_ptr();
    ext::sprintf(text, FMT_INT.as_ptr(), mhz.wrapping_mul(2));
    text
}

/// ARCS GetRelativeTime: whole seconds since the first call, from Count and
/// the measured rate. Returns 0 on the first call.
#[allow(non_snake_case)]
pub extern "C" fn GetRelativeTime() -> u32 {
    let st = CLOCK.get();
    if st.last_count == 0 {
        st.rate = cpu_hz_rounded();
        st.last_count = ext::get_count_register();
        return 0;
    }
    let now = ext::get_count_register();
    let mut residue = if now < st.last_count {
        st.residue.wrapping_sub(st.last_count).wrapping_add(now).wrapping_sub(1)
    } else {
        st.residue.wrapping_add(now).wrapping_sub(st.last_count)
    };
    st.residue = residue;
    st.last_count = now;
    if st.rate < residue {
        let mut seconds = st.seconds;
        loop {
            residue = residue.wrapping_sub(st.rate);
            seconds = seconds.wrapping_add(1);
            if st.rate >= residue {
                break;
            }
        }
        st.residue = residue;
        st.seconds = seconds;
    }
    st.seconds
}

/// ARCS private vector 12: the CPU clock in MHz.
pub extern "C" fn cpu_mhz_private_vector() -> i32 {
    ((cpu_hz_rounded() << 1) as i32) / 1_000_000
}

#[cfg(not(test))]
mod ext {
    use core::arch::asm;

    pub use crate::cpu_regs_access::get_count_register;
    pub use crate::hw::{r64, w64};
    pub use crate::unreached;

    pub fn set_count(v: u32) {
        unsafe { asm!("mtc0 {v}, $9", v = in(reg) v, options(nostack, preserves_flags)) }
    }

    pub fn read_count() -> u32 {
        let v: u32;
        unsafe { asm!("mfc0 {v}, $9", v = out(reg) v, options(nostack, preserves_flags)) }
        v
    }

    pub fn sprintf(dst: *mut u8, fmt: *const u8, value: i32) {
        unsafe { crate::libc_stdio::sprintf(dst, fmt, value) };
    }
}

#[cfg(test)]
mod ext {
    use std::cell::RefCell;

    /// Timer and Count moving together: each timer read advances both.
    #[derive(Default)]
    pub struct Clock {
        pub timer: u64,
        pub timer_step: u64,
        pub count: u32,
        pub count_per_step: u32,
        pub counts: Vec<u32>,
        pub text: String,
        pub count_writes: u32,
        /// Count ticks spent before the next timer write takes effect.
        pub write_stall: u32,
    }

    thread_local!(pub static CLK: RefCell<Clock> = RefCell::new(Clock::default()));

    pub fn r64(_a: u32) -> u64 {
        CLK.with(|c| {
            let mut c = c.borrow_mut();
            c.timer += c.timer_step;
            c.count = c.count.wrapping_add(c.count_per_step);
            c.timer
        })
    }
    pub fn w64(_a: u32, _v: u64) {
        CLK.with(|c| {
            let mut c = c.borrow_mut();
            c.count = c.count.wrapping_add(std::mem::take(&mut c.write_stall));
            c.timer = 0;
        });
    }
    pub fn set_count(_v: u32) {
        CLK.with(|c| {
            let mut c = c.borrow_mut();
            c.count = 0;
            c.count_writes += 1;
        });
    }
    pub fn read_count() -> u32 {
        CLK.with(|c| c.borrow().count)
    }
    pub fn get_count_register() -> u32 {
        CLK.with(|c| c.borrow_mut().counts.remove(0))
    }
    pub fn sprintf(dst: *mut u8, _fmt: *const u8, value: i32) {
        let s = format!("{value}\0");
        unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), dst, s.len()) };
        CLK.with(|c| c.borrow_mut().text = s);
    }
    pub fn unreached(what: &str) -> ! {
        panic!("{what}")
    }
}

#[cfg(test)]
mod tests {
    use super::ext::*;
    use super::*;

    // The relative-time state is one static.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn clock(timer_step: u64, count_per_step: u32) {
        CLK.with(|c| *c.borrow_mut() = Clock { timer_step, count_per_step, ..Clock::default() });
    }

    #[test]
    fn rounds_to_the_nearest_known_clock() {
        assert_eq!(nearest_known_rate(89_990_000), 90_000_000);
        assert_eq!(nearest_known_rate(1), 1_000_000);
        // Between two entries, the closer one; at the midpoint, the lower.
        assert_eq!(nearest_known_rate(3_000_000), 2_000_000);
        assert_eq!(nearest_known_rate(3_000_001), 4_000_000);
    }

    #[test]
    fn far_beyond_the_table_the_measured_rate_stands() {
        assert_eq!(nearest_known_rate(505_000_000), 501_130_000);
        assert_eq!(nearest_known_rate(506_000_000), 506_000_000);
    }

    #[test]
    fn a_90_mhz_count_is_a_180_mhz_cpu() {
        let _g = LOCK.lock().unwrap();
        // 41 timer ticks per read at 66.6665 MHz; Count runs 1.35 times as fast.
        clock(41, 55);
        assert_eq!(cpu_hz_rounded(), 90_000_000);
        // Five Count writes: one before the runs and one at the start of each.
        CLK.with(|c| assert_eq!(c.borrow().count_writes, 5));
        let text = cpufreq_string();
        assert_eq!(unsafe { core::ffi::CStr::from_ptr(text.cast()) }.to_str(), Ok("180"));
    }

    #[test]
    fn a_slow_first_timer_write_is_not_counted_as_cpu_clock() {
        let _g = LOCK.lock().unwrap();
        // 97.5 MHz Count, and 2000 ticks before the first run's timer write lands.
        clock(41, 60);
        CLK.with(|c| c.borrow_mut().write_stall = 2000);
        assert_eq!(cpu_hz_rounded(), 97_500_000);
    }

    #[test]
    fn relative_time_counts_whole_seconds_of_count() {
        let _g = LOCK.lock().unwrap();
        clock(41, 55);
        CLK.with(|c| c.borrow_mut().counts = vec![1000, 90_001_001, 270_000_000]);
        *CLOCK.get() = ClockState { cpufreq: [0; 4], seconds: 0, residue: 0, last_count: 0, rate: 0 };
        assert_eq!(GetRelativeTime(), 0);
        assert_eq!(CLOCK.get().rate, 90_000_000);
        assert_eq!(GetRelativeTime(), 1);
        assert_eq!(GetRelativeTime(), 2);
    }
}
