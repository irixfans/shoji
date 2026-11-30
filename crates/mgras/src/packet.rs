//! Numeric FIFO packets: one 64-bit store each, the register in bits 48:40, the 32-bit value in the low half and
//! bit 50 as the execute mark. Software expectation from the public driver, not a hardware measurement; the GL
//! command tokens are not defined yet, so nothing here is a token. The sequences follow gr4's `2d-transactions` page.
use mgras_defs::mgras::hq4_numeric_packet as np;
use mgras_defs::re4;

/// The constant framing every packet carries (gr4 `HQ4_NUMERIC_PACKET`).
pub const FRAMING: u64 = 0x0018_0004_0000_0000;
pub const EXECUTE: u64 = 1 << np::execute::SHIFT;

/// The register selector is the low nine bits of a register's offset in the raster engine's space.
pub const fn selector(offset: u64) -> u64 {
    offset & np::selector::MASK
}

pub const fn packet(reg: u64, payload: u32, execute: bool) -> u64 {
    let p = np::payload::set(np::selector::set(FRAMING, selector(reg)), payload as u64);
    if execute {
        p | EXECUTE
    } else {
        p
    }
}

pub const PP1_FILL_COPY: u32 = 0x0c00_6300;
pub const PP1_FILL_XOR: u32 = 0x1800_6304;
pub const FILL_MODE_SOLID: u32 = 0;
/// Glyph opaque and glyph stipple, block type 1.
pub const FILL_MODE_GLYPH_OPAQUE: u32 = 0x0040_0018;
/// The value of the alias write that executes a block.
pub const ALIAS_BLOCK: u32 = 0x18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Copy,
    Xor,
}

/// A rectangle by its corner and size, both at least 1, the far corner inside 16 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Block {
    pub fn new(x: u16, y: u16, w: u16, h: u16) -> Option<Block> {
        let ok = w != 0 && h != 0 && x.checked_add(w - 1).is_some() && y.checked_add(h - 1).is_some();
        ok.then_some(Block { x, y, w, h })
    }

    /// The two corner packets: x in bits 31:16 and y in 15:0, the end inclusive.
    fn corners(&self) -> [u64; 2] {
        let start = (self.x as u32) << 16 | self.y as u32;
        let end = ((self.x + self.w - 1) as u32) << 16 | (self.y + self.h - 1) as u32;
        [packet(re4::block_xy_start::OFFSET, start, false), packet(re4::block_xy_end::OFFSET, end, false)]
    }

    fn arm(&self) -> [u64; 3] {
        let [a, b] = self.corners();
        [a, b, packet(re4::instr_alias::OFFSET, ALIAS_BLOCK, true)]
    }
}

/// The mirror's pixel word as the board takes it: red in 7:0, green 15:8, blue 23:16, the top byte zero.
pub const fn packed(color: u32) -> u32 {
    color & 0x00ff_ffff
}

/// A fixed-size run of packets, so the crate needs no allocator.
#[derive(Clone, Debug)]
pub struct Seq<const N: usize> {
    w: [u64; N],
    len: usize,
}

impl<const N: usize> Seq<N> {
    pub const fn new() -> Self {
        Seq { w: [0; N], len: 0 }
    }

    pub fn push(&mut self, p: u64) {
        self.w[self.len] = p;
        self.len += 1;
    }

    pub fn as_slice(&self) -> &[u64] {
        &self.w[..self.len]
    }
}

impl<const N: usize> Default for Seq<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// A solid rectangle: fill mode, a second fill mode, colour, the two corners and the alias write with execute.
pub fn fill(b: Block, color: u32, op: Op) -> [u64; 6] {
    let pp1 = match op {
        Op::Copy => PP1_FILL_COPY,
        Op::Xor => PP1_FILL_XOR,
    };
    let [start, end] = b.corners();
    [
        packet(re4::pp1_fill_mode::OFFSET, pp1, false),
        packet(re4::fill_mode::OFFSET, FILL_MODE_SOLID, false),
        packet(re4::color_packed::OFFSET, packed(color), false),
        start,
        end,
        packet(re4::instr_alias::OFFSET, ALIAS_BLOCK, true),
    ]
}

/// The widest and tallest glyph [`glyph`] encodes.
pub const GLYPH_MAX_W: u32 = 16;
pub const GLYPH_MAX_H: u32 = 32;
/// The most packets one glyph takes: five per row at 9 to 16 wide.
pub const GLYPH_SEQ: usize = 5 * GLYPH_MAX_H as usize;

/// An 8-bit component in bits 11:4 of a 12-bit field, as the public driver writes it; the board's use of the low nibble is unknown.
const fn bg12(c: u32) -> u32 {
    (c & 0xff) << 4
}

/// The state a run of opaque glyphs shares: fill modes, foreground, and the background as two 12-bit-field words
/// (green and red, then blue). The background's pixel is `bg` in the same word as `fg`.
pub fn glyph_state(fg: u32, bg: u32) -> [u64; 5] {
    let bg = packed(bg);
    let (r, g, b) = (bg & 0xff, (bg >> 8) & 0xff, bg >> 16);
    [
        packet(re4::pp1_fill_mode::OFFSET, PP1_FILL_COPY, false),
        packet(re4::fill_mode::OFFSET, FILL_MODE_GLYPH_OPAQUE, false),
        packet(re4::color_packed::OFFSET, packed(fg), false),
        packet(re4::background_rg::OFFSET, bg12(g) << 12 | bg12(r), false),
        packet(re4::background_ba::OFFSET, bg12(b), false),
    ]
}

/// One glyph of `w` (1 to 16) by `h` (1 to 32) at (`x`, `y`), bit 7 of byte 0 leftmost, `pitch` bytes a row.
/// Up to 8 wide the block is armed once and each row is one execute of the high character register; 9 to 16 wide
/// each row is armed alone, the high register staged and the low one executed. Bits past the width are cleared here
/// rather than left to the board's clipping, which is inferred. None for a glyph outside those limits.
pub fn glyph(x: u16, y: u16, w: u32, h: u32, pitch: usize, bits: &[u8]) -> Option<Seq<GLYPH_SEQ>> {
    let row_bytes = if w <= 8 { 1 } else { 2 };
    if w == 0 || w > GLYPH_MAX_W || h == 0 || h > GLYPH_MAX_H || pitch < row_bytes || bits.len() < pitch * (h as usize - 1) + row_bytes {
        return None;
    }
    let keep = (!0u16) << (16 - w);
    let row = |r: usize| {
        let i = r * pitch;
        let v = if w <= 8 { (bits[i] as u16) << 8 } else { (bits[i] as u16) << 8 | bits[i + 1] as u16 };
        v & keep
    };
    let whole = Block::new(x, y, w as u16, h as u16)?;
    let mut s = Seq::new();
    if w <= 8 {
        for p in whole.arm() {
            s.push(p);
        }
        for r in 0..h as usize {
            s.push(packet(re4::glyph_hi::OFFSET, ((row(r) >> 8) as u32) << 24, true));
        }
    } else {
        for r in 0..h as usize {
            for p in (Block { y: y + r as u16, h: 1, ..whole }).arm() {
                s.push(p);
            }
            let v = row(r) as u32;
            s.push(packet(re4::glyph_hi::OFFSET, v << 16, false));
            s.push(packet(re4::glyph_lo::OFFSET, v << 24, true));
        }
    }
    Some(s)
}
