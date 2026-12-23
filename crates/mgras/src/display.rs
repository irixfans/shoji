//! The display node the firmware stage writes for a board it found, as the video port hands it to the miniport:
//! the widget, where its window is reached, the byte-lane rule the stage's probe picked and the mode the board
//! is driven in. A version 2 block adds the host the board sits in (XIO widget or Indigo2 GIO slot), which picks its register layout.
//! Later versions append the shadow frame, then a GIO board's video timing.
use mmio::Lane;
pub use shadow_refresh::Shadow;

use crate::gio::TIMING_BYTES;
use crate::layout::Host;

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-MGRAS";

/// Version of the device-specific block with no host word, which always describes an XIO board.
pub const VERSION: u32 = 1;
/// The version that adds the host code as its last word.
pub const VERSION_HOST: u32 = 2;
/// Words in a version 1 block: version, widget, window address, window size, lane rule, width, height, bits a pixel.
const WORDS: usize = 8;
/// A version 2 block has the host code after those.
const WORDS_HOST: usize = 9;
/// Version 3 is version 2 followed by the shadow frame the stage reserved: its address and its size.
pub const VERSION_SHADOW: u32 = 3;
const WORDS_SHADOW: usize = WORDS_HOST + 2;
/// Version 4 is version 3 followed by the GIO board's video timing tables, for the HAL's text head to start the board with.
pub const VERSION_TIMING: u32 = 4;
pub const WORDS_TIMING: usize = WORDS_SHADOW + TIMING_BYTES / 4;
/// Physical address of an Indigo2's GIO graphics slot (board 0) and of its second slot (board 1) (established, IP22 and IP28 board tables).
const GIO_BOARDS: [u32; 2] = [0x1f00_0000, 0x1f40_0000];
/// What the kernel maps of a GIO board's window; whether it decodes more is unknown (gr4 `indigo2-second-board.md`).
pub const GIO_WINDOW_BYTES: u32 = 1 << 20;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub host: Host,
    /// The XIO widget number, or on a GIO board the board number: 0 for the graphics slot, 1 for the second slot.
    pub widget: u32,
    /// The window's address where the HAL's `Io` reaches it: in the Origin's I/O space the widget's number shifted left 24, on the
    /// Octane its small window's physical address ([`Config::octane`]).
    pub base: u32,
    pub size: u32,
    pub lane: Lane,
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
    /// The frame text-mode Setup draws into, which the stage kept out of NT's memory (version 3); none from an older block.
    pub shadow: Shadow,
}

impl Config {
    /// The board at `widget` in the one mode this driver drives, 1280 x 1024 at 32 bits.
    pub const fn new(widget: u8, lane: Lane) -> Config {
        Config { host: Host::Xio, widget: widget as u32, base: (widget as u32) << 24, size: WINDOW_BYTES, lane, width: 1280, height: 1024, bits_per_pixel: 32, shadow: Shadow::NONE }
    }

    /// The board at `widget` of the Octane's Crossbow, whose small window for the widget is a physical address.
    pub const fn octane(widget: u8, lane: Lane) -> Config {
        Config { base: OCTANE_SMALL_WINDOWS + ((widget as u32) << 24), ..Config::new(widget, lane) }
    }

    /// The Indigo2's board number `board` (0 or 1, any other is clamped to 1), at its GIO slot's physical address.
    pub const fn indigo2(board: u8, lane: Lane) -> Config {
        let board = if board == 0 { 0 } else { 1 };
        Config { host: Host::Gio, widget: board as u32, base: GIO_BOARDS[board as usize], size: GIO_WINDOW_BYTES, ..Config::new(0, lane) }
    }

    /// Where the Crossbow is for [`crate::take_back`]: widget 0's window, which the board's address less its widget's offset gives.
    pub const fn takeback(&self) -> crate::TakeBack {
        crate::TakeBack { xbow: (self.base - (self.widget << 24)) as u64, widget: self.widget as u8 }
    }

    /// Whether the window is the Octane's, which the OS maps (the Origin's is reached through the KX window).
    pub const fn is_octane(&self) -> bool {
        matches!(self.host, Host::Xio) && self.base >= OCTANE_SMALL_WINDOWS
    }

    /// Whether the OS maps the window for the driver (the Octane's and the Indigo2's), rather than the KX window reaching it.
    pub const fn is_mapped(&self) -> bool {
        self.is_octane() || matches!(self.host, Host::Gio)
    }

