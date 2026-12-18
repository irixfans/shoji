//! GBE's hardware cursor: a 32 by 32 glyph of two-bit pixels (0 transparent, 1 to 3 the three cursor colours) over the
//! picture, bypassing the gamma map. Registers and rules are the crime repository's `devices/gbe/gbe.md` ("Cursor glyph and
//! crosshair", the `CRS_*` entries and the IRIX kernel's `crimePositionCursor`).
use crime_defs::gbe as r;

use crate::mode::Regs;

/// 32 rows of two 16-pixel words.
pub const GLYPH_WORDS: usize = 64;
/// `CRS_CTL` bit 0.
const ENABLE: u32 = 1;
/// Colour 1 is black and colour 2 white, in the colour map's `RR GG BB 00` byte order (the kernel's text port writes white as 0xffffff00).
const BLACK: u32 = 0;
const WHITE: u32 = 0xffff_ff00;
/// The IRIX kernel packs each coordinate into 12 bits, x in 11:0 and y in 27:16.
const COORD_MAX: i32 = 0xfff;

/// The glyph for a GDI pointer: `and` over `xor`, one `u32` a row with column 0 in bit 31. AND 0 XOR 0 is black (colour 1),
/// AND 0 XOR 1 white (colour 2), AND 1 XOR 0 the screen (transparent). Both 1 inverts the screen, which the cursor cannot do: None.
pub fn glyph(and: &[u32; 32], xor: &[u32; 32]) -> Option<[u32; GLYPH_WORDS]> {
    let mut g = [0u32; GLYPH_WORDS];
    for row in 0..32 {
        if and[row] & xor[row] != 0 {
            return None;
        }
        for (half, word) in g[2 * row..2 * row + 2].iter_mut().enumerate() {
            for k in 0..16 {
                let bit = 31 - (16 * half + k);
                let code = match ((and[row] >> bit) & 1, (xor[row] >> bit) & 1) {
                    (0, 0) => 1,
                    (0, _) => 2,
                    _ => 0,
                };
                *word |= code << (30 - 2 * k);
            }
        }
    }
    Some(g)
}

/// `CRS_POS` for a pointer at `at` whose hot spot is `hot` pixels into the glyph, as the kernel writes it. A glyph corner
/// above or left of the screen's origin, or past 12 bits: None, hidden (unknown: how wide the register is and whether it is signed).
pub fn position(at: (i32, i32), hot: (i32, i32)) -> Option<u32> {
    let (x, y) = (at.0 - hot.0, at.1 - hot.1);
    ((0..=COORD_MAX).contains(&x) && (0..=COORD_MAX).contains(&y)).then(|| x as u32 | (y as u32) << 16)
}

/// What the display shows of the cursor, kept to put it back after a mode set clears it.
pub struct Cursor {
    glyph: [u32; GLYPH_WORDS],
    pos: u32,
    loaded: bool,
    placed: bool,
    on: bool,
}

impl Cursor {
    /// Nothing loaded, nothing shown: all zero, so the device extension's zeroed memory is a valid one.
    pub const fn new() -> Self {
        Cursor { glyph: [0; GLYPH_WORDS], pos: 0, loaded: false, placed: false, on: false }
    }

    /// Takes `glyph` as the pointer and shows it at `pos` (None: hidden). The cursor is off while the glyph loads.
    pub fn load<G: Regs>(&mut self, g: &mut G, glyph: &[u32; GLYPH_WORDS], pos: Option<u32>) {
        self.off(g);
        self.glyph = *glyph;
        self.loaded = true;
        self.write_glyph(g);
        self.place(g, pos);
    }

    /// Moves the glyph to `pos`, or hides it. A move is the kernel's retrace sequence: off, position, on.
    pub fn place<G: Regs>(&mut self, g: &mut G, pos: Option<u32>) {
        self.placed = pos.is_some();
        self.pos = pos.unwrap_or(0);
        match pos {
            Some(p) if self.loaded => {
                self.off(g);
                g.wr(r::crs_pos::OFFSET as u32, p);
                g.wr(r::crs_ctl::OFFSET as u32, ENABLE);
                self.on = true;
            }
            _ => self.off(g),
        }
    }

    /// Puts the cursor back after a mode set switched it off and wrote the text port's colours.
    pub fn restore<G: Regs>(&mut self, g: &mut G) {
        self.on = false;
        if self.loaded {
            self.write_glyph(g);
            let pos = self.placed.then_some(self.pos);
            self.place(g, pos);
        }
    }

    fn off<G: Regs>(&mut self, g: &mut G) {
        if self.on {
            g.wr(r::crs_ctl::OFFSET as u32, 0);
            self.on = false;
        }
    }

