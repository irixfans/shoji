//! One mode set, in the order IRIX's board manager follows for a plain (not externally synchronised) timing: odsy
//! `devices/display/README.md`, "The order of one mode set", steps 1 to 13. Writes are 64-bit display-FIFO stores (header, data).
//! A level wait that times out abandons the set with whatever was written left on the board, as the shipped driver does.
use crate::timing::{at, Mode, Refusal, DCD2_SETTLE_US};
use crate::Window;
use cmd_core::Stall;
use mmio::Io;
use odsy_defs::board::{strap::board_rev, BOARD_DISPLAY_FIFO_PORT, BOARD_FLAG_INTR_ENABLE, BOARD_LEVELS_STRAPS};
use odsy_defs::display::{aux_ctl, cmap_unit_ctl, cursor_ctl, dac_ctl, datapath_ctl, frame_table, gen_sync_detect, genlock_ctl, line_table};
use odsy_defs::display::{vtg_chan_en, vtg_ctl, vtg_init_state};
use odsy_defs::pbj::{dcb_ctl, hif_ctl, scan_cfg_a, scan_cfg_b, scan_cfg_c, scan_height, scan_width};

/// Display registers are read back through the window at board +0x220000, a doubleword per address, the data in the low word.
pub(crate) const READBACK: u32 = 0x22_0000;
/// A poll bound of one second at a microsecond a poll; the shipped driver's own bounds are not published.
const LEVEL_POLLS: u32 = 1_000_000;
/// Step 5: the clock settles for 100 ms.
const CLOCK_SETTLE_US: u32 = 100_000;
/// Halfwords sent between waits for an empty display FIFO: "every 64 entries".
const WAIT_EVERY_DWORDS: usize = 16;
/// Bit 31 of the flag-interrupt enable word, which the loader sets or clears by the genlock enable (step 13).
const FLAG_BIT31: u32 = 1 << 31;

/// The two clock parts a board carries (README, "Programmable clock, I2C"): which one a board has is the board record's variant
/// word, whose source is not established, so the caller names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockPart {
    /// Two-wire address 0x26, registers written 5, 4, 2, 3, 0, 1, 7, 6 and then 8 = 90 (reset).
    Pll26,
    /// Address 0x58, registers 0 to 7.
    Fs58,
    /// The digital-output board's part (board halfword 298 = 3), loaded as `odsy_LoadDCD2Regs` does ([`Mode::dcd2_writes`]). The loader
    /// passing the record to that helper is established; whether it replaces or follows the 0x26 and 0x58 writes is not.
    Dcd2,
    /// The same board's device at 0x1f, which takes registers 5 and 6 after the pause.
    Dcd2Dac,
    /// The same board's device at 0x17, written last ([`Mode::dcd2_tail`]).
    Dcd2Dev17,
}

impl ClockPart {
    /// The part's seven-bit two-wire address (odsy `devices/pbj/i2c-controller.md`).
    pub const fn device(self) -> u8 {
        match self {
            ClockPart::Pll26 => 0x26,
            ClockPart::Fs58 => 0x58,
            ClockPart::Dcd2 => 0x5c,
            ClockPart::Dcd2Dac => 0x1f,
            ClockPart::Dcd2Dev17 => 0x17,
        }
    }

    /// The part a board without the digital-output option carries, from the strap word's board revision: 0 the first, anything else the
    /// second (inferred: the kernel picks by its variant word, and that word being this nibble is a reading of the strap decode).
    pub fn from_strap(strap: u32) -> Self {
        if board_rev::get(strap) == 0 { ClockPart::Pll26 } else { ClockPart::Fs58 }
    }

    /// [`ClockPart::from_strap`] of the word the board holds.
    pub fn of_board<B: Io>(b: &mut B, win: &Window) -> Self {
        Self::from_strap(win.rd(b, BOARD_LEVELS_STRAPS))
    }
}

