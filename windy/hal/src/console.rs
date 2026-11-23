//! Boot text on Newport (design 4.7), drawn as Linux's console does: a block fill per cell, then
//! a stipple row per scan line. A full screen scrolls with a screen-to-screen copy.
use crate::font::Font;
use ip22hw::backend::Backend;
use ip22hw::newport::{CONSOLE_PALETTE, HOST_DRAWMODE1, TOPSCAN_ROW0, XYWIN_BIAS};
use ip22hw::rex3::{self, drawmode0 as dm0, reg, Rex3, Timeout};

const BACKGROUND: u32 = 4;
const FOREGROUND: u32 = 15;
const TAB: u32 = 8;
const IDLE_TRIES: u32 = 64;
const BLOCK: u32 = dm0::BLOCK | dm0::DOSETUP | dm0::STOP_X | dm0::STOP_Y;

pub struct Console<'a, B: Backend> {
    rex: Rex3<B>,
    font: Font<'a>,
    cols: u32,
    rows: u32,
    col: u32,
    row: u32,
}

impl<'a, B: Backend> Console<'a, B> {
    /// Takes over the display at `width` x `height` pixels.
    pub fn new(b: B, font: Font<'a>, width: u32, height: u32) -> Result<Self, Timeout> {
        let mut c = Console { rex: Rex3::new(b), cols: width / font.width, rows: height / font.height, font, col: 0, row: 0 };
        c.reclaim()?;
        Ok(c)
    }

    /// Sets the drawing state and the 16 text colours again and clears the screen: after a
    /// video driver has had the display, as at a bug check.
    pub fn reclaim(&mut self) -> Result<(), Timeout> {
        let c = self;
        c.idle()?;
        c.rex.set(reg::CLIPMODE, rex3::CLIPMODE_OFF);
        c.rex.set(reg::XYWIN, XYWIN_BIAS);
        c.rex.set(reg::TOPSCAN, TOPSCAN_ROW0);
        c.rex.set(reg::WRMASK, 0xffff_ffff);
        c.rex.set(reg::DRAWMODE1, HOST_DRAWMODE1);
        for (i, rgb) in CONSOLE_PALETTE.iter().enumerate() {
            ip22hw::cmap::set_entry(&mut c.rex, i as u16, *rgb)?;
        }
        c.clear()
    }

    /// A screen clear can take a while to drain, so the wait is longer than a driver's.
    fn idle(&mut self) -> Result<(), Timeout> {
        (0..IDLE_TRIES).find_map(|_| self.rex.wait_graphics_idle().ok()).ok_or(Timeout)
    }

    pub fn size(&self) -> (u32, u32) {
        (self.cols, self.rows)
    }

    pub fn cursor(&self) -> (u32, u32) {
        (self.col, self.row)
    }

    /// Fills a pixel rectangle with the background.
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Timeout> {
        self.idle()?;
        self.rex.set(reg::DRAWMODE0, dm0::DRAW | BLOCK);
        self.rex.set(reg::COLORI, BACKGROUND);
        self.rex.set(reg::XYSTARTI, x << 16 | y);
        self.rex.go(reg::XYENDI, (x + w - 1) << 16 | (y + h - 1));
        Ok(())
    }

    pub fn clear(&mut self) -> Result<(), Timeout> {
        self.col = 0;
        self.row = 0;
        self.fill(0, 0, self.cols * self.font.width, self.rows * self.font.height)
    }

    fn scroll(&mut self) -> Result<(), Timeout> {
        let (w, h) = (self.cols * self.font.width, self.font.height);
        self.idle()?;
        self.rex.set(reg::DRAWMODE0, dm0::SCR2SCR | BLOCK);
        self.rex.set(reg::XYSTARTI, h);
        self.rex.set(reg::XYENDI, (w - 1) << 16 | (self.rows * h - 1));
        self.rex.go(reg::XYMOVE, (-(h as i32) as u32) & 0xffff);
        self.row = self.rows - 1;
        self.fill(0, self.row * h, w, h)
    }

