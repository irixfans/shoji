//! What an Express (GR2) board needs from the machine around it: the graphics reset and the retrace-latch clear, which
//! differ between the Indy and the Indigo2 (chips platforms/ip22/graphics-reset-and-retrace-latch.md). The board's own
//! start is `gr2`'s; this is only its two lines out of the board.
use cmd_core::Stall;
use ioc2::ioc::{port_config, Board, GEN_CONTROL, GEN_CONTROL_RETRACE_CLEAR_N, INT2_PORT_CONFIG};
use ip22hw::hw::Hw;
use mmio::Io;

/// The graphics slot and the first expansion slot, as the kernel's table probes them.
pub const GRAPHICS_SLOT: u64 = 0x1f00_0000;
pub const EXPANSION_SLOT: u64 = 0x1f40_0000;
/// MC `cpuctrl0` bit 10, the graphics reset (active low).
const MC_GRR: u32 = 1 << 10;
/// How long the reset is held low. The kernel's `Gr2Reset` holds 10 microseconds, the PROM 5.
const RESET_US: u32 = 10;

pub struct ExpressBus<H: Hw> {
    hw: H,
    board: Board,
    /// The slot's PORT_CONFIG reset and retrace-clear bits on an Indigo2.
    port: (u8, u8),
    count_hz: u32,
}

impl<H: Hw> ExpressBus<H> {
    /// The lines for the board at `base`. An Indy's expansion slot has no known reset or latch line, so it gets none.
    pub fn new(hw: H, board: Board, base: u64, count_hz: u32) -> Option<Self> {
        let port = match (board, base) {
            (_, GRAPHICS_SLOT) => (port_config::SG_RESET_N, port_config::CLR_SG_RETRACE_N),
            (Board::Indigo2, EXPANSION_SLOT) => (port_config::S0_RESET_N, port_config::CLR_S0_RETRACE_N),
            _ => return None,
        };
        Some(ExpressBus { hw, board, port, count_hz })
    }

    /// Clears `bits` of the byte at `addr`, flushes, and sets them again, the read-modify-write pair the shipped handlers use.
    fn pulse_byte(&mut self, addr: u32, bits: u8, hold_us: u32) {
        let v = self.hw.read8(addr);
        self.hw.write8(addr, v & !bits);
        self.hw.sync();
        if hold_us != 0 {
            self.stall_us(hold_us);
        }
        let v = self.hw.read8(addr);
        self.hw.write8(addr, v | bits);
    }
}

/// One diagnostic line on serial channel B: the Express board's screen is dark when its head is refused, so this is the only place
/// the reason shows.
pub fn say<H: Io>(h: &mut H, why: core::fmt::Arguments<'_>) {
    struct Serial<'a, H: Io>(&'a mut H);
    impl<H: Io> core::fmt::Write for Serial<'_, H> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            s.bytes().for_each(|c| ioc2::ioc::scc_put(self.0, c));
            Ok(())
        }
    }
    let _ = core::fmt::Write::write_fmt(&mut Serial(h), format_args!("[ip22] {why}\r\n"));
}

impl<H: Hw> Io for ExpressBus<H> {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.hw.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.hw.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.hw.sync()
    }
}

impl<H: Hw> Stall for ExpressBus<H> {
    fn stall_us(&mut self, us: u32) {
        let ticks = (u64::from(self.count_hz) * u64::from(us) / 1_000_000) as u32;
        let t0 = self.hw.count();
        while self.hw.count().wrapping_sub(t0) < ticks {}
    }
}

impl<H: Hw> gr2::bringup::Bus for ExpressBus<H> {
    /// An Indy resets the board through the MC; an Indigo2 through the slot's PORT_CONFIG bit, and leaves the MC alone.
    fn graphics_reset(&mut self) {
        match self.board {
            Board::Indy => {
                let v = mc::read(&mut self.hw, mc::CPUCTRL0);
                mc::write(&mut self.hw, mc::CPUCTRL0, v & !MC_GRR);
                self.hw.sync();
                self.stall_us(RESET_US);
                let v = mc::read(&mut self.hw, mc::CPUCTRL0);
                mc::write(&mut self.hw, mc::CPUCTRL0, v | MC_GRR);
            }
            Board::Indigo2 => self.pulse_byte(INT2_PORT_CONFIG, self.port.0, RESET_US),
        }
    }

    /// The latch clears on a low then high pulse of one bit: the slot's PORT_CONFIG bit on an Indigo2, IOC2 general control bit 0 on an Indy.
    fn retrace_latch_pulse(&mut self) {
        match self.board {
            Board::Indy => self.pulse_byte(GEN_CONTROL, GEN_CONTROL_RETRACE_CLEAR_N, 0),
            Board::Indigo2 => self.pulse_byte(INT2_PORT_CONFIG, self.port.1, 0),
        }
    }

