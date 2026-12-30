//! Encoders for the console tokens the text and display heads use: `COLOR`, `RECTI2D`, `CMOV2I` and `DRAWCHAR`. A
//! token is a store whose address is the command (slot = offset bits 10:2); the stored word is its first operand and
//! the rest go to the data port. Operand layouts are the PROM routines' as the gr2 pipeline page reads them.
use gr2_defs::hq2::fifo_window;

pub const COLOR_SLOT: u32 = 402;
pub const RECTI2D_SLOT: u32 = 405;
pub const CMOV2I_SLOT: u32 = 406;
pub const DRAWCHAR_SLOT: u32 = 408;
/// Only the PROM's console pair has this one.
pub const RECTCOPY_SLOT: u32 = 409;

/// A slot's address inside the board window.
pub const fn slot_addr(slot: u32) -> u64 {
    fifo_window::OFFSET + slot as u64 * 4
}

/// The kernel image's and the X server's data port (slot 479).
pub const DATA_PORT: u64 = fifo_window::OFFSET + 0x77c;
/// The data port the PROM's own routines use (slot 0).
pub const PROM_DATA_PORT: u64 = fifo_window::OFFSET;

/// The data port for the loaded pair, told apart by its copy routine.
pub const fn data_port(copy: bool) -> u64 {
    if copy {
        PROM_DATA_PORT
    } else {
        DATA_PORT
    }
}

/// The longest command encoded here, in words: a `DRAWCHAR` strip, the width then six header words and 18 row words.
pub const MAX_WORDS: usize = 25;
/// Rows one `DRAWCHAR` carries, and the widest strip in pixels; a taller or wider glyph is sent in several.
pub const STRIP_ROWS: usize = 18;
pub const STRIP_WIDTH: u32 = 32;

/// One command: `words[0]` goes to the token's address, the rest to the data port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cmd {
    addr: u64,
    n: u8,
    w: [u32; MAX_WORDS],
}

impl Cmd {
    pub const NONE: Cmd = Cmd { addr: 0, n: 0, w: [0; MAX_WORDS] };

    const fn new(slot: u32, words: &[u32]) -> Cmd {
        let mut w = [0; MAX_WORDS];
        let mut i = 0;
        while i < words.len() {
            w[i] = words[i];
            i += 1;
        }
        Cmd { addr: slot_addr(slot), n: words.len() as u8, w }
    }

    pub const fn addr(&self) -> u64 {
        self.addr
    }

    pub fn words(&self) -> &[u32] {
        &self.w[..self.n as usize]
    }

    pub const fn len(&self) -> usize {
        self.n as usize
    }
}

/// `COLOR`: the pixel value later drawing uses (its meaning as an index is inferred).
pub const fn color(pixel: u8) -> Cmd {
    Cmd::new(COLOR_SLOT, &[pixel as u32])
}

/// `RECTI2D`: the box from (`x1`, `y1`) to (`x2`, `y2`), both corners drawn (the PROM clears with
/// width - 1 and height - 1), y as the board counts it, from the bottom ([`recti2d_top`]). The inclusive corner is inferred.
pub const fn recti2d(x1: u16, y1: u16, x2: u16, y2: u16) -> Cmd {
    Cmd::new(RECTI2D_SLOT, &[x1 as u32, y1 as u32, x2 as u32, y2 as u32])
}

/// `RECTI2D` for a box in screen lines counted from the top of a `height`-line picture, both corners drawn. The console
/// tokens count y from the bottom, and a short picture is the bottom `height` rows of the 1024-row space, so the lines
/// run `height - 1 - y` with the lower one first (inferred: NetBSD's grtwo flips y with the same comment, the PROM
/// text port moves a flat panel up by 256, and `RECTCOPY` flips by 1024). None for a box off the picture.
pub const fn recti2d_top(x1: u16, y1: u16, x2: u16, y2: u16, height: u16) -> Option<Cmd> {
    if y1 > y2 || y2 >= height {
        return None;
    }
    Some(recti2d(x1, height - 1 - y2, x2, height - 1 - y1))
}

/// `CMOV2I`: the current position the next `DRAWCHAR` draws at, `x` on the token and `y` as data.
pub const fn cmov2i(x: u16, y: u16) -> Cmd {
    Cmd::new(CMOV2I_SLOT, &[x as u32, y as u32])
}

