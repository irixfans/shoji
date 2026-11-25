//! The O2 display miniport's logic, apart from NT: the display data the firmware leaves in the
//! configuration tree and the copy of a linear shadow frame into GBE's 64 KiB tiles.
#![no_std]

pub mod display;

/// Pixel order inside one GBE fetch (unknown on hardware).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PixelOrder {
    LeftmostAtLowAddress,
    LeftmostAtHighAddress,
}
pub const PIXEL_ORDER: PixelOrder = PixelOrder::LeftmostAtLowAddress;

/// A tile is 128 rows of 512 bytes.
pub const TILE_ROWS: usize = 128;
pub const TILE_ROW_BYTES: usize = 512;
pub const TILE_BYTES: usize = TILE_ROWS * TILE_ROW_BYTES;
/// Scan lines per refresher band.
pub const BAND_ROWS: usize = 16;
/// 1280x1024 at 8 bits is 3 tiles by 8 plus the right edge: 10 by 8 at 32 bits is the largest list.
pub const MAX_TILES: usize = 80;

/// Resource list layout (an NT `CM_PARTIAL_RESOURCE_LIST`): a header, then 16-byte descriptors.
pub const FULL_PREFIX: usize = 8;
pub const HEADER: usize = 8;
pub const DESC: usize = 16;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;
/// Words in a version 1 display block.
const WORDS: usize = 8;

/// The firmware's display data: version, size, depth, tile list, entry view, shadow.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
    /// Physical address of the normal plane's list of 16-bit big-endian tile entries.
    pub list: u32,
    /// 0: entries are `physical >> 16`; 1: `(0x4000_0000 + physical) >> 16`.
    pub view: u32,
    pub shadow_base: u32,
    pub shadow_size: u32,
}

fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
}

/// Find the first version 1 display block in the full resource descriptor the video port hands
/// over. Anything malformed stops the walk.
pub fn parse(full: &[u8]) -> Option<Config> {
    parse_list(full.get(FULL_PREFIX..)?)
}

/// The same for the bare resource list, as the configuration tree's node holds it (what the HAL reads from the loader).
pub fn parse_list(list: &[u8]) -> Option<Config> {
    let count = u32::from_le_bytes(list.get(4..8)?.try_into().ok()?) as usize;
    let mut at = HEADER;
    for _ in 0..count {
        let d = list.get(at..at + DESC)?;
        let mut extra = 0usize;
        if d[0] == TYPE_DEVICE_SPECIFIC {
            extra = u32::from_le_bytes(d[4..8].try_into().ok()?) as usize;
            let data = list.get(at + DESC..at + DESC + extra)?;
            if data.len() >= WORDS * 4 && word(data, 0) == 1 {
                return Some(Config {
                    width: word(data, 1),
                    height: word(data, 2),
                    bits_per_pixel: word(data, 3),
                    list: word(data, 4),
                    view: word(data, 5),
                    shadow_base: word(data, 6),
                    shadow_size: word(data, 7),
                });
            }
        }
        at += DESC + extra;
    }
    None
}

impl Config {
    /// What the miniport can drive: 8 bits a pixel, a width of whole tiles, whole bands high, a
    /// known view and a shadow that holds the frame.
    pub fn supported(&self) -> bool {
        let w = self.width as usize;
        self.bits_per_pixel == 8
            && w != 0
            && w % TILE_ROW_BYTES == 0
            && self.height != 0
            && self.height as usize % BAND_ROWS == 0
            && self.view <= 1
            && self.shadow_base % 4 == 0
            && self.shadow_size as usize >= w * self.height as usize
            && self.tile_count() <= MAX_TILES
            && self.height as usize / BAND_ROWS <= 64
    }
    pub fn tiles_across(&self) -> usize {
        self.width as usize / TILE_ROW_BYTES
    }
    pub fn tile_count(&self) -> usize {
        self.tiles_across() * (self.height as usize).div_ceil(TILE_ROWS)
    }
    pub fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize
    }
    pub fn bands(&self) -> usize {
        self.height as usize / BAND_ROWS
    }
    /// The physical base of a tile whose list entry is `entry`, under the declared view.
    pub fn tile_base(&self, entry: u16) -> u32 {
        ((entry as u32) << 16).wrapping_sub(if self.view == 1 { 0x4000_0000 } else { 0 })
    }
}

/// The tiles as mapped for the CPU, in list order (left to right, then top to bottom).
pub struct Tiles {
    pub base: [*mut u8; MAX_TILES],
}

