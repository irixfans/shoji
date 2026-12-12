//! The VPro's two-wire (I2C) master, the clock port of a mode set: the option port (control 0x2740, status 0x2741) in the PB&J
//! display address space, driven as IRIX's `odsy_i2c.o` does for one register write (odsy `devices/pbj/i2c-controller.md`): start with the
//! address byte, the register number, the value with the stop, each byte's done flag polled, and the driver's reset on any failure. The
//! sequence and its limits are established; what each bit does in the hardware is inferred from the protocol and the driver's use.
//! Control words are display-FIFO stores; the status is read back at the first word of its slot (the other registers use the second).
use crate::modeset::{dbe, delay, level, ClockFailed, ClockPart, ClockPort, READBACK};
use crate::Window;
use cmd_core::Stall;
use mmio::Io;
use odsy_defs::pbj::{i2c_opt_ctl as ctl, i2c_opt_data as st};

/// Passes of the done polls (80 ms), the acknowledge poll and the busy poll, each pass 100 microseconds: the driver's own.
const DONE_POLLS: u32 = 800;
const ACK_POLLS: u32 = 400;
const BUSY_POLLS: u32 = 400;
const POLL_US: u32 = 100;
/// The idle wait of the reset has no bound in the driver and gets ours: 10 microseconds a pass, 100 ms.
const IDLE_POLLS: u32 = 10_000;
/// Settling after each of the two force-idle pushes at the start of a transfer.
const START_SETTLE_US: u32 = 20;
/// Values of the status state field (bits 13:10) when the controller is idle.
const IDLE_STATES: [u32; 2] = [0, 10];

/// The two-wire master on the option port, which the clock part, the digital-output board and the compositor hang off. `shadow` is the
/// control word the driver keeps and pushes whole.
pub struct TwoWire {
    win: Window,
    shadow: u32,
}

/// Why a transfer ended; the reset has run by the time a caller sees it.
struct Failed;

fn set(v: u32, shift: u32, on: bool) -> u32 {
    v & !(1 << shift) | (on as u32) << shift
}

impl TwoWire {
    pub fn option(win: Window) -> Self {
        TwoWire { win, shadow: 0 }
    }

    fn push<B: Io>(&self, b: &mut B) {
        dbe(b, &self.win, ctl::OFFSET, self.shadow);
    }

    /// Waits for the display FIFO to hold `lvl` entries or fewer so earlier pushes have landed, then reads the status.
    fn status<B: Io + Stall>(&self, b: &mut B, lvl: u32) -> Result<u32, Failed> {
        level(b, &self.win, lvl).map_err(|_| Failed)?;
        Ok(self.win.rd(b, READBACK + st::OFFSET as u32 * 8))
    }

    /// Polls status bit `shift` until it equals `want`, `passes` times 100 microseconds.
    fn poll<B: Io + Stall>(&self, b: &mut B, shift: u32, want: bool, passes: u32) -> Result<(), Failed> {
        for _ in 0..passes {
            if (self.status(b, 15)? >> shift & 1 != 0) == want {
                return Ok(());
            }
            b.stall_us(POLL_US);
        }
        Err(Failed)
    }

    /// Start condition with the address byte, which the device must acknowledge.
    fn start<B: Io + Stall>(&mut self, b: &mut B, address_byte: u8) -> Result<(), Failed> {
        level(b, &self.win, 14).map_err(|_| Failed)?;
        self.shadow = set(self.shadow, ctl::force_idle::SHIFT, true);
        self.push(b);
        b.stall_us(START_SETTLE_US);
        level(b, &self.win, 15).map_err(|_| Failed)?;
        self.shadow = set(set(self.shadow, ctl::force_idle::SHIFT, false), ctl::force_stop::SHIFT, false);
        self.push(b);
        b.stall_us(START_SETTLE_US);
        level(b, &self.win, 13).map_err(|_| Failed)?;
        // the control register is read back to refresh the shadow; the status read of the same step is not used
        self.shadow = self.win.rd(b, READBACK + ctl::OFFSET as u32 * 8);
        let mut v = ctl::data::set(self.shadow, address_byte as u32);
        for shift in [ctl::start::SHIFT, ctl::xfer::SHIFT, ctl::send::SHIFT] {
            v = set(v, shift, true);
        }
        self.shadow = set(set(v, ctl::stop::SHIFT, false), ctl::force_stop::SHIFT, false);
        self.push(b);
        // the start bit is not repeated by the next push
        self.shadow = set(self.shadow, ctl::start::SHIFT, false);
        self.poll(b, st::done::SHIFT, true, DONE_POLLS)?;
        self.poll(b, st::nack::SHIFT, false, ACK_POLLS)
    }