/// Reset value for the 0x26 part's register 8 (README step 4).
pub const PLL26_RESET: (u8, u8) = (8, 90);

/// The clock part's two-wire write: one register, one byte. The failure is the transfer's, not a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockFailed;

pub trait ClockPort {
    /// Whether a mode set can change the pixel clock at all. A mode is only offered when it can.
    const PROGRAMMABLE: bool;

    fn write<B: Io + Stall>(&mut self, b: &mut B, part: ClockPart, reg: u8, value: u8) -> Result<(), ClockFailed>;
}

/// A port that cannot program the clock: a mode is refused rather than set with the pixel clock unchanged.
pub struct NoClockPort;

impl ClockPort for NoClockPort {
    const PROGRAMMABLE: bool = false;

    fn write<B: Io + Stall>(&mut self, _b: &mut B, _part: ClockPart, _reg: u8, _value: u8) -> Result<(), ClockFailed> {
        Err(ClockFailed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeError {
    /// Nothing was written: the mode or the port cannot be set.
    Refused(Refusal),
    /// The clock port cannot change the pixel clock.
    NoClockPort,
    /// A display FIFO wait ran out (the shipped driver returns 16). The board is left part-written; reset and start again.
    Timeout,
}

pub(crate) fn dbe<B: Io>(b: &mut B, win: &Window, addr: u64, v: u32) {
    win.wr64(b, BOARD_DISPLAY_FIFO_PORT, 0x3000_0001 | ((addr as u32) << 14), v);
}

fn readback<B: Io>(b: &mut B, win: &Window, addr: u64) -> u32 {
    win.rd(b, READBACK + addr as u32 * 8 + 4)
}

/// Waits until the display FIFO holds `most` entries or fewer.
pub(crate) fn level<B: Io + Stall>(b: &mut B, win: &Window, most: u32) -> Result<(), ModeError> {
    for _ in 0..LEVEL_POLLS {
        if win.rd(b, BOARD_LEVELS_STRAPS) & 0x7f <= most {
            return Ok(());
        }
        b.stall_us(1);
    }
    Err(ModeError::Timeout)
}

pub(crate) fn delay<B: Stall>(b: &mut B, mut us: u32) {
    // Stall impls cap a single call
    while us > 0 {
        let n = us.min(1000);
        b.stall_us(n);
        us -= n;
    }
}

/// Sends `n` 16-bit entries as one block at display address `addr`: a header word, the entries two to a word (the even one low),
/// and zero halfwords to fill the last doubleword, as the zeroed buffers the shipped driver sends from do.
fn send_block<B: Io + Stall>(b: &mut B, win: &Window, addr: u64, n: usize, entry: impl Fn(usize) -> u16) -> Result<(), ModeError> {
    let count = n.div_ceil(2);
    let header = 0x3000_0000 | ((addr as u32) << 14) | count as u32;
    let get = |i: usize| if i < n { entry(i) as u32 } else { 0 };
    let word = |k: usize| if k == 0 { header } else if k <= count { get(2 * (k - 1)) | get(2 * (k - 1) + 1) << 16 } else { 0 };
    for d in 0..(1 + count).div_ceil(2) {
        if d % WAIT_EVERY_DWORDS == 0 {
            level(b, win, 0)?;
        }
        win.wr64(b, BOARD_DISPLAY_FIFO_PORT, word(2 * d), word(2 * d + 1));
    }
    Ok(())
}

/// Writes the registers in order, stopping at the first failure.
fn write_clock<B: Io + Stall, C: ClockPort>(b: &mut B, clock: &mut C, part: ClockPart, regs: impl IntoIterator<Item = (u8, u8)>) -> bool {
    regs.into_iter().all(|(reg, v)| clock.write(b, part, reg, v).is_ok())
}

/// Sets `mode`. Returns whether the clock part took all its writes: a failed write skips the rest and the set goes on, as the
/// shipped driver's does.
pub fn set_mode<B: Io + Stall, C: ClockPort>(b: &mut B, win: &Window, mode: &Mode, part: ClockPart, clock: &mut C) -> Result<bool, ModeError> {
    mode.check().map_err(ModeError::Refused)?;
    if !C::PROGRAMMABLE {
        return Err(ModeError::NoClockPort);
    }
    let w = |off| mode.word(off);

    // 1. the board's lock and semaphore are the video port's serial calls; the FIFO drains
    level(b, win, 0)?;

    // 2. clock-speed codes: 0x2b00, then the host-interface word with both selects and the run bit clear
    dbe(b, win, dcb_ctl::OFFSET, w(at::DCB_CLOCK) & 7);
    let mut hif = readback(b, win, hif_ctl::OFFSET);
    hif = hif_ctl::clock_sel_a::set(hif, w(at::DDC_CLOCK) & 7);
    hif = hif_ctl::clock_sel_b::set(hif, w(at::I2C_CLOCK) & 7);
    hif = hif_ctl::clock_run::set(hif, 0);
    dbe(b, win, hif_ctl::OFFSET, hif);

    // 3. the genlock word is cleared before the clock changes
    dbe(b, win, genlock_ctl::OFFSET, 0);

    // 4. the clock part: a failed write skips the rest, including the reset
    let mut clock_ok;
    if part == ClockPart::Dcd2 {
        // odsy_LoadDCD2Regs' order. Unknown, so not written: the bodies of odsy_initDCD2DAC (before the first group) and
        // odsy_reconfigDCD2FPLD (before the last), which the page does not publish beyond device 0x1f register 3 = 0.
        let (first, last) = mode.dcd2_writes();
        clock_ok = write_clock(b, clock, ClockPart::Dcd2, first);
        if clock_ok {
            delay(b, DCD2_SETTLE_US);
            clock_ok = write_clock(b, clock, ClockPart::Dcd2Dac, last) && write_clock(b, clock, ClockPart::Dcd2Dev17, mode.dcd2_tail());
        }
    } else {
        let regs = mode.clock(part == ClockPart::Fs58);
        let reset = (part == ClockPart::Pll26).then_some(PLL26_RESET);
        clock_ok = write_clock(b, clock, part, regs.into_iter().chain(reset));
    }

    // 5. the clock settles
    delay(b, CLOCK_SETTLE_US);
    level(b, win, 13)?;

    // 6. the clock runs: the run bit, then the generator's first word
    dbe(b, win, hif_ctl::OFFSET, hif_ctl::clock_run::set(hif, 1));
    dbe(b, win, vtg_ctl::OFFSET, 1);

    // 7. clear both table areas, then send the mode's tables
    send_block(b, win, frame_table::OFFSET, 256, |_| 0)?;
    send_block(b, win, line_table::OFFSET, 2048, |_| 0)?;
    send_block(b, win, frame_table::OFFSET, mode.frame_entries(), |i| mode.frame_entry(i))?;
    send_block(b, win, line_table::OFFSET, mode.line_entries(), |i| mode.line_entry(i))?;

    // 8. scan-out size and the interlace, second-channel and field-sequential words (dual-head is refused, so the second-channel flag is 0)
    level(b, win, 15)?;
    level(b, win, 3)?;
    dbe(b, win, scan_width::OFFSET, w(at::WIDTH));
    dbe(b, win, scan_height::OFFSET, w(at::HEIGHT));
    dbe(b, win, scan_cfg_a::OFFSET, w(at::FLAGS) & 3);
    dbe(b, win, scan_cfg_b::OFFSET, 0);
    dbe(b, win, scan_cfg_c::OFFSET, w(at::FLAGS) & 0x20);
    dbe(b, win, cmap_unit_ctl::OFFSET, w(at::FLAGS) & 0x20);

    // 9. the cursor-control mirror (always 0 here: setup writes 0 and nothing sets the cursor), then the DAC, data-path and state words
    dbe(b, win, cursor_ctl::OFFSET, 0);
    level(b, win, 1)?;
    dbe(b, win, dac_ctl::OFFSET, w(at::DAC_CONTROL));
    let dp = w(at::DATA_PATH);
    dbe(b, win, datapath_ctl::OFFSET, if dp & 0x40 != 0 { dp | 0x80 } else { dp });
    dbe(b, win, aux_ctl::OFFSET, w(at::SM_CONTROL));

    // 10. the twelve genlock detector words (the record's own copy of word 224 is zero: genlock is refused)
    for i in 0..at::GENLOCK_WORDS {
        dbe(b, win, gen_sync_detect::OFFSET + i as u64, w(at::GENLOCK + 4 * i));
    }

    // 11. plain timing. Bit 6 of the generator word stays clear: only the external-sync path, which is refused, sets it.
    level(b, win, 13)?;
    dbe(b, win, vtg_ctl::OFFSET, w(at::VTG_CONTROL) & !0x40);
    dbe(b, win, vtg_init_state::OFFSET, w(at::VTG_INIT));
    let chan = readback(b, win, vtg_chan_en::OFFSET);
    dbe(b, win, vtg_chan_en::OFFSET, (w(at::VTG_CHAN_EN) & !0x20) | (chan & 0x20));

    // 13. (12 is the external-sync form.) Without genlock the flag-enable word's bit 31 is cleared and the genlock word stays 0.
    level(b, win, 15)?;
    let flags = win.rd(b, BOARD_FLAG_INTR_ENABLE);
    win.wr(b, BOARD_FLAG_INTR_ENABLE, flags & !FLAG_BIT31);
    Ok(clock_ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::tests::{entry, header, record};
    use crate::timing::{flag, Modes};
    use mmio::rec::{Op, Recorder};
    use mmio::Lane;
    use std::vec;
    use std::vec::Vec;

    const BASE: u64 = 0x1_0000_0000;
    const PORT: u64 = BASE + 0x400000;
    const LEVELS: u64 = BASE + 0x106c;
    const FLAGS_EN: u64 = BASE + 0x1034;
    /// Where the fake clock port logs a write, so it sits in the recorder's order with the display stores.
    const CLOCK_LOG: u64 = 0xc10c_0000;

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

    struct Port {
        fail_at: Option<usize>,
        calls: usize,
    }

    impl ClockPort for Port {
        const PROGRAMMABLE: bool = true;

        fn write<B: Io + Stall>(&mut self, b: &mut B, part: ClockPart, reg: u8, value: u8) -> Result<(), ClockFailed> {
            self.calls += 1;
            if self.fail_at == Some(self.calls) {
                return Err(ClockFailed);
            }
            b.io_write(CLOCK_LOG, 4, (part as u64) << 16 | (reg as u64) << 8 | value as u64);
            Ok(())
        }
    }

    fn port() -> Port {
        Port { fail_at: None, calls: 0 }
    }

    fn board() -> Board {
        let mut r = Recorder::new();
        r.regs.insert(LEVELS, 0);
        Board(r)
    }

    fn win() -> Window {
        Window { base: BASE, lane: Lane::Through }
    }

    fn readback(addr: u64) -> u64 {
        BASE + 0x22_0000 + addr * 8 + 4
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Ev {
        /// A single display register store: address, data.
        Reg(u32, u32),
        /// A block: address and the data words after the header.
        Block(u32, Vec<u32>),
        /// A clock port write: part, register, value.
        Clock(u8, u8, u8),
        Flags(u32),
    }

    /// The recorder's stores as events. The port takes one 64-bit store, the first word of the stream in its high half.
    fn events(b: &Board) -> Vec<Ev> {
        enum St {
            Header,
            Data { addr: u32, left: usize, got: Vec<u32>, single: bool, pad: bool },
            Pad,
        }
        let mut out = Vec::new();
        let mut st = St::Header;
        for op in &b.0.ops {
            let Op::IoWrite { pa, v, .. } = *op else { continue };
            match pa {
                PORT => {
                    for w in [(v >> 32) as u32, v as u32] {
                        st = match std::mem::replace(&mut st, St::Header) {
                            St::Header => {
                                assert_eq!(w >> 28, 3, "header {w:#x}");
                                let count = (w & 0x3fff) as usize;
                                St::Data { addr: (w >> 14) & 0x3fff, left: count, got: Vec::new(), single: count == 1, pad: (1 + count) % 2 == 1 }
                            }
                            St::Data { addr, left, mut got, single, pad } => {
                                got.push(w);
                                if left > 1 {
                                    St::Data { addr, left: left - 1, got, single, pad }
                                } else {
                                    out.push(if single { Ev::Reg(addr, got[0]) } else { Ev::Block(addr, got) });
                                    if pad { St::Pad } else { St::Header }
                                }
                            }
                            St::Pad => {
                                assert_eq!(w, 0, "pad word");
                                St::Header
                            }
                        };
                    }
                }
                CLOCK_LOG => out.push(Ev::Clock((v >> 16) as u8, (v >> 8) as u8, v as u8)),
                FLAGS_EN => out.push(Ev::Flags(v as u32)),
                _ => {}
            }
        }
        assert!(matches!(st, St::Header), "a block was cut short");
        out
    }

    fn mode_with(words: &[(usize, u32)], frame: &[u16], line: &[u16]) -> Vec<u8> {
        let mut r = record(frame.len(), line.len());
        for &(off, v) in words {
            r[off..off + 4].copy_from_slice(&v.to_be_bytes());
        }
        let mut v = header(1);
        entry(&mut v, 60, &r, frame, line);
        v
    }

    const FRAME: [u16; 4] = [0, 1, 0, 0];
    const LINE: [u16; 5] = [0x8001, 2, 3, 4, 5];

    fn full() -> Vec<u8> {
        let mut words = vec![
            (at::VTG_CONTROL, 0x1f0),
            (at::VTG_INIT, 0x11),
            (at::VTG_CHAN_EN, 0x3f_ffff),
            (at::GENLOCK_CONTROL, 0x77),
            (at::DAC_CONTROL, 4),
            (at::DATA_PATH, 0x306),
            (at::SM_CONTROL, 0x1020_0000),
            (at::WIDTH, 1024),
            (at::HEIGHT, 768),
            (at::FLAGS, flag::INTERLACED | flag::FIELD_SEQUENTIAL),
            (at::DCB_CLOCK, 9),
            (at::DDC_CLOCK, 5),
            (at::I2C_CLOCK, 3),
        ];
        words.extend((0..12).map(|i| (at::GENLOCK + 4 * i, 0xa000 + i as u32)));
        words.extend((0..8).map(|i| (at::CLOCK_A + 4 * i, 0x100 + 0xa0 + i as u32)));
        words.extend((0..8).map(|i| (at::CLOCK_B + 4 * i, 0xb0 + i as u32)));
        mode_with(&words, &FRAME, &LINE)
    }

    fn run(blob: &[u8], part: ClockPart, b: &mut Board, p: &mut Port) -> Result<bool, ModeError> {
        let m = Modes::parse(blob).unwrap().get(0).unwrap();
        set_mode(b, &win(), &m, part, p)
    }

    #[test]
    fn a_plain_mode_is_set_in_the_published_order() {
        let mut b = board();
        b.0.regs.insert(readback(0x2700), 0x0004_0abc | 0x0007_f000);
        b.0.regs.insert(readback(0x2483), 0x20);
        b.0.regs.insert(FLAGS_EN, 0xffff_ffff);
        let blob = full();
        assert_eq!(run(&blob, ClockPart::Pll26, &mut b, &mut port()), Ok(true));
        // step 2: 0x2700 keeps the read-back's other bits, takes the selects (DDC 5 in 14:12, I2C 3 in 17:15), run bit clear
        let hif = (0x0004_0abc | 0x0007_f000) & !(0x7 << 12) & !(0x7 << 15) & !(1 << 18) | 5 << 12 | 3 << 15;
        let mut want = vec![Ev::Reg(0x2b00, 1), Ev::Reg(0x2700, hif), Ev::Reg(0x27cc, 0)];
        want.extend([(5, 0xa0), (4, 0xa1), (2, 0xa2), (3, 0xa3), (0, 0xa4), (1, 0xa5), (7, 0xa6), (6, 0xa7), (8, 90)].map(|(r, v)| Ev::Clock(0, r, v)));
        want.extend([Ev::Reg(0x2700, hif | 1 << 18), Ev::Reg(0x2481, 1)]);
        want.push(Ev::Block(0x2400, vec![0; 128]));
        want.push(Ev::Block(0x2000, vec![0; 1024]));
        want.push(Ev::Block(0x2400, vec![0x0001_0000, 0]));
        want.push(Ev::Block(0x2000, vec![0x0002_8001, 0x0004_0003, 5]));
        want.extend([Ev::Reg(0x2802, 1024), Ev::Reg(0x2803, 768), Ev::Reg(0x2804, 1), Ev::Reg(0x2805, 0), Ev::Reg(0x2806, 0x20), Ev::Reg(0x2929, 0x20)]);
        want.extend([Ev::Reg(0x2581, 0), Ev::Reg(0x26c0, 4), Ev::Reg(0x2600, 0x306), Ev::Reg(0x2680, 0x1020_0000)]);
        want.extend((0..12).map(|i| Ev::Reg(0x27c0 + i, 0xa000 + i)));
        // step 11: bit 6 of the generator word is dropped, channel enable bit 5 comes from the read-back copy
        want.extend([Ev::Reg(0x2481, 0x1b0), Ev::Reg(0x2482, 0x11), Ev::Reg(0x2483, 0x3f_ffff & !0x20 | 0x20)]);
        want.push(Ev::Flags(0x7fff_ffff));
        assert_eq!(events(&b), want);
    }

    #[test]
    fn the_second_part_takes_registers_in_order_and_no_reset() {
        let mut b = board();
        run(&full(), ClockPart::Fs58, &mut b, &mut port()).unwrap();
        let clock: Vec<_> = events(&b).into_iter().filter(|e| matches!(e, Ev::Clock(..))).collect();
        assert_eq!(clock, (0..8).map(|r| Ev::Clock(1, r, 0xb0 + r)).collect::<Vec<_>>());
    }

    #[test]
    fn the_digital_output_part_takes_its_three_groups_in_order_with_the_builders_zeros() {
        let mut b = board();
        let blob = mode_with(&[(260, 187), (288, 64), (292, 3), (304, 19), (308, 142)], &FRAME, &LINE);
        assert_eq!(run(&blob, ClockPart::Dcd2, &mut b, &mut port()), Ok(true));
        let clock: Vec<_> = events(&b).into_iter().filter(|e| matches!(e, Ev::Clock(..))).collect();
        // the first eight and the last two go to different devices; the record has no words 264 to 280 (all zero), so the tail is zeros and 0x32 = 7
        let want = [(2, 0, 0), (2, 1, 64), (2, 2, 3), (2, 3, 0), (2, 4, 0), (2, 5, 19), (2, 6, 142), (2, 7, 0), (3, 5, 0), (3, 6, 187)];
        let tail = [(4, 0, 0), (4, 1, 0), (4, 2, 0), (4, 3, 0), (4, 4, 0), (4, 5, 0), (4, 0x32, 7)];
        assert_eq!(clock, want.into_iter().chain(tail).map(|(p, r, v)| Ev::Clock(p, r, v)).collect::<Vec<_>>());
        // a failure in the first eight skips the pause and the last two
        let mut p = Port { fail_at: Some(4), calls: 0 };
        assert_eq!(run(&blob, ClockPart::Dcd2, &mut board(), &mut p), Ok(false));
        assert_eq!(p.calls, 4);
    }

    #[test]
    fn data_path_bit_6_sets_bit_7_and_the_channel_enable_bit_5_is_the_boards() {
        let mut b = board();
        let blob = mode_with(&[(at::DATA_PATH, 0x40), (at::VTG_CHAN_EN, 0x20)], &FRAME, &LINE);
        run(&blob, ClockPart::Pll26, &mut b, &mut port()).unwrap();
        let e = events(&b);
        assert!(e.contains(&Ev::Reg(0x2600, 0xc0)));
        // the board's copy has bit 5 clear, and that wins over the record's
        assert!(e.contains(&Ev::Reg(0x2483, 0)));
    }

    #[test]
    fn a_failed_clock_write_skips_the_rest_and_the_set_goes_on() {
        let mut b = board();
        let mut p = Port { fail_at: Some(3), calls: 0 };
        assert_eq!(run(&full(), ClockPart::Pll26, &mut b, &mut p), Ok(false));
        let e = events(&b);
        assert_eq!(e.iter().filter(|e| matches!(e, Ev::Clock(..))).count(), 2);
        assert_eq!(p.calls, 3);
        assert!(e.contains(&Ev::Reg(0x2481, 1)) && e.contains(&Ev::Reg(0x2483, 0x3f_ffff & !0x20)));
    }

    #[test]
    fn a_refused_mode_and_a_port_that_cannot_program_the_clock_write_nothing() {
        let blob = mode_with(&[(at::SYNC_MODE, -2i32 as u32)], &FRAME, &LINE);
        let mut b = board();
        assert_eq!(run(&blob, ClockPart::Pll26, &mut b, &mut port()), Err(ModeError::Refused(Refusal::ExternalSync)));
        let mut b2 = board();
        let ok = full();
        let m_ok = Modes::parse(&ok).unwrap().get(0).unwrap();
        assert_eq!(set_mode(&mut b2, &win(), &m_ok, ClockPart::Pll26, &mut NoClockPort), Err(ModeError::NoClockPort));
        assert!(b.0.ops.is_empty());
        assert!(b2.0.ops.is_empty());
    }

    #[test]
    fn a_level_wait_that_runs_out_abandons_the_set() {
        let mut b = board();
        // the first wait (level 0) passes, the clock settle's (level 13) never does
        b.0.regs.insert(LEVELS, 0x7f);
        b.0.queue(LEVELS, 0);
        assert_eq!(run(&full(), ClockPart::Pll26, &mut b, &mut port()), Err(ModeError::Timeout));
        let e = events(&b);
        // everything up to the wait was written, nothing after
        assert_eq!(e.last(), Some(&Ev::Clock(0, 8, 90)));
        assert!(!e.contains(&Ev::Reg(0x2481, 1)));
    }

    #[test]
    fn a_block_waits_for_an_empty_fifo_every_sixteen_doublewords() {
        let mut b = board();
        // 126 entries: header + 63 words = 32 doublewords, so waits before doublewords 0 and 16
        send_block(&mut b, &win(), 0x2000, 126, |i| i as u16).unwrap();
        let ops = &b.0.ops;
        let waits: Vec<usize> = (0..ops.len()).filter(|&i| matches!(ops[i], Op::IoRead { pa, .. } if pa == LEVELS)).collect();
        assert_eq!(waits.len(), 2);
        let stores = |lo: usize, hi: usize| ops[lo..hi].iter().filter(|o| matches!(o, Op::IoWrite { pa, .. } if *pa == PORT)).count();
        assert_eq!(stores(0, waits[1]), 16);
        assert_eq!(stores(waits[1], ops.len()), 16);
    }
}
