//! The genlock event, as IRIX's `odsyGenlockInterrupt` services it (odsy `devices/pbj/PBJ.h` section 5, `devices/display/video-sync-hooks.md`
//! 1.5): the flags source's bit 31 says the lock state changed, and the handler retunes the clock part to run locked or free. The roles of
//! the registers are inferred from the driver's stores and message text; what the retune does in the part is not published.
//! The retune is two-wire traffic with polls of up to 80 ms, so a caller runs it from a deferred routine, never the interrupt.
use crate::modeset::{dbe, free_registers, genlock_registers, level, readback, vtg_word, ClockPart, ClockPort};
use crate::timing::Mode;
use crate::Window;
use cmd_core::Stall;
use mmio::Io;
use odsy_defs::display::{genlock_ctl, genlock_status, vtg_ctl};

/// Bit 31 of the flags register and of its enable word.
pub const GEN_LOCK_FLAG: u32 = 1 << 31;

/// The part at 0x26's register 0 while running free and while locked, and its register 7's oscillator-divide bit that locking clears.
const PLL_INPUT_FREE: u8 = 0x01;
const PLL_INPUT_LOCKED: u8 = 0x11;
const PLL_OSC_DIV: u8 = 7;
const PLL_OSC_BIT: u8 = 0x80;

/// What a mode set in the external-sync form leaves for the handler: the part, the register values for both states and the generator
/// word it keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Genlock {
    part: ClockPart,
    free: [(u8, u8); 4],
    locked: [(u8, u8); 4],
    vtg: u32,
    /// Whether the board last reported lock.
    pub locked_now: bool,
}

/// What one pass found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Status bit 0 clear: the driver logs "Invalid GenState" and does nothing.
    Invalid,
    /// The generator's genlock word has its enable (bit 6) clear: not ours to service.
    Disabled,
    /// The clock part took the retune; the new state.
    Retuned { locked: bool },
    /// A two-wire transfer failed; the generator word is left as it was (what IRIX does then is not published).
    ClockFailed,
    /// The display FIFO did not drain.
    Timeout,
}

impl Genlock {
    /// The state for `mode` set with external sync on `part`; `None` for the digital-output board's parts, whose retune is not published.
    pub fn for_mode(mode: &Mode, part: ClockPart) -> Option<Genlock> {
        matches!(part, ClockPart::Pll26 | ClockPart::Fs58).then(|| Genlock {
            part,
            free: free_registers(mode),
            locked: genlock_registers(mode),
            vtg: vtg_word(mode, true),
            locked_now: false,
        })
    }

