//! Pushing a linear 8-bit shadow frame buffer into GBE's tiles, for a client that draws into memory (Setup's text mode, the
//! stock `framebuf.dll`) and reports nothing it touched: changed bands are copied a few at a time, in the rule's lanes.

use crate::gdi::TileMem;
use crate::rule::Rule;
use gbe::mode::{Depth, Mode, TILE_BYTES, TILE_ROW_BYTES};

/// Scan lines per dirty band.
pub const BAND_ROWS: u32 = 16;
/// A `u64` marks every band of a 1024-line screen.
pub const MAX_BANDS: u32 = 64;

const fn bands(m: &Mode) -> u32 {
    m.format.height.div_ceil(BAND_ROWS)
}

/// The band's first word and its length in words; the last band of a height that is not a multiple of 16 is short.
fn span(m: &Mode, band: u32) -> (usize, usize) {
    let row = m.format.width as usize / 4;
    let rows = (m.format.height - band * BAND_ROWS).min(BAND_ROWS) as usize;
    (band as usize * BAND_ROWS as usize * row, rows * row)
}

/// Whether the shadow can serve `m`: 8 bits a pixel, whole doublewords a row, at most [`MAX_BANDS`] bands.
pub const fn serves(m: &Mode) -> bool {
    matches!(m.depth, Depth::Bits8) && m.format.width % 8 == 0 && bands(m) <= MAX_BANDS
}

/// Does band `band` of the shadow differ from `copy`, the last frame pushed?
///
/// # Safety
/// Both pointers must be valid for reads of the mode's frame, word aligned.
pub unsafe fn band_differs(m: &Mode, shadow: *const u32, copy: *const u32, band: u32) -> bool {
    let (first, n) = span(m, band);
    (first..first + n).any(|i| shadow.add(i).read_volatile() != copy.add(i).read())
}

/// Copies band `band` of the shadow into the tiles, doublewords at a time, and into `copy`. `mem` is the tile pool as the
/// CPU reaches it with tile 0 at offset 0.
///
/// # Safety
/// As [`band_differs`]; `copy` must be writable.
pub unsafe fn push_band(m: &Mode, rule: Rule, mem: &mut impl TileMem, shadow: *const u32, copy: *mut u32, band: u32) {
    let (first, _) = span(m, band);
    let row = m.format.width as usize / 4;
    let y0 = band * BAND_ROWS;
    for y in y0..(y0 + BAND_ROWS).min(m.format.height) {
        let mut x = 0;
        while x < m.format.width {
            let (tile, at) = m.locate(x, y);
            // the rest of this tile's row, in doublewords
            let n = (m.format.width - x).min(TILE_ROW_BYTES - x % TILE_ROW_BYTES) as usize;
            for d in 0..n / 8 {
                let i = (y - y0) as usize * row + x as usize / 4 + 2 * d + first;
                let (lo, hi) = (shadow.add(i).read_volatile(), shadow.add(i + 1).read_volatile());
                copy.add(i).write(lo);
                copy.add(i + 1).write(hi);
                let mut b = [0u8; 8];
                b[..4].copy_from_slice(&lo.to_le_bytes());
                b[4..].copy_from_slice(&hi.to_le_bytes());
                let (off, v) = rule.ram_store(tile as usize * TILE_BYTES as usize + at as usize + 8 * d, &b);
                mem.store(off, 8, v);
            }
            x += n as u32;
        }
    }
}

/// What one refresher pass did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub scanned: u32,
    pub pushed: u32,
}

/// Walks the bands round-robin, a few at a time, so each pass is short.
pub struct Refresher {
    cursor: u32,
    dirty: u64,
}

impl Refresher {
    pub const fn new() -> Self {
        Refresher { cursor: 0, dirty: 0 }
    }

    /// Push every band again (after a mode set or a map).
    pub fn invalidate(&mut self) {
        self.dirty = u64::MAX;
    }

