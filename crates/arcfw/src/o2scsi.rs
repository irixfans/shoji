//! The O2's two onboard AIC-7880s as the stock PROM leaves them. The PROM's slot scan zeroes the command
//! register, probes the base registers and gives each memory one `0x80000000` plus a 4 KiB-rounded share of
//! an allocation that starts at `0x1000`; it skips every I/O register. The Adaptec driver's chip set-up then
//! clears the status errors and writes command `0x46`, cache line `0x20` and latency `0x10`. Chips
//! `platforms/ip32/mace-base.md` at ec0741bf and 66ca2252, established for PROM 4.8 and 4.18 (the I/O
//! register staying all ones is inferred from the chip's register description).

/// Vendor and device id of the AIC-7880 (`9004:8078`).
pub const ID: u32 = 0x8078_9004;
/// PCI devices on the MACE bridge that hold the controllers.
pub const DEVICES: [u32; 2] = [1, 2];
/// First memory allocation, shared by every device the scan reaches.
pub const FIRST_WINDOW: u32 = 0x1000;
/// PCI memory starts here; the low CPU alias maps `0x80000000` to physical `0x1a000000`.
pub const MEMORY_BASE: u32 = 0x8000_0000;
const ALIAS_PHYS: u32 = 0x1a00_0000;

pub const STATUS_COMMAND: u32 = 0x04;
pub const CACHE_LATENCY: u32 = 0x0c;
pub const BAR_FIRST: u32 = 0x10;
pub const BAR_END: u32 = 0x28;
/// Status bits the chip set-up clears, written to the status half of register 4.
pub const STATUS_CLEAR: u32 = 0xe900;
/// Memory decode, bus master and parity response; I/O decode stays off.
pub const COMMAND: u32 = 0x46;
/// Byte `0x0c` is the cache line size, byte `0x0d` the latency timer.
pub const CACHE_LINE: u32 = 0x20;
pub const LATENCY: u32 = 0x10;

/// Configuration space of one device on bus 0, a word at a time.
pub trait Config {
    fn read(&mut self, dev: u32, reg: u32) -> u32;
    fn write(&mut self, dev: u32, reg: u32, v: u32);
}

/// Uncached CPU address of register 0 of a controller whose memory base register holds `bar`.
pub fn register_base(bar: u32) -> u32 {
    0xa000_0000 | (ALIAS_PHYS + (bar - MEMORY_BASE))
}

/// CPU address of register `reg` for a byte access by the little-endian CPU. The low alias keeps the bus's
/// big-endian lanes, so the byte sits at `reg ^ 3` (measured on QEMU's O2; unknown on hardware).
pub const fn register_address(base: u32, reg: u32) -> u32 {
    base + (reg ^ 3)
}

/// Does what the PROM does to devices 1 and 2: returns each controller's memory base, or `None` where
/// the device is not an AIC-7880. The I/O base register is written all ones and left there.
pub fn assign<C: Config>(c: &mut C) -> [Option<u32>; 2] {
    let mut next = FIRST_WINDOW;
    let mut out = [None; 2];
    for (slot, &dev) in DEVICES.iter().enumerate() {
        if c.read(dev, 0) != ID {
            continue;
        }
        let w = c.read(dev, STATUS_COMMAND);
        c.write(dev, STATUS_COMMAND, w & !0xffff);
        let mut bar = BAR_FIRST;
        while bar != BAR_END {
            c.write(dev, bar, u32::MAX);
            let back = c.read(dev, bar);
            if back & 1 == 0 && back & !0xf != 0 {
                let size = (!(back & !0xf)).wrapping_add(1).max(0x1000);
                let at = MEMORY_BASE | next;
                c.write(dev, bar, at);
                next += (size + 0xfff) & !0xfff;
                if out[slot].is_none() {
                    out[slot] = Some(at);
                }
            }
            bar += 4;
        }
        set_up_chip(c, dev);
    }
    out
}

