//! The O2's GBE display, apart from NT: the display data the firmware leaves in the configuration tree, the boot text
//! head over its tiles (`display`), the mode set (`mode`) and the hardware cursor (`cursor`).
#![no_std]

pub mod cursor;
pub mod display;
pub mod mode;

/// Pixel order inside one GBE fetch: software expectation (Linux's frame buffer and NetBSD's crmfb work on O2s), not measured;
/// crime `devices/gbe/gbe.md` "Tile and pixel layout by depth".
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
    /// The physical base of a tile whose list entry is `entry`, under the declared view.
    pub fn tile_base(&self, entry: u16) -> u32 {
        ((entry as u32) << 16).wrapping_sub(if self.view == 1 { 0x4000_0000 } else { 0 })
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

    #[test]
    fn colour_map_entries_put_red_on_top() {
        assert_eq!(cmap_entry(0x11, 0x22, 0x33), 0x1122_3300);
    }
}
