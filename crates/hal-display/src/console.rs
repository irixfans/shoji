//! NT's text screen over any `Head`: the character grid, cursor and scrolling, white on blue.
use crate::font::Font;
use crate::head::{Fault, Head, BLUE, WHITE};

const TAB: u32 = 8;
const SPACE: u8 = b' ';

/// Room for the character cells of the largest screen the console takes: 240 columns by 100 rows (1920 x 1200 in an
/// 8 x 12 font). A HAL keeps one in static storage; a bigger screen is serial only.
pub const MAX_CELLS: usize = 240 * 100;
pub type Cells = [u8; MAX_CELLS];

pub struct Console<'a, H: Head> {
    head: H,
    font: Font<'a>,
    /// The text on the screen, a byte a cell: a head that cannot copy rows scrolls by repainting from it.
    cells: &'a mut [u8],
    cols: u32,
    rows: u32,
    col: u32,
    row: u32,
}

impl<'a, H: Head> Console<'a, H> {
    /// Takes over `head`'s display, keeping its text in `cells`. A screen that does not fit them is a `Fault`.
    pub fn new(head: H, font: Font<'a>, cells: &'a mut [u8]) -> Result<Self, Fault> {
        let (w, h) = head.size();
        let (cols, rows) = (w / font.width, h / font.height);
        if cols == 0 || rows == 0 || cols as usize * rows as usize > cells.len() {
            return Err(Fault);
        }
        let mut c = Console { head, cols, rows, font, cells, col: 0, row: 0 };
        c.reclaim()?;
        Ok(c)
    }

    /// Takes the display back and clears it to blue: after a video driver has had it, as at a bug check.
    pub fn reclaim(&mut self) -> Result<(), Fault> {
        self.head.reset(BLUE, WHITE)?;
        self.col = 0;
        self.row = 0;
        self.cells.fill(SPACE);
        Ok(())
    }

    pub fn size(&self) -> (u32, u32) {
        (self.cols, self.rows)
    }

    /// The head, for a HAL that has to reach the board beside the console.
    pub fn head(&mut self) -> &mut H {
        &mut self.head
    }

    pub fn cursor(&self) -> (u32, u32) {
        (self.col, self.row)
    }

    /// Puts the cursor at (`col`, `row`), kept on the screen: what the kernel's `HalSetDisplayParameters` asks.
    pub fn set_cursor(&mut self, col: u32, row: u32) {
        self.col = col.min(self.cols - 1);
        self.row = row.min(self.rows - 1);
    }

    pub fn clear(&mut self) -> Result<(), Fault> {
        self.col = 0;
        self.row = 0;
        self.cells.fill(SPACE);
        self.head.fill(0, 0, self.cols * self.font.width, self.rows * self.font.height)
    }

    fn cell(&mut self, col: u32, row: u32) -> &mut u8 {
        &mut self.cells[(row * self.cols + col) as usize]
    }

    /// Up one text row: by the head's copy, or else by repainting every row from the cells.
    fn scroll(&mut self) -> Result<(), Fault> {
        let (cols, rows, ch) = (self.cols as usize, self.rows as usize, self.font.height);
        let w = self.cols * self.font.width;
        self.cells.copy_within(cols..cols * rows, 0);
        self.cells[cols * (rows - 1)..cols * rows].fill(SPACE);
        self.row = self.rows - 1;
        if self.head.copy_up(ch, w, (self.rows - 1) * ch, ch)? {
            return self.head.fill(0, self.row * ch, w, ch);
        }
        self.head.fill(0, 0, w, self.rows * ch)?;
        for r in 0..self.rows {
            for c in 0..self.cols {
                let ch_at = self.cells[(r * self.cols + c) as usize];
                if ch_at != SPACE {
                    self.head.glyph(c * self.font.width, r * ch, self.font.width, self.font.glyph(ch_at))?;
                }
            }
        }
        Ok(())
    }

    /// One character: control characters move the cursor, anything else is drawn.
    fn put(&mut self, c: u8) -> Result<(), Fault> {
        match c {
            b'\r' => self.col = 0,
            b'\n' => {
                self.col = 0;
                self.row += 1;
            }
            b'\t' => self.col = (self.col / TAB + 1) * TAB,
            _ => {
                self.head.glyph(self.col * self.font.width, self.row * self.font.height, self.font.width, self.font.glyph(c))?;
                *self.cell(self.col, self.row) = c;
                self.col += 1;
            }
        }
        if self.col >= self.cols {
            self.col = 0;
            self.row += 1;
        }
        if self.row >= self.rows {
            self.scroll()?;
        }
        Ok(())
    }