    /// The version 1 block, which has no host word and so describes an XIO board only; [`Config::words_host`] describes any.
    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.widget, self.base, self.size, lane_code(self.lane), self.width, self.height, self.bits_per_pixel]
    }

    pub const fn words_host(&self) -> [u32; WORDS_HOST] {
        let w = self.words();
        [VERSION_HOST, w[1], w[2], w[3], w[4], w[5], w[6], w[7], self.host.code()]
    }

    /// The version 3 block: version 2's words, then the shadow frame; the same board with another frame is [`Config::with_shadow`].
    pub const fn words_shadow(&self) -> [u32; WORDS_SHADOW] {
        let w = self.words_host();
        let s = self.shadow.words();
        [VERSION_SHADOW, w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], s[0], s[1]]
    }

    pub fn words_timing(&self, timing: &[u8; TIMING_BYTES]) -> [u32; WORDS_TIMING] {
        let mut out = [0; WORDS_TIMING];
        out[..WORDS_SHADOW].copy_from_slice(&self.words_shadow());
        out[0] = VERSION_TIMING;
        for (w, b) in out[WORDS_SHADOW..].iter_mut().zip(timing.chunks_exact(4)) {
            *w = u32::from_le_bytes(b.try_into().unwrap());
        }
        out
    }

    /// The timing tables of the first version 4 block in a resource list.
    pub fn timing_in_list(list: &[u8]) -> Option<&[u8]> {
        let data = device_blocks(list).find(|d| d.len() >= WORDS_TIMING * 4 && d[..4] == VERSION_TIMING.to_le_bytes())?;
        Some(&data[WORDS_SHADOW * 4..WORDS_TIMING * 4])
    }

    pub const fn with_shadow(self, shadow: Shadow) -> Config {
        Config { shadow, ..self }
    }

    /// Whether the address, window size and widget agree with each other for the host.
    const fn window_ok(&self) -> bool {
        match self.host {
            Host::Xio => self.widget < 16 && (self.base == self.widget << 24 || self.base == OCTANE_SMALL_WINDOWS + (self.widget << 24)) && self.size >= WINDOW_BYTES,
            Host::Gio => self.widget < 2 && self.base == GIO_BOARDS[self.widget as usize] && self.size >= GIO_WINDOW_BYTES,
        }
    }

    /// The first version 1 device-specific block of a bare NT resource list (as the loader block holds it) that describes a
    /// 32-bit mode over a window the board decodes.
    pub fn parse_list(list: &[u8]) -> Option<Config> {
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        for data in device_blocks(list) {
            let version = if data.len() >= 4 { word(data, 0) } else { 0 };
            let host = match version {
                VERSION if data.len() >= WORDS * 4 => Some(Host::Xio),
                VERSION_HOST if data.len() >= WORDS_HOST * 4 => Host::from_code(word(data, 8)),
                VERSION_SHADOW if data.len() >= WORDS_SHADOW * 4 => Host::from_code(word(data, 8)),
                VERSION_TIMING if data.len() >= WORDS_TIMING * 4 => Host::from_code(word(data, 8)),
                _ => None,
            };
            // an unreadable block, or a host this driver does not know, is skipped like another version
            if let Some(host) = host {
                let c = Config {
                    host,
                    widget: word(data, 1),
                    base: word(data, 2),
                    size: word(data, 3),
                    lane: lane_from_code(word(data, 4))?,
                    width: word(data, 5),
                    height: word(data, 6),
                    bits_per_pixel: word(data, 7),
                    shadow: if version >= VERSION_SHADOW { Shadow { base: word(data, 9), size: word(data, 10) } } else { Shadow::NONE },
                };
                return (c.window_ok() && c.bits_per_pixel == 32 && c.width != 0 && c.height != 0).then_some(c);
            }
        }
        None
    }

    /// The same from what the video port returns: the interface type and bus number, then the list.
    pub fn parse(full: &[u8]) -> Option<Config> {
        Config::parse_list(full.get(FULL_PREFIX..)?)
    }
}

