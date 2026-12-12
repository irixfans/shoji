//! The display node the firmware stage writes for a pipe it found, as the video port hands it to the miniport:
//! the widget, where its window is reached, the byte-lane rule and `SYS_END` setting the stage's probe picked and the mode
//! the pipe is driven in.
use crate::board::Kind;
use mmio::Lane;
pub use shadow_refresh::Shadow;

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-KONA";

/// Version of the device-specific block the stage writes. Version 1 stops after the bits a pixel; version 2 adds the board
/// kind (`board::Kind::code`), and the parser still reads version 1 as an unspecified kind.
pub const VERSION: u32 = 2;
/// Version 3 is version 2 followed by the shadow frame the stage reserved: its address and its size.
pub const VERSION_SHADOW: u32 = 3;
/// Words in a version 3 block.
const WORDS_SHADOW: usize = 12;
/// Words in a version 1 block: version, widget, window address, window size, lane rule, `SYS_END`, width, height, bits a pixel.
const WORDS_V1: usize = 9;
/// Words in a version 2 block: the version 1 words, then the board kind.
const WORDS: usize = 10;
/// The XG widget decodes a 16 MiB window (observed, kona `devices/xg`).
pub const WINDOW_BYTES: u32 = 16 << 20;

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
    /// The window's address in the node's I/O space, where the HAL's `Io` reaches it: the widget's number shifted left 24.
    pub base: u32,
    pub size: u32,
    pub lane: Lane,
    /// The widget control register's byte-order bit the probe answered under.
    pub sys_end: bool,
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
    /// The product the stage's attach reads named; `Unspecified` from a version 1 block or a stage that did not probe.
    pub kind: Kind,
    /// The frame text-mode Setup draws into, which the stage kept out of NT's memory (version 3); none from an older block.
    pub shadow: Shadow,
}

impl Config {
    /// The board at `widget` in the one mode this driver drives, 1280 x 1024 at 32 bits, of unspecified kind.
    pub const fn new(widget: u8, lane: Lane, sys_end: bool) -> Config {
        Config { widget: widget as u32, base: (widget as u32) << 24, size: WINDOW_BYTES, lane, sys_end, width: 1280, height: 1024, bits_per_pixel: 32, kind: Kind::Unspecified, shadow: Shadow::NONE }
    }

    pub const fn with_kind(self, kind: Kind) -> Config {
        Config { kind, ..self }
    }

    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.widget, self.base, self.size, lane_code(self.lane), self.sys_end as u32, self.width, self.height, self.bits_per_pixel, self.kind.code()]
    }

    pub const fn with_shadow(self, shadow: Shadow) -> Config {
        Config { shadow, ..self }
    }

    /// The version 3 block: version 2's words, then the shadow frame.
    pub const fn words_shadow(&self) -> [u32; WORDS_SHADOW] {
        let w = self.words();
        let s = self.shadow.words();
        [VERSION_SHADOW, w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], w[9], s[0], s[1]]
    }

    /// The first version 1, 2 or 3 device-specific block of a bare NT resource list (as the loader block holds it) that describes a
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
                let version = if data.len() >= 4 { word(data, 0) } else { 0 };
                let words = match version {
                    1 => WORDS_V1,
                    2 => WORDS,
                    VERSION_SHADOW => WORDS_SHADOW,
                    _ => 0,
                };
                if words != 0 && data.len() >= words * 4 {
                    let c = Config {
                        widget: word(data, 1),
                        base: word(data, 2),
                        size: word(data, 3),
                        lane: lane_from_code(word(data, 4))?,
                        sys_end: word(data, 5) != 0,
                        width: word(data, 6),
                        height: word(data, 7),
                        bits_per_pixel: word(data, 8),
                        kind: if version >= 2 { Kind::from_code(word(data, 9))? } else { Kind::Unspecified },
                        shadow: if version == VERSION_SHADOW { Shadow { base: word(data, 10), size: word(data, 11) } } else { Shadow::NONE },
                    };
                    return (c.widget < 16 && c.base == c.widget << 24 && c.size >= WINDOW_BYTES && c.bits_per_pixel == 32 && c.width != 0 && c.height != 0)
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
        let c = Config::new(11, Lane::Reversed, true);
        assert_eq!(c.base, 0x0b00_0000);
        assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
    }

    #[test]
    fn the_full_form_has_the_interface_prefix() {
        let c = Config::new(15, Lane::Xor4, false);
        let mut full = std::vec![0u8; FULL_PREFIX];
        full.extend(list(&c.words()));
        assert_eq!(Config::parse(&full), Some(c));
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        let ok = Config::new(11, Lane::Through, true).words();
        for (i, v) in [(0, 4), (0, 0), (1, 16), (2, 0x0c00_0000), (3, 0x1000), (4, 3), (6, 0), (8, 8), (9, 1), (9, 4), (9, 7)] {
            let mut w = ok;
            w[i] = v;
            assert_eq!(Config::parse_list(&list(&w)), None, "word {i} = {v:#x}");
        }
        assert_eq!(Config::parse_list(&list(&ok[..8])), None, "short");
        assert_eq!(Config::parse_list(&list(&ok[..9])), None, "version 2 without its kind");
    }

    #[test]
    fn the_board_kind_round_trips_in_version_2() {
        for k in [Kind::Unspecified, Kind::Ir3, Kind::Ir4] {
            let c = Config::new(12, Lane::Through, false).with_kind(k);
            assert_eq!(c.words()[0], 2);
            assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
        }
        assert_eq!(Config::new(12, Lane::Through, true).kind, Kind::Unspecified);
    }

    #[test]
    fn a_version_3_block_carries_the_shadow_and_older_ones_have_none() {
        let shadow = Shadow { base: 0x0fa0_0000, size: 5 << 20 };
        let c = Config::new(12, Lane::Reversed, true).with_kind(Kind::Ir4).with_shadow(shadow);
        let w = c.words_shadow();
        assert_eq!((w[0], w[10], w[11]), (VERSION_SHADOW, shadow.base, shadow.size));
        assert_eq!(Config::parse_list(&list(&w[..11])), None, "version 3 without its size");
        assert_eq!(Config::parse_list(&list(&c.words())).map(|c| c.shadow), Some(Shadow::NONE));
        assert_eq!(Config::parse_list(&list(&w)), Some(c));
        // the kind and the window rules hold in version 3 too
        let mut bad = w;
        bad[9] = 7;
        assert_eq!(Config::parse_list(&list(&bad)), None);
    }

    #[test]
    fn a_version_1_block_still_parses_with_no_kind() {
        let c = Config::new(11, Lane::Xor4, true);
        let mut v1 = c.words()[..WORDS_V1].to_vec();
        v1[0] = 1;
        assert_eq!(Config::parse_list(&list(&v1)), Some(c));
        // a longer version 1 block does not make its tenth word a kind
        v1.push(Kind::Ir4.code());
        assert_eq!(Config::parse_list(&list(&v1)).map(|c| c.kind), Some(Kind::Unspecified));
        v1.truncate(8);
        assert_eq!(Config::parse_list(&list(&v1)), None);
    }
}
