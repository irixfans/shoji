//! Texture memory and texture state for the rendering engine, as the shipped OpenGL driver sets them up: where a level's tiles
//! sit in the texture translation table, where a texel sits inside a tile, how a texel is stored, and the mode and format
//! words (crime `devices/re/memory.md`, "Texture level layout in the texture TLB" and the sections after it; `devices/re/CRIME_RE.h`;
//! registers from `crime_defs::re`). Only the base level is placed: the engine's level of detail arithmetic is unknown (crime
//! `pixel-arithmetic.md`, "Level of detail"), so a mipmap filter is not offered.
use crate::gdi::RE_BASE;
use crate::rule::Rule;
use crime_defs::re;
use mmio::Io;

/// The texture table holds 28 doublewords of four 16-bit entries (112 tiles).
pub const TLB_REGS: usize = re::tlb_tex::COUNT as usize;
/// Tiles are 128 rows of 512 bytes.
const TILE_ROWS: u32 = 128;
const TILE_ROW_BYTES: u32 = 512;
/// A level's slot is `10 - log2(larger side)`; the first entry of slots 0 to 3, and the two shared tiles slots 4 and 5 use.
const START: [u32; 4] = [0, 64, 80, 88];
const SHARED: [u32; 2] = [92, 93];
/// Largest and smallest larger side: 1024 is the engine's limit (`TEX_MAX_LOG2`); 8 is the smallest level whose placement
/// the driver's table gives, and below it is unknown (crime `memory.md`, "Levels smaller than 128 texels").
const MAX_LOG2: u32 = 10;
const MIN_LOG2: u32 = 3;
/// The byte offset of a level of 64, 32, 16 and 8 texels inside the shared tile, and which shared tile (0 first, 1 second).
const SMALL: [(u32, usize); 4] = [(0, 0), (0x8000, 1), (0xc000, 0), (0xe000, 1)];

/// How a texel is stored: Texture.mode's type and depth fields (crime `memory.md`, "16-bit texel types 4 to 8").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 32-bit RGBA8 with the alpha byte unused by the base format (inferred: written as 255).
    Rgb8,
    Rgba8,
    /// A1_RGB5; for RGB the alpha bit is set (inferred: the driver's RGB5 to RGB5_A1 converter was not read).
    Rgb5,
    Rgba5,
    Rgba4,
    /// `0x00AA`.
    Alpha,
    /// I in bits 15:8.
    Intensity,
    /// L in bits 15:8.
    Luminance,
    /// L in bits 15:8, A in 7:0.
    LuminanceAlpha,
}

impl Kind {
    pub const fn texel_type(self) -> u32 {
        use re::tex_mode::texel_type::*;
        match self {
            Kind::Rgb8 | Kind::Rgb5 => RGB,
            Kind::Rgba8 | Kind::Rgba5 => RGBA,
            Kind::Rgba4 => RGBA4,
            Kind::Alpha => ALPHA,
            Kind::Intensity => INTENSITY,
            Kind::Luminance => LUMINANCE,
            Kind::LuminanceAlpha => LUMINANCE_ALPHA,
        }
    }

    /// Texel depth field: 1 for 16 bits, 2 for 32.
    pub const fn depth(self) -> u32 {
        match self {
            Kind::Rgb8 | Kind::Rgba8 => re::tex_mode::texel_depth::BITS32,
            _ => re::tex_mode::texel_depth::BITS16,
        }
    }

    /// Bytes a texel takes.
    pub const fn bytes(self) -> u32 {
        1 << self.depth()
    }

    /// The stored texel for a source pixel of red, green, blue and alpha bytes: the word (or halfword) the CPU stores big-endian.
    /// Intensity and luminance take the red byte, which is where an expanded source puts them.
    pub const fn encode(self, [r, g, b, a]: [u8; 4]) -> u32 {
        let (r, g, b, a) = (r as u32, g as u32, b as u32, a as u32);
        match self {
            Kind::Rgb8 => r << 24 | g << 16 | b << 8 | 0xff,
            Kind::Rgba8 => r << 24 | g << 16 | b << 8 | a,
            Kind::Rgb5 => 1 << 15 | (r >> 3) << 10 | (g >> 3) << 5 | b >> 3,
            Kind::Rgba5 => (a >> 7) << 15 | (r >> 3) << 10 | (g >> 3) << 5 | b >> 3,
            Kind::Rgba4 => (r >> 4) << 12 | (g >> 4) << 8 | (b >> 4) << 4 | a >> 4,
            Kind::Alpha => a,
            Kind::Intensity | Kind::Luminance => r << 8,
            Kind::LuminanceAlpha => r << 8 | a,
        }
    }
}

