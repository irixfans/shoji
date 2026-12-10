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
/// The widgets a board is found at, from the published `hinv` captures (odsy `devices/board/widget-placement.md`): the Octane's
/// small window takes 11 (9 on two captures), an IP35 node's crossbar port number is the widget number, 13 on a Fuel and 12 on a
/// Tezro, Onyx 350 or Origin 350. Any other widget is refused; unknown: the pipe widget of an Onyx 3000's N-brick.
const OCTANE_WIDGETS: [u32; 2] = [9, 11];
const NODE_WIDGETS: [u32; 2] = [12, 13];

/// The hosts that carry a VPro board and where it sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Octane2,
    Fuel,
    Tezro,
    Onyx350,
    Origin350,
}

impl Host {
    /// The crossbar widget number the board has in this host.
    pub const fn widget(self) -> u8 {
        match self {
            Host::Octane2 => 11,
            Host::Fuel => 13,
            Host::Tezro | Host::Onyx350 | Host::Origin350 => 12,
        }
    }
}

/// What the loader's tree said about the board, as the miniport reads it.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// No display node: a board is looked for where the Octane2's is.
    Nothing,
    /// A node is there but is not a placement this driver knows, so no board is looked for anywhere.
    Rejected,
    Node(Config),
}

/// The physical address of the Octane2's widget 11, where the miniport looks when the loader's tree has no node.
pub const OCTANE2_WINDOW: u32 = SMALL_WINDOWS + (11 << 24);

impl Found {
    /// Where to look for the board; `None` when a node named somewhere this driver does not know.
    pub const fn base(&self) -> Option<u32> {
        match self {
            Found::Nothing => Some(OCTANE2_WINDOW),
            Found::Rejected => None,
            Found::Node(c) => Some(c.base),
        }
    }
}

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

    /// The board of `host`: the Octane2's in the Octane's small window, the others by their node's crossbar port.
    pub const fn for_host(host: Host, lane: Lane) -> Config {
        match host {
            Host::Octane2 => Config::new(host.widget(), lane),
            _ => Config::on_node(host.widget(), lane),
        }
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
                    let placed = (OCTANE_WIDGETS.contains(&c.widget) && c.base == SMALL_WINDOWS + (c.widget << 24))
                        || (NODE_WIDGETS.contains(&c.widget) && c.base == c.widget << 24);
                    return (placed && c.width != 0 && c.height != 0).then_some(c);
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
    fn each_host_has_the_widget_its_captures_print() {
        let at = |h| Config::for_host(h, Lane::Through);
        assert_eq!(at(Host::Octane2).base, 0x1b00_0000);
        assert_eq!(at(Host::Fuel).base, 0x0d00_0000);
        for h in [Host::Tezro, Host::Onyx350, Host::Origin350] {
            assert_eq!((at(h).widget, at(h).base), (12, 0x0c00_0000));
        }
        for h in [Host::Octane2, Host::Fuel, Host::Tezro, Host::Onyx350, Host::Origin350] {
            let c = at(h);
            assert_eq!(Config::parse_list(&list(&c.words())), Some(c), "{h:?}");
        }
    }

    #[test]
    fn a_widget_no_capture_places_a_board_at_is_refused() {
        // 9 and 11 take the Octane's window only, 12 and 13 the node's only, and nothing else is a placement
        for (widget, base) in [(0u32, 0x1000_0000u32), (10, 0x1a00_0000), (14, 0x0e00_0000), (15, 0x0f00_0000), (11, 0x0b00_0000), (12, 0x1c00_0000), (13, 0x1d00_0000)] {
            let mut w = Config::new(11, Lane::Through).words();
            w[1] = widget;
            w[2] = base;
            assert_eq!(Config::parse_list(&list(&w)), None, "widget {widget} at {base:#x}");
        }
        let mut w = Config::new(9, Lane::Through).words();
        assert_eq!(Config::parse_list(&list(&w)).map(|c| c.base), Some(0x1900_0000));
        w[2] = 0x0900_0000;
        assert_eq!(Config::parse_list(&list(&w)).map(|c| c.base), None);
    }

    #[test]
    fn a_node_that_is_refused_does_not_send_the_miniport_to_the_octane2() {
        assert_eq!(Found::Nothing.base(), Some(0x1b00_0000));
        assert_eq!(Found::Rejected.base(), None);
        assert_eq!(Found::Node(Config::for_host(Host::Tezro, Lane::Reversed)).base(), Some(0x0c00_0000));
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
