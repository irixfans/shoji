//! The STOP text on a PCI VGA card: the card is put in 80 x 25 text mode with the IBM VGA register set, the loader's OEM font goes into
//! plane 2, and text is written to the character cells. There is no BIOS to do it (`HalCallBios` answers FALSE), and no VPro head.
use hal_display::font::Font;

pub const COLS: u32 = 80;
pub const ROWS: u32 = 25;
const TAB: u32 = 8;
/// Bright white on blue, NT's text screen.
const ATTRIBUTE: u8 = 0x1f;
const SPACE: u8 = b' ';
/// The text page (B8000) from the start of the card's legacy memory (A0000), and one glyph's room in plane 2.
const TEXT: u32 = 0x1_8000;
const GLYPH: u32 = 32;
const CELL_HEIGHT: usize = 16;

/// The card's legacy ranges, ports 0x3c0 to 0x3df and the memory from 0xa0000, one byte at a time.
pub trait Legacy {
    fn out(&mut self, port: u16, v: u8);
    fn inp(&mut self, port: u16) -> u8;
    fn poke(&mut self, off: u32, v: u8);
    fn peek(&mut self, off: u32) -> u8;
}

/// The first of each index and data port pair.
const AC: u16 = 0x3c0;
const MISC: u16 = 0x3c2;
const SEQ: u16 = 0x3c4;
const DAC_MASK: u16 = 0x3c6;
const DAC_INDEX: u16 = 0x3c8;
const DAC_DATA: u16 = 0x3c9;
const GC: u16 = 0x3ce;
const CRTC: u16 = 0x3d4;
const STATUS: u16 = 0x3da;

/// BIOS mode 3: 720 x 400, 9 dot cells 16 lines high, colour addressing (ports 0x3d4 and 0x3da).
const MISC_TEXT: u8 = 0x67;
const SEQ_TEXT: [u8; 4] = [0x00, 0x03, 0x00, 0x02];
const CRTC_TEXT: [u8; 25] = [
    0x5f, 0x4f, 0x50, 0x82, 0x55, 0x81, 0xbf, 0x1f, 0x00, 0x4f, 0x0d, 0x0e, 0x00, 0x00, 0x00, 0x00, 0x9c, 0x8e, 0x8f, 0x28, 0x1f, 0x96, 0xb9, 0xa3,
    0xff,
];
const GC_TEXT: [u8; 9] = [0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x0e, 0x00, 0xff];
const AC_TEXT: [u8; 21] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x14, 0x07, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x0c, 0x00, 0x0f, 0x08, 0x00,
];
/// The DAC entries the attribute controller's 16 colours name, in 6 bits a channel: the EGA colours.
const PALETTE: [(u8, [u8; 3]); 16] = [
    (0x00, [0x00, 0x00, 0x00]),
    (0x01, [0x00, 0x00, 0x2a]),
    (0x02, [0x00, 0x2a, 0x00]),
    (0x03, [0x00, 0x2a, 0x2a]),
    (0x04, [0x2a, 0x00, 0x00]),
    (0x05, [0x2a, 0x00, 0x2a]),
    (0x14, [0x2a, 0x15, 0x00]),
    (0x07, [0x2a, 0x2a, 0x2a]),
    (0x38, [0x15, 0x15, 0x15]),
    (0x39, [0x15, 0x15, 0x3f]),
    (0x3a, [0x15, 0x3f, 0x15]),
    (0x3b, [0x15, 0x3f, 0x3f]),
    (0x3c, [0x3f, 0x15, 0x15]),
    (0x3d, [0x3f, 0x15, 0x3f]),
    (0x3e, [0x3f, 0x3f, 0x15]),
    (0x3f, [0x3f, 0x3f, 0x3f]),
];

/// Whether `text` is the head of a bug check's screen ("STOP: ..."), the one print that may take the card from a video driver.
pub fn is_stop_text(text: &[u8]) -> bool {
    text.windows(5).any(|w| w == b"STOP:")
}

