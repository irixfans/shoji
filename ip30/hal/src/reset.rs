//! Restart and halt (design 6). A cold reset through HEART's MODE register is what Linux does
//! (software expectation); the model does not implement the bit, so a restart on QEMU stops.
use crate::cache::{self, Geometry};
use mmio::Backend;

/// Flushes the caches and asks HEART for a cold reset. The caller spins afterwards.
pub fn cold_reset<B: Backend>(b: &mut B, g: &Geometry) {
    cache::sweep_dcache(b, g);
    let mode = heart::heart64(b, heart::PI + heart::pi::MODE);
    heart::set_heart64(b, heart::PI + heart::pi::MODE, mode | heart::MODE_COLD_RESET);
    b.sync();
}

pub const SAFE_TO_TURN_OFF: &[u8] = b"\nIt is now safe to turn off your computer.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::{Op, Recorder};

    #[test]
    fn restart_writes_back_the_caches_then_sets_the_cold_reset_bit() {
        let mut r = Recorder::new();
        r.regs.insert(0x0ff0_0000, 0x0920_0000_0000_0000u64.swap_bytes());
        cold_reset(&mut r, &Geometry::r10000(0));
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_cache < reset);
        assert_eq!(r.io_writes(), [(0x0ff0_0000, 8, (0x0920_0000_0000_0000u64 | 1 << 23).swap_bytes())]);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }
}
