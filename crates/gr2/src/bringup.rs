//! The text-mode start as data: the order the vendor kernel and PROM start a board below revision 4, one
//! entry per store or small run of stores, executed by [`text_start`]. Values that depend on the board or on
//! the user's files are [`Val`]s and [`Data`]; everything else is a number from the gr2 repository's pages.
use crate::image::Image;
use crate::load;
use crate::probe::{xmap5_chip, Board, Unsupported};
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
    /// Clock select: 2 for monitor code 1, else 1.
    ClockSel,
    /// VC1 frame table pointer: 0x800 below 1026 wide, else 0x900.
    FrameTable,
    /// End of VC1's display-ID table: 0xb00 plus two bytes a line.
    DidEnd,
}

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Reset,
    LatchPulse,
    /// A word store at a window offset; the same value in both byte orders.
    Word(u64, Val),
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
    /// The user's clock bytes, one store each to the clock data port.
    ClockBytes,
    /// The user's VC1 SRAM images (timing, display IDs).
    Vc1Loads,
    /// A Bt457 window's start-up: read mask, blink mask, command, test, identity ramp, overlay entries.
    Dac(u64),
    LoadHq2,
    LoadGe7,
    Repeat(u32, &'static [Op]),
}

/// A block of half-words for VC1 SRAM at byte address `addr`.
#[derive(Clone, Copy, Debug)]
pub struct Vc1Load<'a> {
    pub addr: u16,
    pub data: &'a [u16],
}

/// The data a start needs that is not ours to carry: the user's microcode, timing images and clock bytes.
#[derive(Clone, Copy)]
pub struct Data<'a> {
    /// The 17 clock command bytes (the page's table is in [`CLOCK_BELOW_4`]).
    pub clock: &'a [u8],
    pub vc1: &'a [Vc1Load<'a>],
    pub hq2: &'a Image<'a>,
    pub ge7: &'a Image<'a>,
}

/// The built-in 17-byte clock table of the Indigo's kernel and PROM.
pub const CLOCK_BELOW_4: [u8; 17] = [0xc4, 0x0f, 0x15, 0x20, 0x30, 0x4c, 0x50, 0x60, 0x70, 0x80, 0x91, 0xa5, 0xb6, 0xd1, 0xe0, 0xf0, 0xc4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported(Unsupported),
    /// The clock bytes are not the 17 the protocol sends.
    Clock { len: usize },
    Load(load::Error),
    /// A poll ran out on this port.
    Timeout { off: u64 },
}

pub const BT457: [u64; 3] = [0x6c0a0, 0x6c0c0, 0x6c0e0];
const XMAP_ALL: u64 = 0x6c1a0;
const FIFO: u64 = hq2::fifo_window::OFFSET;
/// FIFO addresses of the console tokens and the data port.
const INIT: u64 = FIFO + 0x644;
const COLOR: u64 = FIFO + 0x648;
const SBOXFI: u64 = FIFO + 0x654;
const DATA_PORT: u64 = FIFO + 0x77c;
const XMAP_STATUS: u64 = xmap5_chip(0) + xmap5::fifostatus::OFFSET;
const CLUT: u64 = XMAP_ALL + xmap5::clut::OFFSET;
const ADDRLO: u64 = XMAP_ALL + xmap5::addrlo::OFFSET;
const ADDRHI: u64 = XMAP_ALL + xmap5::addrhi::OFFSET;

use Op::*;
use Val::Lit;

/// The three-byte colours of the text port, written to the colour table at index 4096 and zeroed again
/// by the pass after it (black, red, green, yellow, blue, magenta, cyan, white).
const TEXT_COLOURS: [u8; 24] = [0, 0, 0, 255, 0, 0, 0, 255, 0, 255, 255, 0, 0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255];

