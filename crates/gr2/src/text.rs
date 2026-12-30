//! The Express board as the HAL's text head: the console microcode's `COLOR` and `RECTI2D` for fills and `CMOV2I` with
//! `DRAWCHAR` for glyphs.
//! `reset` is the whole text start, so the first boot text and the screen after a bug check take one path, and the two
//! text colours are palette entries of the page the boot window reads (CLUT index 4096 + n).
use crate::bringup::{text_start, Bus, Data};
use crate::fifo::Fifo;
use crate::palette;
use crate::probe::Board;
use crate::token::{cmov2i, color, data_port, drawchar, recti2d_top, Cmd, STRIP_ROWS};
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

fn fifo(win: &Window, data: &Data<'_>) -> Fifo {
    let mut f = Fifo::new(win.base);
    f.port = data_port(data.hq2.has_copy());
    f
}

impl<'a, B: Bus> TextHead<'a, B> {
    /// `win` is the window where `bus` reaches the board, with the lane rule the probe found; `board` is what `probe`
    /// returned and `data` the user's timing file and console images ([`text_start`]).
    pub fn new(bus: B, win: Window, board: Board, data: Data<'a>) -> Self {
        let fifo = fifo(&win, &data);
        TextHead { bus, win, board, data, fifo, batch: [Cmd::NONE; BATCH], queued: 0 }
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
        self.fifo.send(&mut self.bus, &self.batch[..n]).map_err(|e| {
            // a dead FIFO fails every later draw the same way: say it once, when it dies
            if e != cmd_core::Error::Dead {
                self.bus.note(format_args!("Express FIFO stopped: {e:?}"));
            }
            Fault
        })
    }

    /// Queues the box of `colour` at (`x`, `y`), `w` by `h` from the top; an empty box draws nothing and lines past the
    /// picture are cut off.
    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, colour: u8) -> Result<(), Fault> {
        let height = self.board.height;
        let h = h.min((height as u32).saturating_sub(y));
        if w == 0 || h == 0 {
            return Ok(());
        }
        let f = |v: u32| u16::try_from(v).map_err(|_| Fault);
        let (x2, y2) = (f(x.checked_add(w - 1).ok_or(Fault)?)?, f(y + h - 1)?);
        self.queue(color(colour))?;
        self.queue(recti2d_top(f(x)?, f(y)?, x2, y2, height).ok_or(Fault)?)
    }

    /// One palette entry of the text page.
    fn set_colour(&mut self, n: u8, c: Rgb) -> Result<(), Fault> {
        palette::load(&self.win, &mut self.bus, n as usize, [[c.0, c.1, c.2]].into_iter()).map_err(|e| {
            self.bus.note(format_args!("Express colour table write failed: {e:?}"));
            Fault
        })
    }
}