pub struct Text<L: Legacy> {
    l: L,
    col: u32,
    row: u32,
}

impl<L: Legacy> Text<L> {
    /// Takes the card: text mode, the font, a blue screen.
    pub fn new(l: L, font: &Font) -> Self {
        let mut t = Text { l, col: 0, row: 0 };
        t.reclaim(font);
        t
    }

    /// Takes the card back after a video driver had it, as at a bug check.
    pub fn reclaim(&mut self, font: &Font) {
        self.set_mode();
        self.load_font(font);
        self.clear();
        self.col = 0;
        self.row = 0;
    }

    pub fn size(&self) -> (u32, u32) {
        (COLS, ROWS)
    }

    pub fn cursor(&self) -> (u32, u32) {
        (self.col, self.row)
    }

    pub fn set_cursor(&mut self, col: u32, row: u32) {
        self.col = col.min(COLS - 1);
        self.row = row.min(ROWS - 1);
    }

    pub fn write(&mut self, s: &[u8]) {
        for &c in s {
            self.put(c);
        }
    }

    fn seq(&mut self, i: u8, v: u8) {
        self.l.out(SEQ, i);
        self.l.out(SEQ + 1, v);
    }

    fn gc(&mut self, i: u8, v: u8) {
        self.l.out(GC, i);
        self.l.out(GC + 1, v);
    }

    fn crtc(&mut self, i: u8, v: u8) {
        self.l.out(CRTC, i);
        self.l.out(CRTC + 1, v);
    }

    fn set_mode(&mut self) {
        self.l.out(MISC, MISC_TEXT);
        // the sequencer is held in synchronous reset while its clocking and memory mode change
        self.seq(0, 0x01);
        for (i, &v) in SEQ_TEXT.iter().enumerate() {
            self.seq(i as u8 + 1, v);
        }
        self.seq(0, 0x03);
        // CRTC registers 0 to 7 ignore writes while CR11 bit 7 is set
        self.crtc(0x11, CRTC_TEXT[0x11] & 0x7f);
        for (i, &v) in CRTC_TEXT.iter().enumerate() {
            self.crtc(i as u8, v);
        }
        for (i, &v) in GC_TEXT.iter().enumerate() {
            self.gc(i as u8, v);
        }
        // the flip-flop is back at "index" after a read of the status port; an index written with bit 5 clear leaves the palette to the
        // attribute controller's own registers, so they are loaded with the screen off
        self.l.inp(STATUS);
        for (i, &v) in AC_TEXT.iter().enumerate() {
            self.l.out(AC, i as u8);
            self.l.out(AC, v);
        }
        self.l.out(DAC_MASK, 0xff);
        for (n, rgb) in PALETTE {
            self.l.out(DAC_INDEX, n);
            for c in rgb {
                self.l.out(DAC_DATA, c);
            }
        }
        // the hardware cursor off
        self.crtc(0x0a, 0x20);
        self.l.inp(STATUS);
        self.l.out(AC, 0x20);
    }

    /// The font goes to plane 2, 32 bytes a character, with the cell's 16 lines centred round the glyph's rows.
    fn load_font(&mut self, font: &Font) {
        self.seq(2, 0x04);
        self.seq(4, 0x07);
        self.gc(5, 0x00);
        self.gc(6, 0x04);
        self.gc(4, 0x02);
        let top = (CELL_HEIGHT - font.height as usize) / 2;
        for c in 0..=255u8 {
            let glyph = font.glyph(c);
            for r in 0..GLYPH as usize {
                let v = r.checked_sub(top).and_then(|i| glyph.get(i)).copied().unwrap_or(0);
                self.l.poke(u32::from(c) * GLYPH + r as u32, v);
            }
        }
        self.seq(2, SEQ_TEXT[1]);
        self.seq(4, SEQ_TEXT[3]);
        self.gc(5, GC_TEXT[5]);
        self.gc(6, GC_TEXT[6]);
        self.gc(4, GC_TEXT[4]);
    }