impl Kind {
    /// A stored texel (the word or halfword [`Kind::encode`] gives) as red, green, blue and alpha from 0.0 to 1.0, widening each
    /// channel by its own maximum (5-bit by 1/31, 4-bit by 1/15, 8-bit by 1/255) as the library's read-back does, so a top code
    /// is full scale. A kind without alpha reads 1.0, one without colour reads 0.0 (software expectation: the engine's own
    /// widening is unknown, crime `memory.md`, "16-bit texel types 4 to 8").
    pub fn decode(self, v: u32) -> [f32; 4] {
        const S5: f32 = 1.0 / 31.0;
        const S4: f32 = 1.0 / 15.0;
        const S8: f32 = 1.0 / 255.0;
        let c5 = |sh: u32| (v >> sh & 0x1f) as f32 * S5;
        let c4 = |sh: u32| (v >> sh & 0xf) as f32 * S4;
        let c8 = |sh: u32| (v >> sh & 0xff) as f32 * S8;
        match self {
            Kind::Rgb8 => [c8(24), c8(16), c8(8), 1.0],
            Kind::Rgba8 => [c8(24), c8(16), c8(8), c8(0)],
            Kind::Rgb5 => [c5(10), c5(5), c5(0), 1.0],
            Kind::Rgba5 => [c5(10), c5(5), c5(0), if v & 0x8000 != 0 { 1.0 } else { 0.0 }],
            Kind::Rgba4 => [c4(12), c4(8), c4(4), c4(0)],
            Kind::Alpha => [0.0, 0.0, 0.0, c8(0)],
            Kind::Intensity => [c8(8); 4],
            Kind::Luminance => [c8(8), c8(8), c8(8), 1.0],
            Kind::LuminanceAlpha => [c8(8), c8(8), c8(8), c8(0)],
        }
    }
}

/// The byte offset inside a 64 KiB tile of the texel at row `yl` (0 to 127) and byte column `bl` (0 to 511) of a subtiled
/// level (Texture.mode bit 24): the permutation two independent routines of the shipped driver compute (crime `memory.md`,
/// "Where a texel sits inside a tile").
pub const fn subtile_offset(yl: u32, bl: u32) -> u32 {
    bl & 7 | (yl & 3) << 3 | (bl >> 3 & 0xf) << 5 | (yl >> 4 & 3) << 9 | (yl >> 2 & 3) << 11 | (bl >> 7 & 3) << 13 | (yl >> 6 & 1) << 15
}

/// Where a level's texels go: its size, how many tiles it takes and which entries of the texture table name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub kind: Kind,
    pub w: u32,
    pub h: u32,
    across: u32,
    down: u32,
    start: u32,
    pitch: u32,
    base: u32,
}

impl Layout {
    /// The placement of a `w` by `h` base level (powers of two, larger side 8 to 1024), or None for a level the driver's table
    /// does not cover.
    pub fn new(kind: Kind, w: u32, h: u32) -> Option<Layout> {
        if !w.is_power_of_two() || !h.is_power_of_two() {
            return None;
        }
        let l = w.max(h).trailing_zeros();
        if !(MIN_LOG2..=MAX_LOG2).contains(&l) {
            return None;
        }
        let (across, down) = ((w * kind.bytes()).div_ceil(TILE_ROW_BYTES), h.div_ceil(TILE_ROWS));
        let (start, pitch, base) = if l < 7 {
            // levels under 128 texels share the last two tiles, each at its own offset
            let (base, tile) = SMALL[6 - l as usize];
            (SHARED[tile], 1, base)
        } else {
            let slot = (MAX_LOG2 - l) as usize;
            (START[slot], if slot == 0 { 8 } else { 4 }, 0)
        };
        Some(Layout { kind, w, h, across, down, start, pitch, base })
    }

    /// log2 of the larger side: Texture.mode `maxLevel`.
    pub fn level(&self) -> u32 {
        self.w.max(self.h).trailing_zeros()
    }

    /// Tiles the level takes.
    pub fn tiles(&self) -> u32 {
        self.across * self.down
    }

    /// The tile (counting from the level's first, row by row) and the byte offset in it of texel (`x`, `y`).
    pub fn locate(&self, x: u32, y: u32) -> (u32, u32) {
        let b = x * self.kind.bytes();
        (y / TILE_ROWS * self.across + b / TILE_ROW_BYTES, self.base + subtile_offset(y % TILE_ROWS, b % TILE_ROW_BYTES))
    }

