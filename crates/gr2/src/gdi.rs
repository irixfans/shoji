//! The Express board as a display driver DLL's head on the console microcode set: a solid fill is `COLOR` then
//! `RECTI2D`, every other call is declined and pushed from the mirror as runs. y runs from the top for both
//! tokens (inferred); no glyph runs or copy until the console `RECTCOPY` is known. The pointer is VC1's hardware
//! cursor ([`cursor`]), not the FIFO.
use crate::cursor::{self, Adjust, GLYPH_WORDS};
use crate::fifo::Fifo;
use crate::probe::{attach, Board, ProbeError};
use crate::timing::Rate;
use crate::token::{color, recti2d, Cmd};
use crate::Window;
use cmd_core::{Error, Stall};
use gdi_core::{Chip as GdiChip, Mirror, Point, Pointer, Rect};
use mmio::{Io, Lane};

/// The miniport's private request for the display driver: the board window and the lane rule the miniport probed.
pub const IOCTL_REGS: u32 = 0x0023_2000;
pub use gdi_core::IOCTL_SAY;

/// What `IOCTL_REGS` returns: the window's kernel address and the lane rule (0 through, 1 xor 4, 2 reversed).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegsReply {
    pub base: u32,
    pub lane: u32,
}

impl RegsReply {
    pub const fn new(base: u32, lane: Lane) -> Self {
        let lane = match lane {
            Lane::Through => 0,
            Lane::Xor4 => 1,
            Lane::Reversed => 2,
        };
        RegsReply { base, lane }
    }

    pub fn lane(&self) -> Option<Lane> {
        match self.lane {
            0 => Some(Lane::Through),
            1 => Some(Lane::Xor4),
            2 => Some(Lane::Reversed),
            _ => None,
        }
    }
}

/// Commands one `send` carries: eight runs.
const BATCH: usize = 16;

pub struct Chip<B> {
    pub b: B,
    pub fifo: Fifo,
    screen: Rect,
    /// The first failed send; the board is dead after it.
    fault: Option<Error>,
    mark: (u64, u32),
    batch: [Cmd; BATCH],
    queued: usize,
    win: Window,
    /// The timing file's cursor adjustments; None where the cursor is not modelled (a screen under 1026 wide, no timing set).
    adjust: Option<Adjust>,
    pointer: PointerState,
}

#[derive(Clone, Copy)]
struct PointerState {
    glyph: [u16; GLYPH_WORDS],
    hot: Point,
    at: Option<Point>,
    loaded: bool,
    shown: bool,
    /// The frame table register as last written; 0 when unknown, so the next position writes it.
    frame: u16,
}

impl PointerState {
    const NONE: PointerState = PointerState { glyph: [0; GLYPH_WORDS], hot: Point { x: 0, y: 0 }, at: None, loaded: false, shown: false, frame: 0 };
}

impl<B: Io + Stall> Chip<B> {
    /// The console token set is the same pair on every board the probe accepts, so nothing here depends on the revision.
    pub fn new(b: B, win: Window, board: &Board) -> Self {
        let screen = Rect::new(0, 0, board.width as i32, board.height as i32);
        // the text start put the cursor frame table in on a wide screen; the narrow one is not modelled (unknown)
        let adjust = Rate::for_monitor(board.monitor).filter(|_| board.width > 1025).map(Rate::cursor_adjust);
        let pointer = PointerState { frame: cursor::FRAME_CURSOR, ..PointerState::NONE };
        Chip { b, fifo: Fifo::new(win.base, win.lane), screen, fault: None, mark: (0, 0), batch: [Cmd::NONE; BATCH], queued: 0, win, adjust, pointer }
    }

    /// Reads the board at `win` without storing to it, then takes it: the HAL or the miniport started it already.
    pub fn open(mut b: B, win: Window) -> Result<Self, ProbeError> {
        let board = attach(&win, &mut b)?;
        Ok(Self::new(b, win, &board))
    }

    pub fn fault(&self) -> Option<Error> {
        self.fault
    }

    /// Words stored to the FIFO since start-up.
    pub fn stores(&self) -> u64 {
        self.fifo.acct.sent
    }

    fn queue(&mut self, c: Cmd) {
        if self.queued == BATCH {
            self.flush();
        }
        self.batch[self.queued] = c;
        self.queued += 1;
    }

