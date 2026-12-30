//! The text-mode start as data: the order the vendor kernel and PROM start a board, one entry per store or small
//! run of stores, executed by [`text_start`]. The clock load is the one part that differs by revision (a 17-byte table
//! below 4, a 56-bit serial word from 4 up); the rest is shared. Values that depend on the board or on the user's
//! files are [`Val`]s and [`Data`]; everything else is a number from the gr2 repository's pages.
use crate::image::Image;
use crate::load;
use crate::probe::{xmap5_chip, Board, Unsupported};
use crate::timing::Rate;
use crate::token::data_port;
use crate::Window;
use cmd_core::{Stall, Wait};
use gr2_defs::{bt457, clock, ge7, hq2, vc1_express as vc1, xmap5};
use mmio::Io;

/// What the board needs from its host beyond the window: the MC graphics reset and the INT2 retrace latch.
pub trait Bus: Io + Stall {
    /// MC `cpuctrl0` bit 10 low for 10 us, then high.
    fn graphics_reset(&mut self);
    /// INT2's retrace latch clear: bit 3 of its port byte cleared, then set.
    fn retrace_latch_pulse(&mut self);
    /// Why a start or a draw stopped, for the host to show (the HAL writes it to its serial console); dropped by default.
    fn note(&mut self, _why: core::fmt::Arguments<'_>) {}
}

/// A value the board or the media decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Val {
    Lit(u32),
    /// The engine count, with bit 4 also set at 8.
    NumGe,
    Class,
    Width,
    WidthM1,
    HeightM1,
    /// Clock select below revision 4: 2 for monitor code 1, else 1.
    ClockSel,
    /// `port0` from revision 4 up: 7, or 0x47 on a second graphics board (`Data::second_board`).
    Port0Late,
    /// VC1 frame table pointer: 0x800 below 1026 wide, else 0x900.
    FrameTable,
    /// Start of VC1's display-ID table: it ends at 0x1300, so it begins two bytes a line below that.
    DidStart,
    /// End of VC1's display-ID table.
    DidEnd,
}

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Reset,
    LatchPulse,
    /// A word store at a window offset; the same value in both byte orders.
    Word(u64, Val),
    /// A token's further operand, to the loaded pair's data port.
    Data(Val),
    /// A byte-port store, and a half-word-port store.
    Port(u64, Val),
    Port16(u64, Val),
    /// Constant bytes to one port.
    PortBytes(u64, &'static [u8]),
    /// `count` stores of one byte to one port.
    PortFill { off: u64, value: u8, count: u32 },
    /// Poll a port until `read & mask == want`, at most `polls` reads `stall_us` apart.
    WaitPort { off: u64, mask: u8, want: u8, polls: u32, stall_us: u32 },
    Delay(u32),
    /// One of VC1's internal registers: `addrhi` 0, `addrlo` = register, then `command`.
    Vc1Reg(u8, Val),
    /// The 17 clock bytes, one store each to the clock data port.
    ClockBytes,
    /// The seven clock bytes as 56 single-bit stores, least significant bit first, the last with bit 1 also set.
    ClockBits56,
    /// VC1's display-ID tables: a line table address for every line, then the two default line tables.
    DisplayIds,
    /// The user's VC1 SRAM images (timing, display IDs).
    Vc1Loads,
    /// A Bt457 window's start-up: read mask, blink mask, command, test, identity ramp, overlay entries.
    Dac(u64),
    LoadHq2,
    LoadGe7,
    Repeat(u32, &'static [Op]),
}

/// A block for VC1 SRAM at byte address `addr`: big-endian half-words, as the timing file holds them.
#[derive(Clone, Copy, Debug)]
pub struct Vc1Load<'a> {
    pub addr: u16,
    pub data: &'a [u8],
}

/// The data a start needs that is not ours to carry: the user's microcode, timing images and clock bytes.
#[derive(Clone, Copy)]
pub struct Data<'a> {
    /// The 17 clock command bytes below revision 4 ([`CLOCK_BELOW_4`]), or the seven of revision 4 and up
    /// ([`crate::timing::Rate::clock7`]).
    pub clock: &'a [u8],
    /// The timing file's blocks ([`crate::timing::Timing::loads`]).
    pub vc1: &'a [Vc1Load<'a>],
    /// Another graphics board is live ahead of this one in the kernel's board table, which `port0` records from revision 4.
    pub second_board: bool,
    pub hq2: &'a Image<'a>,
    pub ge7: &'a Image<'a>,
}