    /// One pass of the handler after the flags source reported [`GEN_LOCK_FLAG`].
    pub fn service<B: Io + Stall, C: ClockPort>(&mut self, b: &mut B, win: &Window, clock: &mut C) -> Outcome {
        if level(b, win, 0).is_err() {
            return Outcome::Timeout;
        }
        let status = readback(b, win, genlock_status::OFFSET);
        if genlock_status::valid::get(status) == 0 {
            return Outcome::Invalid;
        }
        if genlock_ctl::enabled::get(readback(b, win, genlock_ctl::OFFSET)) == 0 {
            return Outcome::Disabled;
        }
        let locked = genlock_status::lost::get(status) == 0;
        let done = match self.part {
            ClockPart::Fs58 => {
                let regs = if locked { self.locked } else { self.free };
                regs.into_iter().all(|(r, v)| clock.write(b, self.part, r, v).is_ok())
            }
            _ => clock.read(b, self.part, PLL_OSC_DIV).is_ok_and(|old| {
                let (input, osc) = if locked { (PLL_INPUT_LOCKED, old & !PLL_OSC_BIT) } else { (PLL_INPUT_FREE, old | PLL_OSC_BIT) };
                clock.write(b, self.part, 0, input).is_ok() && clock.write(b, self.part, PLL_OSC_DIV, osc).is_ok()
            }),
        };
        if !done {
            return Outcome::ClockFailed;
        }
        // bit 1 of the generator word is set while locked (inferred); the copy is the handler's own
        self.vtg = vtg_ctl::locked::set(self.vtg, locked as u32);
        self.locked_now = locked;
        if level(b, win, 15).is_err() {
            return Outcome::Timeout;
        }
        dbe(b, win, vtg_ctl::OFFSET, self.vtg);
        Outcome::Retuned { locked }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modeset::{set_mode_sync, ClockFailed, Sync};
    use crate::timing::tests::{entry, header, record};
    use crate::timing::{at, Modes};
    use mmio::rec::{Op, Recorder};
    use mmio::Lane;
    use std::vec;
    use std::vec::Vec;

    const BASE: u64 = 0x1_0000_0000;
    const PORT: u64 = BASE + 0x40_0000;
    const LEVELS: u64 = BASE + 0x106c;
    const FLAGS_EN: u64 = BASE + 0x1034;

    struct Board(Recorder);

    impl Io for Board {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.0.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.0.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {}
    }

    impl Stall for Board {
        fn stall_us(&mut self, _us: u32) {}
    }

    /// Records writes as (part, register, value); reads answer from `reg7`.
    struct Port {
        log: Vec<(ClockPart, u8, u8)>,
        reg7: u8,
        fail_reads: bool,
        fail_writes: bool,
    }

    fn port(reg7: u8) -> Port {
        Port { log: vec![], reg7, fail_reads: false, fail_writes: false }
    }

    impl ClockPort for Port {
        const PROGRAMMABLE: bool = true;

        fn write<B: Io + Stall>(&mut self, _b: &mut B, part: ClockPart, reg: u8, value: u8) -> Result<(), ClockFailed> {
            if self.fail_writes {
                return Err(ClockFailed);
            }
            self.log.push((part, reg, value));
            Ok(())
        }

        fn read<B: Io + Stall>(&mut self, _b: &mut B, _part: ClockPart, reg: u8) -> Result<u8, ClockFailed> {
            assert_eq!(reg, 7);
            if self.fail_reads { Err(ClockFailed) } else { Ok(self.reg7) }
        }
    }

    fn win() -> Window {
        Window { base: BASE, lane: Lane::Through }
    }

    fn rb(addr: u64) -> u64 {
        BASE + 0x22_0000 + addr * 8 + 4
    }

    fn board(status: u32, control: u32) -> Board {
        let mut r = Recorder::new();
        r.regs.insert(LEVELS, 0);
        r.regs.insert(rb(0x27cd), status as u64);
        r.regs.insert(rb(0x27cc), control as u64);
        r.regs.insert(FLAGS_EN, 0x7fff);
        Board(r)
    }

    fn blob(words: &[(usize, u32)]) -> Vec<u8> {
        let mut r = record(4, 5);
        for &(off, v) in words {
            r[off..off + 4].copy_from_slice(&v.to_be_bytes());
        }
        let mut v = header(1);
        entry(&mut v, 60, &r, &[0, 1, 0, 0], &[0x8001, 2, 3, 4, 5]);
        v
    }

    fn words() -> Vec<(usize, u32)> {
        let mut w = vec![(at::WIDTH, 1280), (at::HEIGHT, 1024), (at::VTG_CONTROL, 0x1f0), (at::GENLOCK_CONTROL, 0x40)];
        w.extend((0..8).map(|i| (at::CLOCK_B + 4 * i, 0xb0 + i as u32)));
        w.extend((0..4).map(|i| (at::GEN_AMI + 4 * i, 0xc0 + i as u32)));
        w.push((at::CLOCK_A + 24, 0xf5));
        w
    }

    fn stores(b: &Board) -> Vec<(u32, u32)> {
        b.0.ops
            .iter()
            .filter_map(|o| match *o {
                Op::IoWrite { pa, v, .. } if pa == PORT => Some((((v >> 32) as u32 >> 14) & 0x3fff, v as u32)),
                _ => None,
            })
            .collect()
    }

    fn flags_word(b: &Board) -> u32 {
        b.0.ops.iter().rev().find_map(|o| match *o {
            Op::IoWrite { pa, v, .. } if pa == FLAGS_EN => Some(v as u32),
            _ => None,
        }).unwrap()
    }

    #[test]
    fn external_sync_retunes_the_second_part_and_enables_the_genlock_interrupt() {
        let v = blob(&words());
        let m = Modes::parse(&v).unwrap().get(0).unwrap();
        let (mut b, mut p) = (board(0, 0), port(0));
        assert_eq!(set_mode_sync(&mut b, &win(), &m, ClockPart::Fs58, &mut p, Sync::External), Ok(true));
        // the eight registers, then registers 1, 2, 5 and 6 from words 236 to 248
        let tail: Vec<_> = p.log[8..].iter().map(|&(_, r, v)| (r, v)).collect();
        assert_eq!(tail, vec![(1, 0xc0), (2, 0xc1), (5, 0xc2), (6, 0xc3)]);
        let s = stores(&b);
        // the generator word carries 0x42; the genlock word is written last with word 88
        assert!(s.contains(&(0x2481, 0x1f0 | 0x42)));
        assert_eq!(s.last(), Some(&(0x27cc, 0x40)));
        assert_eq!(flags_word(&b), 0x7fff | GEN_LOCK_FLAG);
    }

    #[test]
    fn external_sync_on_the_first_part_writes_register_0_and_register_7_without_bit_7() {
        let v = blob(&words());
        let m = Modes::parse(&v).unwrap().get(0).unwrap();
        let (mut b, mut p) = (board(0, 0), port(0));
        set_mode_sync(&mut b, &win(), &m, ClockPart::Pll26, &mut p, Sync::External).unwrap();
        // nine writes of the plain set, then register 0 from word 228 (the builder's 0) and register 7 from word 120 & 0x7f
        let tail: Vec<_> = p.log[9..].iter().map(|&(_, r, v)| (r, v)).collect();
        assert_eq!(tail, vec![(0, 0), (7, 0x75)]);
    }

    #[test]
    fn internal_sync_clears_bit_31_and_writes_no_genlock_word() {
        let v = blob(&words());
        let m = Modes::parse(&v).unwrap().get(0).unwrap();
        let (mut b, mut p) = (board(0, 0), port(0));
        b.0.regs.insert(FLAGS_EN, 0xffff_ffff);
        set_mode_sync(&mut b, &win(), &m, ClockPart::Fs58, &mut p, Sync::Internal).unwrap();
        assert_eq!(flags_word(&b), 0x7fff_ffff);
        assert!(!stores(&b).contains(&(0x27cc, 0x40)));
    }

    #[test]
    fn external_sync_is_refused_for_the_digital_output_board() {
        let v = blob(&words());
        let m = Modes::parse(&v).unwrap().get(0).unwrap();
        let (mut b, mut p) = (board(0, 0), port(0));
        assert_eq!(set_mode_sync(&mut b, &win(), &m, ClockPart::Dcd2, &mut p, Sync::External), Err(crate::modeset::ModeError::Refused(crate::timing::Refusal::ExternalSync)));
        assert!(b.0.ops.is_empty() && Genlock::for_mode(&m, ClockPart::Dcd2).is_none());
    }

    #[test]
    fn a_record_with_word_220_minus_2_is_the_external_form() {
        let mut w = words();
        w.push((at::SYNC_MODE, -2i32 as u32));
        let v = blob(&w);
        let m = Modes::parse(&v).unwrap().get(0).unwrap();
        let (mut b, mut p) = (board(0, 0), port(0));
        set_mode_sync(&mut b, &win(), &m, ClockPart::Fs58, &mut p, Sync::Internal).unwrap();
        assert_eq!(flags_word(&b), 0x7fff | GEN_LOCK_FLAG);
    }

    fn genlock(part: ClockPart) -> Genlock {
        let v = blob(&words());
        Genlock::for_mode(&Modes::parse(&v).unwrap().get(0).unwrap(), part).unwrap()
    }

    #[test]
    fn gaining_lock_loads_the_locked_values_on_the_second_part_and_sets_bit_1_of_the_generator_word() {
        let mut g = genlock(ClockPart::Fs58);
        let (mut b, mut p) = (board(0b01, 0x40), port(0));
        assert_eq!(g.service(&mut b, &win(), &mut p), Outcome::Retuned { locked: true });
        assert_eq!(p.log, vec![(ClockPart::Fs58, 1, 0xc0), (ClockPart::Fs58, 2, 0xc1), (ClockPart::Fs58, 5, 0xc2), (ClockPart::Fs58, 6, 0xc3)]);
        assert_eq!(stores(&b), vec![(0x2481, 0x1f0 | 0x42)]);
        assert!(g.locked_now);
    }

    #[test]
    fn losing_lock_restores_the_free_running_values_and_clears_bit_1() {
        let mut g = genlock(ClockPart::Fs58);
        let (mut b, mut p) = (board(0b11, 0x40), port(0));
        assert_eq!(g.service(&mut b, &win(), &mut p), Outcome::Retuned { locked: false });
        // words 132, 136, 148 and 152
        assert_eq!(p.log.iter().map(|&(_, r, v)| (r, v)).collect::<Vec<_>>(), vec![(1, 0xb1), (2, 0xb2), (5, 0xb5), (6, 0xb6)]);
        assert_eq!(stores(&b), vec![(0x2481, 0x1f0 | 0x40)]);
    }

    #[test]
    fn the_first_part_reads_register_7_and_keeps_its_other_bits() {
        let mut g = genlock(ClockPart::Pll26);
        let (mut b, mut p) = (board(0b01, 0x40), port(0xaa));
        g.service(&mut b, &win(), &mut p);
        assert_eq!(p.log.iter().map(|&(_, r, v)| (r, v)).collect::<Vec<_>>(), vec![(0, 0x11), (7, 0x2a)]);
        let (mut b, mut p) = (board(0b11, 0x40), port(0x2a));
        g.service(&mut b, &win(), &mut p);
        assert_eq!(p.log.iter().map(|&(_, r, v)| (r, v)).collect::<Vec<_>>(), vec![(0, 0x01), (7, 0xaa)]);
    }

    #[test]
    fn an_invalid_state_or_a_disabled_genlock_word_does_nothing() {
        let mut g = genlock(ClockPart::Fs58);
        let (mut b, mut p) = (board(0b10, 0x40), port(0));
        assert_eq!(g.service(&mut b, &win(), &mut p), Outcome::Invalid);
        let (mut b2, mut p2) = (board(0b01, 0), port(0));
        assert_eq!(g.service(&mut b2, &win(), &mut p2), Outcome::Disabled);
        assert!(p.log.is_empty() && p2.log.is_empty() && stores(&b).is_empty() && stores(&b2).is_empty());
    }

    #[test]
    fn a_failed_clock_transfer_leaves_the_generator_word_alone() {
        for part in [ClockPart::Fs58, ClockPart::Pll26] {
            let mut g = genlock(part);
            let (mut b, mut p) = (board(0b01, 0x40), port(0));
            p.fail_writes = true;
            assert_eq!(g.service(&mut b, &win(), &mut p), Outcome::ClockFailed);
            assert!(stores(&b).is_empty() && !g.locked_now);
        }
        let mut g = genlock(ClockPart::Pll26);
        let (mut b, mut p) = (board(0b01, 0x40), port(0));
        p.fail_reads = true;
        assert_eq!(g.service(&mut b, &win(), &mut p), Outcome::ClockFailed);
    }
}
