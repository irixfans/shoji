//! What an IMPACT board needs from the machine around it on an Indigo2: the slot's reset line and the memory controller's
//! 64-bit bit for the slot (gr4 `indigo2-host-startup.md`). The board's own start is `mgras::gio`'s.
use cmd_core::Stall;
use ioc2::ioc::{port_config, INT2_PORT_CONFIG};
use ip22hw::hw::Hw;
use mmio::Io;

/// MC `gio64_arb` and its bit for a 64-bit graphics slot.
const GIO64_ARB: u32 = 0x80;
const GRX_SIZE_64: u32 = 1 << 1;
const RESET_US: u32 = 10;

pub struct ImpactBus<H: Hw> {
    hw: H,
    count_hz: u32,
}

impl<H: Hw> ImpactBus<H> {
    pub fn new(hw: H, count_hz: u32) -> Self {
        ImpactBus { hw, count_hz }
    }
}

impl<H: Hw> Io for ImpactBus<H> {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.hw.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.hw.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.hw.sync()
    }
}

impl<H: Hw> Stall for ImpactBus<H> {
    fn stall_us(&mut self, us: u32) {
        let ticks = (u64::from(self.count_hz) * u64::from(us) / 1_000_000) as u32;
        let t0 = self.hw.count();
        while self.hw.count().wrapping_sub(t0) < ticks {}
    }
}

impl<H: Hw> mgras::gio::Bus for ImpactBus<H> {
    fn board_reset(&mut self) {
        let v = self.hw.read8(INT2_PORT_CONFIG);
        self.hw.write8(INT2_PORT_CONFIG, v & !port_config::SG_RESET_N);
        self.hw.sync();
        self.stall_us(RESET_US);
        let v = self.hw.read8(INT2_PORT_CONFIG);
        self.hw.write8(INT2_PORT_CONFIG, v | port_config::SG_RESET_N);
        let v = mc::read(&mut self.hw, GIO64_ARB);
        mc::write(&mut self.hw, GIO64_ARB, v | GRX_SIZE_64);
        self.hw.sync();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::map::MC;
    use ip22hw::rec::Recorder;
    use mgras::gio::Bus;

    #[test]
    fn the_reset_pulses_the_graphics_slot_and_marks_it_64_bit() {
        let mut r = Recorder::new();
        r.count_step = 1000;
        r.set(8, INT2_PORT_CONFIG, 0x1f);
        r.set(32, MC + GIO64_ARB, 0x401);
        let mut b = ImpactBus::new(r, 100_000_000);
        b.board_reset();
        assert_eq!(b.hw.writes8(), [(INT2_PORT_CONFIG, 0x1d), (INT2_PORT_CONFIG, 0x1f)]);
        assert_eq!(b.hw.writes32(), [(MC + GIO64_ARB, 0x403)]);
    }
}
