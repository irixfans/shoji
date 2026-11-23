//! The IOC's 8254 and the Count calibration against it (design 4.3). Counter 2 is fed 1 MHz by a
//! divide-by-20 stage (IOC 2.4). The 8254 is not an interrupt source (Linux: it "does not work
//! because of bug"), so counters 0 and 1 are only parked.

use crate::hw::Hw;
use crate::int3::Int3;
use crate::map::IOC;

const COUNTER2: u32 = IOC + 0xb8;
const CONTROL: u32 = IOC + 0xbc;

/// Control words: counter, read/write LSB then MSB, mode 0, binary; and a counter 2 latch.
const CW_C0_MODE0: u8 = 0x30;
const CW_C1_MODE0: u8 = 0x70;
const CW_C2_MODE0: u8 = 0xb0;
const CW_C2_LATCH: u8 = 0x80;

/// Counter 2 ticks per second.
pub const C2_HZ: u64 = 1_000_000;
/// Load 30 ms, stop at 20 ms elapsed.
const C2_LOAD: u16 = 30_000;
const C2_STOP_AT: u16 = 10_000;

/// Counters 0 and 1 in mode 0 with no count loaded do not count; their interrupts are cleared.
pub fn park<H: Hw>(h: &mut H, int3: &Int3) {
    h.write8(CONTROL, CW_C0_MODE0);
    h.write8(CONTROL, CW_C1_MODE0);
    int3.quiesce(h);
}

fn latch2<H: Hw>(h: &mut H) -> u16 {
    h.write8(CONTROL, CW_C2_LATCH);
    let lo = h.read8(COUNTER2) as u16;
    let hi = h.read8(COUNTER2) as u16;
    hi << 8 | lo
}

/// Ticks of each clock between the first and last read of one sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub count: u32,
    pub c2: u32,
    pub rpss: u32,
}

pub fn sample<H: Hw>(h: &mut H) -> Sample {
    h.write8(CONTROL, CW_C2_MODE0);
    h.write8(COUNTER2, C2_LOAD as u8);
    h.write8(COUNTER2, (C2_LOAD >> 8) as u8);
    let (count0, rpss0) = (h.count(), crate::mc::rpss(h));
    let (mut count1, mut rpss1, mut v);
    loop {
        v = latch2(h);
        count1 = h.count();
        rpss1 = crate::mc::rpss(h);
        // mode 0 counts down; above the load means it went through zero
        if v <= C2_STOP_AT || v > C2_LOAD {
            break;
        }
    }
    Sample {
        count: count1.wrapping_sub(count0),
        c2: C2_LOAD.wrapping_sub(v) as u32,
        rpss: rpss1.wrapping_sub(rpss0),
    }
}

/// Rates in Hz: Count against counter 2, and Count against the MC refresh counter (100 ns).
pub fn rates(s: &Sample) -> (u32, u32) {
    let by_c2 = s.count as u64 * C2_HZ / s.c2.max(1) as u64;
    let by_rpss = s.count as u64 * 10_000_000 / s.rpss.max(1) as u64;
    (by_c2 as u32, by_rpss as u32)
}

pub fn median3(mut r: [u32; 3]) -> u32 {
    r.sort_unstable();
    r[1]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calibration {
    /// Count ticks per second: the median of three 8254 samples.
    pub count_hz: u32,
    /// The same, measured against the MC refresh counter.
    pub count_hz_rpss: u32,
}

impl Calibration {
    /// The two references agree to within 2 percent.
    pub fn agrees(&self) -> bool {
        let (a, b) = (self.count_hz as u64, self.count_hz_rpss as u64);
        a.abs_diff(b) * 50 <= a
    }
}

pub fn calibrate<H: Hw>(h: &mut H) -> Calibration {
    let mut c2 = [0u32; 3];
    let mut rp = [0u32; 3];
    for i in 0..3 {
        let (a, b) = rates(&sample(h));
        c2[i] = a;
        rp[i] = b;
    }
    Calibration { count_hz: median3(c2), count_hz_rpss: median3(rp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{IOC, MC_RPSS};
    use crate::rec::Recorder;

    fn script_sample(r: &mut Recorder, c0: u32, c1_wait: u32, c1: u32, rpss0: u32, rpss1: u32) {
        // first latch still above the stop value, second at 9000 (21000 ticks elapsed)
        r.queue(8, IOC + 0xb8, 15_000 & 0xff);
        r.queue(8, IOC + 0xb8, 15_000 >> 8);
        r.queue(8, IOC + 0xb8, 9_000 & 0xff);
        r.queue(8, IOC + 0xb8, 9_000 >> 8);
        for v in [c0, c1_wait, c1] {
            r.queue_count(v);
        }
        r.queue(32, MC_RPSS, rpss0);
        r.queue(32, MC_RPSS, rpss0 + 100_000);
        r.queue(32, MC_RPSS, rpss1);
    }

    #[test]
    fn one_sample_reports_the_ticks_of_each_clock() {
        let mut r = Recorder::new();
        // Count at 100 MHz: 21 ms is 2_100_000 ticks; the refresh counter at 10 MHz is 210_000
        script_sample(&mut r, 1_000, 1_000_000, 2_101_000, 5_000, 215_000);
        let s = sample(&mut r);
        assert_eq!(s, Sample { count: 2_100_000, c2: 21_000, rpss: 210_000 });
        assert_eq!(rates(&s), (100_000_000, 100_000_000));
        // counter 2 is loaded 30000 low byte first, then latched before every read
        assert_eq!(&r.writes8()[..3], [(IOC + 0xbc, 0xb0), (IOC + 0xb8, 0x30), (IOC + 0xb8, 0x75)]);
    }

    #[test]
    fn the_count_wrapping_between_the_reads_does_not_disturb_the_rate() {
        let mut r = Recorder::new();
        let c0 = 0xffff_f000u32;
        script_sample(&mut r, c0, c0, c0.wrapping_add(2_100_000), 0, 210_000);
        assert_eq!(sample(&mut r).count, 2_100_000);
    }

    #[test]
    fn calibration_is_the_median_of_three_and_cross_checks_the_refresh_counter() {
        let mut r = Recorder::new();
        // rates 100 MHz, 90 MHz (an outlier), 100.1 MHz
        for (count, rp) in [(2_100_000u32, 210_000u32), (1_890_000, 210_000), (2_102_100, 210_000)] {
            script_sample(&mut r, 0, 0, count, 0, rp);
        }
        let c = calibrate(&mut r);
        assert_eq!(c.count_hz, 100_000_000);
        assert_eq!(c.count_hz_rpss, 100_000_000);
        assert!(c.agrees());
        assert!(!Calibration { count_hz: 100_000_000, count_hz_rpss: 90_000_000 }.agrees());
    }
}