    fn clear(&mut self) {
        for i in 0..COLS * ROWS {
            self.cell(i, SPACE);
        }
    }

    fn cell(&mut self, i: u32, c: u8) {
        self.l.poke(TEXT + 2 * i, c);
        self.l.poke(TEXT + 2 * i + 1, ATTRIBUTE);
    }

    fn scroll(&mut self) {
        let row = 2 * COLS;
        for i in 0..row * (ROWS - 1) {
            let v = self.l.peek(TEXT + row + i);
            self.l.poke(TEXT + i, v);
        }
        for col in 0..COLS {
            self.cell((ROWS - 1) * COLS + col, SPACE);
        }
        self.row = ROWS - 1;
    }

    fn put(&mut self, c: u8) {
        match c {
            b'\r' => self.col = 0,
            b'\n' => {
                self.col = 0;
                self.row += 1;
            }
            b'\t' => self.col = (self.col / TAB + 1) * TAB,
            _ => {
                self.cell(self.row * COLS + self.col, c);
                self.col += 1;
            }
        }
        if self.col >= COLS {
            self.col = 0;
            self.row += 1;
        }
        if self.row >= ROWS {
            self.scroll();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_display::font::Rows;
    use std::vec;
    use std::vec::Vec;

    /// The VGA registers the text screen uses, with the rules that matter: CRTC 0 to 7 locked by CR11 bit 7, the attribute controller's
    /// flip-flop and a palette that only loads while its index has bit 5 clear, and a memory write that lands in the plane or page the
    /// registers select (anything else fails the test).
    struct Card {
        misc: u8,
        seq: [u8; 5],
        seq_i: u8,
        crtc: [u8; 25],
        crtc_i: u8,
        gc: [u8; 9],
        gc_i: u8,
        ac: [u8; 21],
        ac_i: u8,
        ac_data: bool,
        screen_on: bool,
        dac: [[u8; 3]; 256],
        dac_i: u8,
        dac_c: usize,
        font: Vec<u8>,
        text: Vec<u8>,
    }

    impl Card {
        fn new() -> Self {
            Card {
                misc: 0,
                seq: [0; 5],
                seq_i: 0,
                // as a BIOS leaves it: CR0 to 7 write-protected
                crtc: { let mut c = [0; 25]; c[0x11] = 0x8e; c },
                crtc_i: 0,
                gc: [0; 9],
                gc_i: 0,
                ac: [0; 21],
                ac_i: 0,
                ac_data: false,
                screen_on: false,
                dac: [[0; 3]; 256],
                dac_i: 0,
                dac_c: 0,
                font: vec![0; 0x1_0000],
                text: vec![0; 0x8000],
            }
        }

        /// The text geometry the CRTC registers give: columns, rows, and the cell's height in lines.
        fn geometry(&self) -> (u32, u32, u32) {
            let cell = u32::from(self.crtc[9] & 0x1f) + 1;
            let lines = u32::from(self.crtc[0x12]) | (u32::from(self.crtc[7] & 0x02) << 7) | (u32::from(self.crtc[7] & 0x40) << 3);
            (u32::from(self.crtc[1]) + 1, (lines + 1) / cell, cell)
        }

        fn char_at(&self, col: u32, row: u32) -> (u8, u8) {
            let i = 2 * (row * COLS + col) as usize;
            (self.text[i], self.text[i + 1])
        }

        fn line(&self, row: u32) -> std::string::String {
            (0..COLS).map(|c| self.char_at(c, row).0 as char).collect::<std::string::String>().trim_end().into()
        }
    }

    impl Legacy for Card {
        fn out(&mut self, port: u16, v: u8) {
            match port {
                AC => {
                    if !self.ac_data {
                        self.ac_i = v & 0x1f;
                        self.screen_on = v & 0x20 != 0;
                    } else if (self.ac_i as usize) < 21 && !(self.ac_i < 16 && self.screen_on) {
                        self.ac[self.ac_i as usize] = v;
                    }
                    self.ac_data = !self.ac_data;
                }
                MISC => self.misc = v,
                SEQ => self.seq_i = v,
                0x3c5 => self.seq[self.seq_i as usize] = v,
                DAC_MASK => assert_eq!(v, 0xff),
                DAC_INDEX => (self.dac_i, self.dac_c) = (v, 0),
                DAC_DATA => {
                    self.dac[self.dac_i as usize][self.dac_c] = v;
                    self.dac_c += 1;
                    if self.dac_c == 3 {
                        (self.dac_i, self.dac_c) = (self.dac_i.wrapping_add(1), 0);
                    }
                }
                GC => self.gc_i = v,
                0x3cf => self.gc[self.gc_i as usize] = v,
                CRTC => self.crtc_i = v,
                0x3d5 => {
                    let locked = self.crtc[0x11] & 0x80 != 0 && self.crtc_i < 8;
                    if !locked {
                        self.crtc[self.crtc_i as usize] = v;
                    }
                }
                _ => panic!("write to port {port:#x}"),
            }
        }

        fn inp(&mut self, port: u16) -> u8 {
            assert_eq!(port, STATUS);
            self.ac_data = false;
            0
        }

        fn poke(&mut self, off: u32, v: u8) {
            let text_page = self.gc[6] & 0x0c == 0x0c && self.seq[2] == 0x03;
            if self.misc & 0x02 == 0 {
                panic!("memory is off");
            }
            if text_page && self.gc[5] & 0x10 != 0 {
                self.text[off as usize - TEXT as usize] = v;
            } else if self.seq[2] == 0x04 && self.seq[4] & 0x04 != 0 && self.gc[5] == 0 && self.gc[6] & 0x0c == 0x04 {
                self.font[off as usize] = v;
            } else {
                panic!("a write at {off:#x} with SR2 {:#x} SR4 {:#x} GR5 {:#x} GR6 {:#x}", self.seq[2], self.seq[4], self.gc[5], self.gc[6]);
            }
        }

        fn peek(&mut self, off: u32) -> u8 {
            self.text[off as usize - TEXT as usize]
        }
    }

    fn rows() -> std::boxed::Box<Rows> {
        std::boxed::Box::new([[0; 16]; 256])
    }

    /// Glyph `c` is twelve rows of `c * 16 + 1`; characters past 3 are blank.
    fn glyphs(rows: &mut Rows) -> Font<'_> {
        let bytes: Vec<u8> = (0..4u8).flat_map(|c| [c * 16 + 1; 12]).collect();
        Font::from_glyphs(8, 12, &bytes, rows).unwrap()
    }

    #[test]
    fn only_a_bug_checks_text_takes_the_card_from_a_video_driver() {
        assert!(is_stop_text(b"\nSTOP: c000021a {Fatal System Error}\n"));
        assert!(is_stop_text(b"*** STOP: 0x0000001E (0xC0000005)"));
        assert!(!is_stop_text(b"bcm570x: register miniport status 00000000\n"));
        assert!(!is_stop_text(b""));
    }

    #[test]
    fn the_registers_make_an_80_by_25_text_screen_of_16_line_cells() {
        let mut r = rows();
        let t = Text::new(Card::new(), &glyphs(&mut r));
        assert_eq!(t.l.geometry(), (80, 25, 16));
        assert_eq!(t.l.misc, 0x67, "colour addressing, memory on");
        assert!(t.l.screen_on, "the attribute controller ends with video enabled");
        let mut crtc = CRTC_TEXT;
        crtc[0x0a] = 0x20;
        assert_eq!(t.l.crtc, crtc, "the table, with the hardware cursor off");
        assert_eq!(t.l.ac, AC_TEXT);
        assert_eq!(t.l.gc, GC_TEXT);
        assert_eq!(t.l.seq[1..], SEQ_TEXT, "the clocking and memory mode, the map mask back to the text planes");
        assert_eq!(t.l.seq[0], 0x03, "the sequencer is out of reset");
    }

    #[test]
    fn white_on_blue_through_the_attribute_controller_and_the_dac() {
        let mut r = rows();
        let t = Text::new(Card::new(), &glyphs(&mut r));
        let (_, attr) = t.l.char_at(0, 0);
        let (fore, back) = (usize::from(attr & 0x0f), usize::from(attr >> 4));
        assert_eq!(t.l.dac[t.l.ac[fore] as usize], [0x3f, 0x3f, 0x3f]);
        assert_eq!(t.l.dac[t.l.ac[back] as usize], [0x00, 0x00, 0x2a]);
    }

    #[test]
    fn the_font_lands_in_plane_2_32_bytes_a_character_centred_in_the_cell() {
        let mut r = rows();
        let t = Text::new(Card::new(), &glyphs(&mut r));
        let mut want = [0u8; 32];
        want[2..14].fill(0x21);
        assert_eq!(t.l.font[2 * 32..3 * 32], want, "glyph 2: twelve rows between two blank lines either side");
        assert!(t.l.font[4 * 32..].iter().all(|&b| b == 0), "characters past the font's are blank");
    }

    #[test]
    fn a_new_screen_is_spaces_and_the_cursor_is_at_the_top_left() {
        let mut r = rows();
        let t = Text::new(Card::new(), &glyphs(&mut r));
        assert!((0..ROWS).all(|r| (0..COLS).all(|c| t.l.char_at(c, r) == (b' ', 0x1f))));
        assert_eq!(t.cursor(), (0, 0));
        assert_eq!(t.size(), (80, 25));
    }

    #[test]
    fn text_goes_to_the_cells_with_newline_return_and_tab() {
        let mut r = rows();
        let mut t = Text::new(Card::new(), &glyphs(&mut r));
        t.write(b"*** STOP\r\nab\tc");
        assert_eq!(t.l.line(0), "*** STOP");
        assert_eq!(t.l.line(1), "ab      c");
        assert_eq!(t.cursor(), (9, 1));
        assert_eq!(t.l.char_at(0, 0), (b'*', 0x1f));
    }

    #[test]
    fn a_long_line_wraps_and_the_screen_scrolls_at_the_bottom() {
        let mut r = rows();
        let mut t = Text::new(Card::new(), &glyphs(&mut r));
        for i in 0..ROWS {
            t.write(&[b'A' + i as u8, b'\n']);
        }
        assert_eq!(t.cursor(), (0, 24), "the 25th newline scrolled the first row away");
        assert_eq!(t.l.line(0), "B");
        assert_eq!(t.l.line(23), "Y");
        assert_eq!(t.l.line(24), "", "the new last row is blank");
        t.write(&[b'x'; 81]);
        assert_eq!(t.l.line(23).len(), 80);
        assert_eq!(t.l.line(24), "x");
    }

    #[test]
    fn the_cursor_is_kept_on_the_screen() {
        let mut r = rows();
        let mut t = Text::new(Card::new(), &glyphs(&mut r));
        t.set_cursor(200, 100);
        assert_eq!(t.cursor(), (79, 24));
        t.set_cursor(3, 7);
        t.write(b"z");
        assert_eq!(t.l.char_at(3, 7).0, b'z');
    }

    #[test]
    fn reclaiming_clears_the_screen_and_reloads_the_font_over_what_a_driver_left() {
        let mut r = rows();
        let font = glyphs(&mut r);
        let mut t = Text::new(Card::new(), &font);
        t.write(b"boot text");
        t.l.font.fill(0xff);
        t.l.crtc = [0; 25];
        t.l.crtc[0x11] = 0x8e;
        t.l.misc = 0xe3;
        t.reclaim(&font);
        assert_eq!(t.l.geometry(), (80, 25, 16));
        assert_eq!(t.l.misc, 0x67);
        assert_eq!(t.l.line(0), "");
        assert_eq!(t.cursor(), (0, 0));
        assert_eq!(t.l.font[2 * 32 + 2], 0x21);
        assert_eq!(t.l.font[0xff * 32], 0, "plane 2 holds the font and nothing a graphics mode left");
    }
}
