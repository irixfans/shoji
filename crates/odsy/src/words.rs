//! The words of a solid quad fill and of a PIO pixel cell, in the order the public OpenBSD console driver sends them
//! (its fill, and the glyph path with the cell's own fill left out). Every chunk handed to a [`Sink`] is whole commands,
//! so a sink may send between chunks. Pixels are 32-bit, red in bits 7:0, as that driver draws them.
use odsy_defs::buzz::{CMD_FLUSH, CMD_PAD, CMD_PATH_SELECT, CMD_PRIM_BEGIN, CMD_PRIM_END, CMD_RECT_COPY, CMD_WAIT};
use odsy_defs::buzz::{BLK_PIO_PIXELS, SLOT15_TEN_OPERAND_WORD, SYNC_WAIT_FIRST, SYNC_WAIT_SECOND};

/// Vertex2 with integer x and y, two operands.
pub const VERTEX2I: u32 = 0x8080_c800;
/// Colour3 with unsigned bytes, three operands.
pub const COLOR3UB: u32 = 0xc580_cc08;
/// The primitive-begin operand for quads.
pub const QUADS: u32 = 7;
/// Primitive-begin operand for the destination box of a pixel write.
const PIXEL_BOX: u32 = 10;
/// Sequencer register 0x29 selects the microcode entry the destination box reaches (0x12f); the second form puts it back.
const SEQ_ENTRY_PIXELS: u32 = 0x2900_812f;
const SEQ_ENTRY_DEFAULT: u32 = 0x2900_80d6;
/// Block 0x170 and the bare word 0x71 that follow it: fixed words, sent verbatim.
const PIXEL_FORMAT: u32 = 0x4000 | (1 << 10) | BLK_PIO_PIXELS;
const PIXEL_START: u32 = 0x71;
/// The format operand of the first group, and of each row (OpenBSD's values; the board's use of the count fields is unknown).
const FIRST_GROUP: u32 = 0x0f00_104c;
const ROW_GROUP: u32 = 0x0fd1_104c;
/// A burst of pixels is led by `0x14011 | n << 10`; id 0x11 is the 8-bit-per-channel data port.
const BURST_LEAD: u32 = 0x0001_4011;
/// Pixels in one burst, as the public driver sends them.
pub const BURST_PIXELS: u32 = 14;
/// A cell is at most this many pixels wide.
pub const CELL_WIDTH_MAX: u32 = 16;
/// Colour-mode and path words sent before a pixel write: block 0x005 to 0x2400, colour 0, block 0x053 with 2 and four zeros.
const BLOCK_005: u32 = 0x2400;
const BLOCK_005_DEFAULT: u32 = 0x2000;
const COPY_MODE: u32 = 2;

pub const QUICK_SETTLE: [u32; 4] = [CMD_WAIT, SYNC_WAIT_FIRST, CMD_PAD, CMD_PAD];
pub const FULL_SETTLE: [u32; 15] = [
    CMD_WAIT, SYNC_WAIT_FIRST, CMD_PAD, CMD_PAD, CMD_FLUSH, CMD_WAIT, SYNC_WAIT_SECOND, CMD_PAD, CMD_PAD, CMD_PAD, CMD_PAD, CMD_WAIT,
    SYNC_WAIT_FIRST, CMD_PAD, CMD_PAD,
];

/// Where encoded words go. Each call is whole commands.
pub trait Sink {
    fn put(&mut self, w: &[u32]);
}

#[cfg(test)]
impl Sink for std::vec::Vec<u32> {
    fn put(&mut self, w: &[u32]) {
        self.extend_from_slice(w)
    }
}

/// Words collected on the stack, for the chunks whose length is known.
struct Buf<const N: usize> {
    w: [u32; N],
    n: usize,
}

impl<const N: usize> Buf<N> {
    fn new() -> Self {
        Buf { w: [0; N], n: 0 }
    }

    fn push(&mut self, v: u32) {
        self.w[self.n] = v;
        self.n += 1;
    }