    fn note(&mut self, why: core::fmt::Arguments<'_>) {
        say(&mut self.hw, why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gr2::bringup::Bus;
    use ip22hw::map::MC;
    use ip22hw::rec::{Op, Recorder};

    fn rec() -> Recorder {
        // a Count that moves, so a stall ends
        let mut r = Recorder::new();
        r.count_step = 1000;
        r
    }

    fn bus(board: Board, base: u64, r: Recorder) -> ExpressBus<Recorder> {
        ExpressBus::new(r, board, base, 100_000_000).unwrap()
    }

    #[test]
    fn an_indy_resets_the_board_with_mc_bit_10_and_leaves_the_other_bits() {
        let mut r = rec();
        r.set(32, MC, 0x0004_2412);
        let mut b = bus(Board::Indy, GRAPHICS_SLOT, r);
        b.graphics_reset();
        assert_eq!(b.hw.writes32(), [(MC, 0x0004_2012), (MC, 0x0004_2412)]);
        let sync = b.hw.ops.iter().position(|o| *o == Op::Sync).unwrap();
        let low = b.hw.ops.iter().position(|o| *o == Op::Write32(MC, 0x0004_2012)).unwrap();
        assert!(low < sync, "the first store is flushed before the hold");
        assert!(b.hw.writes8().is_empty(), "the Indy's reset touches nothing but the MC");
    }

    #[test]
    fn an_indigo2_resets_the_graphics_slot_through_port_config_and_never_the_mc() {
        let mut r = rec();
        r.set(8, INT2_PORT_CONFIG, 0x1f);
        let mut b = bus(Board::Indigo2, GRAPHICS_SLOT, r);
        b.graphics_reset();
        assert_eq!(b.hw.writes8(), [(INT2_PORT_CONFIG, 0x1d), (INT2_PORT_CONFIG, 0x1f)]);
        assert!(b.hw.writes32().is_empty());
    }

    #[test]
    fn the_expansion_slot_uses_its_own_bits_on_an_indigo2_and_has_no_lines_on_an_indy() {
        let mut r = rec();
        r.set(8, INT2_PORT_CONFIG, 0x1f);
        let mut b = bus(Board::Indigo2, EXPANSION_SLOT, r);
        b.graphics_reset();
        b.retrace_latch_pulse();
        assert_eq!(b.hw.writes8(), [(INT2_PORT_CONFIG, 0x1b), (INT2_PORT_CONFIG, 0x1f), (INT2_PORT_CONFIG, 0x0f), (INT2_PORT_CONFIG, 0x1f)]);
        assert!(ExpressBus::new(rec(), Board::Indy, EXPANSION_SLOT, 100_000_000).is_none());
        assert!(ExpressBus::new(rec(), Board::Indigo2, 0x1f60_0000, 100_000_000).is_none());
    }

    #[test]
    fn the_retrace_latch_is_pulsed_low_then_high_on_the_machines_own_bit() {
        let mut r = rec();
        r.set(8, INT2_PORT_CONFIG, 0x17);
        let mut b = bus(Board::Indigo2, GRAPHICS_SLOT, r);
        b.retrace_latch_pulse();
        assert_eq!(b.hw.writes8(), [(INT2_PORT_CONFIG, 0x17 & !0x08), (INT2_PORT_CONFIG, 0x17 | 0x08)]);
        let mut r = rec();
        r.set(8, GEN_CONTROL, 0xfe);
        let mut b = bus(Board::Indy, GRAPHICS_SLOT, r);
        b.retrace_latch_pulse();
        assert_eq!(b.hw.writes8(), [(GEN_CONTROL, 0xfe), (GEN_CONTROL, 0xff)]);
    }

    #[test]
    fn a_note_goes_out_channel_b_as_a_line() {
        use ioc2::ioc::{SCC_B_CMD, SCC_B_DATA};
        let mut r = rec();
        r.set(8, SCC_B_CMD, 0x04);
        let mut b = bus(Board::Indigo2, GRAPHICS_SLOT, r);
        b.note(format_args!("Express board refused: {:?}", 7));
        let sent: std::vec::Vec<u8> = b.hw.writes8().into_iter().filter(|&(a, _)| a == SCC_B_DATA).map(|(_, v)| v).collect();
        assert_eq!(sent, b"[ip22] Express board refused: 7\r\n");
    }

    #[test]
    fn the_reset_holds_for_its_microseconds_of_count_and_a_latch_pulse_does_not_wait() {
        let mut r = rec();
        r.set(8, INT2_PORT_CONFIG, 0x1f);
        let mut b = bus(Board::Indigo2, GRAPHICS_SLOT, r);
        b.graphics_reset();
        // 10 us at 100 MHz is 1000 ticks and Count moves 1000 a read: the stall takes a start read and one more
        assert_eq!(b.hw.count, 2000);
        b.retrace_latch_pulse();
        assert_eq!(b.hw.count, 2000, "a latch pulse reads no Count");
    }
}