    /// Scans up to `scan` bands from the cursor and pushes the changed ones, at most `push` of them; a changed band past
    /// the budget stays marked and the next pass starts there.
    ///
    /// # Safety
    /// As [`push_band`].
    pub unsafe fn run(
        &mut self,
        m: &Mode,
        rule: Rule,
        mem: &mut impl TileMem,
        shadow: *const u32,
        copy: *mut u32,
        scan: u32,
        push: u32,
    ) -> Pass {
        let n = bands(m);
        let mut pass = Pass::default();
        while pass.scanned < scan.min(n) {
            let b = self.cursor % n;
            if self.dirty >> b & 1 != 0 || band_differs(m, shadow, copy, b) {
                if pass.pushed == push {
                    self.dirty |= 1 << b;
                    break;
                }
                push_band(m, rule, mem, shadow, copy, b);
                self.dirty &= !(1 << b);
                pass.pushed += 1;
            }
            pass.scanned += 1;
            self.cursor = (b + 1) % n;
        }
        pass
    }
}

impl Default for Refresher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gbe::mode::mode;
    use std::vec;
    use std::vec::Vec;

    struct Pool(Vec<u8>);

    impl TileMem for Pool {
        fn store(&mut self, off: usize, bytes: usize, v: u64) {
            self.0[off..off + bytes].copy_from_slice(&v.to_le_bytes()[..bytes]);
        }
        fn load(&mut self, off: usize, bytes: usize) -> u64 {
            let mut le = [0u8; 8];
            le[..bytes].copy_from_slice(&self.0[off..off + bytes]);
            u64::from_le_bytes(le)
        }
    }

    /// What the display reads from a pool stored under `rule`.
    fn display(rule: Rule, pool: &[u8]) -> Vec<u8> {
        match rule {
            Rule::Reversed => pool.to_vec(),
            Rule::PassThrough => pool.chunks(8).flat_map(|d| d.iter().rev().copied()).collect(),
        }
    }

    fn frame(m: &Mode) -> Vec<u32> {
        (0..m.format.width * m.format.height / 4).map(|i| i.wrapping_mul(0x0101_0101) ^ 0x0302_0100).collect()
    }

    #[test]
    fn a_push_puts_each_pixel_in_its_tile_in_the_displays_byte_order_under_each_rule() {
        // 800x600: the second tile column is partial and the last band is 8 lines
        let m = mode(3);
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let shadow = frame(&m);
            let mut copy = vec![0u32; shadow.len()];
            let mut pool = Pool(vec![0; m.tile_count() as usize * TILE_BYTES as usize]);
            for b in 0..bands(&m) {
                unsafe { push_band(&m, rule, &mut pool, shadow.as_ptr(), copy.as_mut_ptr(), b) };
            }
            assert_eq!(copy, shadow);
            let shown = display(rule, &pool.0);
            let bytes: Vec<u8> = shadow.iter().flat_map(|w| w.to_le_bytes()).collect();
            for y in 0..m.format.height {
                for x in 0..m.format.width {
                    let (tile, at) = m.locate(x, y);
                    let off = tile as usize * TILE_BYTES as usize + at as usize;
                    assert_eq!(shown[off], bytes[(y * m.format.width + x) as usize], "{rule:?} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn only_changed_bands_are_pushed_and_the_budget_leaves_the_rest_marked() {
        let m = mode(2 * 3);
        let mut shadow = frame(&m);
        let mut copy = shadow.clone();
        let mut pool = Pool(vec![0; m.tile_count() as usize * TILE_BYTES as usize]);
        let mut r = Refresher::new();
        let run = |r: &mut Refresher, shadow: &Vec<u32>, copy: &mut Vec<u32>, pool: &mut Pool, push| unsafe {
            r.run(&m, Rule::Reversed, pool, shadow.as_ptr(), copy.as_mut_ptr(), 48, push)
        };
        assert_eq!(run(&mut r, &shadow, &mut copy, &mut pool, 4), Pass { scanned: 48, pushed: 0 });
        for band in [0usize, 5, 9] {
            shadow[band * 16 * 256 + 3] ^= 1;
        }
        assert_eq!(run(&mut r, &shadow, &mut copy, &mut pool, 2).pushed, 2);
        assert_eq!(run(&mut r, &shadow, &mut copy, &mut pool, 2).pushed, 1);
        assert_eq!(copy, shadow);
        // band 9 starts at row 144: tile row 1, tile 2, row 16 of it; the changed bit is in the fourth word of the row
        assert_eq!(pool.0[2 * TILE_BYTES as usize + 16 * 512 + 12], shadow[9 * 16 * 256 + 3].to_le_bytes()[0]);
    }
}
