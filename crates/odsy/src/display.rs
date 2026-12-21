//! The display node the firmware stage writes for a board it started, as the HAL reads it to draw its console: the
//! widget, where its window is reached, the byte-lane rule the stage's probe picked and the scan-out size.
use mmio::Lane;
pub use shadow_refresh::Shadow;

/// The display node's identifier.
pub const IDENTIFIER: &str = "SGI-ODSY";

/// Version of the device-specific block this parser reads.
pub const VERSION: u32 = 1;
/// Version 2 adds the host's interrupt allocation after the version 1 words.
pub const VERSION_2: u32 = 2;
/// Version 3 is version 2 followed by the shadow frame the stage reserved (its address and size); the route words are there and
/// read as no allocation when they are zero.
pub const VERSION_3: u32 = 3;
/// Words in a version 1 block: version, widget, window address, lane rule, width, height.
const WORDS: usize = 6;
/// Words a version 2 block adds: the NT interrupt level and vector, the target, the five source vectors (one byte each, the
/// first four in one word), and the two addresses (low, high).
const ROUTE_WORDS: usize = 9;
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
        self.base_with(false)
    }

    /// As `base`, but with `node_required` (the service's `NodeRequired` value, which a family CD sets because its stage always writes a node)
    /// a tree with no display node is not answered with a look at the Octane2's window, which on any other machine is a bus error.
    pub const fn base_with(&self, node_required: bool) -> Option<u32> {
        match self {
            Found::Nothing if node_required => None,
            Found::Nothing => Some(OCTANE2_WINDOW),
            Found::Rejected => None,
            Found::Node(c) => Some(c.base),
        }
    }
}

/// What the video port's walk of the display nodes found: whether a node was there at all, and the parsed form of one that is a VPro's.
#[derive(Default)]
pub struct Node {
    seen: bool,
    config: Option<Config>,
}

impl Node {
    /// One display node the video port offers: `id` is its identifier string and `data` its full resource descriptor. A node that is another
    /// board's is still a node, so the miniport does not go and look for the Octane2's board; true when this one is ours.
    pub fn offer(&mut self, id: Option<&[u8]>, data: &[u8]) -> bool {
        self.seen = true;
        if id.is_some_and(|id| hal_display::node::names_another_board(id, IDENTIFIER)) {
            return false;
        }
        if self.config.is_none() {
            self.config = Config::parse(data);
        }
        self.config.is_some()
    }

    pub fn found(self) -> Found {
        match (self.config, self.seen) {
            (Some(c), _) => Found::Node(c),
            (None, true) => Found::Rejected,
            (None, false) => Found::Nothing,
        }
    }
}

/// Interface type and bus number precede the resource list in what `VideoPortGetDeviceData` returns.
pub const FULL_PREFIX: usize = 8;

const HEADER: usize = 8;
const DESC: usize = 16;
const TYPE_DEVICE_SPECIFIC: u8 = 5;
type Vec9 = [u32; ROUTE_WORDS];

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub widget: u32,
    /// The window's physical address, where the HAL's `Io` reaches it.
    pub base: u32,
    pub lane: Lane,
    pub width: u32,
    pub height: u32,
    /// The host's interrupt allocation, when the stage that wrote the node made one (version 2). Without it the driver takes no interrupt.
    pub irq: Option<Irq>,
    /// The frame text-mode Setup draws into, which the stage kept out of NT's memory (version 3); none from an older block.
    pub shadow: Shadow,
}

/// What the host allocated for the board's five sources and the NT interrupt the HAL maps them to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Irq {
    pub level: u32,
    pub vector: u32,
    pub route: crate::intr::Route,
}

impl Irq {
    /// The words a version 2 block adds after the version 1 words.
    pub const fn words(&self) -> [u32; ROUTE_WORDS] {
        let v = self.route.vectors;
        [
            self.level,
            self.vector,
            self.route.target as u32,
            u32::from_le_bytes([v[0], v[1], v[2], v[3]]),
            v[4] as u32,
            self.route.error_addr as u32,
            (self.route.error_addr >> 32) as u32,
            self.route.flags_addr as u32,
            (self.route.flags_addr >> 32) as u32,
        ]
    }

