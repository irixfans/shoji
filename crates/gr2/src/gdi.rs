//! The Express board as a display driver DLL's head on the console microcode set: a solid fill is `COLOR` then
//! `RECTI2D`, a text run is `CMOV2I` and `DRAWCHAR` per glyph strip, a screen copy is `RECTCOPY` where the loaded pair has
//! it, and every other call is declined and pushed from the mirror as runs. Fills count y from the bottom
//! ([`recti2d_top`]), `RECTCOPY` from the top. The pointer is VC1's hardware cursor ([`cursor`]), not the FIFO.
use crate::cursor::{self, Adjust, Picture, GLYPH_WORDS};
use crate::fifo::Fifo;
use crate::load::has_copy;
use crate::probe::{attach, Board, ProbeError};
use crate::start::STATE_FULL;
use crate::stream;
use crate::timing::Rate;
use crate::token::{cmov2i, color, copy_lines, data_port, drawchar, rectcopy, recti2d_top, Cmd, STRIP_ROWS, STRIP_WIDTH};
use crate::Window;
use cmd_core::{Error, Stall};
use gdi_core::{Chip as GdiChip, Glyph, Mirror, Point, Pointer, Rect};
use gr2_defs::ge7;
use crate::Lane;
use mmio::Io;

/// The miniport's private request for the display driver: the board window and the lane rule the miniport probed.
pub const IOCTL_REGS: u32 = 0x0023_2000;
pub use gdi_core::IOCTL_SAY;

