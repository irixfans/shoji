//! The display node the firmware stage writes for an Express board it found, as the video port hands it to the
//! miniport: where the graphics window is and the screen the stage expects. The byte lane is not in it, since the
//! stage cannot know it (request GR2-9) and the miniport probes it.

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-GR2";
/// Version of the device-specific block this parser reads: version, window address, window size, width, height.
pub const VERSION: u32 = 1;
/// Version 2 is version 1 followed by where the stage left the user's files: an address and a length for each of
/// the console HQ2 image, the console GE7 image and the 60 Hz and 72 Hz timing files (0 for a file that is absent).
pub const VERSION_FILES: u32 = 2;
/// Version 3 is version 2 followed by the shadow frame the stage reserved: its address and its size.
pub const VERSION_SHADOW: u32 = 3;
const WORDS: usize = 5;
const WORDS_FILES: usize = WORDS + 2 * FILES;
const WORDS_SHADOW: usize = WORDS_FILES + 2;
const FILES: usize = 4;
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

/// The frame the stage kept out of NT's memory for a client that draws into memory (Setup's text mode): one byte a pixel,
/// both words 0 when the stage left none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shadow {
    pub base: u32,
    pub size: u32,
}

/// A file the stage read into firmware-permanent memory: its physical address and length, both 0 when it is absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct File {
    pub addr: u32,
    pub len: u32,
}

/// The user's files the text start needs, as the stage describes them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub console_hq2: File,
    pub console_ge7: File,
    pub timing_60hz: File,
    pub timing_72hz: File,
}

impl Files {
    const fn words(&self) -> [u32; 2 * FILES] {
        let f = [self.console_hq2, self.console_ge7, self.timing_60hz, self.timing_72hz];
        [f[0].addr, f[0].len, f[1].addr, f[1].len, f[2].addr, f[2].len, f[3].addr, f[3].len]
    }

    fn from_words(w: &[u32]) -> Files {
        let f = |i: usize| File { addr: w[2 * i], len: w[2 * i + 1] };
        Files { console_hq2: f(0), console_ge7: f(1), timing_60hz: f(2), timing_72hz: f(3) }
    }
}

/// The words of one device-specific block when it carries `version` and is long enough for it.
fn block_words(data: &[u8], version: u32) -> Option<[u32; WORDS_SHADOW]> {
    let n = match version {
        VERSION => WORDS,
        VERSION_FILES => WORDS_FILES,
        VERSION_SHADOW => WORDS_SHADOW,
        _ => return None,
    };
    if data.len() < n * 4 {
        return None;
    }
    let mut w = [0u32; WORDS_SHADOW];
    for (i, c) in data[..n * 4].chunks_exact(4).enumerate() {
        w[i] = u32::from_le_bytes(c.try_into().unwrap());
    }
    (w[0] == version).then_some(w)
}

