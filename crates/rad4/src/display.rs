//! The RAD4 as a boot text head: a linear frame buffer in BAR2, which the firmware stage brings up and
//! describes in the display node, and the HAL draws into through the same 32-bit stores the miniport uses.
use hal_display::linear::{Format32, Linear, Surface, XRGB8888};
use mmio::Io;

use crate::{Bus, MODES};

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-RAD4";

/// Colour is RGB in bits 23:16, 15:8 and 7:0; the top byte is the overlay.
pub const FORMAT: Format32 = XRGB8888;

/// The node's device-specific words: version, then the frame buffer's address where the HAL's `Io`
/// reaches it, width and height in pixels, row stride in bytes, bits a pixel and the mode table index.
pub const VERSION: u32 = 1;
const WORDS: usize = 7;

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub fb: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bits_per_pixel: u32,
    pub mode: u32,
}

impl Config {
    /// The node's data for mode `mode` of [`MODES`], with the frame buffer at `fb`.
    pub fn for_mode(fb: u32, mode: usize) -> Config {
        let m = &MODES[mode];
        Config { fb, width: m.width, height: m.height, stride: m.stride(), bits_per_pixel: 32, mode: mode as u32 }
    }

    pub fn words(&self) -> [u32; WORDS] {
        [VERSION, self.fb, self.width, self.height, self.stride, self.bits_per_pixel, self.mode]
    }

    /// The first version 1 device-specific block of an NT resource list (the bare list, as the loader block
    /// holds it) with a 32-bit true-colour mode that fits the frame buffer.
    pub fn parse_list(list: &[u8]) -> Option<Config> {
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        let count = u32::from_le_bytes(list.get(4..8)?.try_into().ok()?) as usize;
        let mut at = 8;
        for _ in 0..count {
            let d = list.get(at..at + 16)?;
            let mut extra = 0usize;
            if d[0] == 5 {
                extra = u32::from_le_bytes(d[4..8].try_into().ok()?) as usize;
                let data = list.get(at + 16..at + 16 + extra)?;
                if data.len() >= WORDS * 4 && word(data, 0) == VERSION {
                    let c = Config { fb: word(data, 1), width: word(data, 2), height: word(data, 3), stride: word(data, 4), bits_per_pixel: word(data, 5), mode: word(data, 6) };
                    return (c.bits_per_pixel == 32 && c.stride >= 4 * c.width && c.stride as u64 * c.height as u64 <= crate::FB_LEN as u64).then_some(c);
                }
            }
            at += 16 + extra;
        }
        None
    }
}

/// BAR2 as a `Surface`: 32-bit stores through `io` at `base` plus the offset.
pub struct Framebuffer<I: Io> {
    pub io: I,
    base: u64,
}

impl<I: Io> Surface for Framebuffer<I> {
    fn read32(&mut self, off: u32) -> u32 {
        self.io.read32(self.base + off as u64)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.io.write32(self.base + off as u64, v)
    }
}

/// The text head for the card the node describes, drawn through `io`.
pub fn head<I: Io>(io: I, c: &Config) -> Linear<Framebuffer<I>> {
    Linear::new(Framebuffer { io, base: c.fb as u64 }, c.width, c.height, c.stride, FORMAT)
}

/// A card's two BARs reached through one `Io`: the stage's way to run [`crate::start`] through the KX window.
pub struct IoBus<I: Io> {
    pub io: I,
    pub bar0: u64,
    pub bar2: u64,
}

impl<I: Io> Bus for IoBus<I> {
    fn bar0_read(&mut self, off: u32) -> u32 {
        self.io.read32(self.bar0 + off as u64)
    }
    fn bar0_write(&mut self, off: u32, v: u32) {
        self.io.write32(self.bar0 + off as u64, v)
    }
    fn bar2_write(&mut self, off: u32, v: u32) {
        self.io.write32(self.bar2 + off as u64, v)
    }
    fn bar2_read(&mut self, off: u32) -> u32 {
        self.io.read32(self.bar2 + off as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_display::font::{fixture, Font};
    use hal_display::Console;
    use mmio::rec::Recorder;

    fn list(words: &[u32]) -> std::vec::Vec<u8> {
        let mut b = std::vec::Vec::new();
        for w in [0x0002_0001u32, 1, 5 | 1 << 8, 4 * words.len() as u32, 0, 0] {
            b.extend_from_slice(&w.to_le_bytes());
        }
        for w in words {
            b.extend_from_slice(&w.to_le_bytes());
        }
        b
    }

    #[test]
    fn the_node_data_round_trips_and_a_mode_fills_in_the_geometry() {
        let c = Config::for_mode(0x5000_0000, 0);
        assert_eq!((c.width, c.height, c.stride, c.bits_per_pixel), (1280, 1024, 5120, 32));
        assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
    }

    #[test]
    fn data_that_is_not_ours_or_does_not_fit_the_frame_buffer_is_refused() {
        let mut w = Config::for_mode(0x5000_0000, 0).words();
        w[0] = 2;
        assert_eq!(Config::parse_list(&list(&w)), None);
        let mut w = Config::for_mode(0x5000_0000, 0).words();
        w[5] = 8;
        assert_eq!(Config::parse_list(&list(&w)), None);
        let mut w = Config::for_mode(0x5000_0000, 0).words();
        w[3] = 2048;
        assert_eq!(Config::parse_list(&list(&w)), None);
        assert_eq!(Config::parse_list(&list(&[1, 2])), None);
    }

    #[test]
    fn the_boot_screen_is_white_text_on_blue_at_the_frame_buffer_address() {
        let c = Config::for_mode(0x5000_0000, 7);
        let (mut rows, mut cells) = (fixture::rows(), [0u8; 80 * 40]);
        let font = Font::parse(&fixture::fnt(), &mut rows).unwrap();
        let mut con = Console::new(head(Recorder::new(), &c), font, &mut cells).unwrap();
        con.write(b"\x01");
        let w = con.head().surface().io.io_writes();
        assert_eq!(w[0], (0x5000_0000, 4, 0x0000_00aa));
        assert!(w.iter().all(|x| x.0 >= 0x5000_0000 && x.0 < 0x5000_0000 + 4 * 640 * 480));
        // glyph 1 has its rightmost column set in every row: the cell's last pixel on the first row is at x = 7
        assert!(w.contains(&(0x5000_0000 + 4 * 7, 4, 0x00ff_ffff)));
    }

    // mode 0 is the card's boot mode: 0x00RRGGBB pixels from BAR2 offset 0 with a row stride of four times the width (psitech text-console page)
    #[test]
    fn the_boot_mode_screen_is_linear_from_the_start_of_bar2_with_a_four_byte_pixel() {
        let c = Config::for_mode(0x5000_0000, crate::BOOT_MODE);
        assert_eq!((c.width, c.height, c.stride), (1280, 1024, 5120));
        let (mut rows, mut cells) = (fixture::rows(), [0u8; 160 * 85]);
        let font = Font::parse(&fixture::fnt(), &mut rows).unwrap();
        let mut con = Console::new(head(Recorder::new(), &c), font, &mut cells).unwrap();
        assert_eq!(con.size(), (160, 85));
        con.write(b"\n\x01");
        let w = con.head().surface().io.io_writes();
        assert!(w.iter().all(|x| x.0 >= 0x5000_0000 && x.0 < 0x5000_0000 + 0x80_0000));
        // glyph 1 on the second text row: its rightmost pixel of the first scan line, 12 rows down
        assert!(w.contains(&(0x5000_0000 + 12 * 5120 + 4 * 7, 4, 0x00ff_ffff)));
    }
}