/// One band of the frame: where each row goes.
fn row_dst(cfg: &Config, tiles: &Tiles, y: usize, tx: usize) -> *mut u8 {
    let tile = tiles.base[(y / TILE_ROWS) * cfg.tiles_across() + tx];
    unsafe { tile.add((y % TILE_ROWS) * TILE_ROW_BYTES) }
}

/// Whether the shadow's `band` differs from `copy`, the last frame pushed.
///
/// # Safety
/// `shadow` and `copy` hold `cfg.frame_bytes()` bytes, 4-byte aligned.
pub unsafe fn band_differs(cfg: &Config, shadow: *const u32, copy: *const u32, band: usize) -> bool {
    let words_per_row = cfg.width as usize / 4;
    let first = band * BAND_ROWS * words_per_row;
    for i in first..first + BAND_ROWS * words_per_row {
        if unsafe { shadow.add(i).read_volatile() != copy.add(i).read() } {
            return true;
        }
    }
    false
}

/// Copy the shadow's `band` into the tiles, and into `copy`.
///
/// # Safety
/// As [`band_differs`]; every pointer in `tiles` covers its whole 64 KiB tile.
pub unsafe fn push_band(cfg: &Config, tiles: &Tiles, shadow: *const u32, copy: *mut u32, band: usize) {
    let words_per_row = cfg.width as usize / 4;
    for y in band * BAND_ROWS..(band + 1) * BAND_ROWS {
        for tx in 0..cfg.tiles_across() {
            let dst = row_dst(cfg, tiles, y, tx) as *mut u32;
            let at = y * words_per_row + tx * TILE_ROW_BYTES / 4;
            for i in 0..TILE_ROW_BYTES / 4 {
                unsafe {
                    let v = shadow.add(at + i).read_volatile();
                    copy.add(at + i).write(v);
                    dst.add(i).write_volatile(v);
                }
            }
        }
    }
}

/// Walks the bands round-robin, a few at a time, so each pass stays short.
pub struct Refresher {
    cursor: usize,
    dirty: u64,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Pass {
    pub scanned: u32,
    pub pushed: u32,
}

impl Refresher {
    pub const fn new() -> Self {
        Refresher { cursor: 0, dirty: 0 }
    }

    /// Push every band again (after a mode set).
    pub fn invalidate(&mut self) {
        self.dirty = u64::MAX;
    }

    /// Scan up to `scan` bands from the cursor and push the changed ones, at most `push`; a changed
    /// band past the budget stays marked and the next pass starts there.
    ///
    /// # Safety
    /// As [`push_band`].
    pub unsafe fn run(&mut self, cfg: &Config, tiles: &Tiles, shadow: *const u32, copy: *mut u32, scan: u32, push: u32) -> Pass {
        let bands = cfg.bands();
        let mut pass = Pass::default();
        while (pass.scanned as usize) < (scan as usize).min(bands) {
            let b = self.cursor;
            if self.dirty >> b & 1 != 0 || unsafe { band_differs(cfg, shadow, copy, b) } {
                if pass.pushed == push {
                    self.dirty |= 1 << b;
                    break;
                }
                unsafe { push_band(cfg, tiles, shadow, copy, b) };
                self.dirty &= !(1 << b);
                pass.pushed += 1;
            }
            pass.scanned += 1;
            self.cursor = (b + 1) % bands;
        }
        pass
    }
}

impl Default for Refresher {
    fn default() -> Self {
        Self::new()
    }
}

/// GBE's colour-map entry for palette index values: red, green, blue in bits 31:8.
pub const fn cmap_entry(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) << 24 | (g as u32) << 16 | (b as u32) << 8
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn cfg() -> Config {
        Config { width: 1024, height: 768, bits_per_pixel: 8, list: 0x07e0_0000, view: 0, shadow_base: 0x07c0_0000, shadow_size: 1 << 20 }
    }

    /// The firmware's block as the loader hands it: prefix, list header, a device-specific descriptor.
    fn blob(words: &[u32]) -> Vec<u8> {
        let mut b = vec![0u8; 8]; // interface type and bus number
        b.extend_from_slice(&0x0002_0001u32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&[5, 1, 0, 0]);
        b.extend_from_slice(&((words.len() * 4) as u32).to_le_bytes());
        b.extend_from_slice(&[0; 8]);
        for w in words {
            b.extend_from_slice(&w.to_le_bytes());
        }
        b
    }

    #[test]
    fn parses_the_firmware_block() {
        let b = blob(&[1, 1024, 768, 8, 0x07e0_0000, 0, 0x07c0_0000, 786432]);
        let c = parse(&b).unwrap();
        assert_eq!(c.width, 1024);
        assert_eq!(c.list, 0x07e0_0000);
        assert_eq!(c.shadow_size, 786432);
        assert!(c.supported());
    }

