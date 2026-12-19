//! Restart, return to the PROM and power-off (design 4.8).
use crate::cache::{sweep_dcache, Geometry};
use ip22hw::hw::Hw;
use ioc2::ioc;

/// Serial channel B's note that the machine is restarting, ended by the routine the kernel asked for, so a
/// console log shows where one boot ends.
pub const RESTARTING: &[u8] = b"\r\nWindy HAL: restarting, routine ";
pub const SAFE_TO_TURN_OFF: &[u8] = b"\r\nIt is now safe to turn off your computer.\r\n";

/// WR_ST restarts the CPU only, re-reads the CPU-config EEPROM and keeps refresh running. The
/// PROM patch's hook then re-enters the layer through the hand-off block. The caller spins afterwards.
pub fn restart<H: Hw>(h: &mut H, g: &Geometry, routine: u32) {
    for &c in RESTARTING.iter().chain(&[b'0' + (routine % 10) as u8, b'\r', b'\n']) {
        ioc::scc_put(h, c);
    }
    sweep_dcache(h, g);
    mc::set_cpuctrl0_bits(h, mc::cpuctrl0::WR_ST);
    h.sync();
}

/// SIN has the same effect as cycling power: the stock PROM sizes memory and boots normally.
pub fn return_to_prom<H: Hw>(h: &mut H, g: &Geometry) {
    sweep_dcache(h, g);
    mc::set_cpuctrl0_bits(h, mc::cpuctrl0::SIN);
    h.sync();
}

/// Prints the message on serial channel B and turns the supply off.
pub fn halt<H: mmio::Io>(h: &mut H) {
    for &c in SAFE_TO_TURN_OFF {
        ioc::scc_put(h, c);
    }
    ioc::scc_flush(h);
    ioc::power_off(h);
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
        restart(&mut r, &G, 3);
        assert_eq!(r.writes32(), [(MC, mc::cpuctrl0::INT_EN | 0xa0 | mc::cpuctrl0::WR_ST)]);
        let text: std::vec::Vec<u8> = r.writes8().iter().filter(|&&(a, _)| a == IOC + 0x34).map(|&(_, v)| v).collect();
        assert_eq!(text, b"\r\nWindy HAL: restarting, routine 3\r\n");
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache(..))).unwrap();
        let store = r.ops.iter().position(|o| matches!(o, Op::Write32(..))).unwrap();
        assert!(last_cache < store);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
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
