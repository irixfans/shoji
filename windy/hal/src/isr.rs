//! What each CPU line does once the kernel has entered the HAL (design 4.2): the INT3 demultiplexers
//! pick one source per interrupt, and the line stays up if more wait, so the kernel re-enters.
use ip22hw::hw::Hw;
use ip22hw::int3::{Enables, Int3};

/// Interrupts the HAL could not attribute to anything it enabled.
#[derive(Default)]
pub struct Stats {
    /// Local 0 and local 1 dispatches with no enabled source behind them.
    pub spurious_local: u32,
    /// 8254 timer interrupts: the timers are parked, so every one is spurious.
    pub spurious_timer: u32,
}

impl Stats {
    pub const fn new() -> Stats {
        Stats { spurious_local: 0, spurious_timer: 0 }
    }
}

/// IP2: the vector to call. An empty status or a source the HAL has not enabled is counted.
pub fn local0<H: Hw>(h: &mut H, int3: &Int3, e: &Enables, st: &mut Stats) -> Option<u8> {
    let v = int3.local0_vector(h, e).filter(|&v| e.is_enabled(v));
    st.spurious_local += v.is_none() as u32;
    v
}

/// IP3: the vector to call.
pub fn local1<H: Hw>(h: &mut H, int3: &Int3, e: &Enables, st: &mut Stats) -> Option<u8> {
    let v = int3.local1_vector(h, e).filter(|&v| e.is_enabled(v));
    st.spurious_local += v.is_none() as u32;
    v
}

/// IP4 and IP5: acknowledges whichever 8254 interrupts are latched and counts them.
pub fn timers<H: Hw>(h: &mut H, int3: &Int3, st: &mut Stats) {
    let pending = int3.timers_pending(h);
    if pending != 0 {
        int3.clear_timers(h, pending);
        st.spurious_timer += pending.count_ones();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::ioc::Board;
    use ip22hw::map::INT3;
    use ip22hw::rec::{Op, Recorder};

    const L0_STAT: u32 = INT3;
    const L1_STAT: u32 = INT3 + 8;
    const MAP_STAT: u32 = INT3 + 0x10;

    fn indy() -> Int3 {
        Int3::new(Board::Indy)
    }

    #[test]
    fn an_enabled_local_0_source_is_served_and_not_counted() {
        let mut r = Recorder::new();
        let (mut st, e) = (Stats::new(), Enables { local0: 0b0000_1010, ..Default::default() });
        r.set(8, L0_STAT, 0b0000_1010);
        assert_eq!(local0(&mut r, &indy(), &e, &mut st), Some(0x23));
        assert_eq!(st.spurious_local, 0);
        assert!(r.ops.iter().all(|o| !matches!(o, Op::Read32(..))), "INT3 is read by byte");
    }

    #[test]
    fn an_empty_local_0_dispatch_is_counted_and_nothing_is_called() {
        let mut r = Recorder::new();
        let mut st = Stats::new();
        assert_eq!(local0(&mut r, &indy(), &Enables::default(), &mut st), None);
        assert_eq!(st.spurious_local, 1);
    }

    #[test]
    fn a_mappable_summary_with_no_enabled_source_behind_it_is_counted() {
        let mut r = Recorder::new();
        let (mut st, e) = (Stats::new(), Enables { local0: 0x80, map0: 0x10, ..Default::default() });
        r.set(8, L0_STAT, 0x80);
        r.set(8, MAP_STAT, 0x10);
        assert_eq!(local0(&mut r, &indy(), &e, &mut st), Some(0x34));
        r.set(8, MAP_STAT, 0x20);
        assert_eq!(local0(&mut r, &indy(), &e, &mut st), None);
        assert_eq!(st.spurious_local, 1);
    }

    #[test]
    fn local_1_serves_its_highest_enabled_bit_and_counts_a_masked_one() {
        let mut r = Recorder::new();
        let (mut st, e) = (Stats::new(), Enables { local1: 0b0010_0010, ..Default::default() });
        r.set(8, L1_STAT, 0b0010_0010);
        assert_eq!(local1(&mut r, &indy(), &e, &mut st), Some(0x2d));
        r.set(8, L1_STAT, 0b0100_0000);
        assert_eq!(local1(&mut r, &indy(), &e, &mut st), None);
        assert_eq!(st.spurious_local, 1);
    }

    #[test]
    fn a_spurious_8254_interrupt_is_acknowledged_by_byte_and_counted() {
        let mut r = Recorder::new();
        let mut st = Stats::new();
        r.set(8, MAP_STAT, 0b0001_0001);
        timers(&mut r, &indy(), &mut st);
        assert_eq!(st.spurious_timer, 1);
        assert!(r.writes8().contains(&(INT3 + 0x20, 1)), "only the latched timer is cleared");
        r.set(8, MAP_STAT, 0b11);
        timers(&mut r, &indy(), &mut st);
        assert_eq!(st.spurious_timer, 3);
        // nothing latched: nothing written
        let n = r.writes8().len();
        r.set(8, MAP_STAT, 0);
        timers(&mut r, &indy(), &mut st);
        assert_eq!((st.spurious_timer, r.writes8().len()), (3, n));
    }
}
