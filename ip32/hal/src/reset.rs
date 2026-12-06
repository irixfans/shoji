//! Restart (design 3.10). NT never calls the firmware after the kernel starts, so a restart
//! is a CRIME cold reset: the firmware restarts at the flash vector.
use crate::cache::{sweep_dcache, Geometry};
use crate::Backend;
use crime::CONTROL_COLD_RESET;

/// Flushes the data cache and stores a lone 0x800 doubleword to CRIME's control register, as Linux
/// and NetBSD do. The chip model refuses bit 11 with any other bit, so the register is not read first.
/// The caller spins afterwards.
pub fn cold_reset<B: Backend>(b: &mut B, g: &Geometry) {
    sweep_dcache(b, g);
    crime::set_control(b, CONTROL_COLD_RESET);
    b.sync();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use crime::rule::wire64;

    #[test]
    fn reset_flushes_the_cache_then_stores_a_lone_bit_11_doubleword_without_reading_control() {
        let mut r = Recorder::new();
        set64(&mut r, crime::CONTROL, 0x120 | 0x200);
        cold_reset(&mut r, &Geometry::R5000);
        // QEMU refuses bit 11 with any other bit, so the store must not carry the register's own bits
        assert_eq!(writes(&r, 8), [(crime::CONTROL, wire64(0x800))]);
        assert!(r.ops.iter().all(|o| !matches!(o, Op::IoWrite { bytes, .. } if *bytes != 8)));
        assert!(!r.ops.iter().any(|o| matches!(o, Op::IoRead { pa, .. } if *pa == crime::CONTROL)));
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap();
        let store = r.ops.iter().position(|o| matches!(o, Op::IoWrite { bytes: 8, .. })).unwrap();
        assert!(last_cache < store);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }
}
