//! The run-time test for CRIME's byte rule (crime `devices/re/memory.md`, "A run-time test that decides it"): three registers
//! read as the processor does. On QEMU it shows the model's convention, not the silicon's; the status is read at +0x4000 only.
use crate::rule::Rule;
use mmio::Io;

/// The engine status word's offset in the engine window (idle bit 28 set and level bits 24:18 clear when idle and empty).
const STATUS: u64 = 0x4000;
/// GBE's `DEVICE_ID`.
const GBE_DEVICE_ID: u64 = 0x14;
const GBE_ID: u32 = 0x666;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    /// `ld` of the CRIME ID at +0.
    pub id: u64,
    /// `lw` at the engine status register's address.
    pub status: u32,
    /// `lw` of GBE `DEVICE_ID`.
    pub gbe: u32,
}

fn id_byte(v: u64) -> bool {
    v >> 8 == 0 && matches!(v >> 4, 0xa | 0xb)
}

fn idle(w: u32) -> bool {
    w & 1 << 28 != 0 && w >> 18 & 0x7f == 0
}

/// Reads the three registers, the ID first, before any drawing. `crime`, `engine` and `gbe` are the windows' addresses.
pub fn run<B: Io>(b: &mut B, crime: u64, engine: u64, gbe: u64) -> Probe {
    let id = b.read64(crime);
    let status = b.read32(engine + STATUS);
    Probe { id, status, gbe: b.read32(gbe + GBE_DEVICE_ID) }
}

impl Probe {
    /// The rule the readings agree on, or `None` when they disagree or match neither. What a word read at +0x4000 returns
    /// under the lane rule is unknown, so only the ID and GBE's ID decide it; the status must also read idle when swapped.
    pub fn rule(&self) -> Option<Rule> {
        let lane = id_byte(self.id) && self.gbe == GBE_ID;
        let swapped = id_byte(self.id.swap_bytes()) && idle(self.status.swap_bytes()) && self.gbe.swap_bytes() == GBE_ID;
        match (lane, swapped) {
            (true, false) => Some(Rule::PassThrough),
            (false, true) => Some(Rule::Reversed),
            _ => None,
        }
    }
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;

    /// A chip that follows one rule, read by a little-endian processor.
    struct Chip(Rule);

    impl Io for Chip {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            let status = 1u64 << 28;
            // big-endian doublewords: the ID byte in the low lane, status in the upper word of its doubleword
            match (pa, bytes, self.0) {
                (0x1400_0000, 8, Rule::PassThrough) => 0xa1,
                (0x1400_0000, 8, Rule::Reversed) => 0xa1u64 << 56,
                (0x1500_4000, 4, Rule::Reversed) => (status as u32).swap_bytes() as u64,
                (0x1500_4004, _, _) => panic!("bus error: nothing shipped reads the status word's second half"),
                (0x1600_0014, 4, Rule::PassThrough) => GBE_ID as u64,
                (0x1600_0014, 4, Rule::Reversed) => GBE_ID.swap_bytes() as u64,
                _ => 0,
            }
        }
        fn io_write(&mut self, _: u64, _: u8, _: u64) {}
        fn sync(&mut self) {}
    }

    #[test]
    fn the_three_readings_name_the_rule_a_chip_follows_without_reading_the_status_words_second_half() {
        for r in [Rule::PassThrough, Rule::Reversed] {
            let p = run(&mut Chip(r), 0x1400_0000, 0x1500_0000, 0x1600_0000);
            assert_eq!(p.rule(), Some(r), "{p:x?}");
        }
    }

    #[test]
    fn a_chip_whose_readings_disagree_names_no_rule() {
        let p = Probe { id: 0xa1, status: 0, gbe: GBE_ID.swap_bytes() };
        assert_eq!(p.rule(), None);
        assert_eq!(Probe { id: 0, status: 0, gbe: 0 }.rule(), None);
    }
}
