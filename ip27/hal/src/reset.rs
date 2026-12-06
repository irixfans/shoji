//! Restart and halt (design 4.10). The Hub reset is what the PROM and Linux do; the machine
//! comes back big-endian and the PROM runs again.
use crate::cache::{self, Geometry};
use arcfw::restart::{block_address, BOOT_STATUS, MAX_CPUS, SIGNATURE, SPB_KSEG0, START};
use mmio::Backend;

/// Takes START off every restart block the stage chained. The blocks stay in RAM across the reset, and a parked processor
/// that wakes before the boot processor rebuilds them jumps to the old kernel's entry.
fn withdraw_starts<B: Backend>(b: &mut B) {
    let mut at = b.ram_load32(SPB_KSEG0 + 12);
    for _ in 0..MAX_CPUS {
        if !block_address(at) || b.ram_load32(at) != SIGNATURE {
            return;
        }
        // ProcessorId and BootStatus are one doubleword
        let (id, status) = (b.ram_load32(at + 24), b.ram_load32(at + 4 * BOOT_STATUS as u32));
        if status & START != 0 {
            b.ram_store64(at + 24, u64::from(id) | u64::from(status & !START) << 32);
        }
        at = b.ram_load32(at + 12);
    }
}

/// Flushes the caches and resets the whole Hub. The caller spins afterwards.
pub fn whole_hub_reset<B: Backend>(b: &mut B, g: &Geometry) {
    withdraw_starts(b);
    cache::sweep_dcache(b, g);
    hub::set_hub64(b, hub::HUB_NI_PORT_RESET, hub::PORT_RESET_WHOLE_HUB);
    b.sync();
}

pub const SAFE_TO_TURN_OFF: &[u8] = b"\nIt is now safe to turn off your computer.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use arcfw::restart::{READY, SIGNATURE, SPB_KSEG0, START};
    use mmio::rec::{Op, Recorder};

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

    const BLOCKS: u32 = 0xa000_2000;

    /// The stage's SPB and restart blocks as the last boot left them: processor 1's block released (START and READY set).
    fn chained(r: &mut Recorder) {
        r.ram.insert(SPB_KSEG0 + 12, BLOCKS);
        for i in 0..3u32 {
            let at = BLOCKS + 64 * i;
            r.ram.insert(at, SIGNATURE);
            r.ram.insert(at + 12, if i < 2 { at + 64 } else { 0 });
            r.ram.insert(at + 24, i);
            r.ram.insert(at + 28, if i == 0 { 0x3 } else { START | READY | 0x2 });
        }
    }

    #[test]
    fn a_restart_takes_start_off_every_parked_block_before_the_reset() {
        let mut r = Recorder::new();
        chained(&mut r);
        whole_hub_reset(&mut r, &Geometry::r10000(0));
        let status = |i: u32| r.ram[&(BLOCKS + 64 * i + 28)];
        assert_eq!((status(0), status(1), status(2)), (0x3, READY | 0x2, READY | 0x2), "only START goes");
        assert_eq!((r.ram[&(BLOCKS + 64 + 24)], r.ram[&(BLOCKS + 128 + 24)]), (1, 2), "the processor ids stay");
        let last_clear = r.ops.iter().rposition(|o| matches!(o, Op::RamStore64 { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_clear < reset);
    }

    #[test]
    fn a_restart_with_no_blocks_chained_touches_no_memory() {
        let mut r = Recorder::new();
        whole_hub_reset(&mut r, &Geometry::r10000(0));
        assert!(r.ops.iter().all(|o| !matches!(o, Op::RamStore64 { .. })));
    }
}
