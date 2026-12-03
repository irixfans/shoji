//! Restart and halt (design 4.7). The Bedrock's local reset is what OpenBSD and the PROM do; the machine
//! comes back big-endian and the PROM runs again.
use crate::cache::{self, Geometry};
use mmio::Backend;

/// Invalidates the SPB, flushes the caches and resets the node (NI port reset bit 2). The caller spins afterwards.
/// The old restart blocks still say started: a processor the reset parks early would jump to the dead kernel's entry.
pub fn local_reset<B: Backend>(b: &mut B, g: &Geometry) {
    b.ram_store64(arcfw::restart::SPB_KSEG0, 0);
    cache::sweep_dcache(b, g);
    bedrock::set_bedrock64(b, bedrock::NI_PORT_RESET, bedrock::PORT_RESET_LOCAL);
    b.sync();
}

pub const SAFE_TO_TURN_OFF: &[u8] = b"\nIt is now safe to turn off your computer.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::{Op, Recorder};

    #[test]
    fn restart_writes_back_the_caches_then_resets_the_node() {
        let mut r = Recorder::new();
        local_reset(&mut r, &Geometry::r10000(0));
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_cache < reset);
        assert_eq!(r.io_writes(), [(0x0168_0008, 8, 4u64.swap_bytes())]);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }

    #[test]
    fn restart_invalidates_the_spb_before_the_write_back() {
        let mut r = Recorder::new();
        local_reset(&mut r, &Geometry::r10000(0));
        let spb = r.ops.iter().position(|o| *o == Op::RamStore64 { addr: arcfw::restart::SPB_KSEG0, v: 0 });
        let first_cache = r.ops.iter().position(|o| matches!(o, Op::Cache { .. }));
        assert!(spb.is_some() && spb < first_cache);
    }
}