    /// The texture table entry (0 to 111) that names the level's tile `j`.
    fn entry(&self, j: u32) -> u32 {
        self.start + j / self.across * self.pitch + j % self.across
    }
}

/// The texture table for `l`: tile `j` of the level is the 64 KiB tile `tile(j)` (physical address >> 16), each entry with its
/// valid bit (bit 15, inferred in crime `memory.md` "Validity and misses"), four to a doubleword with entry 0 in bits 63:48. The
/// shipped driver loads all 28 doublewords on every bind, and so does this.
pub fn tlb_image(l: &Layout, tile: impl Fn(u32) -> u32) -> [u64; TLB_REGS] {
    let mut regs = [0u64; TLB_REGS];
    for j in 0..l.tiles() {
        let e = l.entry(j);
        let v = (re::tlbtile::valid::set(0, 1) | tile(j) & 0x7fff) as u64;
        regs[(e / 4) as usize] |= v << (48 - 16 * (e % 4));
    }
    regs
}

/// Loads the texture table, then the zero store to the register at +0x4008 that shipped code makes after every table load.
pub fn load_tlb<I: Io>(io: &mut I, rule: Rule, regs: &[u64; TLB_REGS]) {
    for (i, v) in regs.iter().enumerate() {
        rule.write64(io, RE_BASE + re::tlb_tex::OFFSET + 8 * i as u64, *v);
    }
    rule.write32(io, RE_BASE + re::set_startptr::OFFSET, 0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Repeat,
    /// Clamp to the edge texel (code 2). The shipped library sends it for `GL_CLAMP` too, unless the environment variable
    /// `GLCRMTEXALLCLAMPMODES` is set, so the border-colour codes 0 and 3 are never used here (software expectation).
    Edge,
}

impl Wrap {
    /// The wrap for a `GL_TEXTURE_WRAP_*` value: repeat, or the edge for `GL_CLAMP`, `GL_CLAMP_TO_EDGE` and `GL_CLAMP_TO_BORDER`
    /// (which the library also sends as 2). None for anything else.
    pub const fn from_gl(v: u32) -> Option<Wrap> {
        match v {
            GL_REPEAT => Some(Wrap::Repeat),
            GL_CLAMP | GL_CLAMP_TO_EDGE | GL_CLAMP_TO_BORDER => Some(Wrap::Edge),
            _ => None,
        }
    }
}

const GL_REPEAT: u32 = 0x2901;
const GL_CLAMP: u32 = 0x2900;
const GL_CLAMP_TO_BORDER: u32 = 0x812d;
const GL_CLAMP_TO_EDGE: u32 = 0x812f;
const GL_NEAREST: u32 = 0x2600;
const GL_LINEAR: u32 = 0x2601;
const GL_NEAREST_MIPMAP_NEAREST: u32 = 0x2700;
const GL_LINEAR_MIPMAP_LINEAR: u32 = 0x2703;
const GL_MODULATE: u32 = 0x2100;
const GL_DECAL: u32 = 0x2101;
const GL_BLEND: u32 = 0x0be2;
const GL_REPLACE: u32 = 0x1e01;
const GL_REPLACE_EXT: u32 = 0x8062;

/// Texture.mode's minification code (bits 9:7) for a `GL_TEXTURE_MIN_FILTER` value: NEAREST 0, LINEAR 1 and the four mipmap
/// modes 2 to 5 in enum order. The engine's level-of-detail rule is unknown (crime `pixel-arithmetic.md`), so the head holds
/// only level 0 and offers 0 and 1.
pub const fn min_filter_code(v: u32) -> Option<u32> {
    match v {
        GL_NEAREST => Some(re::tex_mode::min_filter::NEAREST),
        GL_LINEAR => Some(re::tex_mode::min_filter::LINEAR),
        GL_NEAREST_MIPMAP_NEAREST..=GL_LINEAR_MIPMAP_LINEAR => Some(v - GL_NEAREST_MIPMAP_NEAREST + 2),
        _ => None,
    }
}

/// Texture.mode's magnification bit (6) for a `GL_TEXTURE_MAG_FILTER` value: set only for LINEAR.
pub const fn mag_filter_bit(v: u32) -> Option<u32> {
    match v {
        GL_NEAREST => Some(re::tex_mode::mag_filter::NEAREST),
        GL_LINEAR => Some(re::tex_mode::mag_filter::LINEAR),
        _ => None,
    }
}

/// How the engine combines the texel with the fragment (Texture.mode bits 1:0). BLEND carries the environment colour as
/// `Texture.envColor` takes it (red in 31:24). Its equation is OpenGL's and the rounding is unknown (software expectation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Modulate,
    Decal,
    Blend(u32),
    Replace,
}