    fn extend(&mut self, v: &[u32]) {
        for &x in v {
            self.push(x);
        }
    }

    fn done(&self) -> &[u32] {
        &self.w[..self.n]
    }
}

/// Words of the fill: begin, quads, colour, four vertices, end.
pub const QUAD_WORDS: usize = 19;

/// A solid quad over (`x`, `y`) to (`x + w`, `y + h`), then the quick settle, as one chunk. `colour` is a pixel in the
/// board's order (red in bits 7:0); the quad's colour operands are its three bytes. Corners run clockwise from the top left.
pub fn quad_fill<S: Sink>(s: &mut S, x: i32, y: i32, w: u32, h: u32, colour: u32) {
    let (x0, y0, x1, y1) = (x as u32, y as u32, x.wrapping_add(w as i32) as u32, y.wrapping_add(h as i32) as u32);
    let mut b = Buf::<{ QUAD_WORDS + 4 }>::new();
    b.extend(&[CMD_PRIM_BEGIN, QUADS, COLOR3UB, colour & 0xff, (colour >> 8) & 0xff, (colour >> 16) & 0xff]);
    for (vx, vy) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        b.extend(&[VERTEX2I, vx, vy]);
    }
    b.push(CMD_PRIM_END);
    b.extend(&QUICK_SETTLE);
    s.put(b.done());
}

/// One cell of pixels: `w` (1 to [`CELL_WIDTH_MAX`]) columns and `h` rows at (`x`, `y`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

fn float(v: i32) -> u32 {
    (v as f32).to_bits()
}

/// The words of a pixel write: state and settle, the destination box and the fixed pair, then each row's pair and bursts
/// from `row(r, out)`, which writes the `w` pixels of row `r` into `out`, then end, settle and the restore. Chunks are the
/// prelude, one per row and the tail.
pub fn pio_cell<S: Sink>(s: &mut S, c: Cell, mut row: impl FnMut(u32, &mut [u32])) {
    assert!(c.w >= 1 && c.w <= CELL_WIDTH_MAX && c.h >= 1);
    let mut b = Buf::<48>::new();
    b.extend(&[CMD_PATH_SELECT, BLOCK_005, COLOR3UB, 0, 0, 0, CMD_RECT_COPY, COPY_MODE, 0, 0, 0, 0]);
    b.extend(&FULL_SETTLE);
    b.extend(&[SEQ_ENTRY_PIXELS, CMD_PRIM_BEGIN, PIXEL_BOX, SLOT15_TEN_OPERAND_WORD]);
    let (x1, y1) = (c.x.wrapping_add(c.w as i32), c.y.wrapping_add(c.h as i32));
    b.extend(&[0, 0, 0, 0, float(c.x), float(c.y), 0, float(x1), float(y1), 0]);
    b.extend(&[VERTEX2I, 0, 0, PIXEL_FORMAT, FIRST_GROUP, PIXEL_START]);
    s.put(b.done());

    let mut px = [0u32; CELL_WIDTH_MAX as usize];
    for r in 0..c.h {
        row(r, &mut px[..c.w as usize]);
        let mut b = Buf::<{ 3 + CELL_WIDTH_MAX as usize + 2 }>::new();
        b.extend(&[PIXEL_FORMAT, ROW_GROUP, PIXEL_START]);
        for burst in px[..c.w as usize].chunks(BURST_PIXELS as usize) {
            b.push(BURST_LEAD | (burst.len() as u32) << 10);
            b.extend(burst);
        }
        s.put(b.done());
    }

    let mut b = Buf::<32>::new();
    b.push(CMD_PRIM_END);
    b.extend(&QUICK_SETTLE);
    b.extend(&[SEQ_ENTRY_DEFAULT, CMD_RECT_COPY, 0, 0, 0, 0, 0, CMD_PATH_SELECT, BLOCK_005_DEFAULT]);
    b.extend(&FULL_SETTLE);
    s.put(b.done());
}
