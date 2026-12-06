//! The display node the firmware stage writes for a board it started, as the HAL reads it to draw its console: the
//! widget, where its window is reached, the byte-lane rule the stage's probe picked and the scan-out size.
use mmio::Lane;

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-ODSY";

/// Version of the device-specific block this parser reads.
pub const VERSION: u32 = 1;
/// Words in a version 1 block: version, widget, window address, lane rule, width, height.
const WORDS: usize = 6;
/// Physical address of widget 0's small window on the Octane: widget `n` is at this plus `n << 24`.
const SMALL_WINDOWS: u32 = 0x1000_0000;
/// Interface type and bus number precede the resource list in what `VideoPortGetDeviceData` returns.
pub const FULL_PREFIX: usize = 8;

const HEADER: usize = 8;
const DESC: usize = 16;
const TYPE_DEVICE_SPECIFIC: u8 = 5;

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub widget: u32,
    /// The window's physical address, where the HAL's `Io` reaches it.
    pub base: u32,
    pub lane: Lane,
    pub width: u32,
    pub height: u32,
}

impl Config {
    /// The board at `widget`, scanning out the 1280 x 1024 the stage's start-up sets.
    pub const fn new(widget: u8, lane: Lane) -> Config {
        Config { widget: widget as u32, base: SMALL_WINDOWS + ((widget as u32) << 24), lane, width: 1280, height: 1024 }
    }

    /// The board at `widget` of an IP35 node, whose small windows start at address 0 (nasid 0): widget `n` is at `n << 24`.
    pub const fn on_node(widget: u8, lane: Lane) -> Config {
        Config { base: (widget as u32) << 24, ..Config::new(widget, lane) }
    }

    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.widget, self.base, crate::gdi::lane_code(self.lane), self.width, self.height]
    }

    /// The same from what the video port returns: the interface type and bus number, then the list.
    pub fn parse(full: &[u8]) -> Option<Config> {
        Config::parse_list(full.get(FULL_PREFIX..)?)
    }

    /// The first version 1 device-specific block of a bare NT resource list (as the loader block holds it).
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
                        lane: crate::gdi::lane_from_code(word(data, 3))?,
                        width: word(data, 4),
                        height: word(data, 5),
                    };
                    return (c.widget < 16 && (c.base == SMALL_WINDOWS + (c.widget << 24) || c.base == c.widget << 24) && c.width != 0 && c.height != 0).then_some(c);
                }
            }
            at += DESC + extra;
        }
        None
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
        assert_eq!(c.base, 0x1b00_0000);
        assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
    }

    #[test]
    fn a_node_board_sits_in_the_window_of_its_widget_number_alone() {
        let c = Config::on_node(13, Lane::Through);
        assert_eq!(c.base, 0x0d00_0000);
        let mut w = c.words();
        assert_eq!(Config::parse_list(&list(&w)), Some(c));
        // a window that is neither form of widget 13's is refused
        w[2] = 0x0c00_0000;
        assert_eq!(Config::parse_list(&list(&w)), None);
    }

    #[test]
    fn the_full_form_has_the_interface_prefix() {
        let c = Config::on_node(13, Lane::Reversed);
        let mut full = std::vec![0u8; FULL_PREFIX];
        full.extend(list(&c.words()));
        assert_eq!(Config::parse(&full), Some(c));
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        let ok = Config::new(11, Lane::Through).words();
        for (i, v) in [(0, 2), (1, 16), (2, 0x0b00_0100), (3, 3), (4, 0), (5, 0)] {
            let mut w = ok;
            w[i] = v;
            assert_eq!(Config::parse_list(&list(&w)), None, "word {i} = {v:#x}");
        }
        assert_eq!(Config::parse_list(&list(&ok[..5])), None, "short");
    }
}
