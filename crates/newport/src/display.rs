//! Newport as a boot text head (design 4.7), drawn as Linux's console does: a block fill per cell,
//! then a stipple row per scan line. A full screen scrolls with a screen-to-screen copy.
use crate::rex3::{self, drawmode0 as dm0, reg, Rex3, Timeout};
use crate::{CONSOLE_PALETTE, HOST_DRAWMODE1, TOPSCAN_ROW0, XYWIN_BIAS};
use hal_display::{Fault, Head, Rgb};
use mmio::Block;

/// The display node's identifier, in the `SGI-` family the other heads use. The one definition: the stage that writes the
/// node and the HAL that looks it up both import it.
pub const IDENTIFIER: &str = "SGI-NEWPORT";

/// Colour-map entries of the text screen's two colours, in the 16-colour text palette.
const BACKGROUND: u32 = 4;
const FOREGROUND: u32 = 15;
const IDLE_TRIES: u32 = 64;
const BLOCK: u32 = dm0::BLOCK | dm0::DOSETUP | dm0::STOP_X | dm0::STOP_Y;

pub struct Display<B: Block> {
    rex: Rex3<B>,
    width: u32,
    height: u32,
}

impl<B: Block> Display<B> {
    pub fn new(b: B, width: u32, height: u32) -> Self {
        Display { rex: Rex3::new(b), width, height }
    }

    /// A screen clear can take a while to drain, so the wait is longer than a driver's.
    fn idle(&mut self) -> Result<(), Fault> {
        (0..IDLE_TRIES).find_map(|_| self.rex.wait_graphics_idle().ok()).ok_or(Fault)
    }
}

impl From<Timeout> for Fault {
    fn from(_: Timeout) -> Fault {
        Fault
    }
}

impl<B: Block> Head for Display<B> {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        self.idle()?;
        self.rex.set(reg::CLIPMODE, rex3::CLIPMODE_OFF);
        self.rex.set(reg::XYWIN, XYWIN_BIAS);
        self.rex.set(reg::TOPSCAN, TOPSCAN_ROW0);
        self.rex.set(reg::WRMASK, 0xffff_ffff);
        self.rex.set(reg::DRAWMODE1, HOST_DRAWMODE1);
        for (i, rgb) in CONSOLE_PALETTE.iter().enumerate() {
            let rgb = match i as u32 {
                BACKGROUND => [back.0, back.1, back.2],
                FOREGROUND => [fore.0, fore.1, fore.2],
                _ => *rgb,
            };
            crate::cmap::set_entry(&mut self.rex, i as u16, rgb)?;
        }
        let (w, h) = (self.width, self.height);
        self.fill(0, 0, w, h)
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        self.idle()?;
        self.rex.set(reg::DRAWMODE0, dm0::DRAW | BLOCK);
        self.rex.set(reg::COLORI, BACKGROUND);
        self.rex.set(reg::XYSTARTI, x << 16 | y);
        self.rex.go(reg::XYENDI, (x + w - 1) << 16 | (y + h - 1));
        Ok(())
    }

    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        self.fill(x, y, w, rows.len() as u32)?;
        self.idle()?;
        self.rex.set(reg::COLORI, FOREGROUND);
        self.rex.set(reg::DRAWMODE0, dm0::DRAW | dm0::BLOCK | dm0::STOP_X | dm0::EN_ZPATTERN);
        self.rex.set(reg::XYSTARTI, x << 16 | y);
        self.rex.set(reg::XYENDI, (x + w - 1) << 16);
        for &r in rows {
            self.rex.go(reg::ZPATTERN, (r as u32) << 24);
        }
        Ok(())
    }

    fn copy_up(&mut self, y: u32, w: u32, h: u32, by: u32) -> Result<bool, Fault> {
        self.idle()?;
        self.rex.set(reg::DRAWMODE0, dm0::SCR2SCR | BLOCK);
        self.rex.set(reg::XYSTARTI, y);
        self.rex.set(reg::XYENDI, (w - 1) << 16 | (y + h - 1));
        self.rex.go(reg::XYMOVE, (-(by as i32) as u32) & 0xffff);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_display::font::{fixture, Font};
    use hal_display::Console;
    use std::vec::Vec;

    /// REX3 that is always idle and remembers each store.
    #[derive(Default)]
    struct Fake(Vec<(u32, u32)>);

    impl Block for Fake {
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

    fn console<'a>(rows: &'a mut hal_display::font::Rows, cells: &'a mut [u8]) -> Console<'a, Display<Fake>> {
        let font = Font::parse(&fixture::fnt(), rows).unwrap();
        let mut c = Console::new(Display::new(Fake::default(), 32, 36), font, cells).unwrap();
        c.head().rex.b.0.clear();
        c
    }

    fn writes<'a>(c: &'a mut Console<'_, Display<Fake>>) -> &'a Vec<(u32, u32)> {
        &c.head().rex.b.0
    }

    #[test]
    fn the_node_is_named_sgi_newport() {
        assert_eq!(IDENTIFIER, "SGI-NEWPORT");
    }

    #[test]
    fn a_glyph_is_a_background_cell_then_one_stipple_row_per_scan_line() {
        let (mut r, mut cells) = (fixture::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells);
        c.write(b"\x01");
        let w = writes(&mut c);
        let stipples: Vec<u32> = w.iter().filter(|w| w.0 == (reg::ZPATTERN | rex3::GO)).map(|w| w.1).collect();
        assert_eq!(stipples, [0x0100_0000; 12]);
        assert!(w.contains(&(reg::XYSTARTI, 0)));
        assert!(w.contains(&(reg::XYENDI | rex3::GO, 7 << 16 | 11)));
        assert_eq!(c.cursor(), (1, 0));
    }

    #[test]
    fn a_full_screen_scrolls_up_one_row_and_clears_the_last() {
        let (mut r, mut cells) = (fixture::rows(), [0u8; 12]);
        let mut c = console(&mut r, &mut cells);
        c.write(b"\n\n");
        c.head().rex.b.0.clear();
        c.write(b"\n");
        let w = writes(&mut c);
        assert!(w.contains(&(reg::DRAWMODE0, dm0::SCR2SCR | BLOCK)));
        assert!(w.contains(&(reg::XYMOVE | rex3::GO, 0xfff4)));
        assert_eq!(w.last(), Some(&(reg::XYENDI | rex3::GO, 31 << 16 | 35)));
    }

    #[test]
    fn taking_the_display_loads_white_on_blue_into_the_text_palette_and_clears() {
        let (mut r, mut cells) = (fixture::rows(), [0u8; 12]);
        let font = Font::parse(&fixture::fnt(), &mut r).unwrap();
        let mut c = Console::new(Display::new(Fake::default(), 32, 36), font, &mut cells).unwrap();
        let w = writes(&mut c);
        assert_eq!(w.last(), Some(&(reg::XYENDI | rex3::GO, 31 << 16 | 35)));
        assert!(w.contains(&(reg::TOPSCAN, TOPSCAN_ROW0)));
        // the colour map's data word is red, green, blue in the top three bytes
        assert!(w.iter().any(|x| x.1 == 0x0000_aa00));
        assert!(w.iter().any(|x| x.1 == 0xffff_ff00));
    }
}