    /// Draws `s`; a head that stops answering ends the text.
    pub fn write(&mut self, s: &[u8]) {
        for &c in s {
            if self.put(c).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::fixture as tests;
    use crate::font::Rows;
    use crate::head::Rgb;
    use std::vec::Vec;

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Reset(Rgb, Rgb),
        Fill(u32, u32, u32, u32),
        Glyph(u32, u32, u32, u8),
        CopyUp(u32, u32, u32, u32),
    }

    /// A 32 x 36 pixel head that logs its calls; `blit` says whether it can copy.
    struct Log {
        calls: Vec<Call>,
        blit: bool,
        dead: bool,
    }

    impl Head for Log {
        fn size(&self) -> (u32, u32) {
            (32, 36)
        }
        fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
            self.calls.push(Call::Reset(back, fore));
            Ok(())
        }
        fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
            self.calls.push(Call::Fill(x, y, w, h));
            Ok(())
        }
        fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
            self.calls.push(Call::Glyph(x, y, w, rows[0]));
            if self.dead { Err(Fault) } else { Ok(()) }
        }
        fn copy_up(&mut self, y: u32, w: u32, h: u32, by: u32) -> Result<bool, Fault> {
            self.calls.push(Call::CopyUp(y, w, h, by));
            Ok(self.blit)
        }
    }

    fn console<'a>(rows: &'a mut Rows, cells: &'a mut [u8], blit: bool) -> Console<'a, Log> {
        let font = Font::parse(&tests::fnt(), rows).unwrap();
        let mut c = Console::new(Log { calls: Vec::new(), blit, dead: false }, font, cells).unwrap();
        c.head.calls.clear();
        c
    }

    #[test]
    fn taking_the_display_resets_the_head_to_white_on_blue() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let font = Font::parse(&tests::fnt(), &mut r).unwrap();
        let c = Console::new(Log { calls: Vec::new(), blit: true, dead: false }, font, &mut cells).unwrap();
        assert_eq!(c.head.calls, [Call::Reset(BLUE, WHITE)]);
        assert_eq!(c.size(), (4, 3));
    }

    #[test]
    fn a_head_that_does_not_override_driver_ran_sees_nothing() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.head.driver_ran();
        assert!(c.head.calls.is_empty());
    }

    #[test]
    fn a_character_is_one_cell_at_the_cursor() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.write(b"\x01\x02");
        assert_eq!(c.head.calls, [Call::Glyph(0, 0, 8, 1), Call::Glyph(8, 0, 8, 2)]);
        assert_eq!(c.cursor(), (2, 0));
    }

    #[test]
    fn the_cursor_follows_newline_return_tab_and_wraps_at_the_last_column() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.write(b"\x01\x01\r");
        assert_eq!(c.cursor(), (0, 0));
        c.write(b"\t");
        assert_eq!(c.cursor(), (0, 1));
        c.write(b"\x01\x01\x01\x01");
        assert_eq!(c.cursor(), (0, 2));
        c.write(b"\n");
        assert_eq!(c.cursor(), (0, 2));
    }

    #[test]
    fn the_cursor_can_be_placed_and_stays_on_the_screen() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.set_cursor(2, 1);
        c.write(b"\x01");
        assert_eq!(c.head.calls, [Call::Glyph(16, 12, 8, 1)]);
        c.set_cursor(99, 99);
        assert_eq!(c.cursor(), (3, 2));
    }

    #[test]
    fn a_full_screen_scrolls_up_one_row_and_clears_the_last() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.write(b"\n\n");
        c.head.calls.clear();
        c.write(b"\n");
        assert_eq!(c.head.calls, [Call::CopyUp(12, 32, 24, 12), Call::Fill(0, 24, 32, 12)]);
        assert_eq!(c.cursor(), (0, 2));
    }

    #[test]
    fn a_head_that_cannot_copy_repaints_the_screen_from_the_cells() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, false);
        c.write(b"\x01\n\x02\n\x03");
        c.head.calls.clear();
        c.write(b"\n");
        // rows 2 and 3 of the text are now rows 1 and 2 of the screen, and the first row is gone
        assert_eq!(c.head.calls, [Call::CopyUp(12, 32, 24, 12), Call::Fill(0, 0, 32, 36), Call::Glyph(0, 0, 8, 2), Call::Glyph(0, 12, 8, 3)]);
        assert_eq!(c.cursor(), (0, 2));
    }

    #[test]
    fn a_screen_that_does_not_fit_the_cells_is_refused() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 11]);
        let font = Font::parse(&tests::fnt(), &mut r).unwrap();
        assert!(Console::new(Log { calls: Vec::new(), blit: true, dead: false }, font, &mut cells).is_err());
    }

    #[test]
    fn reclaiming_clears_and_homes() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.write(b"\x01\n\x01");
        c.head.calls.clear();
        c.reclaim().unwrap();
        assert_eq!(c.head.calls, [Call::Reset(BLUE, WHITE)]);
        assert_eq!(c.cursor(), (0, 0));
    }

    #[test]
    fn a_head_that_stops_answering_ends_the_text() {
        let (mut r, mut cells) = (tests::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells, true);
        c.head.dead = true;
        c.write(b"\x01\x01\x01");
        assert_eq!(c.head.calls.len(), 1);
    }
}