/// The built-in 17-byte clock table of the Indigo's kernel and PROM.
pub const CLOCK_BELOW_4: [u8; 17] = [0xc4, 0x0f, 0x15, 0x20, 0x30, 0x4c, 0x50, 0x60, 0x70, 0x80, 0x91, 0xa5, 0xb6, 0xd1, 0xe0, 0xf0, 0xc4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported(Unsupported),
    /// The clock bytes are not the 17 (below revision 4) or seven (from 4 up) the protocol sends.
    Clock { len: usize },
    Load(load::Error),
    /// A poll ran out on this port.
    Timeout { off: u64 },
}

/// VC1 SRAM: the display-ID table (a half-word a line) and the two default line tables it points at.
const DID_END: u16 = 0x1300;
const DID_LINE: u16 = 0x1400;
const DID_LINE_LAST: u16 = 0x1404;
pub const BT457: [u64; 3] = [0x6c0a0, 0x6c0c0, 0x6c0e0];
pub(crate) const XMAP_ALL: u64 = 0x6c1a0;
const FIFO: u64 = hq2::fifo_window::OFFSET;
/// FIFO addresses of the console tokens and the data port.
const INIT: u64 = FIFO + 0x644;
const COLOR: u64 = FIFO + 0x648;
const SBOXFI: u64 = FIFO + 0x654;
pub(crate) const XMAP_STATUS: u64 = xmap5_chip(0) + xmap5::fifostatus::OFFSET;
pub(crate) const CLUT: u64 = XMAP_ALL + xmap5::clut::OFFSET;
pub(crate) const ADDRLO: u64 = XMAP_ALL + xmap5::addrlo::OFFSET;
pub(crate) const ADDRHI: u64 = XMAP_ALL + xmap5::addrhi::OFFSET;

use Op::*;
use Val::Lit;

/// The three-byte colours of the text port, written to the colour table at index 4096 and zeroed again
/// by the pass after it (black, red, green, yellow, blue, magenta, cyan, white).
const TEXT_COLOURS: [u8; 24] = [0, 0, 0, 255, 0, 0, 0, 255, 0, 255, 255, 0, 0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255];

const CLUT_BLOCK: &[Op] = &[
    // status bit 1 set means the FIFO has room for a burst (an idle chip reads 0x02)
    WaitPort { off: XMAP_STATUS, mask: 2, want: 2, polls: 10_000, stall_us: 1 },
    PortFill { off: CLUT, value: 0, count: 256 * 3 },
];

const UNBLANK: &[Op] = &[
    Port(BT457[0] + bt457::addr::OFFSET, Lit(4)),
    Port(BT457[0] + bt457::ctrl::OFFSET, Lit(0xff)),
    Port(BT457[1] + bt457::addr::OFFSET, Lit(4)),
    Port(BT457[1] + bt457::ctrl::OFFSET, Lit(0xff)),
    Port(BT457[2] + bt457::addr::OFFSET, Lit(4)),
    Port(BT457[2] + bt457::ctrl::OFFSET, Lit(0xff)),
];

/// The graphics reset, which comes before the clock on every revision.
const START_HEAD: &[Op] = &[Reset];

/// The clock start below revision 4: select, 17 bytes, load.
const CLOCK_BELOW_4_OPS: &[Op] = &[Port(clock::port0::OFFSET, Val::ClockSel), Port(clock::port1::OFFSET, Lit(0)), ClockBytes, Port(clock::port1::OFFSET, Lit(0x40))];

/// The clock start from revision 4 up: select, 56 bits, then `port1` 0, 3 us, 1 (gr2 devices/clock).
const CLOCK_4_UP_OPS: &[Op] = &[Port(clock::port0::OFFSET, Val::Port0Late), ClockBits56, Port(clock::port1::OFFSET, Lit(0)), Delay(3), Port(clock::port1::OFFSET, Lit(1))];

