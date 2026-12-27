//! The words of a solid quad fill, a screen-to-screen copy and a PIO pixel cell, in the order the public OpenBSD console
//! driver sends them (its fill, its copy, and the glyph path with the cell's own fill left out). Every chunk handed to a [`Sink`] is whole commands,
//! so a sink may send between chunks. Pixels are 32-bit, red in bits 7:0, as that driver draws them.
use odsy_defs::buzz::{CMD_DMA_PRELUDE, CMD_FLUSH, CMD_PAD, CMD_PATH_SELECT, CMD_PRIM_BEGIN, CMD_PRIM_END, CMD_RECT_COPY, CMD_WAIT, OP_COPY};
use odsy_defs::buzz::{BLK_PIO_PIXELS, SLOT15_TEN_OPERAND_WORD, SYNC_WAIT_FIRST, SYNC_WAIT_SECOND};

/// Vertex2 with integer x and y, two operands.
pub const VERTEX2I: u32 = 0x8080_c800;
/// Colour3 with unsigned bytes, three operands.
pub const COLOR3UB: u32 = 0xc580_cc08;
/// Vertex3 with float x, y and z, three operands.
pub const VERTEX3F: u32 = 0x8080_cc03;
/// The primitive-begin operand for quads.
pub const QUADS: u32 = 7;
/// The primitive-begin operand for triangles.
pub const TRIANGLES: u32 = 4;
/// Primitive-begin operand for the destination box of a pixel write.
const PIXEL_BOX: u32 = 10;
/// Sequencer register 0x29 selects the microcode entry the destination box reaches (0x12f); the second form puts it back.
const SEQ_ENTRY_PIXELS: u32 = 0x2900_812f;
const SEQ_ENTRY_DEFAULT: u32 = 0x2900_80d6;
/// Block 0x170 and the bare word 0x71 that follow it: fixed words, sent verbatim.
const PIXEL_FORMAT: u32 = 0x4000 | (1 << 10) | BLK_PIO_PIXELS;
const PIXEL_START: u32 = 0x71;
/// The format operand of the first group, and of each row with its first burst's length in bits 23:20 (the IRIX form).
const FIRST_GROUP: u32 = 0x0f00_104c;
const ROW_GROUP: u32 = 0x0f01_104c;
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

/// The operand of the block that precedes a copy (OpenBSD's value; what its bits select is unknown).
const COPY_PRELUDE: u32 = 0x0012_0000;
/// The copy's eight operands that do not move with the rectangle: both base words, and the source description, the
/// destination description and the destination control. The values are OpenBSD's, which sends them for every copy.
const COPY_BASE: u32 = 0x2000;
const COPY_SRC_DESC: u32 = 0x8050_2050;
const COPY_DST_DESC: u32 = 0x8222_3042;
const COPY_DST_CTRL: u32 = 0x3222_204b;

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

/// Words of a triangle: begin, three colours and vertices, end, then the quick settle.
pub const TRIANGLE_WORDS: usize = 2 + 3 * 8 + 1 + 4;

/// One triangle: per vertex a colour (three bytes, red first) then the float position (x, y, z in the pixel units of the
/// quad's integer corners), one chunk. libGLcore sends the same begin, attribute, position and end words for a triangle; the
/// depth state is set around it by [`depth_on`].
pub fn triangle<S: Sink>(s: &mut S, xyz: [[f32; 3]; 3], rgb: [[u8; 3]; 3]) {
    let mut b = Buf::<TRIANGLE_WORDS>::new();
    b.extend(&[CMD_PRIM_BEGIN, TRIANGLES]);
    for (p, c) in xyz.iter().zip(rgb.iter()) {
        b.extend(&[COLOR3UB, c[0] as u32, c[1] as u32, c[2] as u32, VERTEX3F, p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]);
    }
    b.push(CMD_PRIM_END);
    b.extend(&QUICK_SETTLE);
    s.put(b.done());
}

/// The far plane in position z units, the depth clear's operand (odsy `devices/buzz/raster.md`, "The depth clear").
pub const Z_FAR: f32 = 8_589_901_824.0;
const RASTER_ENABLES: u32 = 0x0001_0404;
const DEPTH_FUNC: u32 = 0x0001_0420;
const WRITE_MASK: u32 = 0x0001_0452;
const DEPTH_TEST: u32 = 1 << 16;
const DEPTH_WRITE: u32 = 1 << 24;
const COLOUR_WRITE: u32 = 0x00f0_0000;

/// Turns the depth test on with GL's comparison less `GL_NEVER`; colour and depth writes as asked. The buffer is inside each
/// framebuffer pixel, so nothing is allocated (odsy `devices/buzz/measured.md` section 8, inferred).
pub fn depth_on<S: Sink>(s: &mut S, func: u32, colour: bool, write: bool) {
    let mask = if colour { COLOUR_WRITE } else { 0 } | if write { DEPTH_WRITE } else { 0 };
    s.put(&[RASTER_ENABLES, DEPTH_TEST, DEPTH_FUNC, func & 7, WRITE_MASK, mask]);
}

/// Back to what the console leaves: every test off, colour writes on.
pub fn depth_off<S: Sink>(s: &mut S) {
    s.put(&[RASTER_ENABLES, 0, WRITE_MASK, COLOUR_WRITE]);
}

/// Writes depth `z` (0.0 to 1.0) over (`x0`, `y0`) to (`x1`, `y1`) and no colour: a quad whose test always passes.
pub fn depth_clear<S: Sink>(s: &mut S, x0: i32, y0: i32, x1: i32, y1: i32, z: f32) {
    depth_on(s, 7, false, true);
    let mut b = Buf::<{ 2 + 4 * 4 + 1 + 4 }>::new();
    b.extend(&[CMD_PRIM_BEGIN, QUADS]);
    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        b.extend(&[VERTEX3F, float(x), float(y), (z * Z_FAR).to_bits()]);
    }
    b.push(CMD_PRIM_END);
    b.extend(&QUICK_SETTLE);
    s.put(b.done());
    depth_off(s);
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
        b.extend(&[PIXEL_FORMAT, ROW_GROUP | c.w.min(BURST_PIXELS) << 20, PIXEL_START]);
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

/// Words of a copy: the prelude block, the eight-operand copy block, then the quick settle.
pub const COPY_WORDS: usize = 2 + 9 + 4;

/// Copies the `w` x `h` block at (`sx`, `sy`) to (`dx`, `dy`), one chunk. Coordinates are 16-bit fields of the operands; the
/// caller keeps them in range and the two blocks apart (what the board does with overlap is unknown).
pub fn rect_copy<S: Sink>(s: &mut S, sx: u32, sy: u32, w: u32, h: u32, dx: u32, dy: u32) {
    let xy = |x: u32, y: u32| (x & 0xffff) | (y & 0xffff) << 16;
    let mut b = Buf::<COPY_WORDS>::new();
    b.extend(&[CMD_DMA_PRELUDE, COPY_PRELUDE, OP_COPY, COPY_BASE, xy(sx, sy), COPY_SRC_DESC, xy(w, h)]);
    b.extend(&[COPY_DST_DESC, COPY_BASE, xy(dx, dy), COPY_DST_CTRL]);
    b.extend(&QUICK_SETTLE);
    s.put(b.done());
}
