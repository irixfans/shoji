//! The display node the firmware stage writes for a board it found, as the video port hands it to the miniport:
//! the widget, where its window is reached, the byte-lane rule the stage's probe picked and the mode the board
//! is driven in.
use mmio::Lane;

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-MGRAS";

/// Version of the device-specific block this parser reads.
pub const VERSION: u32 = 1;
/// Words in a version 1 block: version, widget, window address, window size, lane rule, width, height, bits a pixel.
const WORDS: usize = 8;
/// Physical address of widget 0's small window on the Octane: widget `n` is at this plus `n << 24`.
const OCTANE_SMALL_WINDOWS: u32 = 0x1000_0000;
/// The board decodes a 2 MiB window (inferred, gr4 `board-facts`).
pub const WINDOW_BYTES: u32 = 2 << 20;

/// The layout of an NT `CM_PARTIAL_RESOURCE_LIST` and its descriptors; the miniport asserts these against the DDK's.
pub const HEADER: usize = 8;
pub const DESC: usize = 16;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;
/// Interface type and bus number precede the resource list in what `VideoPortGetDeviceData` returns.
pub const FULL_PREFIX: usize = 8;

/// The lane rule as a word: 0 through, 1 xor 4, 2 reversed.
pub const fn lane_code(l: Lane) -> u32 {
    match l {
        Lane::Through => 0,
        Lane::Xor4 => 1,
        Lane::Reversed => 2,
    }
}

pub const fn lane_from_code(c: u32) -> Option<Lane> {
    match c {
        0 => Some(Lane::Through),
        1 => Some(Lane::Xor4),
        2 => Some(Lane::Reversed),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub widget: u32,
    /// The window's address where the HAL's `Io` reaches it: in the Origin's I/O space the widget's number shifted left 24, on the
    /// Octane its small window's physical address ([`Config::octane`]).
    pub base: u32,
    pub size: u32,
    pub lane: Lane,
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
}

impl Config {
    /// The board at `widget` in the one mode this driver drives, 1280 x 1024 at 32 bits.
    pub const fn new(widget: u8, lane: Lane) -> Config {
        Config { widget: widget as u32, base: (widget as u32) << 24, size: WINDOW_BYTES, lane, width: 1280, height: 1024, bits_per_pixel: 32 }
    }

    /// The board at `widget` of the Octane's Crossbow, whose small window for the widget is a physical address.
    pub const fn octane(widget: u8, lane: Lane) -> Config {
        Config { base: OCTANE_SMALL_WINDOWS + ((widget as u32) << 24), ..Config::new(widget, lane) }
    }

    /// Whether the window is the Octane's, which the OS maps (the Origin's is reached through the KX window).
    pub const fn is_octane(&self) -> bool {
        self.base >= OCTANE_SMALL_WINDOWS
    }

    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.widget, self.base, self.size, lane_code(self.lane), self.width, self.height, self.bits_per_pixel]
    }

    /// The first version 1 device-specific block of a bare NT resource list (as the loader block holds it) that describes a
    /// 32-bit mode over a window the board decodes.
    pub fn parse_list(list: &[u8]) -> Option<Config> {
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        let count = u32::from_le_bytes(list.get(4..8)?.try_into().ok()?) as usize;
        let mut at = HEADER;
        for _ in 0..count {
            let d = list.get(at..at + DESC)?;
            let mut extra = 0usize;
            if d[0] == TYPE_DEVICE_SPECIFIC {
                extra = u32::from_le_bytes(d[4..8].try_into().ok()?) as usize;
                let data = list.get(at + DESC..at + DESC + extra)?;
                if data.len() >= WORDS * 4 && word(data, 0) == VERSION {
                    let c = Config {
                        widget: word(data, 1),
                        base: word(data, 2),
                        size: word(data, 3),
                        lane: lane_from_code(word(data, 4))?,
                        width: word(data, 5),
                        height: word(data, 6),
                        bits_per_pixel: word(data, 7),
                    };
                    return (c.widget < 16 && (c.base == c.widget << 24 || c.base == OCTANE_SMALL_WINDOWS + (c.widget << 24)) && c.size >= WINDOW_BYTES && c.bits_per_pixel == 32 && c.width != 0 && c.height != 0)
                        .then_some(c);
                }
            }
            at += DESC + extra;
        }
        None
    }

    /// The same from what the video port returns: the interface type and bus number, then the list.
    pub fn parse(full: &[u8]) -> Option<Config> {
        Config::parse_list(full.get(FULL_PREFIX..)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn list(words: &[u32]) -> Vec<u8> {
        let mut b = Vec::new();
        for w in [0x0002_0001u32, 1, 5 | 1 << 8, 4 * words.len() as u32, 0, 0] {
            b.extend_from_slice(&w.to_le_bytes());
        }
        for w in words {
            b.extend_from_slice(&w.to_le_bytes());
        }
        b
    }

    #[test]
    fn the_node_data_round_trips_through_a_resource_list() {
        let c = Config::new(11, Lane::Reversed);
        assert_eq!(c.base, 0x0b00_0000);
        assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
    }

    #[test]
    fn the_full_form_has_the_interface_prefix() {
        let c = Config::new(15, Lane::Xor4);
        let mut full = std::vec![0u8; FULL_PREFIX];
        full.extend(list(&c.words()));
        assert_eq!(Config::parse(&full), Some(c));
    }

    #[test]
    fn an_octane_board_is_in_the_small_window_the_octane_gives_its_widget() {
        let c = Config::octane(11, Lane::Reversed);
        assert_eq!(c.base, 0x1b00_0000);
        assert!(c.is_octane() && !Config::new(11, Lane::Reversed).is_octane());
        assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
        // a window that follows neither machine's rule for the widget is refused
        let mut w = Config::octane(11, Lane::Through).words();
        w[2] = 0x1c00_0000;
        assert_eq!(Config::parse_list(&list(&w)), None);
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        let ok = Config::new(11, Lane::Through).words();
        for (i, v) in [(0, 2), (1, 16), (2, 0x0c00_0000), (3, 0x1000), (4, 3), (5, 0), (7, 8)] {
            let mut w = ok;
            w[i] = v;
            assert_eq!(Config::parse_list(&list(&w)), None, "word {i} = {v:#x}");
        }
        assert_eq!(Config::parse_list(&list(&ok[..7])), None, "short");
    }
}
