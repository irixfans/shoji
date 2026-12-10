//! The Express board as the HAL's text head: the console microcode's `COLOR` and `RECTI2D` for fills and glyph runs.
//! `reset` is the whole text start, so the first boot text and the screen after a bug check take one path, and the two
//! text colours are palette entries of the page the boot window reads (CLUT index 4096 + n).
use crate::bringup::{text_start, Bus, Data};
use crate::fifo::Fifo;
use crate::palette;
use crate::probe::Board;
use crate::token::{color, recti2d, Cmd};
use crate::Window;
use hal_display::{Fault, Head, Rgb};

/// Colour numbers of the background and the foreground; the pixel value is the palette index within the page.
const BACK: u8 = 0;
const FORE: u8 = 1;
const BATCH: usize = 16;

pub struct TextHead<'a, B: Bus> {
    bus: B,
    win: Window,
    board: Board,
    data: Data<'a>,
    fifo: Fifo,
    batch: [Cmd; BATCH],
    queued: usize,
}

impl<'a, B: Bus> TextHead<'a, B> {
    /// `win` is the window where `bus` reaches the board, with the lane rule the probe found; `board` is what `probe`
    /// returned and `data` the user's timing file and console images ([`text_start`]).
    pub fn new(bus: B, win: Window, board: Board, data: Data<'a>) -> Self {
        TextHead { bus, win, board, data, fifo: Fifo::new(win.base, win.lane), batch: [Cmd::NONE; BATCH], queued: 0 }
    }

    #[cfg(test)]
    pub(crate) fn bus(&self) -> &B {
        &self.bus
    }

    fn queue(&mut self, c: Cmd) -> Result<(), Fault> {
        if self.queued == BATCH {
            self.flush()?;
        }
        self.batch[self.queued] = c;
        self.queued += 1;
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Fault> {
        let n = core::mem::take(&mut self.queued);
        self.fifo.send(&mut self.bus, &self.batch[..n]).map_err(|_| Fault)
    }

    /// Queues the box of `colour` at (`x`, `y`), `w` by `h`; an empty box draws nothing.
    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, colour: u8) -> Result<(), Fault> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        let f = |v: u32| u16::try_from(v).map_err(|_| Fault);
        let (x2, y2) = (f(x.checked_add(w - 1).ok_or(Fault)?)?, f(y.checked_add(h - 1).ok_or(Fault)?)?);
        self.queue(color(colour))?;
        self.queue(recti2d(f(x)?, f(y)?, x2, y2))
    }

    /// One palette entry of the text page.
    fn set_colour(&mut self, n: u8, c: Rgb) -> Result<(), Fault> {
        palette::load(&self.win, &mut self.bus, n as usize, [[c.0, c.1, c.2]].into_iter()).map_err(|_| Fault)
    }
}