    fn write_glyph<G: Regs>(&self, g: &mut G) {
        g.wr(r::crs_cm::OFFSET as u32, BLACK);
        g.wr(r::crs_cm::OFFSET as u32 + r::crs_cm::STRIDE as u32, WHITE);
        for (i, w) in self.glyph.iter().enumerate() {
            g.wr(r::crs_gly::OFFSET as u32 + r::crs_gly::STRIDE as u32 * i as u32, *w);
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    #[derive(Default)]
    struct Fake(Vec<(u32, u32)>);

    impl Regs for Fake {
        fn wr(&mut self, off: u32, v: u32) {
            self.0.push((off, v));
        }
        fn rd(&mut self, _: u32) -> u32 {
            0
        }
        fn stall_us(&mut self, _: u32) {}
    }

    const POS: u32 = r::crs_pos::OFFSET as u32;
    const CTL: u32 = r::crs_ctl::OFFSET as u32;
    const GLY: u32 = r::crs_gly::OFFSET as u32;

    /// 3 by 2: black, white, clear on the first row; the second row clear.
    fn arrow() -> ([u32; 32], [u32; 32]) {
        let (mut and, mut xor) = ([!0u32; 32], [0u32; 32]);
        and[0] = 0x3fff_ffff;
        xor[0] = 0x4000_0000;
        (and, xor)
    }

    #[test]
    fn a_pointer_is_two_bit_pixels_leftmost_in_the_top_bits_of_the_first_word_of_its_row() {
        let (and, xor) = arrow();
        let g = glyph(&and, &xor).unwrap();
        assert_eq!(g[0], 0b01 << 30 | 0b10 << 28);
        assert_eq!(g.iter().filter(|&&w| w != 0).count(), 1);
        // the right half of a row: column 16 is the top pair of the second word, column 31 the bottom pair
        let (mut and, mut xor) = ([!0u32; 32], [0u32; 32]);
        and[5] = !(1 << 15 | 1);
        xor[5] = 1;
        let g = glyph(&and, &xor).unwrap();
        assert_eq!((g[10], g[11]), (0, 0b01 << 30 | 0b10));
    }

    #[test]
    fn a_pixel_that_inverts_the_screen_is_refused() {
        let (and, mut xor) = arrow();
        xor[3] = 0x8000_0000;
        assert!(glyph(&and, &xor).is_none());
    }

    #[test]
    fn the_position_is_the_pointer_less_the_hot_spot_in_twelve_bits_a_coordinate() {
        assert_eq!(position((100, 50), (1, 2)), Some(99 | 48 << 16));
        assert_eq!(position((0, 0), (0, 0)), Some(0));
        assert_eq!(position((1279, 1023), (0, 0)), Some(1279 | 1023 << 16));
        // a glyph corner off the top or left is not a position the register is known to take
        assert_eq!(position((2, 50), (3, 0)), None);
        assert_eq!(position((50, 2), (0, 3)), None);
        assert_eq!(position((0x1000, 0), (0, 0)), None);
    }

    #[test]
    fn a_load_writes_the_glyph_with_the_cursor_off_and_switches_it_on_last() {
        let (and, xor) = arrow();
        let (mut g, mut c) = (Fake::default(), Cursor::new());
        c.load(&mut g, &glyph(&and, &xor).unwrap(), position((100, 50), (1, 2)));
        assert_eq!(g.0[0], (r::crs_cm::OFFSET as u32, BLACK));
        assert_eq!(g.0[1], (r::crs_cm::OFFSET as u32 + 4, WHITE));
        assert_eq!(g.0[2], (GLY, 0b01 << 30 | 0b10 << 28));
        assert_eq!(g.0.len(), 2 + 64 + 2);
        assert_eq!(g.0[66..], [(POS, 99 | 48 << 16), (CTL, 1)]);
        assert!(g.0.iter().all(|w| w.0 != CTL || w.1 == 1), "never on before it was off: it started off");
    }

    #[test]
    fn a_load_over_a_shown_cursor_switches_it_off_first() {
        let (and, xor) = arrow();
        let gl = glyph(&and, &xor).unwrap();
        let (mut g, mut c) = (Fake::default(), Cursor::new());
        c.load(&mut g, &gl, Some(5));
        g.0.clear();
        c.load(&mut g, &gl, Some(7));
        assert_eq!(g.0[0], (CTL, 0));
        assert_eq!(g.0.last(), Some(&(CTL, 1)));
    }

    #[test]
    fn a_move_is_off_position_on_and_a_hide_is_one_write_then_none() {
        let (and, xor) = arrow();
        let (mut g, mut c) = (Fake::default(), Cursor::new());
        c.load(&mut g, &glyph(&and, &xor).unwrap(), Some(1));
        g.0.clear();
        c.place(&mut g, Some(9));
        assert_eq!(g.0, [(CTL, 0), (POS, 9), (CTL, 1)]);
        g.0.clear();
        c.place(&mut g, None);
        c.place(&mut g, None);
        assert_eq!(g.0, [(CTL, 0)]);
        g.0.clear();
        c.place(&mut g, Some(4));
        assert_eq!(g.0, [(POS, 4), (CTL, 1)]);
    }

    #[test]
    fn a_move_before_any_glyph_writes_nothing() {
        let (mut g, mut c) = (Fake::default(), Cursor::new());
        c.place(&mut g, Some(3));
        assert!(g.0.is_empty());
    }

    #[test]
    fn a_mode_set_that_switched_the_cursor_off_is_undone_from_what_was_kept() {
        let (and, xor) = arrow();
        let (mut g, mut c) = (Fake::default(), Cursor::new());
        c.load(&mut g, &glyph(&and, &xor).unwrap(), Some(11));
        g.0.clear();
        c.restore(&mut g);
        assert_eq!(g.0[0], (r::crs_cm::OFFSET as u32, BLACK));
        assert_eq!(g.0[2], (GLY, 0b01 << 30 | 0b10 << 28));
        assert_eq!(g.0[66..], [(POS, 11), (CTL, 1)]);
        // a hidden pointer stays hidden
        c.place(&mut g, None);
        g.0.clear();
        c.restore(&mut g);
        assert_eq!(g.0.iter().filter(|w| w.0 == CTL).count(), 0);
        let (mut g, mut fresh) = (Fake::default(), Cursor::new());
        fresh.restore(&mut g);
        assert!(g.0.is_empty());
    }
}