/// The back-end registers, the six HQ2 words, the console images, the start and the first tokens, the unblank
/// and the ready word. Rated in the README: established for the stores, inferred where noted.
pub const START_TAIL: &[Op] = &[
    LatchPulse,
    Dac(BT457[0]),
    Dac(BT457[1]),
    Dac(BT457[2]),
    Port(vc1::sysctl::OFFSET, Lit(1)),
    Vc1Reg(0x26, Lit(0)),
    Port(vc1::addrhi::OFFSET, Lit(9)),
    Port(vc1::addrlo::OFFSET, Lit(0xf0)),
    Port16(vc1::sram::OFFSET, Lit(0)),
    Port16(vc1::sram::OFFSET, Val::Width),
    Vc1Loads,
    Vc1Reg(0, Val::FrameTable),
    DisplayIds,
    Vc1Reg(0x14, Lit(0)),
    Vc1Reg(0x40, Val::DidStart),
    Vc1Reg(0x42, Val::DidEnd),
    Vc1Reg(0x44, Lit(0xff04)),
    Vc1Reg(0x60, Lit(0)),
    Port(vc1::addrhi::OFFSET, Lit(0x0a)),
    Port(vc1::addrlo::OFFSET, Lit(0)),
    Repeat(128, &[Port16(vc1::sram::OFFSET, Lit(0))]),
    Vc1Reg(0x20, Lit(0xa00)),
    Vc1Reg(0x22, Lit(0)),
    Vc1Reg(0x24, Lit(0)),
    Vc1Reg(0x26, Lit(0)),
    Port(vc1::sysctl::OFFSET, Lit(0x0c)),
    // XMAP5 pass 1: mode entry 0 and the five misc bytes
    Port(ADDRHI, Lit(0)),
    Port(ADDRLO, Lit(0)),
    Word(XMAP_ALL + xmap5::mode::OFFSET, Lit(xmap5::BOOT_MODE_WORD_DID0)),
    Port(ADDRHI, Lit(0)),
    Port(ADDRLO, Lit(0)),
    PortBytes(XMAP_ALL + xmap5::misc::OFFSET, &[0, 0, 0, 14, 0]),
    // pass 2: the text colours at colour-table index 4096
    Port(ADDRHI, Lit(16)),
    Port(ADDRLO, Lit(0)),
    PortBytes(CLUT, &TEXT_COLOURS),
    // pass 3: entries 256 to 8191 zero, 31 blocks of 256
    Port(ADDRHI, Lit(1)),
    Port(ADDRLO, Lit(0)),
    Repeat(31, CLUT_BLOCK),
    Word(hq2::numge::OFFSET, Val::NumGe),
    Word(hq2::refresh::OFFSET, Lit(16)),
    Word(hq2::fifo_full_timeout::OFFSET, Lit(100)),
    Word(hq2::fifo_empty_timeout::OFFSET, Lit(255)),
    Word(hq2::fifo_full::OFFSET, Lit(hq2::FIFO_FULL_INIT)),
    Word(hq2::fifo_empty::OFFSET, Lit(1)),
    LoadHq2,
    LoadGe7,
    Word(hq2::gepc::OFFSET, Lit(0)),
    Word(hq2::unstall::OFFSET, Lit(0)),
    Word(INIT, Val::Class),
    Delay(9),
    Word(COLOR, Lit(0)),
    Word(SBOXFI, Lit(0)),
    Data(Lit(0)),
    Data(Val::WidthM1),
    Data(Val::HeightM1),
    WaitPort { off: XMAP_STATUS, mask: 1, want: 0, polls: 10_000, stall_us: 1 },
    Repeat(1, UNBLANK),
    Word(ge7::ucode_ready::OFFSET, Lit(1)),
];

/// Where a picture of `height` lines starts its display-ID table: the kernel's `0x1300 - 2 * height` (gr2 `devices/vc1-express`,
/// `Gr2SetMonitor`), 0xb00 for the 1024 lines the board starts with.
const fn did_start(height: u16) -> u16 {
    DID_END - 2 * height
}

fn val(v: Val, board: &Board, data: &Data<'_>) -> u32 {
    match v {
        Lit(x) => x,
        Val::NumGe => board.engines as u32 | if board.engines == 8 { 0x10 } else { 0 },
        Val::Class => board.class as u32,
        Val::Width => board.width as u32,
        Val::WidthM1 => board.width as u32 - 1,
        Val::HeightM1 => board.height as u32 - 1,
        Val::ClockSel => {
            if board.monitor == 1 {
                2
            } else {
                1
            }
        }
        Val::Port0Late => {
            if data.second_board {
                0x47
            } else {
                7
            }
        }
        Val::FrameTable => {
            if board.width < 1026 {
                0x800
            } else {
                0x900
            }
        }
        Val::DidStart => did_start(board.height) as u32,
        Val::DidEnd => DID_END as u32,
    }
}

struct Run<'a> {
    win: &'a Window,
    board: &'a Board,
    data: &'a Data<'a>,
}

