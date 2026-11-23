//! Restart (design 3.10). NT never calls the firmware after the kernel starts, so a restart
//! is a CRIME cold reset: the firmware restarts at the flash vector.
use crate::cache::{sweep_dcache, Geometry};
use o2hw::map::{CRIME_CONTROL, CRIME_CONTROL_COLD_RESET};
use o2hw::{rule, Backend};

/// Flushes the data cache and sets the cold-reset bit, keeping the watchdog and other
/// control bits. The caller spins afterwards.
pub fn cold_reset<B: Backend>(b: &mut B, g: &Geometry) {
    sweep_dcache(b, g);
    let c = rule::read64(b, CRIME_CONTROL);
    rule::write64(b, CRIME_CONTROL, c | CRIME_CONTROL_COLD_RESET);
    b.sync();
}

#[cfg(test)]
mod tests {
    use super::*;
    use o2hw::rec::{Op, Recorder};

    #[test]
    fn reset_flushes_the_cache_then_sets_bit_11_and_keeps_the_rest() {
        let mut r = Recorder::new();
        r.set_reg64(CRIME_CONTROL, 0x200 | 0xa0);
        cold_reset(&mut r, &Geometry::R5000);
        assert_eq!(r.stores64(), [(CRIME_CONTROL, rule::wire64(0x200u64 | 0xa0 | 0x800))]);
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache(..))).unwrap();
        let store = r.ops.iter().position(|o| matches!(o, Op::Store64(..))).unwrap();
        assert!(last_cache < store);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }
}