/// The device-specific blocks of a bare NT resource list, up to the first descriptor that runs past it.
fn device_blocks(list: &[u8]) -> impl Iterator<Item = &[u8]> {
    let count = list.get(4..8).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    let mut at = HEADER;
    (0..count)
        .map_while(move |_| {
            let d = list.get(at..at + DESC)?;
            let extra = if d[0] == TYPE_DEVICE_SPECIFIC { u32::from_le_bytes(d[4..8].try_into().ok()?) as usize } else { 0 };
            let data = list.get(at + DESC..at + DESC + extra)?;
            at += DESC + extra;
            Some((d[0], data))
        })
        .filter_map(|(kind, data)| (kind == TYPE_DEVICE_SPECIFIC).then_some(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn the_crossbow_is_widget_0s_window_on_both_hosts() {
        assert_eq!(Config::octane(11, Lane::Through).takeback(), crate::TakeBack { xbow: 0x1000_0000, widget: 11 });
        assert_eq!(Config::new(11, Lane::Through).takeback(), crate::TakeBack { xbow: 0, widget: 11 });
    }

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
    fn an_indigo2_board_round_trips_through_a_version_2_block_and_a_version_1_block_cannot_describe_it() {
        for board in [0, 1] {
            let c = Config::indigo2(board, Lane::Through);
            assert_eq!((c.host, c.widget, c.base), (Host::Gio, board as u32, [0x1f00_0000, 0x1f40_0000][board as usize]));
            assert!(c.is_mapped() && !c.is_octane());
            assert_eq!(Config::parse_list(&list(&c.words_host())), Some(c));
            // no host word: read as an XIO board, whose widget and window rules the GIO address breaks
            assert_eq!(Config::parse_list(&list(&c.words())), None);
        }
    }

    #[test]
    fn an_xio_board_reads_the_same_from_either_version() {
        for c in [Config::new(11, Lane::Xor4), Config::octane(11, Lane::Through)] {
            assert_eq!(Config::parse_list(&list(&c.words_host())), Some(c));
            assert_eq!(Config::parse_list(&list(&c.words())), Some(c));
        }
        assert!(!Config::new(11, Lane::Through).is_mapped() && Config::octane(11, Lane::Through).is_mapped());
    }

    #[test]
    fn a_version_2_block_with_an_unknown_host_or_a_short_one_or_the_wrong_window_is_refused() {
        let ok = Config::indigo2(0, Lane::Through).words_host();
        for (i, v) in [(8, 2), (1, 2), (2, 0x1f40_0000), (2, 0x1f00_0000 + (1 << 24)), (3, 0x1000)] {
            let mut w = ok;
            w[i] = v;
            assert_eq!(Config::parse_list(&list(&w)), None, "word {i} = {v:#x}");
        }
        assert_eq!(Config::parse_list(&list(&ok[..8])), None, "short");
    }

    #[test]
    fn a_gio_window_needs_only_what_the_kernel_maps() {
        let mut w = Config::indigo2(0, Lane::Through).words_host();
        w[3] = GIO_WINDOW_BYTES;
        assert!(Config::parse_list(&list(&w)).is_some());
        w[3] = GIO_WINDOW_BYTES - 1;
        assert_eq!(Config::parse_list(&list(&w)), None);
    }

    #[test]
    fn a_version_3_block_carries_the_shadow_and_reads_as_version_2_for_the_rest() {
        let shadow = Shadow { base: 0x0fa0_0000, size: 5 << 20 };
        for c in [Config::new(11, Lane::Xor4), Config::octane(11, Lane::Through), Config::indigo2(1, Lane::Reversed)] {
            let c = c.with_shadow(shadow);
            let w = c.words_shadow();
            assert_eq!((w[0], w[9], w[10]), (VERSION_SHADOW, shadow.base, shadow.size));
            assert_eq!(Config::parse_list(&list(&w)), Some(c));
            // the same block read as version 2 loses only the frame
            assert_eq!(Config::parse_list(&list(&c.words_host())), Some(Config { shadow: Shadow::NONE, ..c }));
        }
    }

    #[test]
    fn an_indigo2_node_with_the_frame_the_stage_places_below_its_ram_is_read_back_and_holds_the_mode() {
        let geo = shadow_refresh::Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 };
        for ram in [128u32 << 20, 256 << 20] {
            let (shadow, _) = Shadow::below(ram, geo).unwrap();
            let c = Config::indigo2(0, Lane::Through).with_shadow(shadow);
            let read = Config::parse_list(&list(&c.words_shadow())).unwrap();
            assert_eq!(read, c);
            assert!(read.shadow.holds(geo) && read.shadow.base + read.shadow.size <= ram);
        }
    }

    #[test]
    fn a_version_4_block_carries_the_timing_tables_byte_for_byte() {
        let c = Config::indigo2(0, Lane::Through).with_shadow(Shadow { base: 0x0fa0_0000, size: 5 << 20 });
        let timing: [u8; TIMING_BYTES] = core::array::from_fn(|i| (i % 251) as u8);
        let l = list(&c.words_timing(&timing));
        assert_eq!(Config::parse_list(&l), Some(c));
        assert_eq!(Config::timing_in_list(&l), Some(&timing[..]));
        assert_eq!(Config::timing_in_list(&list(&c.words_shadow())), None);
    }

    #[test]
    fn a_version_3_block_without_its_shadow_words_is_refused() {
        let w = Config::new(11, Lane::Through).with_shadow(Shadow { base: 0x0fa0_0000, size: 5 << 20 }).words_shadow();
        assert_eq!(Config::parse_list(&list(&w[..10])), None);
        // an older block describes no frame, which the miniport answers by refusing the frame buffer request
        assert_eq!(Config::parse_list(&list(&Config::new(11, Lane::Through).words())).map(|c| c.shadow), Some(Shadow::NONE));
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
