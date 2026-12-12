//! The register series the board manager writes to the dual-channel option card's device at 0x1f: the DAC initialisation that runs
//! first in `odsy_LoadDCD2Regs`, and the logic reprogramming that runs before the device at 0x17 (odsy `software/kernel/dcd2-dac-init.md`
//! and `devices/pbj/i2c-controller.md`). The driver's behaviour is established; what each DAC register means is inferred.

/// `odsy_i2cPLLRegWrite(port, 3, 0)`: the first write of `odsy_initDCD2DAC`; the series stops when it fails.
pub const FLASH_OFF: (u8, u8) = (3, 0);

/// One `setDACreg(port, flag, v, val)` call: with `flag` set, register 5 takes `(v & 3) | 0x18`, then register 4 takes `val`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DacCall {
    pub select: Option<u8>,
    pub value: u8,
}

const fn call(flag: bool, v: u8, value: u8) -> DacCall {
    DacCall { select: if flag { Some(v & 3 | 0x18) } else { None }, value }
}

/// The fifteen fixed calls after the flash write; calls 3 to 6 and the ramp's last two rely on the select the call before left.
const FIXED: [DacCall; 15] = [
    call(true, 0, 0),
    call(true, 3, 9),
    call(false, 3, 8),
    call(false, 3, 9),
    call(false, 3, 41),
    call(false, 3, 9),
    call(true, 0, 4),
    call(true, 2, 255),
    call(true, 0, 5),
    call(true, 2, 0),
    call(true, 0, 6),
    call(true, 2, 236),
    call(true, 0, 7),
    call(true, 2, 65),
    call(true, 0, 0),
];

/// Every `setDACreg` call after the flash write, in order: the fixed ones, then 256 entries of the ramp, each written three times
/// with the select set once (an identity colour table, inferred).
pub fn dac_calls() -> impl Iterator<Item = DacCall> {
    FIXED.into_iter().chain((0..=255u8).flat_map(|i| [call(true, 1, i), call(false, 1, i), call(false, 1, i)]))
}

/// `odsy_reconfigDCD2FPLD` on the same device: registers 3, 1, 2 and 3 again, then a pause of [`crate::timing::DCD2_SETTLE_US`].
pub const RECONFIG: [(u8, u8); 4] = [(3, 8), (1, 0), (2, 0), (3, 1)];

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn writes() -> Vec<(u8, u8)> {
        let mut out = Vec::new();
        for c in dac_calls() {
            out.extend(c.select.map(|s| (5, s)));
            out.push((4, c.value));
        }
        out
    }

    #[test]
    fn the_fixed_calls_write_the_published_registers() {
        let w = writes();
        let want = [
            (5, 0x18), (4, 0), (5, 0x1b), (4, 9), (4, 8), (4, 9), (4, 41), (4, 9),
            (5, 0x18), (4, 4), (5, 0x1a), (4, 255), (5, 0x18), (4, 5), (5, 0x1a), (4, 0),
            (5, 0x18), (4, 6), (5, 0x1a), (4, 236), (5, 0x18), (4, 7), (5, 0x1a), (4, 65), (5, 0x18), (4, 0),
        ];
        assert_eq!(&w[..want.len()], &want);
    }

    #[test]
    fn the_ramp_is_one_pass_of_256_entries_written_three_times() {
        let w = writes();
        // 1 + 26 + 1024 writes in all; the flash write is not in this list
        assert_eq!(w.len(), 26 + 1024);
        let ramp = &w[26..];
        assert_eq!(&ramp[..8], &[(5, 0x19), (4, 0), (4, 0), (4, 0), (5, 0x19), (4, 1), (4, 1), (4, 1)]);
        assert_eq!(&ramp[1020..], &[(5, 0x19), (4, 255), (4, 255), (4, 255)]);
        assert_eq!(dac_calls().count(), 15 + 256 * 3);
    }
}
