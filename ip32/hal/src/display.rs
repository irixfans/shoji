//! GBE tile geometry for the boot display (design 3.9). The firmware leaves GBE running with a
//! tile list; the HAL only reads it. Tiles are 64 KiB: 128 rows of 512 bytes.
use gbe::{PixelOrder, PIXEL_ORDER as GBE_PIXEL_ORDER};

pub const TILE_ROWS: u32 = 128;
pub const TILE_ROW_BYTES: u32 = 512;
pub const TILE_BYTES: u32 = TILE_ROWS * TILE_ROW_BYTES;
/// A GBE fetch is 256 bits.
pub const FETCH_BYTES: u32 = 32;

/// How a tile-list entry turns into a physical address: `(entry << 16) - base`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Entries are `physical >> 16`.
    Low,
    /// Entries are `(0x4000_0000 + physical) >> 16`.
    Full,
}

impl View {
    pub fn from_config(v: u32) -> Option<View> {
        match v {
            0 => Some(View::Low),
            1 => Some(View::Full),
            _ => None,
        }
    }
    pub fn base(self) -> u32 {
        match self {
            View::Low => 0,
            View::Full => 0x4000_0000,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub bpp: u32,
    pub view: View,
}

impl Mode {
    pub fn bytes_per_pixel(&self) -> u32 {
        self.bpp / 8
    }
    /// Pixels across one tile: 512, 256 or 128 at 8, 16 or 32 bits.
    pub fn tile_width(&self) -> u32 {
        TILE_ROW_BYTES / self.bytes_per_pixel()
    }
    pub fn tiles_per_row(&self) -> u32 {
        self.width.div_ceil(self.tile_width())
    }
    pub fn tile_count(&self) -> u32 {
        self.height.div_ceil(TILE_ROWS) * self.tiles_per_row()
    }

    /// Physical address of the first byte of pixel (x, y). `entry(i)` reads tile-list entry i.
    pub fn pixel_addr(&self, entry: impl Fn(u32) -> u16, x: u32, y: u32) -> u32 {
        self.pixel_addr_ordered(GBE_PIXEL_ORDER, entry, x, y)
    }

    fn pixel_addr_ordered(&self, order: PixelOrder, entry: impl Fn(u32) -> u16, x: u32, y: u32) -> u32 {
        let bpp = self.bytes_per_pixel();
        let tile = (y / TILE_ROWS) * self.tiles_per_row() + x / self.tile_width();
        let tile_base = ((entry(tile) as u32) << 16).wrapping_sub(self.view.base());
        let per_fetch = FETCH_BYTES / bpp;
        let col = x % self.tile_width();
        let col = match order {
            PixelOrder::LeftmostAtLowAddress => col,
            PixelOrder::LeftmostAtHighAddress => col - col % per_fetch + (per_fetch - 1 - col % per_fetch),
        };
        tile_base + (y % TILE_ROWS) * TILE_ROW_BYTES + col * bpp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(i: u32) -> u16 {
        // tile i sits at 0x0100_0000 + i * 0x10000
        (0x0100 + i) as u16
    }

    fn mode(bpp: u32, width: u32) -> Mode {
        Mode { width, height: 768, bpp, view: View::Low }
    }

    #[test]
    fn tile_widths_follow_the_pixel_size() {
        assert_eq!(mode(8, 1024).tile_width(), 512);
        assert_eq!(mode(16, 1024).tile_width(), 256);
        assert_eq!(mode(32, 1024).tile_width(), 128);
        assert_eq!(mode(32, 1024).tiles_per_row(), 8);
        assert_eq!(mode(32, 640).tiles_per_row(), 5);
        assert_eq!(mode(32, 1024).tile_count(), 8 * 6);
    }

    #[test]
    fn the_first_pixel_is_the_start_of_the_first_tile() {
        assert_eq!(mode(32, 1024).pixel_addr(list, 0, 0), 0x0100_0000);
    }

    #[test]
    fn rows_are_512_bytes_apart_inside_a_tile() {
        let m = mode(32, 1024);
        assert_eq!(m.pixel_addr(list, 0, 1), 0x0100_0000 + 512);
        assert_eq!(m.pixel_addr(list, 3, 127), 0x0100_0000 + 127 * 512 + 12);
    }

    #[test]
    fn x_crosses_into_the_next_tile_at_the_tile_width() {
        assert_eq!(mode(32, 1024).pixel_addr(list, 128, 0), 0x0101_0000);
        assert_eq!(mode(8, 1024).pixel_addr(list, 511, 0), 0x0100_0000 + 511);
        assert_eq!(mode(8, 1024).pixel_addr(list, 512, 0), 0x0101_0000);
        assert_eq!(mode(16, 1024).pixel_addr(list, 256, 5), 0x0101_0000 + 5 * 512);
    }

    #[test]
    fn y_crosses_into_the_next_tile_row_at_128() {
        let m = mode(32, 1024);
        assert_eq!(m.pixel_addr(list, 0, 128), 0x0100_0000 + 8 * 0x1_0000);
        assert_eq!(m.pixel_addr(list, 130, 129), 0x0100_0000 + 9 * 0x1_0000 + 512 + 8);
    }

    #[test]
    fn the_other_pixel_order_reverses_pixels_within_a_fetch() {
        let m = mode(32, 1024);
        // eight 32-bit pixels per 256-bit fetch
        let at = |x| m.pixel_addr_ordered(PixelOrder::LeftmostAtHighAddress, list, x, 0) - 0x0100_0000;
        assert_eq!(at(0), 28);
        assert_eq!(at(7), 0);
        assert_eq!(at(8), 32 + 28);
        let m8 = mode(8, 1024);
        assert_eq!(m8.pixel_addr_ordered(PixelOrder::LeftmostAtHighAddress, list, 1, 0) - 0x0100_0000, 30);
    }

    #[test]
    fn the_full_view_subtracts_its_base() {
        let m = Mode { view: View::Full, ..mode(32, 1024) };
        let full = |i: u32| ((0x4000_0000u32 + 0x0100_0000 + i * 0x10000) >> 16) as u16;
        assert_eq!(m.pixel_addr(full, 0, 0), 0x0100_0000);
        assert_eq!(m.pixel_addr(full, 128, 0), 0x0101_0000);
        assert_eq!(View::from_config(1), Some(View::Full));
        assert_eq!(View::from_config(2), None);
    }
}
