//! Restart and halt (design 4.10). The Hub reset is what the PROM and Linux do; the machine
//! comes back big-endian and the PROM runs again.
use crate::cache::{self, Geometry};
use ip27hw::map;
use ip27hw::{rule, Backend};

/// Flushes the caches and resets the whole Hub. The caller spins afterwards.
pub fn whole_hub_reset<B: Backend>(b: &mut B, g: &Geometry) {
    cache::sweep_dcache(b, g);
    rule::set_hub64(b, map::HUB_NI_PORT_RESET, map::PORT_RESET_WHOLE_HUB);
    b.sync();
}

pub const SAFE_TO_TURN_OFF: &[u8] = b"\nIt is now safe to turn off your computer.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use ip27hw::rec::{Op, Recorder};

    #[test]
    fn restart_writes_back_the_caches_then_resets_the_hub() {
        let mut r = Recorder::new();
        whole_hub_reset(&mut r, &Geometry::r10000(0));
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_cache < reset);
        assert_eq!(r.io_writes(), [(0x0160_0008, 8, 0x81u64.swap_bytes())]);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }
}