const CLUT_BLOCK: &[Op] = &[
    WaitPort { off: XMAP_STATUS, mask: 2, want: 0, polls: 10_000, stall_us: 1 },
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

/// Reset, clock, back-end registers, the six HQ2 words, the console images, the start and the first
/// tokens, the unblank and the ready word. Rated in the README: established for the stores, inferred where noted.
pub const TEXT_START: &[Op] = &[
    Reset,
    Port(clock::port0::OFFSET, Val::ClockSel),
    Port(clock::port1::OFFSET, Lit(0)),
    ClockBytes,
    Port(clock::port1::OFFSET, Lit(0x40)),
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
    Vc1Reg(0x14, Lit(0)),
    Vc1Reg(0x40, Lit(0xb00)),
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
    Word(DATA_PORT, Lit(0)),
    Word(DATA_PORT, Val::WidthM1),
    Word(DATA_PORT, Val::HeightM1),
    WaitPort { off: XMAP_STATUS, mask: 1, want: 0, polls: 10_000, stall_us: 1 },
    Repeat(1, UNBLANK),
    Word(ge7::ucode_ready::OFFSET, Lit(1)),
];

fn val(v: Val, board: &Board) -> u32 {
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
        Val::FrameTable => {
            if board.width < 1026 {
                0x800
            } else {
                0x900
            }
        }
        Val::DidEnd => 0xb00 + 2 * board.height as u32,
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
                Word(off, v) => win.wr(b, off, val(v, board)),
                Port(off, v) => win.port_wr(b, off, val(v, board) as u8),
                Port16(off, v) => win.port16_wr(b, off, val(v, board) as u16),
                PortBytes(off, bytes) => bytes.iter().for_each(|&x| win.port_wr(b, off, x)),
                PortFill { off, value, count } => (0..count).for_each(|_| win.port_wr(b, off, value)),
                WaitPort { off, mask, want, polls, stall_us } => {
                    Wait { polls, stall_us }.run(b, |b| (win.port_rd(b, off) & mask == want).then_some(())).map_err(|_| Error::Timeout { off })?
                }
                Delay(us) => b.stall_us(us),
                Vc1Reg(r, v) => {
                    self.vc1_addr(b, r as u16);
                    win.port16_wr(b, vc1::command::OFFSET, val(v, board) as u16);
                }
                ClockBytes => self.data.clock.iter().for_each(|&x| win.port_wr(b, clock::data::OFFSET, x)),
                Vc1Loads => {
                    for l in self.data.vc1 {
                        self.vc1_addr(b, l.addr);
                        l.data.iter().for_each(|&h| win.port16_wr(b, vc1::sram::OFFSET, h));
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

/// Starts a board below revision 4 in text mode. Refuses before any access when the board is revision 4
/// or up, or the clock bytes are not 17.
pub fn text_start<B: Bus>(win: &Window, b: &mut B, board: &Board, data: &Data<'_>) -> Result<(), Error> {
    if board.revision >= 4 {
        return Err(Error::Unsupported(Unsupported::Revision { revision: board.revision }));
    }
    if data.clock.len() != CLOCK_BELOW_4.len() {
        return Err(Error::Clock { len: data.clock.len() });
    }
    Run { win, board, data }.ops(b, TEXT_START)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{fixture::*, Kind};
    use mmio::Lane;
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
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            self.ev.push(Ev::R(pa));
            self.regs.get(&pa).copied().unwrap_or_else(|| self.b.load(pa) as u64)
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            self.ev.push(Ev::W(pa, v));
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

    /// The text start written out from the gr2 pages' prose, loops and all, in the order they give.
    fn expected(ge: u8, monitor: u8, clock: &[u8], vc1: &[(u16, &[u16])], loaded: &[Vec<Ev>; 2]) -> Vec<Ev> {
        let mut e = Vec::new();
        e.push(Ev::Reset);
        p8(&mut e, 0x6c000, if monitor == 1 { 2 } else { 1 });
        p8(&mut e, 0x6c004, 0);
        clock.iter().for_each(|&c| p8(&mut e, 0x6c020, c));
        p8(&mut e, 0x6c004, 0x40);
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
        w(&mut e, 0x40644, 0);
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

    #[test]
    fn the_text_start_records_the_pages_sequence_word_for_word() {
        let (hr, gr) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let images = [0x1234u16, 0xabcd];
        let vc = [Vc1Load { addr: 0x0800, data: &images }, Vc1Load { addr: 0x0b00, data: &images[..1] }];
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &vc, hq2: &hq, ge7: &ge };
        for (engines, monitor) in [(2u8, 0u8), (8, 1)] {
            let mut rig = Rig::default();
            text_start(&Window { base: 0, lane: Lane::Through }, &mut rig, &board(engines, monitor), &d).unwrap();
            let want = expected(engines, monitor, &CLOCK_BELOW_4, &[(0x0800, &images), (0x0b00, &images[..1])], &loads(&hq, &ge));
            assert_eq!(rig.ev.len(), want.len());
            assert!(rig.ev == want, "first difference at {:?}", rig.ev.iter().zip(&want).position(|(a, b)| a != b));
        }
    }

    #[test]
    fn a_reversed_lane_swaps_every_port_value_and_leaves_word_stores_alone() {
        let (hr, gr) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], hq2: &hq, ge7: &ge };
        let (mut a, mut b) = (Rig::default(), Rig::default());
        text_start(&Window { base: 0, lane: Lane::Through }, &mut a, &board(1, 0), &d).unwrap();
        text_start(&Window { base: 0, lane: Lane::Reversed }, &mut b, &board(1, 0), &d).unwrap();
        assert_eq!(a.ev.len(), b.ev.len());
        // the first port store: select 1 in bits 31:24 through, in bits 7:0 reversed
        assert_eq!((a.ev[1], b.ev[1]), (Ev::W(0x6c000, 1 << 24), Ev::W(0x6c000, 1)));
    }

    #[test]
    fn revision_4_is_refused_before_any_access() {
        let (hr, gr) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        let mut bd = board(1, 0);
        bd.revision = 4;
        let win = Window { base: 0, lane: Lane::Through };
        assert_eq!(text_start(&win, &mut rig, &bd, &d), Err(Error::Unsupported(Unsupported::Revision { revision: 4 })));
        assert!(rig.ev.is_empty());
        let short = Data { clock: &CLOCK_BELOW_4[..16], ..d };
        assert_eq!(text_start(&win, &mut rig, &board(1, 0), &short), Err(Error::Clock { len: 16 }));
        assert!(rig.ev.is_empty());
    }

    #[test]
    fn a_stuck_colour_table_poll_times_out_on_its_port() {
        let (hr, gr) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let d = Data { clock: &CLOCK_BELOW_4, vc1: &[], hq2: &hq, ge7: &ge };
        let mut rig = Rig::default();
        rig.regs.insert(0x6c11c, 0xffff_ffff);
        let r = text_start(&Window { base: 0, lane: Lane::Through }, &mut rig, &board(1, 0), &d);
        assert_eq!(r, Err(Error::Timeout { off: 0x6c11c }));
    }
}
