//! Restart and halt (design 6). A restart sets HEART's MODE software-reset bit (22), which is what the stock PROM does
//! (software expectation); QEMU's model answers a 64-bit MODE write with the bit by resetting the machine. A halt prints
//! the shutdown line and stops.
use crate::cache::{self, Geometry};
use arcfw::restart::{block_address, BOOT_STATUS, MAX_CPUS, SIGNATURE, SPB_KSEG0, START};
use mmio::Backend;

/// Takes START off every restart block the stage chained. The blocks stay in RAM across the reset, and the parked
/// processor wakes before the boot processor rebuilds them, so it would jump to the old kernel's entry.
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

/// What `HalReturnToFirmware` does for a routine: ntddk's FIRMWARE_REENTRY values, Halt 0, PowerDown 1, Restart 2, Reboot 3,
/// InteractiveMode 4. The Octane has no monitor to enter, so interactive mode restarts; any other value halts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Restart,
    Halt,
}

pub fn action(routine: u32) -> Action {
    match routine {
        2..=4 => Action::Restart,
        _ => Action::Halt,
    }
}

/// Flushes the caches and asks HEART for a software reset, as the stock PROM does. The caller spins afterwards.
pub fn cold_reset<B: Backend>(b: &mut B, g: &Geometry) {
    withdraw_starts(b);
    cache::sweep_dcache(b, g);
    let mode = heart::heart64(b, heart::PI + heart::pi::MODE);
    heart::set_heart64(b, heart::PI + heart::pi::MODE, mode | heart::MODE_SW_RESET);
    b.sync();
}

pub const SAFE_TO_TURN_OFF: &[u8] = b"\nIt is now safe to turn off your computer.\n";

#[cfg(test)]
mod tests {
    use super::*;
    use arcfw::restart::{READY, SIGNATURE, SPB_KSEG0, START};
    use mmio::rec::{Op, Recorder};

    const BLOCKS: u32 = 0xa000_2000;

    #[test]
    fn restart_reboot_and_interactive_mode_restart_and_the_rest_halt() {
        for routine in [2, 3, 4] {
            assert_eq!(action(routine), Action::Restart, "{routine}");
        }
        for routine in [0, 1, 5, u32::MAX] {
            assert_eq!(action(routine), Action::Halt, "{routine}");
        }
    }

    #[test]
    fn a_restart_takes_start_off_the_parked_block_before_the_reset() {
        let mut r = Recorder::new();
        r.regs.insert(0x0ff0_0000, 0u64);
        r.ram.insert(SPB_KSEG0 + 12, BLOCKS);
        for i in 0..2u32 {
            let at = BLOCKS + 64 * i;
            r.ram.insert(at, SIGNATURE);
            r.ram.insert(at + 12, if i == 0 { at + 64 } else { 0 });
            r.ram.insert(at + 24, i);
            r.ram.insert(at + 28, if i == 0 { 0x3 } else { START | READY | 0x2 });
        }
        cold_reset(&mut r, &Geometry::r10000(0));
        assert_eq!(r.ram[&(BLOCKS + 64 + 28)], READY | 0x2, "only START goes");
        assert_eq!(r.ram[&(BLOCKS + 64 + 24)], 1, "the processor id stays");
        let clear = r.ops.iter().rposition(|o| matches!(o, Op::RamStore64 { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(clear < reset);
    }

    #[test]
    fn restart_writes_back_the_caches_then_sets_the_software_reset_bit() {
        let mut r = Recorder::new();
        r.regs.insert(0x0ff0_0000, 0x0920_0000_0000_0000u64.swap_bytes());
        cold_reset(&mut r, &Geometry::r10000(0));
        let last_cache = r.ops.iter().rposition(|o| matches!(o, Op::Cache { .. })).unwrap();
        let reset = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(last_cache < reset);
        assert_eq!(r.io_writes(), [(0x0ff0_0000, 8, (0x0920_0000_0000_0000u64 | 1 << 22).swap_bytes())]);
        assert_eq!(r.ops.last(), Some(&Op::Sync));
    }
}