impl Config {
    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.base, self.size, self.width, self.height]
    }

    /// The version 2 block: the screen and where the files are.
    pub const fn words_with_files(&self, files: &Files) -> [u32; WORDS_FILES] {
        let f = files.words();
        [VERSION_FILES, self.base, self.size, self.width, self.height, f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7]]
    }

    /// The version 3 block: the screen, where the files are and the shadow frame.
    pub const fn words_with_shadow(&self, files: &Files, shadow: &Shadow) -> [u32; WORDS_SHADOW] {
        let w = self.words_with_files(files);
        [VERSION_SHADOW, w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], w[9], w[10], w[11], w[12], shadow.base, shadow.size]
    }

    /// The first device-specific block of a bare NT resource list that carries a known version (any, or with `files` only
    /// version 2 or 3) whose window is a known board's and big enough. A block that does not fit is skipped like another version.
    fn find(list: &[u8], files: bool) -> Option<(Config, Files, Shadow)> {
        let count = u32::from_le_bytes(list.get(4..8)?.try_into().ok()?) as usize;
        let mut at = HEADER;
        for _ in 0..count {
            let d = list.get(at..at + DESC)?;
            let mut extra = 0usize;
            if d[0] == TYPE_DEVICE_SPECIFIC {
                extra = u32::from_le_bytes(d[4..8].try_into().ok()?) as usize;
                let data = list.get(at + DESC..at + DESC + extra)?;
                let version = data.get(..4).map_or(0, |v| u32::from_le_bytes(v.try_into().unwrap()));
                if let Some(w) = block_words(data, version).filter(|_| version >= VERSION_FILES || !files) {
                    let c = Config { base: w[1], size: w[2], width: w[3], height: w[4] };
                    if BOARDS.contains(&c.base) && c.size >= WINDOW_BYTES {
                        let files = if version >= VERSION_FILES { Files::from_words(&w[WORDS..]) } else { Files::default() };
                        let shadow = if version == VERSION_SHADOW { Shadow { base: w[WORDS_FILES], size: w[WORDS_FILES + 1] } } else { Shadow::default() };
                        return Some((c, files, shadow));
                    }
                }
            }
            at += DESC + extra;
        }
        None
    }

    /// The window and screen of the first block of either version.
    pub fn parse_list(list: &[u8]) -> Option<Config> {
        Self::find(list, false).map(|(c, ..)| c)
    }

    /// The same from the full resource descriptor the video port returns.
    pub fn parse(full: &[u8]) -> Option<Config> {
        Self::parse_list(full.get(FULL_PREFIX..)?)
    }

    /// The window, screen and files of the first version 2 or 3 block; a version 1 block carries no files and is skipped.
    pub fn parse_files_list(list: &[u8]) -> Option<(Config, Files)> {
        Self::find(list, true).map(|(c, f, _)| (c, f))
    }

    /// The window and screen from the full resource descriptor, with the shadow frame: empty in a block of an older version.
    pub fn parse_shadow(full: &[u8]) -> Option<(Config, Shadow)> {
        Self::find(full.get(FULL_PREFIX..)?, false).map(|(c, _, s)| (c, s))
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

    const FILES: Files = Files {
        console_hq2: File { addr: 0x65000, len: 3762 },
        console_ge7: File { addr: 0x66000, len: 10286 },
        timing_60hz: File { addr: 0x69000, len: 2176 },
        timing_72hz: File { addr: 0x6a000, len: 2176 },
    };

    #[test]
    fn a_version_2_block_carries_the_files_and_still_parses_as_the_screen() {
        let l = list(&OURS.words_with_files(&FILES), 1);
        assert_eq!(Config::parse_files_list(&l), Some((OURS, FILES)));
        assert_eq!(Config::parse_list(&l), Some(OURS));
        assert_eq!(OURS.words_with_files(&FILES)[1..5], OURS.words()[1..5]);
    }

    #[test]
    fn a_version_1_block_has_no_files_and_a_short_version_2_block_is_skipped() {
        let v1 = list(&OURS.words(), 0);
        assert_eq!(Config::parse_files_list(&v1), None);
        let short = list(&OURS.words_with_files(&FILES)[..12], 0);
        assert_eq!(Config::parse_list(&short), None);
        // a version 1 block ahead of a version 2 block does not hide it from the files' parser
        let mut both = list(&OURS.words(), 0);
        let v2 = list(&OURS.words_with_files(&FILES), 0);
        both[4..8].copy_from_slice(&2u32.to_le_bytes());
        both.extend_from_slice(&v2[HEADER..]);
        assert_eq!(Config::parse_files_list(&both), Some((OURS, FILES)));
    }

    #[test]
    fn a_version_3_block_carries_the_shadow_and_parses_as_version_2_for_the_rest() {
        let shadow = Shadow { base: 0x07e0_0000, size: 0x14_0000 };
        let full = |words: &[u32]| {
            let mut v = std::vec![0u8; FULL_PREFIX];
            v.extend(list(words, 0));
            v
        };
        let v3 = OURS.words_with_shadow(&FILES, &shadow);
        assert_eq!(Config::parse_shadow(&full(&v3)), Some((OURS, shadow)));
        assert_eq!(Config::parse_files_list(&list(&v3, 0)), Some((OURS, FILES)));
        assert_eq!(Config::parse_list(&list(&v3, 0)), Some(OURS));
        assert_eq!(v3[1..13], OURS.words_with_files(&FILES)[1..]);
        // older blocks carry none, and a version 3 block cut short is skipped
        assert_eq!(Config::parse_shadow(&full(&OURS.words_with_files(&FILES))), Some((OURS, Shadow::default())));
        assert_eq!(Config::parse_shadow(&full(&OURS.words())), Some((OURS, Shadow::default())));
        assert_eq!(Config::parse_shadow(&full(&v3[..14])), None);
    }

    #[test]
    fn an_absent_file_reads_as_zero_address_and_length() {
        let mut f = FILES;
        f.timing_72hz = File::default();
        let (_, got) = Config::parse_files_list(&list(&OURS.words_with_files(&f), 0)).unwrap();
        assert_eq!(got.timing_72hz, File { addr: 0, len: 0 });
        assert_eq!(got.timing_60hz, FILES.timing_60hz);
    }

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