/// `DRAWCHAR`: one strip of a bitmap in the `COLOR` colour, its lowest row's left edge at the `CMOV2I` position
/// (offsets 0, as NetBSD sends them). `width` is 1 to 32 pixels; `rows` holds 1 to 18 row words, the bottom row first. A
/// strip up to 16 wide has one halfword a row in bits 15:0, a wider one two as `first << 16 | second`; in both the
/// leftmost pixel is the top bit of its halfword and a narrower glyph is left-aligned. The count word says how many
/// of the 18 row words count; the rest are zero. None for a width or row count out of range, or a row of a narrow
/// strip that has bits above 15. The pixel order is inferred from the PROM banner; the words are what the PROM
/// sends (gr2 `platforms/express/pipeline.md`, "DRAWCHAR row words").
pub fn drawchar(width: u32, rows: &[u32]) -> Option<Cmd> {
    let wide = width > 16;
    if width == 0 || width > STRIP_WIDTH || rows.is_empty() || rows.len() > STRIP_ROWS || (!wide && rows.iter().any(|&r| r > 0xffff)) {
        return None;
    }
    // width, then count, halfwords a row, x offset, y offset, advance, 0 and 18 row words
    let mut w = [0u32; MAX_WORDS];
    (w[0], w[1], w[2]) = (width, rows.len() as u32, if wide { 2 } else { 1 });
    w[7..7 + rows.len()].copy_from_slice(rows);
    Some(Cmd { addr: slot_addr(DRAWCHAR_SLOT), n: MAX_WORDS as u8, w })
}

/// Words of one `RECTCOPY` pass: the board copies this many lines of `width` pixels at a time.
pub const fn copy_lines(width: u16) -> u16 {
    (4864 / ((width as u32 + 3) >> 2)) as u16
}

/// `RECTCOPY`: the `w` by `h` rectangle at (`sx`, `sy`) to (`dx`, `dy`), y the top row counted down in the 1024-line space
/// (gr2 `platforms/express/pipeline.md` at 4ce69fde3e67). `w` is at least 1 and `h` at most [`copy_lines`].
pub const fn rectcopy(sx: u16, sy: u16, w: u16, h: u16, dx: u16, dy: u16) -> Cmd {
    Cmd::new(RECTCOPY_SLOT, &[(w as u32 + 3) >> 2, copy_lines(w) as u32, sx as u32, sy as u32, w as u32, h as u32, dx as u32, dy as u32])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_from_the_top_is_sent_from_the_bottom_with_the_lower_line_first() {
        let c = recti2d_top(3, 0, 9, 4, 1024).unwrap();
        assert_eq!(c.words(), [3, 1019, 9, 1023]);
        // the whole screen and one line at each edge
        assert_eq!(recti2d_top(0, 0, 1279, 1023, 1024).unwrap().words(), [0, 0, 1279, 1023]);
        assert_eq!(recti2d_top(0, 1023, 5, 1023, 1024).unwrap().words(), [0, 0, 5, 0]);
        // a short picture sits in the bottom rows, so its last line is row 0
        assert_eq!(recti2d_top(0, 0, 7, 767, 768).unwrap().words(), [0, 0, 7, 767]);
        assert_eq!(recti2d_top(0, 767, 7, 767, 768).unwrap().words(), [0, 0, 7, 0]);
    }

    #[test]
    fn a_box_off_the_picture_or_upside_down_is_refused() {
        assert_eq!(recti2d_top(0, 0, 1, 1024, 1024), None);
        assert_eq!(recti2d_top(0, 5, 1, 4, 1024), None);
        assert_eq!(recti2d_top(0, 0, 1, 0, 0), None);
    }

    #[test]
    fn cmov2i_is_x_on_the_token_and_y_as_data() {
        let c = cmov2i(12, 345);
        assert_eq!((c.addr(), c.words()), (0x40658, &[12, 345][..]));
    }

    #[test]
    fn a_narrow_strip_is_the_width_six_header_words_and_18_row_words_padded_with_zero() {
        let c = drawchar(8, &[0x8100, 0x4200, 0xff00]).unwrap();
        assert_eq!(c.addr(), 0x40660);
        let mut want = [0u32; 25];
        want[..10].copy_from_slice(&[8, 3, 1, 0, 0, 0, 0, 0x8100, 0x4200, 0xff00]);
        assert_eq!(c.words(), &want[..]);
    }

    #[test]
    fn a_wide_strip_asks_for_two_halfwords_a_row_and_keeps_the_first_in_the_high_half() {
        let c = drawchar(20, &[0x8000_0001, 0xf0f0_0f0f]).unwrap();
        assert_eq!(c.words()[..9], [20, 2, 2, 0, 0, 0, 0, 0x8000_0001, 0xf0f0_0f0f]);
        assert_eq!(c.len(), 25);
        assert_eq!(drawchar(16, &[0xffff]).unwrap().words()[2], 1, "16 pixels still fit one halfword");
        assert_eq!(drawchar(17, &[0xffff]).unwrap().words()[2], 2);
    }

    #[test]
    fn a_strip_the_token_cannot_carry_is_refused() {
        assert_eq!(drawchar(0, &[1]), None);
        assert_eq!(drawchar(33, &[1]), None);
        assert_eq!(drawchar(8, &[]), None);
        assert_eq!(drawchar(8, &[0; 19]), None);
        assert!(drawchar(8, &[0; 18]).is_some());
        assert_eq!(drawchar(16, &[0x1_0000]), None, "a one-halfword row has nothing above bit 15");
        assert!(drawchar(32, &[0x1_0000]).is_some());
    }
}