/// What `IOCTL_REGS` returns: the window's kernel address and the lane rule (0 through, 1 xor 4, 2 reversed, 3 narrow accesses).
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
            Lane::Narrow => 3,
        };
        RegsReply { base, lane }
    }

    pub fn lane(&self) -> Option<Lane> {
        match self.lane {
            0 => Some(Lane::Through),
            1 => Some(Lane::Xor4),
            2 => Some(Lane::Reversed),
            3 => Some(Lane::Narrow),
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
    /// The loaded pair has `RECTCOPY`.
    copy: bool,
    /// The first failed send; the board is dead after it.
    fault: Option<Error>,
    mark: (u64, u32),
    batch: [Cmd; BATCH],
    queued: usize,
    win: Window,
    /// The timing file's cursor adjustments; None where the cursor is not modelled (a screen under 1026 wide, no timing set).
    adjust: Option<Adjust>,
    /// The picture the pointer moves over; the probe refuses a flat panel, so this is always a CRT.
    picture: Picture,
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
    /// Which console pair is loaded is read from the board; nothing else here depends on the board's revision.
    pub fn new(mut b: B, win: Window, board: &Board) -> Self {
        let screen = Rect::new(0, 0, board.width as i32, board.height as i32);
        // the text start put the cursor frame table in on a wide screen; the narrow one is not modelled (unknown)
        let adjust = Rate::for_monitor(board.monitor).filter(|_| board.width > 1025).map(Rate::cursor_adjust);
        let pointer = PointerState { frame: cursor::FRAME_CURSOR, ..PointerState::NONE };
        let copy = has_copy(&win, &mut b);
        let mut fifo = Fifo::new(win.base);
        fifo.port = data_port(copy);
        Chip { b, fifo, screen, copy, fault: None, mark: (0, 0), batch: [Cmd::NONE; BATCH], queued: 0, win, adjust, picture: Picture { height: board.height, panel: false }, pointer }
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
        let spot = p.at.zip(self.adjust).and_then(|(at, adj)| cursor::place(at, p.hot, adj, self.picture));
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

    /// Queues `g` as strips of up to 32 columns and 18 rows, each its own `CMOV2I` at the strip's lowest line and a
    /// `DRAWCHAR` of its rows bottom first. False for a glyph the token cannot take: empty, or not wholly on the screen.
    fn glyph(&mut self, g: &Glyph<'_>) -> bool {
        let inside = g.x >= 0 && g.y >= 0 && g.x as i64 + g.w as i64 <= self.screen.right as i64 && g.y as i64 + g.h as i64 <= self.screen.bottom as i64;
        if g.w == 0 || g.h == 0 || !inside {
            return false;
        }
        for col in (0..g.w).step_by(STRIP_WIDTH as usize) {
            let width = (g.w - col).min(STRIP_WIDTH);
            let mut above = g.h;
            while above > 0 {
                let n = above.min(STRIP_ROWS as u32);
                let mut words = [0u32; STRIP_ROWS];
                for (i, word) in words[..n as usize].iter_mut().enumerate() {
                    let row = g.bits.get((above as usize - 1 - i) * g.pitch + col as usize / 8..).unwrap_or(&[]);
                    let bits = row.iter().take(4).fold(0u32, |w, &b| w << 8 | b as u32) << (8 * (4 - row.len().min(4)));
                    let bits = bits & (u32::MAX << (32 - width));
                    *word = if width > 16 { bits } else { bits >> 16 };
                }
                let line = g.y as u32 + above - 1;
                let (Some(at), Some(strip)) = (u16::try_from(self.screen.bottom as u32 - 1 - line).ok(), drawchar(width, &words[..n as usize])) else {
                    return false;
                };
                self.queue(cmov2i((g.x as u32 + col) as u16, at));
                self.queue(strip);
                above -= n;
            }
        }
        true
    }

    /// One run: the corners are inclusive.
    fn run(&mut self, pixel: u8, x0: i32, y0: i32, x1: i32, y1: i32) {
        if let Some(c) = recti2d_top(x0 as u16, y0 as u16, x1 as u16, y1 as u16, self.screen.bottom as u16) {
            self.queue(color(pixel));
            self.queue(c);
        }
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

    /// One token a pass; the rectangles do not overlap, so their order does not matter.
    fn copy(&mut self, src: Point, dst: Rect) -> bool {
        if !self.copy || self.fault.is_some() {
            return false;
        }
        let Some(r) = dst.intersect(&self.screen) else { return true };
        let (sx, sy) = (src.x + r.left - dst.left, src.y + r.top - dst.top);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if sx < 0 || sy < 0 || sx + w > self.screen.right || sy + h > self.screen.bottom {
            return false;
        }
        // a short picture is the bottom rows of the 1024-line space
        let top = 1024 - self.screen.bottom;
        let pass = copy_lines(w as u16) as i32;
        for at in (0..h).step_by(pass as usize) {
            let n = pass.min(h - at);
            self.queue(rectcopy(sx as u16, (top + sy + at) as u16, w as u16, n as u16, r.left as u16, (top + r.top + at) as u16));
        }
        self.flush();
        self.fault.is_none()
    }

    fn glyphs(&mut self, pixel: u32, glyphs: &mut dyn Iterator<Item = Glyph<'_>>) -> bool {
        if pixel > 0xff || self.fault.is_some() {
            return false;
        }
        let mut first = true;
        let mut ok = true;
        for g in glyphs {
            if core::mem::take(&mut first) {
                self.queue(color(pixel as u8));
            }
            ok = self.glyph(&g);
            if !ok {
                break;
            }
        }
        self.flush();
        ok && self.fault.is_none()
    }

    /// A recorded stream, replayed only onto the full microcode and only when every record is good.
    fn gl_tokens(&mut self, mut words: &[u32]) -> bool {
        if self.fault.is_some() || self.win.rd(&mut self.b, ge7::ucode_ready::OFFSET) != STATE_FULL || !stream::valid(words) {
            return false;
        }
        while let Some((addr, operands, rest)) = stream::split(words) {
            if let Err(e) = self.fifo.send_run(&mut self.b, addr, operands) {
                self.fault = Some(e);
                return false;
            }
            words = rest;
        }
        true
    }

    fn glyph_accel(&self) -> bool {
        true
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