impl Func {
    /// The function for a `GL_TEXTURE_ENV_MODE`, `env` being the environment colour as four floats from 0.0 to 1.0.
    pub fn from_gl(mode: u32, env: [f32; 4]) -> Option<Func> {
        match mode {
            GL_MODULATE => Some(Func::Modulate),
            GL_DECAL => Some(Func::Decal),
            GL_BLEND => Some(Func::Blend(env_color(env))),
            GL_REPLACE | GL_REPLACE_EXT => Some(Func::Replace),
            _ => None,
        }
    }

    const fn code(self) -> u32 {
        use re::tex_mode::func::*;
        match self {
            Func::Modulate => MODULATE,
            Func::Decal => DECAL,
            Func::Blend(_) => BLEND,
            Func::Replace => REPLACE,
        }
    }
}

/// `Texture.envColor`: each component scaled to 0 to 255 and truncated (not rounded), red in bits 31:24, as the library packs it.
pub fn env_color(c: [f32; 4]) -> u32 {
    let b = |x: f32| {
        let v = if x >= 1.0 { 255.0 } else if x > 0.0 { x * 255.0 } else { 0.0 };
        v as u32
    };
    b(c[0]) << 24 | b(c[1]) << 16 | b(c[2]) << 8 | b(c[3])
}

/// How the base level is sampled and applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampling {
    /// Texture.mode's minification code, 0 to 5 ([`min_filter_code`]).
    pub min_filter: u32,
    pub mag_linear: bool,
    pub wrap_s: Wrap,
    pub wrap_t: Wrap,
    pub func: Func,
}

const fn wrap_code(w: Wrap) -> u32 {
    match w {
        Wrap::Repeat => re::tex_mode::wrap_s::REPEAT,
        Wrap::Edge => re::tex_mode::wrap_s::CLAMP_TO_EDGE,
    }
}

/// Texture.mode (`+0x2110`) as `crmSetTextureParam` builds it for a level at slot `10 - L`: subtiled, the texel kind,
/// `mapLevel` `10 - L`, `maxLevel` `L`, the filters (NEAREST 0 or LINEAR 1), the wrap codes and the function.
pub fn mode_word(l: &Layout, s: &Sampling) -> u32 {
    use re::tex_mode::*;
    let v = tiled::set(0, 1);
    let v = texel_type::set(v, l.kind.texel_type());
    let v = texel_depth::set(v, l.kind.depth());
    let v = map_level::set(v, MAX_LOG2 - l.level());
    let v = max_level::set(v, l.level());
    let v = min_filter::set(v, s.min_filter);
    let v = mag_filter::set(v, s.mag_linear as u32);
    let v = wrap_s::set(v, wrap_code(s.wrap_s));
    let v = wrap_t::set(v, wrap_code(s.wrap_t));
    func::set(v, s.func.code())
}

/// The environment colour store a bind needs: `Texture.envColor` for a BLEND function, nothing for the others.
pub const fn env_store(s: &Sampling) -> Option<(u64, u32)> {
    match s.func {
        Func::Blend(c) => Some((re::tex_envcolor::OFFSET, c)),
        _ => None,
    }
}

