//! The display node the firmware stage writes for an Express board it found, as the video port hands it to the
//! miniport: where the graphics window is and the screen the stage expects. The byte lane is not in it, since the
//! stage cannot know it (request GR2-9) and the miniport probes it.

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-GR2";
/// Version of the device-specific block this parser reads: version, window address, window size, width, height.
pub const VERSION: u32 = 1;
const WORDS: usize = 5;
/// Physical addresses of the graphics slot and of GIO slot 0, the two boards the IP22 kernel's table probes.
const BOARDS: [u32; 2] = [0x1f00_0000, 0x1f40_0000];
/// What the miniport maps: everything the start and the heads touch lies below `0x6d000`.
pub const WINDOW_BYTES: u32 = 0x8_0000;

/// The layout of an NT `CM_PARTIAL_RESOURCE_LIST` and its descriptors; the miniport asserts these against the DDK's.
pub const HEADER: usize = 8;
pub const DESC: usize = 16;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;
/// Interface type and bus number precede the resource list in what `VideoPortGetDeviceData` returns.
pub const FULL_PREFIX: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The window's physical address: one of the two boards of the kernel's table.
    pub base: u32,
    pub size: u32,
    pub width: u32,
    pub height: u32,
}

impl Config {
    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.base, self.size, self.width, self.height]
    }

    /// The first version 1 device-specific block of a bare NT resource list whose window is a known board's and big
    /// enough. A block that does not fit is skipped like another version.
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
                    let c = Config { base: word(data, 1), size: word(data, 2), width: word(data, 3), height: word(data, 4) };
                    if BOARDS.contains(&c.base) && c.size >= WINDOW_BYTES {
                        return Some(c);
                    }
                }
            }
            at += DESC + extra;
        }
        None
    }

    /// The same from the full resource descriptor the video port returns.
    pub fn parse(full: &[u8]) -> Option<Config> {
        Self::parse_list(full.get(FULL_PREFIX..)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// A resource list with `pre` other descriptors (a 2-word device-specific one) ahead of ours.
    fn list(words: &[u32], pre: usize) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&[0, 0, 0, 0]);
        v.extend_from_slice(&((pre + 1) as u32).to_le_bytes());
        for i in 0..=pre {
            let w: Vec<u32> = if i == pre { words.to_vec() } else { std::vec![9, 9] };
            let mut d = std::vec![0u8; DESC];
            d[0] = TYPE_DEVICE_SPECIFIC;
            d[4..8].copy_from_slice(&((w.len() * 4) as u32).to_le_bytes());
            v.extend_from_slice(&d);
            w.iter().for_each(|x| v.extend_from_slice(&x.to_le_bytes()));
        }
        v
    }

    const OURS: Config = Config { base: 0x1f00_0000, size: WINDOW_BYTES, width: 1280, height: 1024 };

    #[test]
    fn a_block_of_our_words_parses_after_another_device_specific_block() {
        assert_eq!(Config::parse_list(&list(&OURS.words(), 1)), Some(OURS));
        let mut full = std::vec![0u8; FULL_PREFIX];
        full.extend(list(&OURS.words(), 0));
        assert_eq!(Config::parse(&full), Some(OURS));
    }

    #[test]
    fn an_unknown_window_a_small_one_another_version_or_a_short_block_is_skipped() {
        let mut w = OURS.words();
        w[1] = 0x1f20_0000;
        assert_eq!(Config::parse_list(&list(&w, 0)), None);
        let mut w = OURS.words();
        w[2] = WINDOW_BYTES - 4;
        assert_eq!(Config::parse_list(&list(&w, 0)), None);
        let mut w = OURS.words();
        w[0] = 2;
        assert_eq!(Config::parse_list(&list(&w, 0)), None);
        assert_eq!(Config::parse_list(&list(&OURS.words()[..4], 0)), None);
        let second = Config { base: 0x1f40_0000, ..OURS };
        assert_eq!(Config::parse_list(&list(&second.words(), 0)), Some(second));
    }
}
