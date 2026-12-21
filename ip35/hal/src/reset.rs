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

/// Which request the PROM is left: Restart for a restart or halt, Reboot for a reboot (IRIX's `he_arcs_restart` and `he_arcs_reboot`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Restart,
    Reboot,
}

/// IRIX's restart routine: the request word, skipping diagnostics, in every node's local block, a second for the console to
/// drain, then reset enable and a warm local reset. No ARCS vector is called. The caller spins afterwards.
pub fn restart<B: Backend>(b: &mut B, g: &Geometry, nodes: &[u8], kind: Kind) {
    b.ram_store64(arcfw::restart::SPB_KSEG0, 0);
    cache::sweep_dcache(b, g);
    let word = match kind {
        Kind::Restart => bedrock::RESTART_WORD_RESTART,
        Kind::Reboot => bedrock::RESTART_WORD_REBOOT,
    } | bedrock::RESTART_WORD_SKIP_DIAGS;
    for &nasid in nodes {
        bedrock::set_bedrock64(b, bedrock::restart_word(nasid), word);
    }
    b.sync();
    let from = bedrock::bedrock64(b, bedrock::PI + bedrock::pi::RT_COUNT) & bedrock::rate::RT_MASK;
    while (bedrock::bedrock64(b, bedrock::PI + bedrock::pi::RT_COUNT) & bedrock::rate::RT_MASK).wrapping_sub(from) < bedrock::pi::RT_HZ {}
    bedrock::set_bedrock64(b, bedrock::NI_RESET_ENABLE, bedrock::RESET_ENABLE);
    bedrock::set_bedrock64(b, bedrock::NI_PORT_RESET, bedrock::PORT_RESET_WARM_LOCAL);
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

    /// IRIX's restart: the word for the PROM in the node's local block, a second's wait, then reset enable 1 and port reset 6.
    #[test]
    fn restart_leaves_the_word_waits_a_second_then_enables_and_warm_resets_the_node() {
        let mut r = bedrock::recorder_with_clock(100_000_000);
        restart(&mut r, &Geometry::r10000(0), &[0, 1], Kind::Restart);
        let w = r.io_writes();
        let swapped = |v: u64| v.swap_bytes();
        assert_eq!(
            w,
            [
                (0x01e0_8010, 8, swapped(0x0ead_0130)),
                ((1 << 33) | 0x01e0_8010, 8, swapped(0x0ead_0130)),
                (0x0168_0010, 8, swapped(1)),
                (0x0168_0008, 8, swapped(6)),
            ]
        );
        let at = |pa: u64| r.ops.iter().rposition(|o| matches!(o, Op::IoWrite { pa: p, .. } if *p == pa)).unwrap();
        let rt = |from: usize, to: usize| r.ops[from..to].iter().filter(|o| matches!(o, Op::IoRead { pa: 0x0103_0100, .. })).count();
        assert!(rt(at((1 << 33) | 0x01e0_8010), at(0x0168_0010)) > 1, "the counter is read while the console drains");
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }

    #[test]
    fn a_reboot_leaves_the_reboot_word() {
        let mut r = bedrock::recorder_with_clock(100_000_000);
        restart(&mut r, &Geometry::r10000(0), &[0], Kind::Reboot);
        assert_eq!(r.io_writes()[0], (0x01e0_8010, 8, 0x0ead_0140u64.swap_bytes()));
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
