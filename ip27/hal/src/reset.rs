//! Restart and halt (design 4.10). The Hub reset is what the PROM and Linux do; the machine
//! comes back big-endian and the PROM runs again.
use crate::cache::{self, Geometry};
use crate::cpus::cached;
use arcfw::restart::{block_address, BOOT_STATUS, MAX_CPUS, SIGNATURE, SPB_KSEG0, START};
use mmio::Backend;

/// Takes START off every restart block the stage chained. The blocks stay in RAM across the reset, and a parked processor
/// that wakes before the boot processor rebuilds them jumps to the old kernel's entry.
fn withdraw_starts<B: Backend>(b: &mut B) {
    let mut at = cached(b.ram_load32(SPB_KSEG0 + 12));
    for _ in 0..MAX_CPUS {
        if !block_address(at) || b.ram_load32(at) != SIGNATURE {
            return;
        }
        // ProcessorId and BootStatus are one doubleword
        let (id, status) = (b.ram_load32(at + 24), b.ram_load32(at + 4 * BOOT_STATUS as u32));
        if status & START != 0 {
            b.ram_store64(at + 24, u64::from(id) | u64::from(status & !START) << 32);
        }
        at = cached(b.ram_load32(at + 12));
    }
}

/// Which request the PROM is left: Restart for a restart or halt (the base I/O PROM stops at its menu), Reboot for a reboot
/// (it boots at once). IRIX's `he_arcs_restart` and `he_arcs_reboot`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Restart,
    Reboot,
}

/// IRIX's restart routine: the request word, skipping diagnostics, in every node's `PI_ERR_STACK_ADDR_A`, a second for the console
/// to drain, then the whole-Hub reset. No ARCS vector is called. The caller spins afterwards.
pub fn restart<B: Backend>(b: &mut B, g: &Geometry, nodes: &[u8], kind: Kind) {
    withdraw_starts(b);
    cache::sweep_dcache(b, g);
    let word = match kind {
        Kind::Restart => hub::RESTART_WORD_RESTART,
        Kind::Reboot => hub::RESTART_WORD_REBOOT,
    } | hub::RESTART_WORD_SKIP_DIAGS;
    for &nasid in nodes {
        hub::set_hub64(b, hub::restart_word(nasid), word);
    }
    b.sync();
    let from = crate::clock::rt_count(b);
    while crate::clock::rt_count(b).wrapping_sub(from) < hub::pi::RT_HZ {}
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
        let mut r = hub::recorder_with_clock(100_000_000);
        restart(&mut r, &Geometry::r10000(0), &[0], Kind::Restart);
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_cache < reset);
        assert_eq!(r.io_writes(), [(0x0180_0418, 8, 0x0ead_0130u64.swap_bytes()), (0x0160_0008, 8, 0x81u64.swap_bytes())]);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }

    /// IRIX's restart: the request word in every node's PI_ERR_STACK_ADDR_A, a second's wait, then the Hub reset.
    #[test]
    fn restart_leaves_the_word_on_every_node_and_waits_a_second_before_the_reset() {
        let mut r = hub::recorder_with_clock(100_000_000);
        restart(&mut r, &Geometry::r10000(0), &[0, 1], Kind::Reboot);
        let w = r.io_writes();
        assert_eq!(w[..2], [(0x0180_0418, 8, 0x0ead_0140u64.swap_bytes()), ((1 << 32) | 0x0180_0418, 8, 0x0ead_0140u64.swap_bytes())]);
        assert_eq!(w[2], (0x0160_0008, 8, 0x81u64.swap_bytes()));
        let last_word = r.ops.iter().rposition(|o| matches!(o, Op::IoWrite { pa, .. } if *pa == (1 << 32) | 0x0180_0418)).unwrap();
        let reads = r.ops[last_word..].iter().filter(|o| matches!(o, Op::IoRead { pa: 0x0103_0100, .. })).count();
        assert!(reads > 1, "the real-time counter is read while the console drains");
    }

    const BLOCKS: u32 = 0xa000_2000;

    /// Where a processor in `slice` lands: slice B's KSEG1 has bit 16 flipped below 128 KiB, KSEG0 does not.
    fn physical(va: u32, slice: u32) -> u32 {
        let flip = if (0xa000_0000..0xa002_0000).contains(&va) { slice << 16 } else { 0 };
        (va & 0x1fff_ffff) ^ flip
    }

    /// The stage's SPB and restart blocks as the last boot left them: processor 1's block released (START and READY set).
    /// The blocks sit where the cached alias finds them; the links are the stage's KSEG1 pointers.
    fn chained(r: &mut Recorder) {
        r.ram.insert(SPB_KSEG0 + 12, BLOCKS);
        for i in 0..3u32 {
            let link = BLOCKS + 64 * i;
            let at = cached(link);
            r.ram.insert(at, SIGNATURE);
            r.ram.insert(at + 12, if i < 2 { link + 64 } else { 0 });
            r.ram.insert(at + 24, i);
            r.ram.insert(at + 28, if i == 0 { 0x3 } else { START | READY | 0x2 });
        }
    }

    #[test]
    fn a_restart_takes_start_off_every_parked_block_before_the_reset() {
        let mut r = hub::recorder_with_clock(100_000_000);
        chained(&mut r);
        restart(&mut r, &Geometry::r10000(0), &[0], Kind::Restart);
        let status = |i: u32| r.ram[&(cached(BLOCKS) + 64 * i + 28)];
        assert_eq!((status(0), status(1), status(2)), (0x3, READY | 0x2, READY | 0x2), "only START goes");
        assert_eq!((r.ram[&(cached(BLOCKS) + 64 + 24)], r.ram[&(cached(BLOCKS) + 128 + 24)]), (1, 2), "the processor ids stay");
        let last_clear = r.ops.iter().rposition(|o| matches!(o, Op::RamStore64 { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_clear < reset);
    }

    #[test]
    fn slice_b_restarting_reaches_the_blocks_slice_a_wrote() {
        assert_ne!(physical(BLOCKS, 1), physical(BLOCKS, 0));
        let mut r = hub::recorder_with_clock(100_000_000);
        chained(&mut r);
        restart(&mut r, &Geometry::r10000(0), &[0], Kind::Restart);
        let stored: std::vec::Vec<u32> = r.ops.iter().filter_map(|o| match o { Op::RamStore64 { addr, .. } => Some(physical(*addr, 1)), _ => None }).collect();
        assert_eq!(stored, [physical(BLOCKS + 64 + 24, 0), physical(BLOCKS + 128 + 24, 0)]);
    }

    #[test]
    fn a_restart_with_no_blocks_chained_touches_no_memory() {
        let mut r = hub::recorder_with_clock(100_000_000);
        restart(&mut r, &Geometry::r10000(0), &[0], Kind::Restart);
        assert!(r.ops.iter().all(|o| !matches!(o, Op::RamStore64 { .. })));
    }
}