    /// Whether the allocation is one a driver can use: a nonzero NT vector, a 4-bit target, vectors below the 128 levels of a
    /// Bedrock interface and addresses in the 48 bits the registers hold.
    fn parse(w: &[u32]) -> Option<Irq> {
        let b = w[3].to_le_bytes();
        let route = crate::intr::Route {
            target: u8::try_from(w[2]).ok().filter(|t| *t < 16)?,
            vectors: [b[0], b[1], b[2], b[3], u8::try_from(w[4]).ok()?],
            error_addr: w[5] as u64 | (w[6] as u64) << 32,
            flags_addr: w[7] as u64 | (w[8] as u64) << 32,
        };
        let ok = w[1] != 0 && route.vectors.iter().all(|v| *v < 128) && route.error_addr >> 48 == 0 && route.flags_addr >> 48 == 0;
        ok.then_some(Irq { level: w[0], vector: w[1], route })
    }
}

impl Config {
    /// The board at `widget`, scanning out the 1280 x 1024 the stage's start-up sets.
    pub const fn new(widget: u8, lane: Lane) -> Config {
        Config { widget: widget as u32, base: SMALL_WINDOWS + ((widget as u32) << 24), lane, width: 1280, height: 1024, irq: None, shadow: Shadow::NONE }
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

    /// The version 1 words; a node with an allocation sets word 0 to [`VERSION_2`] and appends [`Irq::words`].
    pub const fn words(&self) -> [u32; WORDS] {
        [VERSION, self.widget, self.base, crate::gdi::lane_code(self.lane), self.width, self.height]
    }

    /// The version 3 words: the version 1 words, the allocation's (zeros for none) and the shadow frame.
    pub fn words_shadow(&self) -> [u32; WORDS + ROUTE_WORDS + 2] {
        let mut w = [0u32; WORDS + ROUTE_WORDS + 2];
        w[..WORDS].copy_from_slice(&self.words());
        w[0] = VERSION_3;
        if let Some(irq) = &self.irq {
            w[WORDS..WORDS + ROUTE_WORDS].copy_from_slice(&irq.words());
        }
        w[WORDS + ROUTE_WORDS..].copy_from_slice(&self.shadow.words());
        w
    }

    pub const fn with_shadow(self, shadow: Shadow) -> Config {
        Config { shadow, ..self }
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
                let version = if data.len() >= WORDS * 4 { word(data, 0) } else { 0 };
                let has_route = |v| v == VERSION_2 || v == VERSION_3;
                let long = (WORDS + ROUTE_WORDS) * 4 + if version == VERSION_3 { 8 } else { 0 };
                if version == VERSION || (has_route(version) && data.len() >= long) {
                    let words: Vec9 = core::array::from_fn(|i| if has_route(version) { word(data, WORDS + i) } else { 0 });
                    // an allocation a driver cannot use leaves the board without interrupts; it does not refuse the board
                    let irq = if has_route(version) { Irq::parse(&words) } else { None };
                    let at = WORDS + ROUTE_WORDS;
                    let shadow = if version == VERSION_3 { Shadow { base: word(data, at), size: word(data, at + 1) } } else { Shadow::NONE };
                    let c = Config {
                        widget: word(data, 1),
                        base: word(data, 2),
                        lane: crate::gdi::lane_from_code(word(data, 3))?,
                        width: word(data, 4),
                        height: word(data, 5),
                        irq,
                        shadow,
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
    fn a_display_node_that_is_another_boards_still_stops_the_miniport_looking_where_the_octane2_has_its_own() {
        let wide = |s: &str| s.bytes().chain([0]).flat_map(|c| [c, 0]).collect::<Vec<u8>>();
        let mut ours = std::vec![0u8; FULL_PREFIX];
        ours.extend(list(&Config::on_node(13, Lane::Reversed).words()));
        // a VGA card's node on a Fuel, with no data at all or with data that is not a VPro's: a node was there, so no board is looked for
        let mut n = Node::default();
        assert!(!n.offer(None, &[]));
        assert_eq!(n.found().base(), None);
        let mut n = Node::default();
        assert!(!n.offer(Some(&wide("S3")), &[0u8; 4]));
        assert_eq!(n.found().base(), None);
        // the same data under another board's name is not parsed as ours
        let mut n = Node::default();
        assert!(!n.offer(Some(&wide("SGI-KONA")), &ours));
        assert_eq!(n.found().base(), None);
        // no node at all is the one case that looks at the Octane2's window
        assert_eq!(Node::default().found().base(), Some(0x1b00_0000));
        let mut n = Node::default();
        assert!(n.offer(Some(&wide("SGI-ODSY")), &ours));
        assert_eq!(n.found().base(), Some(Config::on_node(13, Lane::Reversed).base));
    }

    #[test]
    fn a_tree_with_no_display_node_is_not_looked_at_for_an_octane2_when_a_node_is_required() {
        assert_eq!(Found::Nothing.base_with(true), None);
        assert_eq!(Found::Nothing.base_with(false), Some(OCTANE2_WINDOW));
        assert_eq!(Found::Node(Config::on_node(13, Lane::Reversed)).base_with(true), Some(0x0d00_0000));
    }

    #[test]
    fn the_full_form_has_the_interface_prefix() {
        let c = Config::on_node(13, Lane::Reversed);
        let mut full = std::vec![0u8; FULL_PREFIX];
        full.extend(list(&c.words()));
        assert_eq!(Config::parse(&full), Some(c));
    }

    fn list_with_irq(c: &Config, irq: &Irq) -> Vec<u8> {
        let mut w = c.words().to_vec();
        w[0] = VERSION_2;
        w.extend(irq.words());
        list(&w)
    }

    fn irq() -> Irq {
        Irq { level: 4, vector: 0x30, route: crate::intr::Route { target: 8, vectors: [3, 4, 5, 6, 7], error_addr: 0x0000_1234_5678_9a80, flags_addr: 0x0000_4321_8765_4380 } }
    }

    #[test]
    fn a_version_2_node_carries_the_hosts_interrupt_allocation() {
        let c = Config::new(11, Lane::Through);
        let got = Config::parse_list(&list_with_irq(&c, &irq())).unwrap();
        assert_eq!(got.irq, Some(irq()));
        assert_eq!((got.widget, got.base, got.width), (11, 0x1b00_0000, 1280));
        assert_eq!(Config::parse_list(&list(&c.words())).unwrap().irq, None, "version 1 has none");
    }

    #[test]
    fn an_allocation_that_cannot_be_used_leaves_the_board_without_interrupts() {
        let c = Config::new(11, Lane::Through);
        let bad = [
            Irq { vector: 0, ..irq() },
            Irq { route: crate::intr::Route { target: 16, ..irq().route }, ..irq() },
            Irq { route: crate::intr::Route { vectors: [3, 4, 5, 128, 7], ..irq().route }, ..irq() },
            Irq { route: crate::intr::Route { error_addr: 1 << 48, ..irq().route }, ..irq() },
        ];
        for irq in bad {
            let got = Config::parse_list(&list_with_irq(&c, &irq)).unwrap();
            assert_eq!((got.irq, got.widget), (None, 11), "{irq:?}");
        }
        // a version 2 block without its extra words is not a block at all
        let mut w = c.words();
        w[0] = VERSION_2;
        assert_eq!(Config::parse_list(&list(&w)), None);
    }

    #[test]
    fn a_version_3_node_carries_the_shadow_with_or_without_an_allocation() {
        let shadow = Shadow { base: 0x0fa0_0000, size: 5 << 20 };
        let with = Config { irq: Some(irq()), ..Config::new(11, Lane::Xor4) }.with_shadow(shadow);
        let got = Config::parse_list(&list(&with.words_shadow())).unwrap();
        assert_eq!((got.irq, got.shadow, got.widget), (Some(irq()), shadow, 11));
        let without = Config::on_node(13, Lane::Through).with_shadow(shadow);
        let w = without.words_shadow();
        assert_eq!(&w[WORDS..WORDS + ROUTE_WORDS], &[0; ROUTE_WORDS]);
        assert_eq!(Config::parse_list(&list(&w)), Some(without));
    }

    #[test]
    fn older_nodes_have_no_shadow_and_a_short_version_3_node_is_refused() {
        let c = Config::new(11, Lane::Through);
        assert_eq!(Config::parse_list(&list(&c.words())).unwrap().shadow, Shadow::NONE);
        assert_eq!(Config::parse_list(&list_with_irq(&c, &irq())).unwrap().shadow, Shadow::NONE);
        let w = c.with_shadow(Shadow { base: 0x0fa0_0000, size: 5 << 20 }).words_shadow();
        assert_eq!(Config::parse_list(&list(&w[..w.len() - 1])), None);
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
