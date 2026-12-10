//! The GBE as a boot text head: 8-bit colour index drawn straight into the tiles the firmware set up. The text
//! uses colour-map entries 0 (background) and 1 (foreground), which `reset` loads; nothing is drawn to the shadow.
use hal_display::{Fault, Head, Rgb};
use mmio::Io;

use crate::{cmap_entry, Config, MAX_TILES, TILE_ROWS, TILE_ROW_BYTES};

/// The display node's identifier: ours, not the stock PROM's "SGI-CRM, Rev B", so Setup's `[Map.Display]` maps it to our driver.
pub const IDENTIFIER: &str = "SGI-CRIME";

/// GBE's registers on the internal bus. They are big-endian: the CPU's 32-bit access swaps the value.
pub const REGS: u32 = 0x1600_0000;
const CTRLSTAT: u32 = 0;
const WID0: u32 = 0x48000;
const CMAP: u32 = 0x50000;
const CMFIFO: u32 = 0x58000;
/// Window mode 0 as the firmware and the miniport set it: both buffer halves, 8-bit colour index, colour map 0.
const WID_I8: u32 = 3;
const CMFIFO_FILL: u32 = 0x3f;
const FIFO_TRIES: u32 = 1000;

const BACKGROUND: u8 = 0;
const FOREGROUND: u8 = 1;

pub struct Display<I: Io> {
    io: I,
    cfg: Config,
    /// Physical base of each tile, in list order.
    bases: [u32; MAX_TILES],
}

impl<I: Io> Display<I> {
    /// Reads the tile list the firmware left (16-bit big-endian entries). `None` when the mode is not one this
    /// head can draw, or the list holds an empty entry.
    pub fn new(mut io: I, cfg: Config) -> Option<Self> {
        if !cfg.supported() {
            return None;
        }
        let mut bases = [0; MAX_TILES];
        for (i, base) in bases.iter_mut().enumerate().take(cfg.tile_count()) {
            let at = cfg.list + 2 * i as u32;
            let entry = (io.read8(at) as u16) << 8 | io.read8(at + 1) as u16;
            if entry == 0 {
                return None;
            }
            *base = cfg.tile_base(entry);
        }
        Some(Display { io, cfg, bases })
    }

    fn wr(&mut self, off: u32, v: u32) {
        self.io.write32(REGS + off, v.swap_bytes());
    }

    fn rd(&mut self, off: u32) -> u32 {
        self.io.read32(REGS + off).swap_bytes()
    }

    /// Loads colour-map entry `i`, waiting a bounded time for the FIFO as the miniport does.
    fn set_colour(&mut self, i: u32, c: Rgb) {
        let want = if self.rd(CTRLSTAT) & 0xf < 2 { 0 } else { CMFIFO_FILL };
        for _ in 0..FIFO_TRIES {
            if self.rd(CMFIFO) & CMFIFO_FILL == want {
                break;
            }
        }
        self.wr(CMAP + 4 * i, cmap_entry(c.0, c.1, c.2));
    }

    /// Physical address of pixel (`x`, `y`): its tile, then its row and column inside it.
    fn at(&self, x: u32, y: u32) -> u32 {
        let tile = (y / TILE_ROWS as u32) * self.cfg.tiles_across() as u32 + x / TILE_ROW_BYTES as u32;
        self.bases[tile as usize] + (y % TILE_ROWS as u32) * TILE_ROW_BYTES as u32 + x % TILE_ROW_BYTES as u32
    }

    /// Pixels `x..x + w` of scan line `y`, `pixel(i)` giving the colour index of the i-th: 32-bit stores where aligned.
    fn row(&mut self, x: u32, y: u32, w: u32, pixel: impl Fn(u32) -> u8) {
        let mut i = 0;
        while i < w {
            let at = self.at(x + i, y);
            if (x + i) % 4 == 0 && i + 4 <= w {
                let v = (0..4).fold(0, |v, k| v | (pixel(i + k) as u32) << (8 * k));
                self.io.write32(at, v);
                i += 4;
            } else {
                self.io.write8(at, pixel(i));
                i += 1;
            }
        }
    }
}