impl<B: Bus> Head for TextHead<'_, B> {
    fn size(&self) -> (u32, u32) {
        (self.board.width as u32, self.board.height as u32)
    }

    /// The text start empties the colour table past entry 255, so the two colours are written after it.
    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        text_start(&self.win, &mut self.bus, &self.board, &self.data).map_err(|_| Fault)?;
        // a reset empties the FIFO, so the writer's dead mark and counts start over
        self.fifo = Fifo::new(self.win.base, self.win.lane);
        self.queued = 0;
        self.set_colour(BACK, back)?;
        self.set_colour(FORE, fore)?;
        let (w, h) = self.size();
        self.rect(0, 0, w, h, BACK)?;
        self.flush()
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        self.rect(x, y, w, h, BACK)?;
        self.flush()
    }

    /// The cell's background, then one box in the foreground for each run of set bits in a row. The glyph token's
    /// operand layout is unread (request GR2-3), so there is no microcode glyph path.
    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        self.rect(x, y, w, rows.len() as u32, BACK)?;
        for (r, bits) in rows.iter().enumerate() {
            let mut c = 0;
            while c < w.min(8) {
                if bits & (0x80 >> c) == 0 {
                    c += 1;
                    continue;
                }
                let start = c;
                while c < w.min(8) && bits & (0x80 >> c) != 0 {
                    c += 1;
                }
                self.rect(x + start, y + r as u32, c - start, 1, FORE)?;
            }
        }
        self.flush()
    }

    /// The kernel console image has no `RECTCOPY`, and the console repaints its rows from its cells.
    fn copy_up(&mut self, _y: u32, _w: u32, _h: u32, _by: u32) -> Result<bool, Fault> {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bringup::CLOCK_BELOW_4;
    use crate::image::{fixture::*, Image, Kind};
    use crate::load::rig::Board as Store;
    use crate::timing::CLOCK7_60;
    use cmd_core::Stall;
    use mmio::{Io, Lane};
    use std::collections::BTreeMap;
    use std::vec::Vec;

    const FIFO: u64 = 0x40000;
    const COLOR_AT: u64 = FIFO + 0x648;
    const RECT_AT: u64 = FIFO + 0x654;
    const DATA_AT: u64 = FIFO + 0x77c;
    const W: usize = 64;
    const H: usize = 48;

    /// A board that keeps the microstores, executes `COLOR` and `RECTI2D` into a frame buffer of palette indices, applies
    /// colour table writes through the XMAP5 broadcast port, and drains a status count of 20 a read.
    struct Rig {
        store: Store,
        fb: Vec<u8>,
        colour: u8,
        pending: Vec<u32>,
        count: u32,
        stuck: Option<u32>,
        overflowed: bool,
        stores: usize,
        addr: [u8; 2],
        rgb: Vec<u8>,
        clut: BTreeMap<u16, [u8; 3]>,
        resets: u32,
    }

    impl Rig {
        fn new() -> Self {
            Rig { store: Store::default(), fb: std::vec![7; W * H], colour: 0, pending: Vec::new(), count: 0, stuck: None, overflowed: false, stores: 0, addr: [0; 2], rgb: Vec::new(), clut: BTreeMap::new(), resets: 0 }
        }
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            match pa {
                0x6a040 => {
                    let c = self.stuck.unwrap_or(self.count);
                    self.count = self.count.saturating_sub(20);
                    (c << 6) as u64
                }
                // idle: busy clear, room for a burst, in the first lane
                0x6c11c => 0x0200_0002,
                _ => self.store.load(pa) as u64,
            }
        }

        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            let v = v as u32;
            match pa {
                0x6c1b4 => self.addr[0] = (v >> 24) as u8,
                0x6c1b0 => self.addr[1] = (v >> 24) as u8,
                0x6c1a8 => {
                    self.rgb.push((v >> 24) as u8);
                    if self.rgb.len() == 3 {
                        let i = (self.addr[0] as u16) << 8 | self.addr[1] as u16;
                        self.clut.insert(i, [self.rgb[0], self.rgb[1], self.rgb[2]]);
                        self.rgb.clear();
                        let next = i + 1;
                        self.addr = [(next >> 8) as u8, next as u8];
                    }
                }
                p if (FIFO..FIFO + 0x20000).contains(&p) => {
                    self.stores += 1;
                    self.count += 1;
                    self.overflowed |= self.count > 63;
                    match p {
                        COLOR_AT => self.colour = v as u8,
                        RECT_AT => self.pending = std::vec![v],
                        DATA_AT => self.pending.push(v),
                        _ => {}
                    }
                    if self.pending.len() == 4 {
                        let q = core::mem::take(&mut self.pending);
                        for y in q[1]..=q[3] {
                            for x in q[0]..=q[2] {
                                self.fb[y as usize * W + x as usize] = self.colour;
                            }
                        }
                    }
                }
                _ => self.store.store(pa, v),
            }
        }

        fn sync(&mut self) {}
    }

    impl Stall for Rig {
        fn stall_us(&mut self, _: u32) {}
    }

    impl Bus for Rig {
        fn graphics_reset(&mut self) {
            self.resets += 1;
            self.stuck = None;
            self.count = 0;
        }
        fn retrace_latch_pulse(&mut self) {}
    }

    fn images() -> (Vec<u8>, Vec<u8>) {
        (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()))
    }

    fn head<'a>(rig: Rig, hq: &'a Image<'a>, ge: &'a Image<'a>, clock: &'a [u8], revision: u8) -> TextHead<'a, Rig> {
        let board = Board { revision, backend: 2, monitor: 0, planes: 8, z: false, engines: 1, ge_rev: 0, class: crate::probe::init_class(revision), width: W as u16, height: H as u16 };
        let data = Data { clock, vc1: &[], second_board: false, hq2: hq, ge7: ge };
        TextHead::new(rig, Window { base: 0, lane: Lane::Through }, board, data)
    }

    const BLUE: Rgb = Rgb(0, 0, 0xaa);
    const WHITE: Rgb = Rgb(0xff, 0xff, 0xff);

    #[test]
    fn reset_starts_the_board_then_sets_the_two_colours_and_clears_to_the_background() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        for (revision, clock) in [(4u8, &CLOCK7_60[..]), (2, &CLOCK_BELOW_4[..])] {
            let mut h = head(Rig::new(), &hq, &ge, clock, revision);
            h.reset(BLUE, WHITE).unwrap();
            let rig = h.bus();
            assert_eq!(rig.resets, 1);
            // the start zeroed colours 256 to 8191, the head's entries come after it
            assert_eq!(rig.clut[&4096], [0, 0, 0xaa]);
            assert_eq!(rig.clut[&4097], [0xff, 0xff, 0xff]);
            assert_eq!(rig.clut[&4098], [0, 0, 0]);
            assert!(rig.fb.iter().all(|&p| p == 0), "cleared to the background colour");
            assert!(!rig.overflowed);
            assert_eq!(h.size(), (W as u32, H as u32));
        }
    }

    #[test]
    fn a_fill_is_the_colour_then_the_inclusive_box() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.bus.fb.fill(5);
        let before = h.bus.stores;
        h.fill(3, 2, 4, 2).unwrap();
        assert_eq!(h.bus.stores - before, 5, "COLOR, then RECTI2D and its three operands");
        let painted: Vec<(usize, usize)> = (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|&(x, y)| h.bus.fb[y * W + x] == 0).collect();
        assert_eq!(painted, [(3, 2), (4, 2), (5, 2), (6, 2), (3, 3), (4, 3), (5, 3), (6, 3)]);
        // an empty box stores nothing, a box off the 16-bit range is a fault
        let n = h.bus.stores;
        h.fill(0, 0, 0, 5).unwrap();
        assert_eq!(h.bus.stores, n);
        assert_eq!(h.fill(70_000, 0, 1, 1), Err(Fault));
    }

    #[test]
    fn a_glyph_paints_its_cell_in_the_background_and_its_set_bits_in_the_foreground() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.bus.fb.fill(9);
        // three rows: a run of two at the left edge, two single bits, and a blank row
        h.glyph(8, 4, 8, &[0b1100_0000, 0b0101_0000, 0]).unwrap();
        let px = |x: usize, y: usize| h.bus.fb[y * W + x];
        let row = |y: usize| (8..16).map(|x| px(x, y)).collect::<Vec<u8>>();
        assert_eq!(row(4), [1, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(row(5), [0, 1, 0, 1, 0, 0, 0, 0]);
        assert_eq!(row(6), [0; 8]);
        assert_eq!((px(7, 4), px(16, 4), px(8, 3), px(8, 7)), (9, 9, 9, 9), "nothing outside the cell");
        assert!(!h.bus.overflowed);
    }

    #[test]
    fn a_dead_fifo_is_a_fault_and_a_reset_brings_it_back() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.bus.stuck = Some(63);
        assert_eq!(h.fill(0, 0, 2, 2), Err(Fault));
        // dead for good: no further stores even once the board drains
        h.bus.stuck = None;
        let n = h.bus.stores;
        assert_eq!(h.fill(0, 0, 2, 2), Err(Fault));
        assert_eq!(h.bus.stores, n);
        h.reset(BLUE, WHITE).unwrap();
        assert_eq!(h.fill(0, 0, 2, 2), Ok(()));
    }

    #[test]
    fn a_start_that_fails_is_a_fault_and_this_head_cannot_copy() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        // the wrong clock length for the revision
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK_BELOW_4, 4);
        assert_eq!(h.reset(BLUE, WHITE), Err(Fault));
        assert_eq!(h.bus.stores, 0);
        assert_eq!(h.copy_up(0, 8, 16, 8), Ok(false));
    }
}