    fn flush(&mut self) {
        let n = core::mem::take(&mut self.queued);
        if let Err(e) = self.fifo.send(&mut self.b, &self.batch[..n]) {
            self.fault.get_or_insert(e);
        }
    }

    /// Hides the cursor if it is on.
    fn hide_pointer(&mut self) {
        if core::mem::take(&mut self.pointer.shown) {
            cursor::show(&self.win, &mut self.b, false);
        }
    }

    /// Loads the saved glyph and colours, then places it.
    fn apply_pointer(&mut self) -> bool {
        self.hide_pointer();
        self.pointer.frame = 0;
        if cursor::load(&self.win, &mut self.b, &self.pointer.glyph).is_err() {
            self.pointer.loaded = false;
            return false;
        }
        self.place_pointer();
        true
    }

    /// Moves the glyph to the saved position, or switches it off where the registers cannot hold it.
    fn place_pointer(&mut self) {
        let p = &mut self.pointer;
        let spot = p.at.zip(self.adjust).and_then(|(at, adj)| cursor::place(at, p.hot, adj));
        match spot {
            Some(s) => {
                cursor::position(&self.win, &mut self.b, s, p.frame);
                p.frame = s.frame;
                if !p.shown {
                    cursor::show(&self.win, &mut self.b, true);
                    p.shown = true;
                }
            }
            None => self.hide_pointer(),
        }
    }

    /// One run: the corners are inclusive.
    fn run(&mut self, pixel: u8, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.queue(color(pixel));
        self.queue(recti2d(x0 as u16, y0 as u16, x1 as u16, y1 as u16));
    }
}

/// Whether row `y` of the span `left..right` has exactly the run `i..=j` of `c`: the same extent, so the
/// run above can be merged into the one below.
fn same_run(m: &Mirror, y: i32, left: i32, right: i32, i: usize, j: usize, c: u8) -> bool {
    let row = m.row(y, left, right);
    row[i..=j].iter().all(|&p| p == c) && (i == 0 || row[i - 1] != c) && (j + 1 == row.len() || row[j + 1] != c)
}

impl<B: Io + Stall> GdiChip for Chip<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        let Some(r) = r.intersect(&m.bounds()).and_then(|r| r.intersect(&self.screen)) else { return };
        if m.bytes_per_pixel() != 1 {
            return;
        }
        for y in r.top..r.bottom {
            let row = m.row(y, r.left, r.right);
            let mut i = 0;
            while i < row.len() {
                let c = row[i];
                let mut j = i;
                while j + 1 < row.len() && row[j + 1] == c {
                    j += 1;
                }
                if y == r.top || !same_run(m, y - 1, r.left, r.right, i, j, c) {
                    let mut end = y + 1;
                    while end < r.bottom && same_run(m, end, r.left, r.right, i, j, c) {
                        end += 1;
                    }
                    self.run(c, r.left + i as i32, y, r.left + j as i32, end - 1);
                }
                i = j + 1;
            }
        }
        self.flush();
    }

    fn fill(&mut self, r: Rect, pixel: u32) -> bool {
        if pixel > 0xff || self.fault.is_some() {
            return false;
        }
        let Some(r) = r.intersect(&self.screen) else { return true };
        self.run(pixel as u8, r.left, r.top, r.right - 1, r.bottom - 1);
        self.flush();
        self.fault.is_none()
    }

    fn set_pointer(&mut self, p: Option<&Pointer>, hot: Point, at: Option<Point>) -> bool {
        let glyph = if self.adjust.is_some() { p.and_then(cursor::glyph_words) } else { None };
        let Some(glyph) = glyph else {
            self.hide_pointer();
            self.pointer.loaded = false;
            return false;
        };
        (self.pointer.glyph, self.pointer.hot, self.pointer.at, self.pointer.loaded) = (glyph, hot, at, true);
        self.apply_pointer()
    }

    fn move_pointer(&mut self, at: Option<Point>) {
        if self.pointer.loaded {
            self.pointer.at = at;
            self.place_pointer();
        }
    }

    fn restore_pointer(&mut self) {
        if self.pointer.loaded {
            self.apply_pointer();
        }
    }

    fn bus(&self) -> (u32, u32) {
        ((self.fifo.acct.sent - self.mark.0) as u32, self.fifo.space.reads.wrapping_sub(self.mark.1))
    }

    fn bus_reset(&mut self) {
        self.mark = (self.fifo.acct.sent, self.fifo.space.reads);
    }
}