impl<I: Io> Head for Display<I> {
    fn size(&self) -> (u32, u32) {
        (self.cfg.width, self.cfg.height)
    }

    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        self.wr(WID0, WID_I8);
        self.set_colour(BACKGROUND as u32, back);
        self.set_colour(FOREGROUND as u32, fore);
        let (w, h) = self.size();
        self.fill(0, 0, w, h)
    }

    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        for row in y..y + h {
            self.row(x, row, w, |_| BACKGROUND);
        }
        Ok(())
    }

    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        for (r, bits) in rows.iter().enumerate() {
            self.row(x, y + r as u32, w, |i| if i < 8 && bits & (0x80 >> i) != 0 { FOREGROUND } else { BACKGROUND });
        }
        Ok(())
    }

    fn copy_up(&mut self, y: u32, w: u32, h: u32, by: u32) -> Result<bool, Fault> {
        for row in y..y + h {
            let mut x = 0;
            while x < w {
                let (src, dst) = (self.at(x, row), self.at(x, row - by));
                if x % 4 == 0 && x + 4 <= w {
                    let v = self.io.read32(src);
                    self.io.write32(dst, v);
                    x += 4;
                } else {
                    let v = self.io.read8(src);
                    self.io.write8(dst, v);
                    x += 1;
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_display::font::{fixture, Font};
    use hal_display::{Console, BLUE, WHITE};
    use std::collections::BTreeMap;
    use std::vec::Vec;

    /// Memory and registers by byte, little-endian words, as the O2's KSEG1 window shows them; the log keeps register stores.
    #[derive(Default)]
    struct Bus {
        mem: BTreeMap<u64, u8>,
        regs: Vec<(u64, u32)>,
    }

    impl Io for Bus {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            (0..bytes as u64).fold(0, |v, i| v | (*self.mem.get(&(pa + i)).unwrap_or(&0) as u64) << (8 * i))
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            if pa >= REGS as u64 && pa < REGS as u64 + 0x10_0000 {
                self.regs.push((pa, v as u32));
                return;
            }
            for i in 0..bytes as u64 {
                self.mem.insert(pa + i, (v >> (8 * i)) as u8);
            }
        }
        fn sync(&mut self) {}
    }

    const LIST: u32 = 0x0780_0000;

    /// 1024 x 768 at 8 bits: two tiles across, six down, tile i at 0x0100_0000 + i * 0x10000 and listed in order.
    fn display() -> Display<Bus> {
        let cfg = Config { width: 1024, height: 768, bits_per_pixel: 8, list: LIST, view: 0, shadow_base: 0x07c0_0000, shadow_size: 1 << 20 };
        let mut bus = Bus::default();
        for i in 0..12u32 {
            let e = (0x0100 + i) as u16;
            bus.mem.insert((LIST + 2 * i) as u64, (e >> 8) as u8);
            bus.mem.insert((LIST + 2 * i + 1) as u64, e as u8);
        }
        Display::new(bus, cfg).unwrap()
    }

    fn pixel(d: &mut Display<Bus>, x: u32, y: u32) -> u8 {
        let at = d.at(x, y);
        d.io.read8(at)
    }

    #[test]
    fn the_identifier_is_ours_and_fits_the_loaders_buffer() {
        assert_eq!(IDENTIFIER, "SGI-CRIME");
        assert!(IDENTIFIER.len() < 32, "hal_display::loader reads an identifier into 32 bytes");
    }

    #[test]
    fn a_pixel_is_found_through_the_tile_list() {
        let d = display();
        assert_eq!(d.at(0, 0), 0x0100_0000);
        assert_eq!(d.at(3, 1), 0x0100_0000 + 512 + 3);
        assert_eq!(d.at(512, 0), 0x0101_0000);
        assert_eq!(d.at(700, 130), 0x0103_0000 + 2 * 512 + 188);
    }

    #[test]
    fn a_list_that_is_empty_or_a_mode_the_head_cannot_draw_is_refused() {
        let cfg = Config { width: 1024, height: 768, bits_per_pixel: 8, list: LIST, view: 0, shadow_base: 0x07c0_0000, shadow_size: 1 << 20 };
        assert!(Display::new(Bus::default(), cfg).is_none());
        assert!(Display::new(Bus::default(), Config { bits_per_pixel: 32, ..cfg }).is_none());
    }

    #[test]
    fn taking_the_display_loads_the_two_text_colours_and_clears_to_the_first() {
        let mut d = display();
        d.reset(BLUE, WHITE).unwrap();
        let regs = d.io.regs.clone();
        // window mode, then colour entries 0 and 1 as red, green, blue in bits 31:8, all byte-swapped for the bus
        assert_eq!(regs[0], ((REGS + WID0) as u64, WID_I8.swap_bytes()));
        assert_eq!(regs[1], ((REGS + CMAP) as u64, 0x0000_aa00u32.swap_bytes()));
        assert_eq!(regs[2], ((REGS + CMAP + 4) as u64, 0xffff_ff00u32.swap_bytes()));
        for (x, y) in [(0, 0), (1023, 767), (511, 128), (512, 127)] {
            assert_eq!(pixel(&mut d, x, y), BACKGROUND);
        }
    }

    #[test]
    fn a_glyph_draws_its_set_bits_in_the_foreground_index() {
        let mut d = display();
        d.glyph(8, 12, 8, &[0b1000_0001, 0, 0xff]).unwrap();
        assert_eq!((pixel(&mut d, 8, 12), pixel(&mut d, 15, 12), pixel(&mut d, 9, 12)), (FOREGROUND, FOREGROUND, BACKGROUND));
        assert_eq!(pixel(&mut d, 9, 13), BACKGROUND);
        assert_eq!(pixel(&mut d, 12, 14), FOREGROUND);
    }

    #[test]
    fn text_in_the_second_tile_column_lands_in_that_tile() {
        let mut d = display();
        d.glyph(512, 0, 8, &[0x80]).unwrap();
        assert_eq!(d.io.mem[&0x0101_0000], FOREGROUND);
    }

    #[test]
    fn copying_up_moves_rows_across_a_tile_boundary() {
        let mut d = display();
        // row 128 is the first row of the second tile row; copy it up by 12 lines into the first
        d.glyph(0, 128, 8, &[0xff]).unwrap();
        d.glyph(512, 128, 8, &[0xff]).unwrap();
        assert!(d.copy_up(128, 1024, 12, 12).unwrap());
        assert_eq!((pixel(&mut d, 0, 116), pixel(&mut d, 7, 116), pixel(&mut d, 512, 116)), (FOREGROUND, FOREGROUND, FOREGROUND));
        assert_eq!(pixel(&mut d, 8, 116), BACKGROUND);
    }

    #[test]
    fn the_console_over_it_is_128_by_64_cells_and_writes_text() {
        let (mut rows, mut cells) = (fixture::rows(), std::vec![0u8; 128 * 64]);
        let font = Font::parse(&fixture::fnt(), &mut rows).unwrap();
        let mut c = Console::new(display(), font, &mut cells).unwrap();
        assert_eq!(c.size(), (128, 64));
        c.write(b"\x01");
        assert_eq!(c.head().io.mem[&0x0100_0007], FOREGROUND);
    }
}