/// The driver's chip set-up: status errors cleared (write-one-to-clear), then command, cache line and latency.
fn set_up_chip<C: Config>(c: &mut C, dev: u32) {
    let w = c.read(dev, STATUS_COMMAND);
    c.write(dev, STATUS_COMMAND, (w & 0xffff) | STATUS_CLEAR << 16);
    let w = c.read(dev, STATUS_COMMAND);
    c.write(dev, STATUS_COMMAND, (w & !0xffff) | COMMAND);
    let w = c.read(dev, CACHE_LATENCY);
    c.write(dev, CACHE_LATENCY, (w & !0xffff) | LATENCY << 8 | CACHE_LINE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device with a 256-byte I/O base register 0 and a 4 KiB memory base register 1, as the chip describes them.
    #[derive(Default)]
    struct Chip {
        present: bool,
        status_command: u32,
        bar: [u32; 6],
        cache: u32,
        writes: std::vec::Vec<(u32, u32)>,
    }
    struct Bus([Chip; 8]);

    impl Config for Bus {
        fn read(&mut self, dev: u32, reg: u32) -> u32 {
            let d = &self.0[dev as usize];
            if !d.present {
                return u32::MAX;
            }
            match reg {
                0 => ID,
                4 => d.status_command,
                0x0c => d.cache,
                0x10..=0x24 => d.bar[(reg as usize - 0x10) / 4],
                _ => 0,
            }
        }
        fn write(&mut self, dev: u32, reg: u32, v: u32) {
            let d = &mut self.0[dev as usize];
            d.writes.push((reg, v));
            match reg {
                4 => d.status_command = (v & 0x0147) | (d.status_command & 0xffff_0000 & !(v & 0xffff_0000)), // status is write-one-to-clear
                0x0c => d.cache = v & 0xffff,
                0x10 => d.bar[0] = (v & 0xffff_ff00) | 1,
                0x14 => d.bar[1] = v & 0xffff_f000,
                _ => {}
            }
        }
    }

    fn bus() -> Bus {
        let mut b = Bus(Default::default());
        for dev in DEVICES {
            b.0[dev as usize].present = true;
            b.0[dev as usize].status_command = 0xa000_0007; // as a PROM left a cold start's errors and enables
        }
        b
    }

    #[test]
    fn the_memory_bases_are_0x80001000_and_0x80002000() {
        let mut b = bus();
        assert_eq!(assign(&mut b), [Some(0x8000_1000), Some(0x8000_2000)]);
        assert_eq!(b.0[1].bar[1], 0x8000_1000);
        assert_eq!(b.0[2].bar[1], 0x8000_2000);
    }

    #[test]
    fn the_io_base_register_is_left_as_the_all_ones_probe() {
        let mut b = bus();
        assign(&mut b);
        for dev in [1, 2] {
            assert_eq!(b.0[dev].bar[0], 0xffff_ff01, "device {dev}");
            assert_eq!(b.0[dev].writes.iter().filter(|&&(r, _)| r == 0x10).map(|&(_, v)| v).collect::<std::vec::Vec<_>>(), [u32::MAX]);
        }
    }

    #[test]
    fn command_cache_line_and_latency_are_what_the_chip_set_up_writes() {
        let mut b = bus();
        assign(&mut b);
        for dev in [1, 2] {
            assert_eq!(b.0[dev].status_command & 0xffff, 0x46, "I/O decode off");
            assert_eq!(b.0[dev].status_command >> 16, 0, "the error bits cleared");
            assert_eq!(b.0[dev].cache & 0xffff, 0x1020);
        }
    }

    #[test]
    fn command_is_zero_before_the_scan_probes_anything() {
        let mut b = bus();
        assign(&mut b);
        let w = &b.0[1].writes;
        assert_eq!(w[0].0, 4);
        assert_eq!(w[0].1 & 0xffff, 0);
        assert_eq!(w[1].0, 0x10);
    }

    #[test]
    fn a_missing_second_controller_leaves_none_and_takes_no_address() {
        let mut b = bus();
        b.0[2].present = false;
        assert_eq!(assign(&mut b), [Some(0x8000_1000), None]);
        assert!(b.0[2].writes.is_empty());
    }

    #[test]
    fn a_missing_first_controller_does_not_move_the_second() {
        let mut b = bus();
        b.0[1].present = false;
        assert_eq!(assign(&mut b), [None, Some(0x8000_1000)]);
    }

    #[test]
    fn registers_are_reached_through_the_low_alias() {
        assert_eq!(register_base(0x8000_1000), 0xba00_1000);
        assert_eq!(register_base(0x8000_2000), 0xba00_2000);
    }

    #[test]
    fn a_byte_register_sits_in_the_opposite_lane_of_its_word() {
        // INTSTAT (0x91) and HCNTRL (0x87): the two registers the polled driver tells a live part by
        assert_eq!(register_address(0xba00_1000, 0x91), 0xba00_1092);
        assert_eq!(register_address(0xba00_1000, 0x87), 0xba00_1084);
        assert_eq!(register_address(0xba00_1000, 0x00), 0xba00_1003);
    }
}