    /// One data byte; with `stop`, the stop condition after it.
    fn send<B: Io + Stall>(&mut self, b: &mut B, byte: u8, stop: bool) -> Result<(), Failed> {
        self.poll(b, st::busy::SHIFT, true, BUSY_POLLS)?;
        level(b, &self.win, 15).map_err(|_| Failed)?;
        let mut v = self.shadow;
        for shift in [ctl::force_stop::SHIFT, ctl::force_idle::SHIFT, ctl::start::SHIFT, ctl::stop::SHIFT] {
            v = set(v, shift, false);
        }
        v = set(set(v, ctl::send::SHIFT, true), ctl::xfer::SHIFT, true);
        self.shadow = ctl::data::set(v, byte as u32);
        self.push(b);
        self.poll(b, st::done::SHIFT, true, DONE_POLLS)?;
        if self.status(b, 15)? >> st::nack::SHIFT & 1 != 0 {
            return Err(Failed);
        }
        if stop {
            level(b, &self.win, 15).map_err(|_| Failed)?;
            let mut v = self.shadow;
            for shift in [ctl::force_stop::SHIFT, ctl::force_idle::SHIFT, ctl::start::SHIFT, ctl::xfer::SHIFT] {
                v = set(v, shift, false);
            }
            self.shadow = set(v, ctl::stop::SHIFT, true);
            self.push(b);
            self.poll(b, st::done::SHIFT, true, DONE_POLLS)?;
        }
        Ok(())
    }

    /// The driver's recovery: the stop routine, then force-idle held until the state field reads idle. The wait is bounded here (see
    /// [`IDLE_POLLS`]); a controller that never idles is left with force-idle cleared.
    fn reset<B: Io + Stall>(&mut self, b: &mut B) {
        let mut v = set(self.shadow, ctl::force_stop::SHIFT, true);
        for shift in [ctl::force_idle::SHIFT, ctl::xfer::SHIFT, ctl::start::SHIFT, ctl::stop::SHIFT] {
            v = set(v, shift, false);
        }
        self.shadow = v;
        if level(b, &self.win, 15).is_ok() {
            self.push(b);
            let _ = self.poll(b, st::done::SHIFT, true, DONE_POLLS);
        }
        self.shadow = set(0, ctl::force_idle::SHIFT, true);
        self.push(b);
        for _ in 0..IDLE_POLLS {
            delay(b, 10);
            match self.status(b, 15) {
                Ok(s) if IDLE_STATES.contains(&(s >> st::state::SHIFT & st::state::MASK)) => break,
                Ok(_) => {}
                Err(Failed) => break,
            }
        }
        self.shadow = set(self.shadow, ctl::force_idle::SHIFT, false);
        self.push(b);
    }

    /// `odsy_i2cPLLRegWrite`: register `reg` of the device at seven-bit address `device` takes `value`.
    pub fn write_register<B: Io + Stall>(&mut self, b: &mut B, device: u8, reg: u8, value: u8) -> Result<(), ClockFailed> {
        let r = self.start(b, device << 1).and_then(|()| self.send(b, reg, false)).and_then(|()| self.send(b, value, true));
        if r.is_err() {
            self.reset(b);
        }
        r.map_err(|Failed| ClockFailed)
    }
}

