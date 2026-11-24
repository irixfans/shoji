//! Chip register blocks reached through a [`Hw`], for the HAL: the chip crates see only a
//! [`mmio::Block`].
use crate::hw::Hw;
use crate::map::HPC3;
use mmio::Block;
use newport::rex3::INDY_BASE;

/// The HPC3 block, for code written against [`Block`]. `count_hz` is the Count rate, which
/// `stall_us` spins on.
pub struct Hpc3Window<'a, H: Hw> {
    pub hw: &'a mut H,
    pub count_hz: u32,
}

impl<H: Hw> Block for Hpc3Window<'_, H> {
    fn read8(&mut self, off: u32) -> u8 {
        self.hw.read8(HPC3 + off)
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.hw.write8(HPC3 + off, v)
    }
    fn read32(&mut self, off: u32) -> u32 {
        self.hw.read32(HPC3 + off)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.hw.write32(HPC3 + off, v)
    }
    fn sync(&mut self) {
        self.hw.sync()
    }
    fn stall_us(&mut self, us: u32) {
        let ticks = (self.count_hz as u64 * us as u64 / 1_000_000) as u32;
        let t0 = self.hw.count();
        while self.hw.count().wrapping_sub(t0) < ticks {}
    }
}

/// REX3 reached by physical address through a [`Hw`], for the HAL.
pub struct Rex3Window<H: Hw>(pub H);

impl<H: Hw> Block for Rex3Window<H> {
    fn read8(&mut self, off: u32) -> u8 {
        self.0.read8(INDY_BASE + off)
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.0.write8(INDY_BASE + off, v)
    }
    fn read32(&mut self, off: u32) -> u32 {
        self.0.read32(INDY_BASE + off)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.0.write32(INDY_BASE + off, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
    fn stall_us(&mut self, _us: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::Recorder;
    use hpc3::{set_descriptor_endian_little, Layout, Regs, GIO_MISC, GIO_MISC_DESC_LITTLE};

    #[test]
    fn gio_misc_is_set_through_the_hpc3_window_without_disturbing_other_bits() {
        let mut r = Recorder::new();
        r.set(32, HPC3 + GIO_MISC, 1);
        let w = Hpc3Window { hw: &mut r, count_hz: 100_000_000 };
        let mut regs = Regs::new(w, Layout::SCSI0);
        set_descriptor_endian_little(&mut regs);
        drop(regs);
        assert_eq!(r.writes32(), [(HPC3 + GIO_MISC, 1 | GIO_MISC_DESC_LITTLE)]);
    }
}