/// Texture.format (`+0x2118`, 64 bits) from log2 width `w` and log2 height `h`: the shifts `10 - w` and `10 - h` that leave a
/// texel index with 4 fraction bits, the wrap shifts `w` and `h`, and the index masks `(1 << (w + 4)) - 1` and the same for `h`.
pub fn format_word(l: &Layout) -> u64 {
    use re::tex_format::*;
    let (w, h) = (l.w.trailing_zeros() as u64, l.h.trailing_zeros() as u64);
    let v = u_shift::set(0, MAX_LOG2 as u64 - w);
    let v = v_shift::set(v, MAX_LOG2 as u64 - h);
    let v = u_wrap_shift::set(v, w);
    let v = v_wrap_shift::set(v, h);
    let v = u_index_mask::set(v, (1 << (w + 4)) - 1);
    v_index_mask::set(v, (1 << (h + 4)) - 1)
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::vec::Vec;

    fn layout(kind: Kind, w: u32, h: u32) -> Layout {
        Layout::new(kind, w, h).unwrap()
    }

    #[test]
    fn the_subtile_permutation_is_the_bit_table_of_the_shipped_routines() {
        // one bit at a time: row bits 0 to 6 and byte-column bits 0 to 8 land where the table puts them
        let rows = [3, 4, 11, 12, 9, 10, 15];
        for (bit, at) in rows.into_iter().enumerate() {
            assert_eq!(subtile_offset(1 << bit, 0), 1 << at, "row bit {bit}");
        }
        let cols = [0, 1, 2, 5, 6, 7, 8, 13, 14];
        for (bit, at) in cols.into_iter().enumerate() {
            assert_eq!(subtile_offset(0, 1 << bit), 1 << at, "column bit {bit}");
        }
    }

    #[test]
    fn the_permutation_visits_every_byte_of_a_tile_once_and_keeps_a_32_byte_cell_two_texels_by_four_rows() {
        let seen: HashSet<u32> = (0..128).flat_map(|y| (0..512).map(move |b| subtile_offset(y, b))).collect();
        assert_eq!(seen.len(), 0x10000);
        assert!(seen.iter().all(|&o| o < 0x10000));
        // 8 bytes of a row are contiguous, and the next row of the cell follows
        assert_eq!(subtile_offset(0, 8) - subtile_offset(0, 0), 0x20);
        assert_eq!(subtile_offset(1, 0), 8);
        assert_eq!(subtile_offset(3, 7), 0x1f);
        // the driver's stepping: after an 8-byte store add 0x18 to reach the next cell, and 0x1e00 more when bits 8:5 wrap to zero
        let step = |bl: u32| {
            let o = subtile_offset(0, bl) + 8 + 0x18;
            if o >> 5 & 0xf == 0 {
                o + 0x1e00
            } else {
                o
            }
        };
        for bl in (0..=496).step_by(8) {
            assert_eq!(step(bl), subtile_offset(0, bl + 8), "{bl}");
        }
    }

    #[test]
    fn a_large_level_sits_at_the_start_entry_of_its_slot_with_the_slot_pitch() {
        // (side, first entry, pitch): crime memory.md "Mip level placement, levels 128 to 1,024"
        for (side, start, pitch) in [(1024, 0, 8), (512, 64, 4), (256, 80, 4), (128, 88, 4)] {
            let l = layout(Kind::Rgba8, side, side);
            assert_eq!((l.start, l.pitch), (start, pitch), "{side}");
        }
        let l = layout(Kind::Rgba8, 256, 256);
        let entries: Vec<u32> = (0..l.tiles()).map(|j| l.entry(j)).collect();
        assert_eq!(entries, [80, 81, 84, 85]);
        let l = layout(Kind::Rgba8, 1024, 1024);
        assert_eq!((l.tiles(), l.entry(0), l.entry(7), l.entry(8), l.entry(63)), (64, 0, 7, 8, 63));
    }

    #[test]
    fn a_tall_narrow_level_needs_the_pitch_of_eight_and_sixteen_bit_texels_halve_the_width() {
        // 16 by 1,024 at 32 bits is one tile wide and eight tall: entries 0, 8, 16 and so on to 56
        let l = layout(Kind::Rgba8, 16, 1024);
        assert_eq!((0..l.tiles()).map(|j| l.entry(j)).collect::<Vec<_>>(), [0, 8, 16, 24, 32, 40, 48, 56]);
        // 1,024 by 1,024 at 16 bits is 4 by 8
        let l = layout(Kind::Rgba4, 1024, 1024);
        assert_eq!((l.across, l.down, l.tiles()), (4, 8, 32));
        assert_eq!((l.entry(3), l.entry(4)), (3, 8));
    }

    #[test]
    fn levels_under_128_texels_share_the_last_two_tiles_at_the_drivers_offsets() {
        for (side, entry, base) in [(64, 92, 0), (32, 93, 0x8000), (16, 92, 0xc000), (8, 93, 0xe000)] {
            let l = layout(Kind::Rgba8, side, side);
            assert_eq!((l.tiles(), l.entry(0), l.base), (1, entry, base), "{side}");
        }
        // texel (0, 0) of a 32 texel level is at the level's offset, the next row 8 bytes on
        let l = layout(Kind::Rgba8, 32, 32);
        assert_eq!(l.locate(0, 0), (0, 0x8000));
        assert_eq!(l.locate(0, 1), (0, 0x8008));
    }

    #[test]
    fn a_level_the_table_does_not_cover_has_no_layout() {
        assert!(Layout::new(Kind::Rgba8, 4, 4).is_none(), "under 8 is unknown");
        assert!(Layout::new(Kind::Rgba8, 2048, 8).is_none(), "over 1024 is not the engine's");
        assert!(Layout::new(Kind::Rgba8, 100, 64).is_none(), "not a power of two");
        assert!(Layout::new(Kind::Rgba8, 1, 8).is_some(), "the larger side decides");
    }

    #[test]
    fn every_texel_of_a_level_has_its_own_byte_in_its_own_tile_whatever_the_size_and_kind() {
        for kind in [Kind::Rgba8, Kind::Rgba4] {
            for (w, h) in [(256, 256), (512, 128), (128, 8), (64, 64), (8, 256), (1024, 4), (16, 16)] {
                let l = layout(kind, w, h);
                let mut seen = HashSet::new();
                for y in 0..h {
                    for x in 0..w {
                        let (j, o) = l.locate(x, y);
                        assert!(j < l.tiles(), "{w}x{h} ({x},{y}) tile {j}");
                        assert!(seen.insert((j, o)), "{w}x{h} ({x},{y}) shares a place");
                        assert_eq!(o % kind.bytes(), 0);
                    }
                }
            }
        }
    }

    #[test]
    fn the_tile_of_a_texel_is_its_tile_row_times_the_width_in_tiles_plus_its_tile_column() {
        // 256 wide at 32 bits is 1,024 bytes: two tiles across; row 128 starts the second tile row
        let l = layout(Kind::Rgba8, 256, 256);
        assert_eq!(l.locate(0, 0).0, 0);
        assert_eq!(l.locate(128, 0).0, 1);
        assert_eq!(l.locate(0, 128).0, 2);
        assert_eq!(l.locate(255, 255).0, 3);
        // inside a tile the byte column is 4 * x mod 512
        assert_eq!(l.locate(130, 0).1, subtile_offset(0, 8));
    }

    #[test]
    fn the_texture_table_packs_four_entries_a_doubleword_with_entry_zero_on_top_and_every_entry_valid() {
        let l = layout(Kind::Rgba8, 256, 256);
        let regs = tlb_image(&l, |j| 0x0300 + j);
        // entries 80, 81 are register 20 slots 0 and 1; 84, 85 are register 21 slots 0 and 1
        assert_eq!(regs[20], 0x8300_8301_0000_0000);
        assert_eq!(regs[21], 0x8302_8303_0000_0000);
        assert_eq!(regs.iter().filter(|&&r| r != 0).count(), 2);
        let l = layout(Kind::Rgba8, 128, 128);
        assert_eq!(tlb_image(&l, |_| 0x0123)[22], 0x8123_0000_0000_0000);
        // entry 93 is register 23, slot 1
        assert_eq!(tlb_image(&layout(Kind::Rgba8, 32, 32), |_| 7)[23], 0x0000_8007_0000_0000);
    }

    #[test]
    fn the_whole_table_is_loaded_in_doublewords_and_the_zero_store_follows() {
        struct Log(Vec<(u64, u8, u64)>);
        impl Io for Log {
            fn io_read(&mut self, _: u64, _: u8) -> u64 {
                unreachable!()
            }
            fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
                self.0.push((pa, bytes, v));
            }
            fn sync(&mut self) {}
        }
        let regs = tlb_image(&layout(Kind::Rgba8, 64, 64), |_| 5);
        let mut io = Log(Vec::new());
        load_tlb(&mut io, Rule::PassThrough, &regs);
        assert_eq!(io.0.len(), TLB_REGS + 1);
        assert!(io.0[..TLB_REGS].iter().enumerate().all(|(i, w)| w.0 == RE_BASE + 0x1600 + 8 * i as u64 && w.1 == 8));
        assert!(io.0[..TLB_REGS].iter().zip(regs).all(|(w, r)| w.2 == r));
        let last = io.0.last().unwrap();
        assert_eq!((last.0 ^ 4, last.1, last.2), (RE_BASE + 0x4008, 4, 0));
    }

    #[test]
    fn each_kind_packs_a_texel_as_the_drivers_converters_do() {
        let px = [0xff, 0x80, 0x10, 0x88];
        assert_eq!(Kind::Rgba8.encode(px), 0xff80_1088);
        assert_eq!(Kind::Rgb8.encode(px), 0xff80_10ff);
        // A[7] << 15 | R[7:3] << 10 | G[7:3] << 5 | B[7:3]
        assert_eq!(Kind::Rgba5.encode(px), 1 << 15 | 0x1f << 10 | 0x10 << 5 | 2);
        assert_eq!(Kind::Rgba5.encode([0, 0, 0, 0x7f]), 0);
        assert_eq!(Kind::Rgb5.encode([0, 0, 0, 0]), 0x8000);
        // R[7:4] << 12 | G[7:4] << 8 | B[7:4] << 4 | A[7:4]
        assert_eq!(Kind::Rgba4.encode(px), 0xf818);
        assert_eq!(Kind::Alpha.encode(px), 0x0088);
        assert_eq!(Kind::Luminance.encode(px), 0xff00);
        assert_eq!(Kind::Intensity.encode(px), 0xff00);
        assert_eq!(Kind::LuminanceAlpha.encode(px), 0xff88);
    }

    #[test]
    fn the_kinds_carry_the_type_and_depth_codes_of_the_drivers_format_table() {
        // (type, depth field): RGB 1, RGBA 2, RGBA4 4, ALPHA 5, INTENSITY 6, LUMINANCE 7, LUMINANCE_ALPHA 8; 16 bits is 1, 32 is 2
        let want = [
            (Kind::Rgb8, 1, 2),
            (Kind::Rgba8, 2, 2),
            (Kind::Rgb5, 1, 1),
            (Kind::Rgba5, 2, 1),
            (Kind::Rgba4, 4, 1),
            (Kind::Alpha, 5, 1),
            (Kind::Intensity, 6, 1),
            (Kind::Luminance, 7, 1),
            (Kind::LuminanceAlpha, 8, 1),
        ];
        for (k, t, d) in want {
            assert_eq!((k.texel_type(), k.depth(), k.bytes()), (t, d, 1 << d), "{k:?}");
        }
    }

    #[test]
    fn the_mode_word_holds_the_slot_the_level_count_the_filters_the_wraps_and_the_function() {
        let l = layout(Kind::Rgba8, 256, 128);
        let s = Sampling { min_filter: 1, mag_linear: false, wrap_s: Wrap::Repeat, wrap_t: Wrap::Edge, func: Func::Replace };
        // subtiled 1 << 24, type 2 << 20, depth 2 << 18, mapLevel 2 << 14, maxLevel 8 << 10, min 1 << 7, wrap s 1 << 4, wrap t 2 << 2, replace 3
        assert_eq!(mode_word(&l, &s), 1 << 24 | 2 << 20 | 2 << 18 | 2 << 14 | 8 << 10 | 1 << 7 | 1 << 4 | 2 << 2 | 3);
        let s = Sampling { min_filter: 0, mag_linear: true, wrap_s: Wrap::Edge, wrap_t: Wrap::Repeat, func: Func::Modulate };
        assert_eq!(mode_word(&layout(Kind::Rgba4, 1024, 1024), &s), 1 << 24 | 4 << 20 | 1 << 18 | 10 << 10 | 1 << 6 | 2 << 4 | 1 << 2);
        assert_eq!(mode_word(&layout(Kind::Rgba8, 64, 64), &Sampling { func: Func::Decal, ..s }) & 3, 1);
    }

    #[test]
    fn the_format_word_is_the_shifts_wrap_shifts_and_index_masks_of_log2_width_and_height() {
        // 256 by 16: w = 8, h = 4
        let v = format_word(&layout(Kind::Rgba8, 256, 16));
        assert_eq!(v, 2 << 44 | 6 << 40 | 8 << 36 | 4 << 32 | 0x0fff << 16 | 0xff);
        // 1,024 square: no shift, 14-bit masks
        assert_eq!(format_word(&layout(Kind::Rgba8, 1024, 1024)), 10 << 36 | 10 << 32 | 0x3fff << 16 | 0x3fff);
    }

    #[test]
    fn a_stored_texel_reads_back_by_its_channels_maximum_so_the_top_code_is_full_scale() {
        for (kind, top) in [(Kind::Rgba8, 0xffff_ffffu32), (Kind::Rgba5, 0xffff), (Kind::Rgba4, 0xffff), (Kind::LuminanceAlpha, 0xffff)] {
            assert_eq!(kind.decode(top), [1.0; 4], "{kind:?}");
            assert_eq!(kind.decode(0), [0.0; 4], "{kind:?}");
        }
        // 5-bit and 4-bit channels are scaled by 1/31 and 1/15, not shifted up
        let v = Kind::Rgba5.decode(1 << 15 | 31 << 10 | 16 << 5 | 1);
        assert_eq!(v, [1.0, 16.0 / 31.0, 1.0 / 31.0, 1.0]);
        let v = Kind::Rgba4.decode(0x8421);
        assert_eq!(v, [8.0 / 15.0, 4.0 / 15.0, 2.0 / 15.0, 1.0 / 15.0]);
    }

    #[test]
    fn a_kind_without_alpha_reads_opaque_and_one_without_colour_reads_black() {
        assert_eq!(Kind::Rgb5.decode(0x7fff)[3], 1.0, "an RGB texel is opaque whatever bit 15 holds");
        assert_eq!(Kind::Rgb8.decode(0x1020_3000)[3], 1.0);
        assert_eq!(Kind::Alpha.decode(0x00ff), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(Kind::Luminance.decode(0x8000), [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0]);
        assert_eq!(Kind::Intensity.decode(0xff00), [1.0; 4]);
        assert_eq!(Kind::Rgba5.decode(0x7fff)[3], 0.0, "the alpha bit alone is the alpha");
    }

    #[test]
    fn packing_then_reading_back_keeps_the_top_bits_of_each_channel() {
        let px = [0xff, 0x80, 0x10, 0x88];
        let r = Kind::Rgba4.decode(Kind::Rgba4.encode(px));
        assert_eq!(r, [1.0, 8.0 / 15.0, 1.0 / 15.0, 8.0 / 15.0]);
        let r = Kind::Rgba8.decode(Kind::Rgba8.encode(px));
        assert_eq!(r, [1.0, 128.0 / 255.0, 16.0 / 255.0, 136.0 / 255.0]);
    }

    #[test]
    fn the_filter_codes_are_the_gl_enums_in_order_and_only_linear_magnifies() {
        assert_eq!([0x2600, 0x2601, 0x2700, 0x2701, 0x2702, 0x2703].map(min_filter_code), [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)]);
        assert_eq!((min_filter_code(0x2704), min_filter_code(0)), (None, None));
        assert_eq!((mag_filter_bit(0x2600), mag_filter_bit(0x2601), mag_filter_bit(0x2700)), (Some(0), Some(1), None));
        let l = layout(Kind::Rgba8, 64, 64);
        let s = Sampling { min_filter: 5, mag_linear: true, wrap_s: Wrap::Edge, wrap_t: Wrap::Edge, func: Func::Modulate };
        assert_eq!(mode_word(&l, &s) >> 6 & 0xf, 1 | 5 << 1, "bit 6 magnify, bits 9:7 minify");
    }

    #[test]
    fn gl_clamp_and_the_edge_and_border_modes_all_send_clamp_to_edge_and_repeat_sends_repeat() {
        assert_eq!([0x2901, 0x2900, 0x812f, 0x812d, 0x2600].map(Wrap::from_gl), [Some(Wrap::Repeat), Some(Wrap::Edge), Some(Wrap::Edge), Some(Wrap::Edge), None]);
        let s = Sampling { min_filter: 0, mag_linear: false, wrap_s: Wrap::Edge, wrap_t: Wrap::Edge, func: Func::Modulate };
        assert_eq!(mode_word(&layout(Kind::Rgba8, 8, 8), &s) >> 2 & 0xf, 2 << 2 | 2, "both wraps are code 2, never 0 or 3");
    }

    #[test]
    fn the_function_codes_are_modulate_0_decal_1_blend_2_replace_3_and_blend_carries_the_environment_colour() {
        let l = layout(Kind::Rgba8, 8, 8);
        let want = [(0x2100, 0), (0x2101, 1), (0x0be2, 2), (0x1e01, 3), (0x8062, 3)];
        for (gl, code) in want {
            let f = Func::from_gl(gl, [0.0; 4]).unwrap();
            let s = Sampling { min_filter: 0, mag_linear: false, wrap_s: Wrap::Edge, wrap_t: Wrap::Edge, func: f };
            assert_eq!(mode_word(&l, &s) & 3, code, "{gl:#x}");
            assert_eq!(env_store(&s).is_some(), code == 2);
        }
        assert_eq!(Func::from_gl(0x2200, [0.0; 4]), None);
        // each component is scaled to 255 and truncated: 0.5 is 127, not 128
        assert_eq!(env_color([1.0, 0.5, 0.0, 2.0]), 0xff7f_00ff);
        assert_eq!(env_color([-1.0, f32::NAN, 0.999, 0.004]), 0x0000_fe01);
        let s = Sampling { min_filter: 0, mag_linear: false, wrap_s: Wrap::Edge, wrap_t: Wrap::Edge, func: Func::from_gl(0x0be2, [1.0, 0.5, 0.0, 1.0]).unwrap() };
        assert_eq!(env_store(&s), Some((0x2168, 0xff7f_00ff)));
    }
}