impl TwoWire {
    /// The last byte of a read: the master refuses to acknowledge it, the byte is taken from the status while the bus is still busy, then
    /// the stop (`odsy_i2c_long_recvbyte`, acknowledge flag 0, stop flag 1).
    fn receive_last<B: Io + Stall>(&mut self, b: &mut B) -> Result<u8, Failed> {
        level(b, &self.win, 15).map_err(|_| Failed)?;
        let v = set(set(self.shadow, ctl::send::SHIFT, false), ctl::start::SHIFT, false);
        self.shadow = set(v, ctl::nack::SHIFT, true);
        self.push(b);
        self.poll(b, st::done::SHIFT, true, DONE_POLLS)?;
        let status = self.status(b, 15)?;
        if status >> st::busy::SHIFT & 1 == 0 {
            return Err(Failed);
        }
        level(b, &self.win, 15).map_err(|_| Failed)?;
        self.shadow = set(self.shadow, ctl::stop::SHIFT, true);
        self.push(b);
        self.poll(b, st::done::SHIFT, true, DONE_POLLS)?;
        Ok(status as u8)
    }

    /// `odsy_i2cPLLRegRead`: the register number, then a second start with the read bit set, then one byte.
    pub fn read_register<B: Io + Stall>(&mut self, b: &mut B, device: u8, reg: u8) -> Result<u8, ClockFailed> {
        let r = self
            .start(b, device << 1)
            .and_then(|()| self.send(b, reg, false))
            .and_then(|()| self.start(b, device << 1 | 1))
            .and_then(|()| self.receive_last(b));
        if r.is_err() {
            self.reset(b);
        }
        r.map_err(|Failed| ClockFailed)
    }
}

impl ClockPort for TwoWire {
    const PROGRAMMABLE: bool = true;

    fn write<B: Io + Stall>(&mut self, b: &mut B, part: ClockPart, reg: u8, value: u8) -> Result<(), ClockFailed> {
        self.write_register(b, part.device(), reg, value)
    }

