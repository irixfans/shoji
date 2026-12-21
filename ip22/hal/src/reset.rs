//! Restart, return to the PROM and power-off (design 4.8).
use crate::cache::{sweep_dcache, Geometry};
use ip22hw::hw::Hw;
use ioc2::ioc;

/// Serial channel B's note that the machine is restarting, ended by the routine the kernel asked for, so a
/// console log shows where one boot ends.
pub const RESTARTING: &[u8] = b"\r\nWindy HAL: restarting, routine ";
pub const SAFE_TO_TURN_OFF: &[u8] = b"\r\nIt is now safe to turn off your computer.\r\n";

/// IRIX leaves through the ARCS vectors: Reboot for a restart and Restart for a halt. Only the little-endian firmware's own entry is
/// called, never SGI's big-endian one; `call` enters it, and returns if the entry does.
fn through_arcs<H: Hw>(h: &mut H, slot: u32, call: impl FnOnce(u32)) -> bool {
    let entry = arcfw::restart::firmware_entry(|a| h.ram_load32(a), slot);
    entry.map(call).is_some()
}

/// Halt, as IRIX does it: the ARCS Restart entry. False when there is no entry of ours to call.
pub fn halt_through_arcs<H: Hw>(h: &mut H, g: &Geometry, call: impl FnOnce(u32)) -> bool {
    sweep_dcache(h, g);
    through_arcs(h, arcfw::restart::FW_RESTART, call)
}

/// WR_ST restarts the CPU only, re-reads the CPU-config EEPROM and keeps refresh running. The
/// PROM patch's hook then re-enters the layer through the hand-off block. IRIX restarts through ARCS Reboot,
/// which is tried first; the caller spins afterwards.
pub fn restart<H: Hw>(h: &mut H, g: &Geometry, routine: u32, call: impl FnOnce(u32)) {
    for &c in RESTARTING.iter().chain(&[b'0' + (routine % 10) as u8, b'\r', b'\n']) {
        ioc::scc_put(h, c);
    }
    sweep_dcache(h, g);
    through_arcs(h, if routine == 3 { arcfw::restart::FW_REBOOT } else { arcfw::restart::FW_RESTART }, call);
    mc::set_cpuctrl0_bits(h, mc::cpuctrl0::WR_ST);
    h.sync();
}

/// SIN has the same effect as cycling power: the stock PROM sizes memory and boots normally.
pub fn return_to_prom<H: Hw>(h: &mut H, g: &Geometry) {
    sweep_dcache(h, g);
    mc::set_cpuctrl0_bits(h, mc::cpuctrl0::SIN);
    h.sync();
}

fn announce<H: mmio::Io>(h: &mut H) {
    for &c in SAFE_TO_TURN_OFF {
        ioc::scc_put(h, c);
    }
    ioc::scc_flush(h);
}

/// Prints the message on serial channel B and turns the supply off.
pub fn halt<H: mmio::Io>(h: &mut H) {
    announce(h);
    ioc::power_off(h);
}

/// IRIX's `cpu_powerdown`: the clock's alarms are masked, then the panel store repeats until the supply goes, clearing an alarm
/// that fires on the way. This is the first pass; the caller repeats `power_off_pass`.
pub fn power_off<H: Hw>(h: &mut H, scale: u32) {
    announce(h);
    ds1386::power_off_setup(h);
    power_off_pass(h, scale);
}