impl<B: Bus> Head for TextHead<'_, B> {
    fn size(&self) -> (u32, u32) {
        (self.board.width as u32, self.board.height as u32)
    }

    /// The text start empties the colour table past entry 255, so the two colours are written after it.
    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        text_start(&self.win, &mut self.bus, &self.board, &self.data).map_err(|e| {
            self.bus.note(format_args!("Express text start failed: {e:?}"));
            Fault
        })?;
        // a reset empties the FIFO, so the writer's dead mark and counts start over
        self.fifo = fifo(&self.win, &self.data);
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

    /// The cell's background box, then the set bits in the foreground, `DRAWCHAR` a strip of up to 18 rows from the
    /// bottom up. The token is transparent, so the box comes first; a cell the picture cuts off keeps only its box.
    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        self.rect(x, y, w, rows.len() as u32, BACK)?;
        let (n, height) = (rows.len() as u32, self.board.height as u32);
        let w = w.min(8);
        if w != 0 && n != 0 && y + n <= height {
            let x = u16::try_from(x).map_err(|_| Fault)?;
            let keep = 0xff00u32 >> w & 0xff;
            self.queue(color(FORE))?;
            for (k, strip) in rows.rchunks(STRIP_ROWS).enumerate() {
                // row words run from the strip's bottom row, the leftmost pixel in bit 15
                let mut words = [0u32; STRIP_ROWS];
                for (word, &bits) in words.iter_mut().zip(strip.iter().rev()) {
                    *word = (bits as u32 & keep) << 8;
                }
                let line = y + n - 1 - (k * STRIP_ROWS) as u32;
                let at = u16::try_from(height - 1 - line).map_err(|_| Fault)?;
                self.queue(cmov2i(x, at))?;
                self.queue(drawchar(w, &words[..strip.len()]).ok_or(Fault)?)?;
            }
        }
        self.flush()
    }

    /// The kernel console pair has no `RECTCOPY`, and the console repaints its rows from its cells.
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
    use crate::Lane;
    use mmio::Io;
    use std::collections::BTreeMap;
    use std::vec::Vec;

    const FIFO: u64 = 0x40000;
    const COLOR_AT: u64 = FIFO + 0x648;
    const RECT_AT: u64 = FIFO + 0x654;
    const CMOV_AT: u64 = FIFO + 0x658;
    const CHAR_AT: u64 = FIFO + 0x660;
    const DATA_AT: u64 = FIFO + 0x77c;
    const W: usize = 64;
    const H: usize = 48;

    /// A board that keeps the microstores, executes `COLOR`, `RECTI2D`, `CMOV2I` and `DRAWCHAR` into a frame buffer of
    /// palette indices (counting y from the bottom as the board does), applies colour table writes through the XMAP5
    /// broadcast port, and drains a status count of 20 a read.
    struct Rig {
        store: Store,
        fb: Vec<u8>,
        colour: u8,
        /// The token being collected: its address and the words so far.
        pending: (u64, Vec<u32>),
        /// The `CMOV2I` position, y from the bottom.
        at: (u32, u32),
        count: u32,
        stuck: Option<u32>,
        overflowed: bool,
        stores: usize,
        addr: [u8; 2],
        rgb: Vec<u8>,
        clut: BTreeMap<u16, [u8; 3]>,
        resets: u32,
        /// Every box the board was sent, as the four words of `RECTI2D`.
        boxes: Vec<[u32; 4]>,
        /// Every `DRAWCHAR` as its 25 words, with the position it drew at.
        chars: Vec<((u32, u32), Vec<u32>)>,
        notes: Vec<std::string::String>,
        /// Where data words were stored.
        ports: std::collections::BTreeSet<u64>,
    }

    impl Rig {
        /// One pixel at (`x`, `y`), y from the bottom, in the current colour.
        fn paint(&mut self, x: u32, y: u32) {
            self.fb[(H - 1 - y as usize) * W + x as usize] = self.colour;
        }

        fn new() -> Self {
            Rig { store: Store::default(), fb: std::vec![7; W * H], colour: 0, pending: (0, Vec::new()), at: (0, 0), count: 0, stuck: None, overflowed: false, stores: 0, addr: [0; 2], rgb: Vec::new(), clut: BTreeMap::new(), resets: 0, boxes: Vec::new(), chars: Vec::new(), notes: Vec::new(), ports: Default::default() }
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
                        RECT_AT | CMOV_AT | CHAR_AT => self.pending = (p, std::vec![v]),
                        DATA_AT | FIFO => {
                            self.ports.insert(p);
                            self.pending.1.push(v);
                        }
                        _ => {}
                    }
                    let (kind, q) = (self.pending.0, self.pending.1.clone());
                    match (kind, q.len()) {
                        (RECT_AT, 4) => {
                            self.boxes.push([q[0], q[1], q[2], q[3]]);
                            for y in q[1]..=q[3] {
                                (q[0]..=q[2]).for_each(|x| self.paint(x, y));
                            }
                        }
                        (CMOV_AT, 2) => self.at = (q[0], q[1]),
                        (CHAR_AT, 25) => {
                            for i in 0..q[1] {
                                for c in 0..q[0] {
                                    let row = q[7 + i as usize];
                                    if row >> (if q[2] == 1 { 15 } else { 31 } - c) & 1 != 0 {
                                        self.paint(self.at.0 + c, self.at.1 + i);
                                    }
                                }
                            }
                            self.chars.push((self.at, q));
                        }
                        _ => return,
                    }
                    self.pending = (0, Vec::new());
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
        fn note(&mut self, why: core::fmt::Arguments<'_>) {
            self.notes.push(std::format!("{why}"));
        }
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
    fn data_words_go_to_the_port_the_loaded_image_reads() {
        let gr = build(Kind::Ge7, &ge7_recs());
        let ge = Image::parse(Kind::Ge7, &gr).unwrap();
        for (copy, port) in [(None, DATA_AT), (Some((409, [0x6275, 0, 0, 0, 0])), FIFO)] {
            let mut recs = hq2_recs().to_vec();
            recs.extend(copy);
            let hr = build(Kind::Hq2, &recs);
            let hq = Image::parse(Kind::Hq2, &hr).unwrap();
            let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
            h.reset(BLUE, WHITE).unwrap();
            assert_eq!(h.bus.ports.iter().copied().collect::<Vec<_>>(), [port]);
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
    fn a_fill_is_sent_from_the_bottom_line_of_the_picture_and_a_box_past_it_is_cut_off() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.bus.boxes.clear();
        h.fill(3, 2, 4, 2).unwrap();
        // lines 2 and 3 of 48 are rows 45 and 44 from the bottom, the lower first
        assert_eq!(h.bus.boxes, [[3, 44, 6, 45]]);
        h.bus.boxes.clear();
        h.fill(0, H as u32 - 2, 8, 5).unwrap();
        assert_eq!(h.bus.boxes, [[0, 0, 7, 1]], "the last two lines");
        h.bus.boxes.clear();
        h.fill(0, H as u32, 8, 5).unwrap();
        assert!(h.bus.boxes.is_empty(), "wholly below the picture");
    }

    #[test]
    fn a_glyph_paints_its_cell_in_the_background_and_its_set_bits_in_the_foreground() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.bus.fb.fill(9);
        let before = h.bus.stores;
        // three rows: a run of two at the left edge, two single bits, and a blank row
        h.glyph(8, 4, 8, &[0b1100_0000, 0b0101_0000, 0]).unwrap();
        let px = |x: usize, y: usize| h.bus.fb[y * W + x];
        let row = |y: usize| (8..16).map(|x| px(x, y)).collect::<Vec<u8>>();
        assert_eq!(row(4), [1, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(row(5), [0, 1, 0, 1, 0, 0, 0, 0]);
        assert_eq!(row(6), [0; 8]);
        assert_eq!((px(7, 4), px(16, 4), px(8, 3), px(8, 7)), (9, 9, 9, 9), "nothing outside the cell");
        assert!(!h.bus.overflowed);
        // COLOR and a box, COLOR, then one CMOV2I and one 25-word DRAWCHAR for the whole cell
        assert_eq!(h.bus.stores - before, 5 + 1 + 2 + 25);
        assert_eq!(h.bus.boxes.last(), Some(&[8, 41, 15, 43]));
    }

    #[test]
    fn a_glyph_is_one_strip_at_its_lowest_line_with_the_bottom_row_first_and_the_leftmost_pixel_on_top() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.glyph(8, 4, 8, &[0b1100_0000, 0b0101_0000, 0b0000_0001]).unwrap();
        let (at, words) = h.bus.chars.last().unwrap();
        // the cell's last line is 6 from the top, so row 41 from the bottom of 48
        assert_eq!(*at, (8, 41));
        let mut want = [0u32; 25];
        want[..10].copy_from_slice(&[8, 3, 1, 0, 0, 0, 0, 0x0100, 0x5000, 0xc000]);
        assert_eq!(words[..], want[..]);
    }

    #[test]
    fn a_narrow_cell_draws_only_its_own_columns() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.glyph(0, 0, 3, &[0xff]).unwrap();
        let (_, words) = h.bus.chars.last().unwrap();
        assert_eq!((words[0], words[7]), (3, 0xe000), "width 3 and only the top three bits");
        assert_eq!((0..8).map(|x| h.bus.fb[x]).collect::<Vec<u8>>(), [1, 1, 1, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_cell_taller_than_one_strip_is_sent_as_strips_of_18_rows_from_the_bottom_up() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        // 20 rows, row r holding the single bit r mod 8 from the left, so a misplaced strip shows
        let rows: Vec<u8> = (0..20).map(|r| 0x80 >> (r % 8)).collect();
        h.glyph(2, 10, 8, &rows).unwrap();
        assert_eq!(h.bus.chars.len(), 2);
        let ((lo_at, lo), (hi_at, hi)) = (&h.bus.chars[0], &h.bus.chars[1]);
        // the lower strip holds lines 2 to 19 of the cell with its last line first, the upper lines 0 and 1
        assert_eq!((lo_at.1, lo[1]), (48 - 1 - 29, 18));
        assert_eq!((hi_at.1, hi[1]), (48 - 1 - 11, 2));
        assert_eq!(lo[7], 0x80u32 >> (19 % 8) << 8);
        assert_eq!(hi[7], 0x80u32 >> (1 % 8) << 8);
        for r in 0..20usize {
            let row: Vec<u8> = (2..10).map(|x| h.bus.fb[(10 + r) * W + x]).collect();
            let mut want = [0u8; 8];
            want[r % 8] = 1;
            assert_eq!(row, want, "line {r}");
        }
        assert!(!h.bus.overflowed);
    }

    #[test]
    fn a_cell_the_picture_cuts_off_keeps_its_clipped_box_and_draws_no_glyph() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        h.bus.fb.fill(9);
        h.glyph(0, H as u32 - 2, 8, &[0xff; 4]).unwrap();
        assert!(h.bus.chars.is_empty());
        assert_eq!(h.bus.fb[(H - 2) * W..(H - 1) * W].iter().filter(|&&p| p == 0).count(), 8);
        assert_eq!(h.bus.fb[(H - 3) * W], 9);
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
        assert_eq!(h.bus().notes, ["Express text start failed: Clock { len: 17 }"]);
    }

    #[test]
    fn a_fifo_that_stops_is_reported_once_and_not_again_for_every_later_draw() {
        let (hr, gr) = images();
        let (hq, ge) = (Image::parse(Kind::Hq2, &hr).unwrap(), Image::parse(Kind::Ge7, &gr).unwrap());
        let mut h = head(Rig::new(), &hq, &ge, &CLOCK7_60, 4);
        h.reset(BLUE, WHITE).unwrap();
        assert!(h.bus().notes.is_empty());
        h.bus.stuck = Some(63);
        assert_eq!(h.fill(0, 0, 2, 2), Err(Fault));
        assert_eq!(h.fill(0, 0, 2, 2), Err(Fault));
        assert_eq!(h.bus().notes, ["Express FIFO stopped: Timeout"]);
    }
}