    fn read<B: Io + Stall>(&mut self, b: &mut B, part: ClockPart, reg: u8) -> Result<u8, ClockFailed> {
        self.read_register(b, part.device(), reg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modeset::set_mode;
    use crate::timing::{at, Modes};
    use mmio::rec::{Op, Recorder};
    use mmio::Lane;
    use std::vec;
    use std::vec::Vec;

    const BASE: u64 = 0x1_0000_0000;
    const PORT: u64 = BASE + 0x40_0000;
    const LEVELS: u64 = BASE + 0x106c;
    const SLOT: u64 = BASE + 0x22_0000;

    #[derive(Default)]
    struct Faults {
        /// Byte index (address 0, register 1, value 2) the device does not acknowledge.
        nack_byte: Option<usize>,
        /// The done flag never comes.
        no_done: bool,
        /// The busy flag never comes up after a start.
        no_busy: bool,
        /// The state field never reads idle.
        stuck_state: bool,
        /// The byte a read returns.
        read_byte: u8,
    }

    /// The controller and the display registers around it: pushes to 0x2740 drive the model, everything else goes to the recorder.
    struct Board {
        rec: Recorder,
        f: Faults,
        ctl: u32,
        status: u32,
        bytes: Vec<u8>,
        /// Every control word pushed.
        pushes: Vec<u32>,
        /// Completed transfers: device, register, value.
        done: Vec<(u8, u8, u8)>,
        /// Completed reads: device, register.
        reads: Vec<(u8, u8)>,
        reg: u8,
        /// Two-wire addresses reading the other word of the slot would give garbage.
        stalls: u64,
    }

    impl Board {
        fn new(f: Faults) -> Self {
            let mut rec = Recorder::new();
            rec.regs.insert(LEVELS, 0);
            Board { rec, f, ctl: 0, status: 0, bytes: Vec::new(), pushes: Vec::new(), done: Vec::new(), reads: Vec::new(), reg: 0, stalls: 0 }
        }

        fn push(&mut self, v: u32) {
            self.pushes.push(v);
            self.ctl = v;
            let bit = |n: u32| v >> n & 1 != 0;
            if bit(14) {
                self.status = self.status & !(0xf << 10) | if self.f.stuck_state { 5 << 10 } else { 0 };
                return;
            }
            if bit(9) && bit(12) && !bit(13) {
                if bit(8) {
                    self.bytes.clear();
                    if !self.f.no_busy {
                        self.status |= 1 << 22;
                    }
                }
                self.bytes.push(v as u8);
                if self.bytes.len() == 2 {
                    self.reg = v as u8;
                }
                let nack = self.f.nack_byte == Some(self.bytes.len() - 1);
                self.status = self.status & !(1 << 8) | (nack as u32) << 8 | if self.f.no_done { 0 } else { 1 << 9 };
            } else if bit(10) && bit(9) && !bit(12) && !bit(11) {
                // the last byte of a read, refused acknowledge: the byte comes up in the status
                self.reads.push((self.bytes[0] >> 1, self.reg));
                self.status = self.status & !0xff | self.f.read_byte as u32 | 1 << 9;
            } else if bit(11) || bit(13) {
                self.status = self.status & !(1 << 22) | if self.f.no_done { 0 } else { 1 << 9 };
                if bit(11) && self.bytes.len() == 3 {
                    self.done.push((self.bytes[0] >> 1, self.bytes[1], self.bytes[2]));
                }
                self.bytes.clear();
            }
        }
    }

    impl Io for Board {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            if pa == SLOT + 8 * 0x2740 {
                return self.ctl as u64;
            }
            if pa == SLOT + 8 * 0x2741 {
                return self.status as u64;
            }
            // the second word of either slot is not the register
            if pa == SLOT + 8 * 0x2740 + 4 || pa == SLOT + 8 * 0x2741 + 4 {
                return 0xdead_beef;
            }
            self.rec.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            if pa == PORT && bytes == 8 && (v >> 32) as u32 >> 14 & 0x3fff == 0x2740 && v >> 32 & 0x3fff == 1 {
                self.push(v as u32);
            } else {
                self.rec.io_write(pa, bytes, v);
            }
        }
        fn sync(&mut self) {}
    }

    impl Stall for Board {
        fn stall_us(&mut self, us: u32) {
            self.stalls += us as u64;
        }
    }

    fn win() -> Window {
        Window { base: BASE, lane: Lane::Through }
    }

    fn write(b: &mut Board, device: u8, reg: u8, value: u8) -> Result<(), ClockFailed> {
        TwoWire::option(win()).write_register(b, device, reg, value)
    }

    #[test]
    fn one_register_write_pushes_the_published_control_words() {
        let mut b = Board::new(Faults::default());
        write(&mut b, 0x26, 5, 0xa0).unwrap();
        assert_eq!(b.done, vec![(0x26, 5, 0xa0)]);
        // force idle, release, address (start, xfer, send), register, value, value with stop (xfer cleared)
        assert_eq!(b.pushes, vec![0x4000, 0, 0x134c, 0x1205, 0x12a0, 0x18a0]);
    }

    #[test]
    fn a_register_read_restarts_with_the_read_bit_and_takes_the_byte_from_the_status() {
        let mut b = Board::new(Faults { read_byte: 0x5a, ..Faults::default() });
        assert_eq!(TwoWire::option(win()).read_register(&mut b, 0x26, 7), Ok(0x5a));
        assert_eq!(b.reads, vec![(0x26, 7)]);
        // the read address byte, then the receive push with the refuse-acknowledge bit, then the stop alone
        let n = b.pushes.len();
        assert_eq!(b.pushes[n - 3] & 0xff, 0x4d);
        assert_eq!(b.pushes[n - 2] & (1 << 10 | 1 << 12), 1 << 10);
        assert_eq!(b.pushes[n - 1] & 1 << 11, 1 << 11);
    }

    #[test]
    fn a_read_the_device_does_not_acknowledge_ends_in_the_reset() {
        let mut b = Board::new(Faults { nack_byte: Some(0), ..Faults::default() });
        assert_eq!(TwoWire::option(win()).read_register(&mut b, 0x26, 7), Err(ClockFailed));
        assert!(b.reads.is_empty());
        assert_eq!(b.pushes.last(), Some(&0));
    }

    #[test]
    fn status_and_control_are_read_at_the_first_word_of_the_slot() {
        // the fake answers 0xdeadbeef at the second word, so a read there would make the write fail
        let mut b = Board::new(Faults::default());
        assert_eq!(write(&mut b, 0x58, 0, 1), Ok(()));
    }

    #[test]
    fn a_device_that_does_not_acknowledge_ends_in_the_reset() {
        for byte in 0..3 {
            let mut b = Board::new(Faults { nack_byte: Some(byte), ..Faults::default() });
            assert_eq!(write(&mut b, 0x26, 5, 1), Err(ClockFailed), "byte {byte}");
            assert!(b.done.is_empty());
            // stop routine (force stop set), then force idle alone, then the controller released
            let tail = &b.pushes[b.pushes.len() - 3..];
            assert_eq!(tail[0] & 1 << 13, 1 << 13, "byte {byte}");
            assert_eq!(&tail[1..], &[0x4000, 0], "byte {byte}");
        }
    }

    #[test]
    fn the_address_nack_leaves_the_stop_routine_with_the_busy_start_bits_cleared() {
        let mut b = Board::new(Faults { nack_byte: Some(0), ..Faults::default() });
        let _ = write(&mut b, 0x26, 5, 1);
        let n = b.pushes.len();
        // 0x124c is the shadow after the address push; the stop routine sets 13 and clears 14, 9, 8 and 11
        assert_eq!(b.pushes[n - 3], 0x304c);
    }

    #[test]
    fn a_done_flag_that_never_comes_gives_up_after_the_drivers_limit_and_resets() {
        let mut b = Board::new(Faults { no_done: true, ..Faults::default() });
        assert_eq!(write(&mut b, 0x26, 5, 1), Err(ClockFailed));
        // 800 passes of 100 us for the address byte, and the stop routine's own poll of 800
        assert!(b.stalls >= 800 * 100 && b.stalls < 3 * 800 * 100 + 200_000, "{}", b.stalls);
        assert_eq!(b.pushes.last(), Some(&0));
    }

    #[test]
    fn a_busy_flag_that_never_comes_up_fails_the_register_byte() {
        let mut b = Board::new(Faults { no_busy: true, ..Faults::default() });
        assert_eq!(write(&mut b, 0x26, 5, 1), Err(ClockFailed));
        assert!(b.done.is_empty());
        // 400 passes of 100 us waiting for busy
        assert!(b.stalls >= 400 * 100);
    }

    #[test]
    fn a_controller_that_never_idles_is_given_up_on_and_released() {
        let mut b = Board::new(Faults { nack_byte: Some(0), stuck_state: true, ..Faults::default() });
        assert_eq!(write(&mut b, 0x26, 5, 1), Err(ClockFailed));
        assert_eq!(b.pushes.last(), Some(&0));
        assert!(b.stalls >= IDLE_POLLS as u64 * 10);
    }

    #[test]
    fn each_part_has_its_two_wire_address_and_the_strap_picks_the_clock_part() {
        let all = [ClockPart::Pll26, ClockPart::Fs58, ClockPart::Dcd2, ClockPart::Dcd2Dac, ClockPart::Dcd2Dev17];
        assert_eq!(all.map(ClockPart::device), [0x26, 0x58, 0x5c, 0x1f, 0x17]);
        // board revision is strap bits 27:24
        assert_eq!(ClockPart::from_strap(0x0000_0000), ClockPart::Pll26);
        assert_eq!(ClockPart::from_strap(0xa0ff_ffff), ClockPart::Pll26);
        assert_eq!(ClockPart::from_strap(0x0100_0000), ClockPart::Fs58);
        assert_eq!(ClockPart::from_strap(0x2f00_0000), ClockPart::Fs58);
    }

    fn mode(words: &[(usize, u32)]) -> Vec<u8> {
        use crate::timing::tests::{entry, header, record};
        let mut r = record(4, 5);
        for &(off, v) in words {
            r[off..off + 4].copy_from_slice(&v.to_be_bytes());
        }
        let mut v = header(1);
        entry(&mut v, 60, &r, &[0, 1, 0, 0], &[0x8001, 2, 3, 4, 5]);
        v
    }

    #[test]
    fn a_mode_set_writes_the_first_clock_part_through_the_controller() {
        let mut words: Vec<(usize, u32)> = (0..8).map(|i| (at::CLOCK_A + 4 * i, 0xa0 + i as u32)).collect();
        words.push((at::WIDTH, 1280));
        let blob = mode(&words);
        let m = Modes::parse(&blob).unwrap().get(0).unwrap();
        let mut b = Board::new(Faults::default());
        assert_eq!(set_mode(&mut b, &win(), &m, ClockPart::Pll26, &mut TwoWire::option(win())), Ok(true));
        let want: Vec<_> = [(5, 0xa0), (4, 0xa1), (2, 0xa2), (3, 0xa3), (0, 0xa4), (1, 0xa5), (7, 0xa6), (6, 0xa7), (8, 90)].map(|(r, v)| (0x26, r, v)).into();
        assert_eq!(b.done, want);
        // the display writes went on after the clock part: the generator's first word follows the run bit
        assert!(b.rec.ops.iter().any(|o| matches!(o, Op::IoWrite { pa, .. } if *pa == PORT)));
    }

    #[test]
    fn a_clock_write_that_fails_skips_the_rest_and_the_set_goes_on() {
        let blob = mode(&[(at::WIDTH, 1280)]);
        let m = Modes::parse(&blob).unwrap().get(0).unwrap();
        let mut b = Board::new(Faults { nack_byte: Some(0), ..Faults::default() });
        assert_eq!(set_mode(&mut b, &win(), &m, ClockPart::Fs58, &mut TwoWire::option(win())), Ok(false));
        assert!(b.done.is_empty());
        // the display half still ran: 0x2481 = 1 is the first write after the clock settles
        let wrote = |hi: u32| b.rec.ops.iter().any(|o| matches!(o, Op::IoWrite { pa, v, .. } if *pa == PORT && (*v >> 32) as u32 == hi));
        assert!(wrote(0x3000_0001 | 0x2481 << 14));
    }

    #[test]
    fn the_digital_output_board_takes_its_writes_in_the_drivers_order() {
        let mut words: Vec<(usize, u32)> = vec![(at::WIDTH, 1280), (at::DCD_260, 187), (at::DCD_292, 0x15), (at::DCD_304, 19)];
        // 264 to 280: device 0x17's registers 0 to 4, and register 5 from the second byte of word 280
        words.extend([(264, 240), (268, 0x30), (272, 0x31), (276, 0x32), (280, 0x1234)]);
        let blob = mode(&words);
        let m = Modes::parse(&blob).unwrap().get(0).unwrap();
        let mut b = Board::new(Faults::default());
        assert_eq!(set_mode(&mut b, &win(), &m, ClockPart::Dcd2, &mut TwoWire::option(win())), Ok(true));
        // the strap reads 0, so the main part is the one at 0x26; its eight registers and the reset come first, then the card's DAC series
        assert_eq!(b.done.len(), 9 + 1051 + 8 + 2 + 4 + 7);
        assert_eq!(b.done[..2], [(0x26, 5, 0), (0x26, 4, 0)]);
        assert_eq!(b.done[9..12], [(0x1f, 3, 0), (0x1f, 5, 0x18), (0x1f, 4, 0)]);
        assert!(b.done[9..1060].iter().all(|w| w.0 == 0x1f));
        let want = [
            (0x5c, 0, 0), (0x5c, 1, 0), (0x5c, 2, 0x15), (0x5c, 3, 0), (0x5c, 4, 0), (0x5c, 5, 19), (0x5c, 6, 0), (0x5c, 7, 0),
            (0x1f, 5, 0), (0x1f, 6, 187),
            (0x1f, 3, 8), (0x1f, 1, 0), (0x1f, 2, 0), (0x1f, 3, 1),
            (0x17, 0, 240), (0x17, 1, 0x30), (0x17, 2, 0x31), (0x17, 3, 0x32), (0x17, 4, 0x34), (0x17, 5, 0x12), (0x17, 0x32, 7),
        ];
        assert_eq!(b.done[1060..], want);
    }

    #[test]
    fn register_0x32_is_left_alone_for_a_dual_head_record() {
        let blob = mode(&[(at::FLAGS, crate::timing::flag::DUAL_HEAD)]);
        let m = Modes::parse(&blob).unwrap().get(0).unwrap();
        assert_eq!(m.dcd2_tail().count(), 6);
        let blob = mode(&[]);
        assert_eq!(Modes::parse(&blob).unwrap().get(0).unwrap().dcd2_tail().last(), Some((0x32, 7)));
    }
}