pub fn power_off_pass<H: Hw>(h: &mut H, scale: u32) {
    ioc::power_off(h);
    crate::clock::stall(h, scale, 10);
    ds1386::power_off_poll(h);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::map::{IOC, MC};
    use ip22hw::rec::{Op, Recorder};

    const G: Geometry = Geometry { d_size: 16384, d_line: 32, d_ways: 1, i_size: 16384, i_line: 32, i_ways: 1, s_size: 0, s_line: 0, pte_cache: 0x18 };

    #[test]
    fn restart_flushes_the_cache_then_sets_wr_st_and_keeps_the_other_bits() {
        let mut r = Recorder::new();
        r.set(32, MC, mc::cpuctrl0::INT_EN | 0xa0);
        r.set(8, IOC + 0x30, 4);
        restart(&mut r, &G, 3, |_| {});
        assert_eq!(r.writes32(), [(MC, mc::cpuctrl0::INT_EN | 0xa0 | mc::cpuctrl0::WR_ST)]);
        let text: std::vec::Vec<u8> = r.writes8().iter().filter(|&&(a, _)| a == IOC + 0x34).map(|&(_, v)| v).collect();
        assert_eq!(text, b"\r\nWindy HAL: restarting, routine 3\r\n");
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache(..))).unwrap();
        let store = r.ops.iter().position(|o| matches!(o, Op::Write32(..))).unwrap();
        assert!(last_cache < store);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }

    /// An SPB and firmware vector of the little-endian layer, with `reboot` and `restart` entries.
    fn layer(r: &mut Recorder) {
        r.set(8, IOC + 0x30, 4);
        r.set(32, 0x8000_1000, arcfw::restart::SPB_SIGNATURE);
        r.set(32, 0x8000_101c, 0x8c);
        r.set(32, 0x8000_1020, 0xa000_1800);
        r.set(32, 0xa000_1814, 0x8002_0100);
        r.set(32, 0xa000_1818, 0x8002_0200);
    }

    #[test]
    fn a_restart_calls_arcs_reboot_before_it_falls_back_to_the_reset() {
        let mut r = Recorder::new();
        layer(&mut r);
        let mut called = None;
        restart(&mut r, &G, 3, |e| called = Some(e));
        assert_eq!(called, Some(0x8002_0200));
    }

    #[test]
    fn a_halt_calls_arcs_restart_and_sweeps_the_cache_first() {
        let mut r = Recorder::new();
        layer(&mut r);
        let mut called = None;
        assert!(halt_through_arcs(&mut r, &G, |e| called = Some(e)));
        assert_eq!(called, Some(0x8002_0100));
        assert!(r.ops.iter().any(|o| matches!(o, Op::Cache(..))));
    }

    #[test]
    fn without_our_vector_nothing_is_called() {
        let mut r = Recorder::new();
        r.set(8, IOC + 0x30, 4);
        // SGI's big-endian SPB reads as this word to a little-endian processor
        r.set(32, 0x8000_1000, 0x4152_4353);
        let mut called = None;
        assert!(!halt_through_arcs(&mut r, &G, |e| called = Some(e)));
        restart(&mut r, &G, 3, |e| called = Some(e));
        assert_eq!(called, None);
        assert_eq!(r.writes32(), [(MC, mc::cpuctrl0::WR_ST)], "the hardware reset still runs");
    }

    #[test]
    fn powering_off_masks_the_clock_alarms_and_clears_the_panel_bit() {
        let mut r = Recorder::new();
        r.set(8, IOC + 0x30, 5);
        r.set(32, ds1386::RTC + 0x2c, 0x01);
        r.count_step = 1000;
        power_off(&mut r, 75);
        let w = r.writes32();
        assert_eq!(w[..3], [(ds1386::RTC + 0x2c, 0x09), (ds1386::RTC + 0x30, 0), (ds1386::RTC + 0x34, 0)]);
        assert_eq!(r.writes8().last(), Some(&(IOC + 0x50, 0)));
        assert_eq!(w.last(), Some(&(ds1386::RTC + 0x2c, 0x05)), "a pending alarm is masked after the panel store");
    }

    #[test]
    fn returning_to_the_prom_sets_sin_not_wr_st() {
        let mut r = Recorder::new();
        return_to_prom(&mut r, &G);
        assert_eq!(r.writes32(), [(MC, mc::cpuctrl0::SIN)]);
    }

    #[test]
    fn halt_prints_the_message_on_channel_b_and_clears_the_power_bit() {
        let mut r = Recorder::new();
        r.set(8, IOC + 0x30, 5);
        halt(&mut r);
        let w = r.writes8();
        let text: std::vec::Vec<u8> = w.iter().filter(|&&(a, _)| a == IOC + 0x34).map(|&(_, v)| v).collect();
        assert_eq!(text, SAFE_TO_TURN_OFF);
        assert_eq!(w.last(), Some(&(IOC + 0x50, 0)));
    }

    /// An SCC channel B that holds four characters and sends one per status read, like a paced transmitter.
    #[derive(Default)]
    struct SlowScc {
        queued: u32,
        ptr: u8,
        queued_at_power_off: Option<u32>,
    }

    impl mmio::Io for SlowScc {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            assert_eq!(pa, ioc::SCC_B_CMD as u64);
            let v = if self.ptr == 1 { (self.queued == 0) as u8 } else { ((self.queued < 4) as u8) << 2 };
            self.ptr = 0;
            self.queued = self.queued.saturating_sub(1);
            v as u64
        }

        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            match pa as u32 {
                ioc::SCC_B_CMD => self.ptr = v as u8,
                ioc::SCC_B_DATA => self.queued += 1,
                ioc::PANEL => self.queued_at_power_off = Some(self.queued),
                _ => panic!("unexpected write to {pa:#x}"),
            }
        }

        fn sync(&mut self) {}
    }

    #[test]
    fn halt_waits_until_every_character_is_sent_before_clearing_the_power_bit() {
        let mut s = SlowScc::default();
        halt(&mut s);
        assert_eq!(s.queued_at_power_off, Some(0));
    }
}