    fn glyph(&mut self, c: u8) -> Result<(), Timeout> {
        let (x, y) = (self.col * self.font.width, self.row * self.font.height);
        self.fill(x, y, self.font.width, self.font.height)?;
        self.idle()?;
        self.rex.set(reg::COLORI, FOREGROUND);
        self.rex.set(reg::DRAWMODE0, dm0::DRAW | dm0::BLOCK | dm0::STOP_X | dm0::EN_ZPATTERN);
        self.rex.set(reg::XYSTARTI, x << 16 | y);
        self.rex.set(reg::XYENDI, (x + self.font.width - 1) << 16);
        for &r in self.font.glyph(c) {
            self.rex.go(reg::ZPATTERN, (r as u32) << 24);
        }
        Ok(())
    }

    /// One character: control characters move the cursor, anything else is drawn.
    fn put(&mut self, c: u8) -> Result<(), Timeout> {
        match c {
            b'\r' => self.col = 0,
            b'\n' => {
                self.col = 0;
                self.row += 1;
            }
            b'\t' => self.col = (self.col / TAB + 1) * TAB,
            _ => {
                self.glyph(c)?;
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

    /// Draws `s`; a REX3 that stops answering ends the text.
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
    use crate::font::Rows;
    use std::vec::Vec;

    /// REX3 that is always idle and remembers each store.
    #[derive(Default)]
    struct Fake(Vec<(u32, u32)>);

    impl Backend for Fake {
        fn read8(&mut self, _: u32) -> u8 {
            0
        }
        fn write8(&mut self, _: u32, _: u8) {}
        fn read32(&mut self, _: u32) -> u32 {
            0
        }
        fn write32(&mut self, off: u32, v: u32) {
            self.0.push((off, v));
        }
        fn sync(&mut self) {}
        fn stall_us(&mut self, _: u32) {}
    }

    fn console(rows: &mut Rows) -> Console<'_, Fake> {
        let font = Font::parse(&crate::font::tests::fnt(), rows).unwrap();
        let mut c = Console::new(Fake::default(), font, 32, 36).unwrap();
        c.rex.b.0.clear();
        c
    }

    fn stipples(c: &Console<Fake>) -> Vec<u32> {
        c.rex.b.0.iter().filter(|w| w.0 == (reg::ZPATTERN | rex3::GO)).map(|w| w.1).collect()
    }

    #[test]
    fn a_glyph_is_a_background_cell_then_one_stipple_row_per_scan_line() {
        let mut r = crate::font::tests::rows();
        let mut c = console(&mut r);
        c.write(b"\x01");
        assert_eq!(stipples(&c), [0x0100_0000; 12]);
        assert!(c.rex.b.0.contains(&(reg::XYSTARTI, 0)));
        assert!(c.rex.b.0.contains(&(reg::XYENDI | rex3::GO, 7 << 16 | 11)));
        assert_eq!(c.cursor(), (1, 0));
    }

    #[test]
    fn the_cursor_follows_newline_return_tab_and_wraps_at_the_last_column() {
        let mut r = crate::font::tests::rows();
        let mut c = console(&mut r);
        assert_eq!(c.size(), (4, 3));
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
    fn a_full_screen_scrolls_up_one_row_and_clears_the_last() {
        let mut r = crate::font::tests::rows();
        let mut c = console(&mut r);
        c.write(b"\n\n");
        c.rex.b.0.clear();
        c.write(b"\n");
        let w = &c.rex.b.0;
        assert!(w.contains(&(reg::DRAWMODE0, dm0::SCR2SCR | BLOCK)));
        assert!(w.contains(&(reg::XYMOVE | rex3::GO, 0xfff4)));
        assert_eq!(w.last(), Some(&(reg::XYENDI | rex3::GO, 31 << 16 | 35)));
        assert_eq!(c.cursor(), (0, 2));
    }
}