    #[test]
    fn refuses_other_versions_and_short_blocks() {
        assert!(parse(&blob(&[2, 1024, 768, 8, 0, 0, 0, 0])).is_none());
        assert!(parse(&blob(&[1, 1024, 768, 8])).is_none());
        assert!(parse(&[0; 4]).is_none());
    }

    #[test]
    fn supports_whole_tiles_and_bands_at_eight_bits() {
        assert!(cfg().supported());
        assert!(!Config { width: 640, ..cfg() }.supported());
        assert!(!Config { bits_per_pixel: 32, ..cfg() }.supported());
        assert!(!Config { height: 770, ..cfg() }.supported());
        assert!(!Config { shadow_size: 100, ..cfg() }.supported());
        assert_eq!(cfg().tile_count(), 12);
    }

    #[test]
    fn the_full_view_subtracts_its_base() {
        let c = Config { view: 1, ..cfg() };
        assert_eq!(c.tile_base(((0x4000_0000u32 + 0x07d0_0000) >> 16) as u16), 0x07d0_0000);
        assert_eq!(cfg().tile_base(0x07d0), 0x07d0_0000);
    }

    struct Fixture {
        shadow: Vec<u32>,
        copy: Vec<u32>,
        tiles: Vec<Vec<u8>>,
    }

    impl Fixture {
        fn new() -> Self {
            let words = 1024 * 768 / 4;
            Fixture { shadow: vec![0; words], copy: vec![0; words], tiles: (0..12).map(|_| vec![0u8; TILE_BYTES]).collect() }
        }
        fn tiles(&mut self) -> Tiles {
            let mut t = Tiles { base: [core::ptr::null_mut(); MAX_TILES] };
            for (i, v) in self.tiles.iter_mut().enumerate() {
                t.base[i] = v.as_mut_ptr();
            }
            t
        }
        fn set(&mut self, x: usize, y: usize, v: u8) {
            let w = &mut self.shadow[(y * 1024 + x) / 4];
            let sh = 8 * ((y * 1024 + x) % 4);
            *w = *w & !(0xff << sh) | (v as u32) << sh;
        }
    }

    #[test]
    fn a_changed_pixel_lands_in_its_tile() {
        let mut f = Fixture::new();
        // (700, 130): tile column 1, tile row 1 is tile 3; row 2 of that tile; column 188
        f.set(700, 130, 0x5a);
        f.set(5, 3, 0x11);
        let t = f.tiles();
        let c = cfg();
        let mut r = Refresher::new();
        let pass = unsafe { r.run(&c, &t, f.shadow.as_ptr(), f.copy.as_mut_ptr(), 48, 48) };
        assert_eq!(pass, Pass { scanned: 48, pushed: 2 });
        assert_eq!(f.tiles[3][2 * 512 + 188], 0x5a);
        assert_eq!(f.tiles[0][3 * 512 + 5], 0x11);
        // the pushed bands are now the copy
        assert_eq!(f.copy, f.shadow);
        let t = f.tiles();
        let pass = unsafe { r.run(&c, &t, f.shadow.as_ptr(), f.copy.as_mut_ptr(), 48, 48) };
        assert_eq!(pass, Pass { scanned: 48, pushed: 0 });
    }

    #[test]
    fn the_push_budget_leaves_the_rest_marked() {
        let mut f = Fixture::new();
        for band in [0usize, 5, 9] {
            f.set(0, band * 16, 1);
        }
        let t = f.tiles();
        let c = cfg();
        let mut r = Refresher::new();
        let p = unsafe { r.run(&c, &t, f.shadow.as_ptr(), f.copy.as_mut_ptr(), 48, 2) };
        assert_eq!(p.pushed, 2);
        let p = unsafe { r.run(&c, &t, f.shadow.as_ptr(), f.copy.as_mut_ptr(), 48, 2) };
        assert_eq!(p.pushed, 1);
        assert_eq!(f.tiles[2][16 * 512], 1); // band 9 starts at row 144: tile row 1, tile 2, row 16
    }

    #[test]
    fn invalidate_pushes_everything_once() {
        let mut f = Fixture::new();
        let t = f.tiles();
        let c = cfg();
        let mut r = Refresher::new();
        r.invalidate();
        let p = unsafe { r.run(&c, &t, f.shadow.as_ptr(), f.copy.as_mut_ptr(), 48, 48) };
        assert_eq!(p.pushed, 48);
    }

    #[test]
    fn colour_map_entries_put_red_on_top() {
        assert_eq!(cmap_entry(0x11, 0x22, 0x33), 0x1122_3300);
    }
}