impl Run<'_> {
    fn vc1_addr<B: Io>(&self, b: &mut B, addr: u16) {
        self.win.port_wr(b, vc1::addrhi::OFFSET, (addr >> 8) as u8);
        self.win.port_wr(b, vc1::addrlo::OFFSET, addr as u8);
    }

    fn ops<B: Bus>(&self, b: &mut B, ops: &[Op]) -> Result<(), Error> {
        let (win, board) = (self.win, self.board);
        for op in ops {
            match *op {
                Reset => b.graphics_reset(),
                LatchPulse => b.retrace_latch_pulse(),
                Word(off, v) => win.wr(b, off, val(v, board, self.data)),
                Data(v) => win.wr(b, data_port(self.data.hq2.has_copy()), val(v, board, self.data)),
                Port(off, v) => win.port_wr(b, off, val(v, board, self.data) as u8),
                Port16(off, v) => win.port16_wr(b, off, val(v, board, self.data) as u16),
                PortBytes(off, bytes) => bytes.iter().for_each(|&x| win.port_wr(b, off, x)),
                PortFill { off, value, count } => (0..count).for_each(|_| win.port_wr(b, off, value)),
                WaitPort { off, mask, want, polls, stall_us } => {
                    Wait { polls, stall_us }.run(b, |b| (win.port_rd(b, off) & mask == want).then_some(())).map_err(|_| Error::Timeout { off })?
                }
                Delay(us) => b.stall_us(us),
                Vc1Reg(r, v) => {
                    self.vc1_addr(b, r as u16);
                    win.port16_wr(b, vc1::command::OFFSET, val(v, board, self.data) as u16);
                }
                ClockBytes => self.data.clock.iter().for_each(|&x| win.port_wr(b, clock::data::OFFSET, x)),
                ClockBits56 => {
                    let last = self.data.clock.len() * 8 - 1;
                    for (i, bit) in self.data.clock.iter().flat_map(|&x| (0..8).map(move |k| x >> k & 1)).enumerate() {
                        win.port_wr(b, clock::data::OFFSET, bit | if i == last { 2 } else { 0 });
                    }
                }
                Vc1Loads => {
                    for l in self.data.vc1 {
                        self.vc1_addr(b, l.addr);
                        l.data.chunks_exact(2).for_each(|h| win.port16_wr(b, vc1::sram::OFFSET, u16::from_be_bytes([h[0], h[1]])));
                    }
                }
                DisplayIds => {
                    let h = board.height as u32;
                    self.vc1_addr(b, did_start(board.height));
                    (0..h).for_each(|y| win.port16_wr(b, vc1::sram::OFFSET, if y + 1 == h { DID_LINE_LAST } else { DID_LINE }));
                    for (addr, words) in [(DID_LINE, &[1u16, 0][..]), (DID_LINE_LAST, &[5, 0, 0, 0, 0, 0][..])] {
                        self.vc1_addr(b, addr);
                        words.iter().for_each(|&w| win.port16_wr(b, vc1::sram::OFFSET, w));
                    }
                }
                Dac(base) => {
                    for (a, v) in [(4, 0), (5, 0), (6, 0xc1), (7, 0)] {
                        win.port_wr(b, base + bt457::addr::OFFSET, a);
                        win.port_wr(b, base + bt457::ctrl::OFFSET, v);
                    }
                    win.port_wr(b, base + bt457::addr::OFFSET, 0);
                    for i in 0..=255u8 {
                        win.port_wr(b, base + bt457::palette::OFFSET, i);
                    }
                    win.port_wr(b, base + bt457::addr::OFFSET, 0);
                    for i in 0..4u8 {
                        win.port_wr(b, base + bt457::overlay::OFFSET, i);
                    }
                }
                LoadHq2 => load::load_hq2(win, b, self.data.hq2).map_err(Error::Load)?,
                LoadGe7 => load::load_ge7(win, b, self.data.ge7).map_err(Error::Load)?,
                Repeat(n, inner) => {
                    for _ in 0..n {
                        self.ops(b, inner)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Starts a board in text mode. Refuses before any access when the clock bytes are not the count the board's
/// revision takes, or the monitor code has no timing set.
pub fn text_start<B: Bus>(win: &Window, b: &mut B, board: &Board, data: &Data<'_>) -> Result<(), Error> {
    let late = board.revision >= 4;
    let want = if late { 7 } else { CLOCK_BELOW_4.len() };
    if data.clock.len() != want {
        return Err(Error::Clock { len: data.clock.len() });
    }
    if Rate::for_monitor(board.monitor).is_none() {
        return Err(Error::Unsupported(Unsupported::Monitor { code: board.monitor }));
    }
    let run = Run { win, board, data };
    run.ops(b, START_HEAD)?;
    run.ops(b, if late { CLOCK_4_UP_OPS } else { CLOCK_BELOW_4_OPS })?;
    run.ops(b, START_TAIL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{fixture::*, Kind};
    use crate::Lane;
    use std::collections::BTreeMap;
    use std::vec::Vec;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Ev {
        R(u64),
        W(u64, u64),
        Reset,
        Latch,
        Delay(u32),
    }

    #[derive(Default)]
    struct Rig {
        b: crate::load::rig::Board,
        regs: BTreeMap<u64, u64>,
        ev: Vec<Ev>,
        /// The address and width of every store.
        widths: Vec<(u64, u8)>,
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            self.ev.push(Ev::R(pa));
            // an idle XMAP5 reads busy clear, room for a burst set, in the first lane of either byte order
            let idle = if pa == 0x6c11c { 0x0200_0002 } else if pa == 0x6c11f { 2 } else { self.b.load(pa) as u64 };
            self.regs.get(&pa).copied().unwrap_or(idle)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.ev.push(Ev::W(pa, v));
            self.widths.push((pa, bytes));
            self.b.store(pa, v as u32);
        }
        fn sync(&mut self) {}
    }

    impl Stall for Rig {
        fn stall_us(&mut self, us: u32) {
            self.ev.push(Ev::Delay(us));
        }
    }

    impl Bus for Rig {
        fn graphics_reset(&mut self) {
            self.ev.push(Ev::Reset);
        }
        fn retrace_latch_pulse(&mut self) {
            self.ev.push(Ev::Latch);
        }
    }

    fn board(engines: u8, monitor: u8) -> Board {
        Board { revision: 2, backend: 1, monitor, planes: 24, z: true, engines, ge_rev: 2, class: 0, width: 1280, height: 1024 }
    }

    fn board4(engines: u8, monitor: u8, revision: u8) -> Board {
        Board { revision, backend: 2, monitor, planes: 24, z: true, engines, ge_rev: 2, class: crate::probe::init_class(revision), width: 1280, height: 1024 }
    }

    fn w(e: &mut Vec<Ev>, pa: u64, v: u32) {
        e.push(Ev::W(pa, v as u64));
    }

    fn p8(e: &mut Vec<Ev>, pa: u64, v: u8) {
        e.push(Ev::W(pa, (v as u64) << 24));
    }

    fn p16(e: &mut Vec<Ev>, pa: u64, v: u16) {
        e.push(Ev::W(pa, (v as u64) << 16));
    }

    fn vc1reg(e: &mut Vec<Ev>, r: u8, v: u16) {
        p8(e, 0x6c054, 0);
        p8(e, 0x6c050, r);
        p16(e, 0x6c040, v);
    }

    /// The text start written out from the gr2 pages' prose, loops and all, in the order they give. `class` is the INIT
    /// operand; `late` is the clock protocol of revision 4 and up, with `second` choosing its `port0` value.
    fn expected(ge: u8, monitor: u8, clock: &[u8], vc1: &[(u16, &[u16])], loaded: &[Vec<Ev>; 2], late: Option<bool>, class: u32) -> Vec<Ev> {
        let mut e = Vec::new();
        e.push(Ev::Reset);
        match late {
            None => {
                p8(&mut e, 0x6c000, if monitor == 1 { 2 } else { 1 });
                p8(&mut e, 0x6c004, 0);
                clock.iter().for_each(|&c| p8(&mut e, 0x6c020, c));
                p8(&mut e, 0x6c004, 0x40);
            }
            Some(second) => {
                p8(&mut e, 0x6c000, if second { 0x47 } else { 7 });
                // 56 single-bit stores, byte by byte and low bit first; bit 1 joins only the very last
                for (i, c) in clock.iter().enumerate() {
                    for k in 0..8 {
                        let last = i == 6 && k == 7;
                        p8(&mut e, 0x6c020, (c >> k & 1) | if last { 2 } else { 0 });
                    }
                }
                p8(&mut e, 0x6c004, 0);
                e.push(Ev::Delay(3));
                p8(&mut e, 0x6c004, 1);
            }
        }
        e.push(Ev::Latch);
        for base in [0x6c0a0u64, 0x6c0c0, 0x6c0e0] {
            for (a, c) in [(4, 0), (5, 0), (6, 0xc1), (7, 0)] {
                p8(&mut e, base, a);
                p8(&mut e, base + 8, c);
            }
            p8(&mut e, base, 0);
            (0..=255u8).for_each(|i| p8(&mut e, base + 4, i));
            p8(&mut e, base, 0);
            (0..4u8).for_each(|i| p8(&mut e, base + 0xc, i));
        }
        p8(&mut e, 0x6c058, 1);
        vc1reg(&mut e, 0x26, 0);
        p8(&mut e, 0x6c054, 9);
        p8(&mut e, 0x6c050, 0xf0);
        p16(&mut e, 0x6c048, 0);
        p16(&mut e, 0x6c048, 1280);
        for (a, d) in vc1 {
            p8(&mut e, 0x6c054, (a >> 8) as u8);
            p8(&mut e, 0x6c050, *a as u8);
            d.iter().for_each(|&h| p16(&mut e, 0x6c048, h));
        }
        vc1reg(&mut e, 0, 0x900);
        // display IDs: a line table address per line, the last one different, then the two default line tables
        p8(&mut e, 0x6c054, 0x0b);
        p8(&mut e, 0x6c050, 0);
        (0..1024).for_each(|y| p16(&mut e, 0x6c048, if y == 1023 { 0x1404 } else { 0x1400 }));
        for (a, d) in [(0x1400u16, &[1u16, 0][..]), (0x1404, &[5, 0, 0, 0, 0, 0][..])] {
            p8(&mut e, 0x6c054, (a >> 8) as u8);
            p8(&mut e, 0x6c050, a as u8);
            d.iter().for_each(|&h| p16(&mut e, 0x6c048, h));
        }
        for (r, v) in [(0x14, 0), (0x40, 0xb00), (0x42, 0xb00 + 2048), (0x44, 0xff04), (0x60, 0)] {
            vc1reg(&mut e, r, v);
        }
        p8(&mut e, 0x6c054, 0x0a);
        p8(&mut e, 0x6c050, 0);
        (0..128).for_each(|_| p16(&mut e, 0x6c048, 0));
        for (r, v) in [(0x20, 0xa00), (0x22, 0), (0x24, 0), (0x26, 0)] {
            vc1reg(&mut e, r, v);
        }
        p8(&mut e, 0x6c058, 0x0c);
        p8(&mut e, 0x6c1b4, 0);
        p8(&mut e, 0x6c1b0, 0);
        w(&mut e, 0x6c1a4, 0x8200_0000);
        p8(&mut e, 0x6c1b4, 0);
        p8(&mut e, 0x6c1b0, 0);
        [0, 0, 0, 14, 0].iter().for_each(|&x| p8(&mut e, 0x6c1a0, x));
        p8(&mut e, 0x6c1b4, 16);
        p8(&mut e, 0x6c1b0, 0);
        for c in [[0, 0, 0], [255, 0, 0], [0, 255, 0], [255, 255, 0], [0, 0, 255], [255, 0, 255], [0, 255, 255], [255, 255, 255]] {
            c.iter().for_each(|&x| p8(&mut e, 0x6c1a8, x));
        }
        p8(&mut e, 0x6c1b4, 1);
        p8(&mut e, 0x6c1b0, 0);
        for _ in 0..31 {
            e.push(Ev::R(0x6c11c));
            (0..256 * 3).for_each(|_| p8(&mut e, 0x6c1a8, 0));
        }
        for (pa, v) in [(0x6a044, ge as u32 | if ge == 8 { 0x10 } else { 0 }), (0x6a080, 16), (0x6a054, 100), (0x6a058, 255), (0x6a05c, 40), (0x6a060, 1)] {
            w(&mut e, pa, v);
        }
        e.extend_from_slice(&loaded[0]);
        e.extend_from_slice(&loaded[1]);
        w(&mut e, 0x6a070, 0);
        w(&mut e, 0x6a078, 0);
        w(&mut e, 0x40644, class);
        e.push(Ev::Delay(9));
        w(&mut e, 0x40648, 0);
        w(&mut e, 0x40654, 0);
        for v in [0, 1279, 1023] {
            w(&mut e, 0x4077c, v);
        }
        e.push(Ev::R(0x6c11c));
        for base in [0x6c0a0u64, 0x6c0c0, 0x6c0e0] {
            p8(&mut e, base, 4);
            p8(&mut e, base + 8, 0xff);
        }
        w(&mut e, 0x1fffc, 1);
        e
    }

    fn loads(hq: &Image<'_>, ge: &Image<'_>) -> [Vec<Ev>; 2] {
        let win = Window { base: 0, lane: Lane::Through };
        let mut a = Rig::default();
        load::load_hq2(&win, &mut a, hq).unwrap();
        let mut b = Rig::default();
        load::load_ge7(&win, &mut b, ge).unwrap();
        [a.ev, b.ev]
    }

    fn parsed() -> (std::vec::Vec<u8>, std::vec::Vec<u8>) {
        (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()))
    }

    const WIN: Window = Window { base: 0, lane: Lane::Through };

    /// Big-endian bytes of two half-words, and the half-words they should reach the port as.
    const IMAGE: [u8; 4] = [0x12, 0x34, 0xab, 0xcd];
    const IMAGE_HW: [u16; 2] = [0x1234, 0xabcd];

    #[test]
    fn the_text_start_records_the_pages_sequence_word_for_word() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let vc = [Vc1Load { addr: 0x0800, data: &IMAGE }, Vc1Load { addr: 0x0400, data: &IMAGE[..2] }];
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &vc, second_board: false, hq2: &hq, ge7: &ge };
        for (engines, monitor) in [(2u8, 0u8), (8, 1)] {
            let mut rig = Rig::default();
            text_start(&WIN, &mut rig, &board(engines, monitor), &d).unwrap();
            let want = expected(engines, monitor, &CLOCK_BELOW_4, &[(0x0800, &IMAGE_HW), (0x0400, &IMAGE_HW[..1])], &loads(&hq, &ge), None, 0);
            assert_eq!(rig.ev.len(), want.len());
            assert!(rig.ev == want, "first difference at {:?}", rig.ev.iter().zip(&want).position(|(a, b)| a != b));
        }
    }

    #[test]
    fn a_short_picture_starts_its_display_id_table_at_0x1300_less_two_bytes_a_line() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let vc = [Vc1Load { addr: 0x0800, data: &IMAGE }];
        let d = Data { clock: &crate::timing::CLOCK7_60, vc1: &vc, second_board: false, hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        let short = Board { height: 768, ..board4(2, 0, 4) };
        text_start(&WIN, &mut rig, &short, &d).unwrap();
        // the table goes in at 0xd00, one half-word a line, and registers 0x40 and 0x42 bound it
        let at = rig.ev.windows(2).position(|e| e == [Ev::W(0x6c054, 0x0d << 24), Ev::W(0x6c050, 0)]).expect("table address");
        let lines = rig.ev[at + 2..].iter().take_while(|e| matches!(e, Ev::W(0x6c048, _))).count();
        assert_eq!(lines, 768);
        let mut regs = Vec::new();
        for (r, v) in [(0x40, 0xd00), (0x42, 0x1300)] {
            vc1reg(&mut regs, r, v);
        }
        assert!(rig.ev.windows(regs.len()).any(|e| e == regs), "registers 0x40 and 0x42 back to back");
    }

    #[test]
    fn a_revision_4_start_sends_the_56_bit_clock_word_and_the_revisions_class() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let vc = [Vc1Load { addr: 0x0800, data: &IMAGE }];
        // revision, monitor code, clock set, second board, class
        for (rev, monitor, clock, second, class) in [(4u8, 0u8, crate::timing::CLOCK7_60, false, 1u32), (6, 1, crate::timing::CLOCK7_72, true, 2), (10, 9, crate::timing::CLOCK7_72, false, 1)] {
            let d = Data { clock: &clock, vc1: &vc, second_board: second, hq2: &hq, ge7: &ge };
            let mut rig = Rig::default();
            text_start(&WIN, &mut rig, &board4(2, monitor, rev), &d).unwrap();
            let want = expected(2, monitor, &clock, &[(0x0800, &IMAGE_HW)], &loads(&hq, &ge), Some(second), class);
            assert_eq!(rig.ev.len(), want.len());
            assert!(rig.ev == want, "revision {rev}: first difference at {:?}", rig.ev.iter().zip(&want).position(|(a, b)| a != b));
        }
    }

    #[test]
    fn the_clock_word_is_the_bytes_least_significant_bit_first_with_bit_1_on_the_last_store() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &crate::timing::CLOCK7_72, vc1: &[], second_board: false, hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        text_start(&WIN, &mut rig, &board4(1, 1, 4), &d).unwrap();
        let bits: Vec<u8> = rig.ev.iter().filter_map(|e| if let Ev::W(0x6c020, v) = e { Some((v >> 24) as u8) } else { None }).collect();
        assert_eq!(bits.len(), 56);
        // byte 3 is 0x04: its only set bit is bit 2, stored 32 + 2 stores in
        assert_eq!(bits[24..32], [0, 0, 1, 0, 0, 0, 0, 0]);
        // the last byte is 0x06: bits 1 and 2 set, and the final store carries bit 1 on top of its own 0
        assert_eq!(bits[48..56], [0, 1, 1, 0, 0, 0, 0, 2]);
    }

    #[test]
    fn a_reversed_lane_swaps_every_port_value_and_leaves_word_stores_alone() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], second_board: false, hq2: &hq, ge7: &ge };
        let (mut a, mut b) = (Rig::default(), Rig::default());
        text_start(&Window { base: 0, lane: Lane::Through }, &mut a, &board(1, 0), &d).unwrap();
        text_start(&Window { base: 0, lane: Lane::Reversed }, &mut b, &board(1, 0), &d).unwrap();
        assert_eq!(a.ev.len(), b.ev.len());
        // the first port store: select 1 in bits 31:24 through, in bits 7:0 reversed
        assert_eq!((a.ev[1], b.ev[1]), (Ev::W(0x6c000, 1 << 24), Ev::W(0x6c000, 1)));
    }

    #[test]
    fn narrow_ports_get_byte_and_half_word_stores_and_only_the_xmap_mode_port_a_word() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let vc = [Vc1Load { addr: 0x0800, data: &IMAGE }];
        let d = Data { clock: &crate::timing::CLOCK7_60, vc1: &vc, second_board: false, hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        text_start(&Window { base: 0, lane: Lane::Narrow }, &mut rig, &board4(2, 0, 4), &d).unwrap();
        let page = |pa: u64| (0x6c000..0x6d000).contains(&pa);
        let words: Vec<u64> = rig.widths.iter().filter(|&&(pa, n)| page(pa) && n == 4).map(|w| w.0).collect();
        assert_eq!(words, [XMAP_ALL + xmap5::mode::OFFSET], "a word store to the colour table port would be a whole entry");
        assert!(rig.widths.iter().filter(|&&(pa, n)| page(pa) && n == 1).all(|w| w.0 & 3 == 3));
        let halves: Vec<u64> = rig.widths.iter().filter(|&&(pa, n)| page(pa) && n == 2).map(|w| w.0 & !3).collect();
        assert!(!halves.is_empty() && halves.iter().all(|&pa| pa == 0x6c040 || pa == 0x6c048), "VC1 command and sram only");
        assert!(rig.widths.iter().filter(|&&(pa, n)| page(pa) && n == 2).all(|w| w.0 & 3 == 2));
        // the half-word carries its value unswapped
        assert!(rig.ev.contains(&Ev::W(0x6c04a, 0x1234)));
    }

    #[test]
    fn a_wrong_clock_length_or_a_monitor_without_timing_is_refused_before_any_access() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], second_board: false, hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        let short = Data { clock: &CLOCK_BELOW_4[..16], ..d };
        assert_eq!(text_start(&WIN, &mut rig, &board(1, 0), &short), Err(Error::Clock { len: 16 }));
        // seventeen bytes are not the revision 4 word
        assert_eq!(text_start(&WIN, &mut rig, &board4(1, 0, 4), &d), Err(Error::Clock { len: 17 }));
        for code in [6, 14] {
            let seven = Data { clock: &crate::timing::CLOCK7_60, ..d };
            assert_eq!(text_start(&WIN, &mut rig, &board4(1, code, 4), &seven), Err(Error::Unsupported(Unsupported::Monitor { code })));
        }
        assert!(rig.ev.is_empty());
    }

    #[test]
    fn a_colour_table_fifo_that_never_has_room_stops_the_start_before_the_microcode() {
        let (hr, gr) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], second_board: false, hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        // busy clear but bit 1 clear: no room
        rig.regs.insert(0x6c11c, 0);
        let r = text_start(&Window { base: 0, lane: Lane::Through }, &mut rig, &board(1, 0), &d);
        assert_eq!(r, Err(Error::Timeout { off: 0x6c11c }));
        assert!(!rig.ev.iter().any(|e| matches!(e, Ev::W(0x60000..=0x6a07f, _))), "no microcode store");
    }

    #[test]
    fn a_stuck_colour_table_poll_times_out_on_its_port() {
        let (hr, gr) = parsed();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], second_board: false, hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        rig.regs.insert(0x6c11c, 0xffff_ffff);
        let r = text_start(&WIN, &mut rig, &board(1, 0), &d);
        assert_eq!(r, Err(Error::Timeout { off: 0x6c11c }));
    }
}
