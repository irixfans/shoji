//! The ARC configuration tree, with ARC 1.2 class and type numbers (what NT matches on).
//! Components sit in one array laid out as NT reads them, so the tree can be handed out by address.
use core::fmt;
use core::mem::{offset_of, size_of};

/// Components a tree holds: eight processors take 33, and the boards, SCSI devices and IOC3 ports of a full Origin 2000 take about as many again.
/// The sibling and child links are `u8` indexes plus one, so 254 is the most.
pub const MAX_NODES: usize = 128;
const _: () = assert!(MAX_NODES <= 254);
const ID_BYTES: usize = 1536;
const CFG_BYTES: usize = 4096;

// Classes.
pub const SYSTEM: u32 = 0;
pub const PROCESSOR: u32 = 1;
pub const CACHE: u32 = 2;
pub const ADAPTER: u32 = 3;
pub const CONTROLLER: u32 = 4;
pub const PERIPHERAL: u32 = 5;
pub const MEMORY: u32 = 6;
// Types.
pub const ARC_SYSTEM: u32 = 0;
pub const CPU: u32 = 1;
pub const FPU: u32 = 2;
pub const PRIMARY_ICACHE: u32 = 3;
pub const PRIMARY_DCACHE: u32 = 4;
pub const SECONDARY_ICACHE: u32 = 5;
pub const SECONDARY_DCACHE: u32 = 6;
pub const SECONDARY_CACHE: u32 = 7;
pub const EISA_ADAPTER: u32 = 8;
pub const SCSI_ADAPTER: u32 = 10;
pub const MULTI_ADAPTER: u32 = 12;
pub const DISK_CONTROLLER: u32 = 13;
pub const CDROM_CONTROLLER: u32 = 15;
pub const SERIAL_CONTROLLER: u32 = 17;
pub const NETWORK_CONTROLLER: u32 = 18;
pub const DISPLAY_CONTROLLER: u32 = 19;
pub const POINTER_CONTROLLER: u32 = 21;
pub const KEYBOARD_CONTROLLER: u32 = 22;
pub const DISK_PERIPHERAL: u32 = 25;
pub const FLOPPY_PERIPHERAL: u32 = 26;
pub const MONITOR_PERIPHERAL: u32 = 29;
pub const POINTER_PERIPHERAL: u32 = 31;
pub const KEYBOARD_PERIPHERAL: u32 = 32;
pub const MEMORY_UNIT: u32 = 37;
// Flags.
pub const READ_ONLY: u32 = 2;
pub const REMOVABLE: u32 = 4;
pub const CONSOLE_IN: u32 = 8;
pub const CONSOLE_OUT: u32 = 16;
pub const INPUT: u32 = 32;
pub const OUTPUT: u32 = 64;

/// ARC cache key: log2 of the size in 4 KiB pages, log2 of the line size, lines per refill (one).
pub const fn cache_key(size_bytes: u32, line_bytes: u32) -> u32 {
    (1 << 24) | (line_bytes.trailing_zeros() << 16) | (size_bytes / 4096).trailing_zeros()
}

/// CONFIGURATION_COMPONENT, 0x24 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Component {
    pub class: u32,
    pub typ: u32,
    pub flags: u32,
    pub version: u16,
    pub revision: u16,
    pub key: u32,
    pub affinity: u32,
    pub cfg_size: u32,
    /// The identifier's bytes with its NUL, 0 for none: NT's loader copies exactly this many and adds no terminator.
    pub id_len: u32,
    pub id: u32,
}

const ZERO: Component = Component { class: 0, typ: 0, flags: 0, version: 0, revision: 0, key: 0, affinity: 0, cfg_size: 0, id_len: 0, id: 0 };

/// Links are node index + 1, so that the all-zero tree is empty and the stage lives in .bss.
#[derive(Clone, Copy)]
struct Link {
    parent: u8,
    child: u8,
    peer: u8,
    /// Disk index + 1 for a peripheral that is a block device, else 0.
    disk: u8,
    cfg_off: u16,
}
const NOLINK: Link = Link { parent: 0, child: 0, peer: 0, disk: 0, cfg_off: 0 };

pub struct Tree {
    nodes: [Component; MAX_NODES],
    ids: [u8; ID_BYTES],
    cfg: [u8; CFG_BYTES],
    links: [Link; MAX_NODES],
    n: usize,
    id_used: usize,
    cfg_used: usize,
    /// Guest address of this structure, set by `link`.
    base: u32,
}

impl Tree {
    pub const fn new() -> Tree {
        Tree {
            nodes: [ZERO; MAX_NODES],
            ids: [0; ID_BYTES],
            cfg: [0; CFG_BYTES],
            links: [NOLINK; MAX_NODES],
            n: 0,
            id_used: 0,
            cfg_used: 0,
            base: 0,
        }
    }

    pub fn clear(&mut self) {
        *self = Tree::new();
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// A tree built into zeroed `.bss` is empty; if not, a wild store reached it, so say how and where.
    pub fn assert_empty(&self) {
        assert!(
            self.n == 0 && self.id_used == 0 && self.cfg_used == 0,
            "tree not empty before it is built: {} nodes, {} id bytes, {} cfg bytes, tree at {:#x}",
            self.n, self.id_used, self.cfg_used, self as *const Tree as usize
        );
    }

    /// Add a component as the last child of `parent` (`None` for the system node); returns its
    /// index. `id` is the identifier text, `cfg` the configuration data. `None` when full.
    pub fn add(&mut self, parent: Option<usize>, class: u32, typ: u32, flags: u32, key: u32, id: &str, cfg: &[u8]) -> Option<usize> {
        let i = self.n;
        if i >= MAX_NODES || self.id_used + id.len() + 1 > ID_BYTES || self.cfg_used + cfg.len() > CFG_BYTES {
            return None;
        }
        self.ids[self.id_used..self.id_used + id.len()].copy_from_slice(id.as_bytes());
        self.ids[self.id_used + id.len()] = 0;
        self.cfg[self.cfg_used..self.cfg_used + cfg.len()].copy_from_slice(cfg);
        // the id offset waits in `id` until `link` makes it an address
        self.nodes[i] = Component {
            class,
            typ,
            flags,
            version: 1,
            revision: 2,
            key,
            affinity: 0xffff_ffff,
            cfg_size: cfg.len() as u32,
            id_len: if id.is_empty() { 0 } else { id.len() as u32 + 1 },
            id: self.id_used as u32,
        };
        self.links[i] = Link { cfg_off: self.cfg_used as u16, ..NOLINK };
        self.id_used += id.len() + 1;
        self.cfg_used = (self.cfg_used + cfg.len() + 3) & !3;
        self.n += 1;
        if let Some(p) = parent {
            self.links[i].parent = p as u8 + 1;
            if self.links[p].child == 0 {
                self.links[p].child = i as u8 + 1;
            } else {
                let mut c = self.links[p].child as usize - 1;
                while self.links[c].peer != 0 {
                    c = self.links[c].peer as usize - 1;
                }
                self.links[c].peer = i as u8 + 1;
            }
        }
        Some(i)
    }

    /// The system node, named `board`, or `board_mp` when the machine has more than one processor: Setup's `[Map.Computer]` then
    /// picks the multiprocessor kernel and HAL by itself. Returns its index.
    pub fn add_system(&mut self, board: &str, cpus: u32, cfg: &[u8]) -> Option<usize> {
        let mut id = [0u8; 24];
        let suffix = if cpus > 1 { "_mp" } else { "" };
        let n = board.len() + suffix.len();
        if n > id.len() {
            return None;
        }
        id[..board.len()].copy_from_slice(board.as_bytes());
        id[board.len()..n].copy_from_slice(suffix.as_bytes());
        self.add(None, SYSTEM, ARC_SYSTEM, 0, 0, core::str::from_utf8(&id[..n]).ok()?, cfg)
    }

    /// Add `n` processors under `sys`, each with its primary caches and FPU as ARC firmware lists them; the key is
    /// the processor number, which NT names its CentralProcessor and FloatingPointProcessor registry keys by.
    pub fn add_cpus(&mut self, sys: usize, n: u32, name: &str, fpu: &str, icache: u32, dcache: u32) -> Option<()> {
        for key in 0..n {
            let cpu = self.add(Some(sys), PROCESSOR, CPU, 0, key, name, &[])?;
            self.add(Some(cpu), CACHE, PRIMARY_ICACHE, 0, icache, "", &[])?;
            self.add(Some(cpu), CACHE, PRIMARY_DCACHE, 0, dcache, "", &[])?;
            self.add(Some(cpu), PROCESSOR, FPU, 0, key, fpu, &[])?;
        }
        Some(())
    }

    /// A display controller as Setup and a HAL read it: one node named `id`, the identifier the family's `[[driver]]` table maps
    /// onto our driver, with the board's words in `cfg`. Returns its index.
    pub fn add_display(&mut self, parent: Option<usize>, id: &str, cfg: &[u8]) -> Option<usize> {
        self.add(parent, CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 0, id, cfg)
    }

    /// A display card other than the RAD4, named for the stock `[Map.Display]` entry that loads `vga.sys` ("S3"): text-mode Setup
    /// stops at a menu for a display it cannot identify. Returns the node's index.
    pub fn add_vga_display(&mut self, sys: usize) -> Option<usize> {
        self.add_vga_card(sys, "S3")
    }

    /// The same node under `id`, which a probe's own `[Map.Display]` line names.
    pub fn add_vga_card(&mut self, sys: usize, id: &str) -> Option<usize> {
        let mut data = [0u8; 48];
        let n = resource_list(&mut data, &[], &[1, 800, 600, 16]);
        let bus = self.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IP27-Internal Bus", &[])?;
        self.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, OUTPUT, 0, id, &data[..n])
    }

    /// Mark component `i` as the block device `disk` (a peripheral Open can read).
    pub fn set_disk(&mut self, i: usize, disk: usize) {
        self.links[i].disk = disk as u8 + 1;
    }

    pub fn disk_of(&self, i: usize) -> Option<usize> {
        (self.links[i].disk != 0).then(|| self.links[i].disk as usize - 1)
    }

    /// Fix the guest address of this structure: identifier pointers become real addresses and
    /// `addr`/`index` work. Call once the tree is built and the structure will not move.
    pub fn link(&mut self, base: u32) {
        self.base = base;
        let ids = base + offset_of!(Tree, ids) as u32;
        for c in &mut self.nodes[..self.n] {
            if c.id < ID_BYTES as u32 {
                c.id += ids;
            }
        }
    }

    pub fn component(&self, i: usize) -> &Component {
        &self.nodes[i]
    }

    pub fn config(&self, i: usize) -> &[u8] {
        let off = self.links[i].cfg_off as usize;
        &self.cfg[off..off + self.nodes[i].cfg_size as usize]
    }

    pub fn identifier(&self, i: usize) -> &str {
        let ids = self.base + offset_of!(Tree, ids) as u32;
        let off = if self.nodes[i].id >= ids { (self.nodes[i].id - ids) as usize } else { self.nodes[i].id as usize };
        let len = self.nodes[i].id_len.saturating_sub(1) as usize;
        core::str::from_utf8(&self.ids[off..off + len]).unwrap_or("?")
    }

    /// The guest address of component `i`.
    pub fn addr(&self, i: usize) -> u32 {
        self.base + (offset_of!(Tree, nodes) + i * size_of::<Component>()) as u32
    }

    /// The index of the component at guest address `a`.
    pub fn index(&self, a: u32) -> Option<usize> {
        let start = self.base + offset_of!(Tree, nodes) as u32;
        let off = a.checked_sub(start)?;
        let (i, r) = (off as usize / size_of::<Component>(), off as usize % size_of::<Component>());
        (r == 0 && i < self.n).then_some(i)
    }

    fn at(&self, link: u8) -> u32 {
        if link == 0 { 0 } else { self.addr(link as usize - 1) }
    }

    /// GetChild: a null component names the system node's tree root.
    pub fn child(&self, a: u32) -> u32 {
        if a == 0 {
            return if self.n == 0 { 0 } else { self.addr(0) };
        }
        self.index(a).map_or(0, |i| self.at(self.links[i].child))
    }

    pub fn peer(&self, a: u32) -> u32 {
        self.index(a).map_or(0, |i| self.at(self.links[i].peer))
    }

    pub fn parent(&self, a: u32) -> u32 {
        self.index(a).map_or(0, |i| self.at(self.links[i].parent))
    }

    /// Walk `name(key)name(key)...` down from the system node, as far as the tree matches. Returns
    /// the deepest matched component and the path bytes consumed. An empty key matches any node
    /// of that name.
    pub fn resolve(&self, path: &[u8]) -> (Option<usize>, usize) {
        if self.n == 0 {
            return (None, 0);
        }
        let (mut cur, mut used) = (0usize, 0usize);
        loop {
            let rest = &path[used..];
            let Some(open) = rest.iter().position(|&c| c == b'(') else { break };
            let Some(close) = rest.iter().position(|&c| c == b')') else { break };
            if close < open {
                break;
            }
            let (name, keytxt) = (&rest[..open], &rest[open + 1..close]);
            let key = parse_dec(keytxt);
            if !keytxt.is_empty() && key.is_none() {
                break;
            }
            let mut c = self.links[cur].child;
            let mut hit = None;
            while c != 0 {
                let nd = &self.nodes[c as usize - 1];
                if mnemonic(nd.class, nd.typ).is_some_and(|m| m.eq_ignore_ascii_case(name)) && key.is_none_or(|k| k == nd.key) {
                    hit = Some(c as usize - 1);
                    break;
                }
                c = self.links[c as usize - 1].peer;
            }
            let Some(h) = hit else { break };
            cur = h;
            used += close + 1;
        }
        (if used == 0 { None } else { Some(cur) }, used)
    }

    /// The ARC path of block device `disk` from its place in the tree (`scsi(0)disk(1)rdisk(0)`).
    pub fn disk_path(&self, disk: usize, w: &mut dyn fmt::Write) -> bool {
        let Some(mut i) = (0..self.n).find(|&i| self.links[i].disk as usize == disk + 1) else { return false };
        let mut up = [0u8; 8];
        let mut depth = 0;
        while self.links[i].parent != 0 {
            if depth == up.len() {
                return false;
            }
            up[depth] = i as u8;
            depth += 1;
            i = self.links[i].parent as usize - 1;
        }
        for &c in up[..depth].iter().rev() {
            let nd = &self.nodes[c as usize];
            let Some(m) = mnemonic(nd.class, nd.typ).and_then(|m| core::str::from_utf8(m).ok()) else { return false };
            if write!(w, "{m}({})", nd.key).is_err() {
                return false;
            }
        }
        true
    }

    /// Print the tree, one line a component, for the console.
    pub fn dump(&self, w: &mut dyn fmt::Write) -> fmt::Result {
        fn walk(t: &Tree, i: u8, depth: usize, w: &mut dyn fmt::Write) -> fmt::Result {
            let mut c = i;
            while c != 0 {
                let (k, nd) = (c as usize - 1, &t.nodes[c as usize - 1]);
                writeln!(w, "  {:d$}class {} type {} key {} flags {:#x} cfg {} id '{}'", "", nd.class, nd.typ, nd.key, nd.flags,
                    nd.cfg_size, t.identifier(k), d = depth * 2)?;
                walk(t, t.links[k].child, depth + 1, w)?;
                c = t.links[k].peer;
            }
            Ok(())
        }
        if self.n == 0 { Ok(()) } else { walk(self, 1, 0, w) }
    }
}

impl Default for Tree {
    fn default() -> Self {
        Tree::new()
    }
}

/// ARC's path mnemonics (specification 1.2, section 3.4) for the components the loaders name.
fn mnemonic(class: u32, typ: u32) -> Option<&'static [u8]> {
    Some(match (class, typ) {
        (ADAPTER, EISA_ADAPTER) => b"eisa",
        (ADAPTER, SCSI_ADAPTER) => b"scsi",
        (ADAPTER, MULTI_ADAPTER) => b"multi",
        (CONTROLLER, DISK_CONTROLLER) => b"disk",
        (CONTROLLER, CDROM_CONTROLLER) => b"cdrom",
        (CONTROLLER, SERIAL_CONTROLLER) => b"serial",
        (CONTROLLER, NETWORK_CONTROLLER) => b"net",
        (CONTROLLER, DISPLAY_CONTROLLER) => b"video",
        (CONTROLLER, POINTER_CONTROLLER) => b"point",
        (CONTROLLER, KEYBOARD_CONTROLLER) => b"key",
        (PERIPHERAL, DISK_PERIPHERAL) => b"rdisk",
        (PERIPHERAL, FLOPPY_PERIPHERAL) => b"fdisk",
        (PERIPHERAL, MONITOR_PERIPHERAL) => b"monitor",
        (PERIPHERAL, POINTER_PERIPHERAL) => b"pointer",
        (PERIPHERAL, KEYBOARD_PERIPHERAL) => b"keyboard",
        _ => return None,
    })
}

pub fn parse_dec(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    s.iter().try_fold(0u32, |n, &c| c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0')))
}

// CM_PARTIAL_RESOURCE_LIST builders, as the HAL and the loaders read them.

fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// A resource list (version 1, revision 2) of ports, memory, interrupts and device-specific words.
/// Each resource is `(kind, [w0, w1, w2])` in CM_PARTIAL_RESOURCE_DESCRIPTOR order: kind 1 port
/// (start, 0, length), 2 interrupt (level, vector, 0), 3 memory (start, 0, length). Device data
/// goes last as kind 5. Returns the bytes written to `out`.
pub fn resource_list(out: &mut [u8], res: &[(u8, [u32; 3])], data: &[u32]) -> usize {
    let n = res.len() + usize::from(!data.is_empty());
    put(out, 0, 0x0002_0001);
    put(out, 4, n as u32);
    let mut at = 8;
    for (kind, w) in res {
        put(out, at, u32::from(*kind) | 1 << 8);
        for (j, v) in w.iter().enumerate() {
            put(out, at + 4 + 4 * j, *v);
        }
        at += 16;
    }
    if !data.is_empty() {
        put(out, at, 5 | 1 << 8);
        put(out, at + 4, 4 * data.len() as u32);
        put(out, at + 8, 0);
        put(out, at + 12, 0);
        at += 16;
        for v in data {
            put(out, at, *v);
            at += 4;
        }
    }
    at
}

/// A resource list with one device-specific block of raw bytes and nothing else: what a network node carries as its station
/// address (`ndis_eth::addr::from_resource_list` reads it back). Returns the bytes written to `out`.
pub fn device_block(out: &mut [u8], data: &[u8]) -> usize {
    put(out, 0, 0x0002_0001);
    put(out, 4, 1);
    put(out, 8, 5 | 1 << 8);
    put(out, 12, data.len() as u32);
    put(out, 16, 0);
    put(out, 20, 0);
    out[24..24 + data.len()].copy_from_slice(data);
    24 + data.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_block_reads_back_as_the_station_address_the_miniport_looks_for() {
        let mac = [0x08, 0x00, 0x69, 0xe1, 0x02, 0xa0];
        let mut out = [0u8; 32];
        let n = device_block(&mut out, &mac);
        assert_eq!(n, 30);
        assert_eq!(ndis_eth::addr::from_resource_list(&out[..n]), Some(mac));
    }

    #[test]
    fn a_device_block_of_another_length_is_not_a_station_address() {
        let mut out = [0u8; 32];
        let n = device_block(&mut out, &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(ndis_eth::addr::from_resource_list(&out[..n]), None);
    }

    fn sample() -> Tree {
        let mut t = Tree::new();
        let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27", &[1, 2, 3, 4]).unwrap();
        let cpu = t.add(Some(sys), PROCESSOR, CPU, 0, 0, "MIPS-R10000", &[]).unwrap();
        t.add(Some(cpu), CACHE, PRIMARY_ICACHE, 0, cache_key(32 << 10, 64), "", &[]).unwrap();
        let scsi = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, 0, "QL10WNT", &[]).unwrap();
        let d1 = t.add(Some(scsi), CONTROLLER, DISK_CONTROLLER, 0, 1, "", &[]).unwrap();
        let p = t.add(Some(d1), PERIPHERAL, DISK_PERIPHERAL, INPUT | OUTPUT, 0, "QEMU", &[]).unwrap();
        t.set_disk(p, 0);
        let cd = t.add(Some(scsi), CONTROLLER, CDROM_CONTROLLER, 0, 4, "", &[]).unwrap();
        let f = t.add(Some(cd), PERIPHERAL, FLOPPY_PERIPHERAL, READ_ONLY, 0, "CD", &[]).unwrap();
        t.set_disk(f, 1);
        t.link(0x8000_1000);
        t
    }

    #[test]
    fn a_path_names_the_disk_it_ends_on() {
        let t = sample();
        let (i, used) = t.resolve(b"scsi(0)disk(1)rdisk(0)partition(1)\\x");
        assert_eq!(t.disk_of(i.unwrap()), Some(0));
        assert_eq!(&b"scsi(0)disk(1)rdisk(0)partition(1)\\x"[used..], b"partition(1)\\x");
    }

    #[test]
    fn a_cd_is_a_floppy_peripheral_under_the_cdrom_controller() {
        let t = sample();
        let (i, _) = t.resolve(b"scsi(0)cdrom(4)fdisk(0)\\mips\\setupldr");
        assert_eq!(t.disk_of(i.unwrap()), Some(1));
    }

    #[test]
    fn an_empty_key_matches_any_node_and_a_wrong_key_none() {
        let t = sample();
        assert!(t.resolve(b"scsi()disk()rdisk()partition(1)").0.is_some());
        assert_eq!(t.resolve(b"scsi(0)disk(2)rdisk(0)").1, "scsi(0)".len());
    }

    #[test]
    fn components_are_reachable_by_address_the_way_nt_walks_them() {
        let t = sample();
        let root = t.child(0);
        assert_eq!(t.index(root), Some(0));
        let cpu = t.child(root);
        assert_eq!(t.identifier(t.index(cpu).unwrap()), "MIPS-R10000");
        let scsi = t.peer(cpu);
        assert_eq!(t.identifier(t.index(scsi).unwrap()), "QL10WNT");
        assert_eq!(t.parent(scsi), root);
        assert_eq!(t.peer(scsi), 0);
        assert_eq!(t.index(root + 1), None);
        assert_eq!(t.config(0), [1, 2, 3, 4]);
    }

    #[test]
    fn the_component_is_36_bytes_with_the_identifier_pointer_last() {
        assert_eq!(size_of::<Component>(), 0x24);
        assert_eq!(offset_of!(Component, id), 0x20);
        let t = sample();
        assert_eq!(t.component(0).id, 0x8000_1000 + offset_of!(Tree, ids) as u32);
    }

    #[test]
    fn an_identifier_is_handed_out_with_its_nul_inside_the_length() {
        let t = sample();
        let (c, ids) = (t.component(0), offset_of!(Tree, ids) as u32 + 0x8000_1000);
        assert_eq!(c.id_len, 9);
        let off = (c.id - ids) as usize;
        assert_eq!(&t.ids[off..off + c.id_len as usize], b"SGI-IP27\0");
        assert_eq!(t.component(2).id_len, 0, "a node with no identifier names none");
        assert_eq!(t.identifier(0), "SGI-IP27");
    }

    #[test]
    fn the_system_node_says_multiprocessor_only_for_more_than_one_processor() {
        for (cpus, id) in [(1, "SGI-IP35"), (2, "SGI-IP35_mp"), (4, "SGI-IP35_mp")] {
            let mut t = Tree::new();
            let sys = t.add_system("SGI-IP35", cpus, &[1, 2]).unwrap();
            t.add_cpus(sys, cpus, "MIPS-R14000", "MIPS-R14000FPC", 7, 8).unwrap();
            assert_eq!((t.identifier(sys), t.config(sys)), (id, &[1u8, 2][..]), "{cpus} processors");
        }
    }

    #[test]
    fn every_processor_gets_a_node_with_its_caches_and_fpu() {
        let mut t = Tree::new();
        let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27", &[]).unwrap();
        t.add_cpus(sys, 2, "MIPS-R10000", "MIPS-R10000FPC", 7, 8).unwrap();
        t.link(0x8000_1000);
        let mut cpu = t.child(t.child(0));
        for key in 0..2 {
            let i = t.index(cpu).unwrap();
            assert_eq!((t.component(i).typ, t.component(i).key, t.identifier(i)), (CPU, key, "MIPS-R10000"));
            let (ic, dc) = (t.child(cpu), t.peer(t.child(cpu)));
            let fpu = t.peer(dc);
            assert_eq!(t.component(t.index(ic).unwrap()).key, 7);
            assert_eq!(t.component(t.index(dc).unwrap()).key, 8);
            let f = t.index(fpu).unwrap();
            assert_eq!((t.component(f).typ, t.component(f).key, t.identifier(f)), (FPU, key, "MIPS-R10000FPC"));
            cpu = t.peer(cpu);
        }
        assert_eq!(cpu, 0);
    }

    #[test]
    fn a_display_is_one_node_under_its_own_identifier() {
        let mut t = Tree::new();
        let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27", &[]).unwrap();
        let pci = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "PCI", &[]).unwrap();
        let mut words = [0u8; 56];
        let n = resource_list(&mut words, &[], &[1, 0x1000, 1280, 1024, 5120, 32, 3]);
        let real = t.add_display(Some(pci), "SGI-RAD4", &words[..n]).unwrap();
        t.link(0x8000_1000);
        assert_eq!(real, pci + 1);
        assert_eq!((t.identifier(real), t.component(real).flags), ("SGI-RAD4", CONSOLE_OUT | OUTPUT));
        assert_eq!(t.config(real), &words[..n]);
        assert_eq!(t.peer(t.addr(real)), 0, "no second display node follows it");
        assert_eq!(t.child(t.addr(pci)), t.addr(real));
    }

    #[test]
    fn a_vga_card_is_one_s3_node() {
        let mut t = Tree::new();
        let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27", &[]).unwrap();
        let s3 = t.add_vga_display(sys).unwrap();
        t.link(0x8000_1000);
        let bus = t.index(t.child(t.child(0))).unwrap();
        assert_eq!(t.identifier(bus), "IP27-Internal Bus");
        assert_eq!(s3, bus + 1);
        assert_eq!((t.identifier(s3), t.component(s3).flags), ("S3", OUTPUT));
        let mut words = [0u8; 48];
        let n = resource_list(&mut words, &[], &[1, 800, 600, 16]);
        assert_eq!(t.config(s3), &words[..n]);
        assert_eq!(t.peer(t.addr(s3)), 0);
    }

    #[test]
    fn a_full_origin_2000_tree_fits() {
        // eight processors, the IOC3's keyboard and mouse, two XIO displays, two PCI buses, a card of seven disks and one of a CD and six disks, and four IOC3s' ports
        let mut t = Tree::new();
        let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27", &[0; 64]).unwrap();
        t.add_cpus(sys, 8, "MIPS-R12000", "MIPS-R12000FPC", 7, 8).unwrap();
        let ioc3 = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IOC3", &[]).unwrap();
        for (ctl, ty, id) in [(KEYBOARD_CONTROLLER, KEYBOARD_PERIPHERAL, "SGI-IOC3-KEYB"), (POINTER_CONTROLLER, POINTER_PERIPHERAL, "SGI-IOC3M")] {
            let c = t.add(Some(ioc3), CONTROLLER, ctl, INPUT, 0, "IOC3-PS2", &[]).unwrap();
            t.add(Some(c), PERIPHERAL, ty, INPUT, 0, id, &[]).unwrap();
        }
        for id in ["SGI-KONA", "SGI-MGRAS"] {
            t.add_display(Some(ioc3), id, &[0; 72]).unwrap();
        }
        let pci = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "PCI", &[]).unwrap();
        t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 1, "PCI", &[]).unwrap();
        t.add_display(Some(pci), "SGI-RAD4", &[0; 56]).unwrap();
        for card in 0..2 {
            let scsi = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, card, "QL10WNT", &[]).unwrap();
            for target in 0..7 {
                let (class, ty) = if card == 1 && target == 0 { (CDROM_CONTROLLER, FLOPPY_PERIPHERAL) } else { (DISK_CONTROLLER, DISK_PERIPHERAL) };
                let c = t.add(Some(scsi), CONTROLLER, class, 0, target, "", &[]).unwrap();
                t.add(Some(c), PERIPHERAL, ty, INPUT | OUTPUT, 0, "SEAGATE ST39140N", &[]).unwrap();
            }
        }
        for port in 0..8 {
            t.add(Some(pci), CONTROLLER, SERIAL_CONTROLLER, INPUT | OUTPUT, port, "IOC3-UART", &[0; 80]).unwrap();
        }
        assert!(t.len() > 48, "the old limit would have refused this tree: {} nodes", t.len());
        t.link(0x8000_1000);
        let last = t.index(t.addr(t.len() - 1)).unwrap();
        assert_eq!((t.identifier(last), t.parent(t.addr(last))), ("IOC3-UART", t.addr(pci)));
    }

    #[test]
    fn a_tree_refuses_a_node_past_its_limit_and_keeps_the_ones_it_has() {
        let mut t = Tree::new();
        let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "S", &[]).unwrap();
        for k in 1..MAX_NODES as u32 {
            t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, k, "A", &[]).unwrap();
        }
        assert_eq!(t.len(), MAX_NODES);
        assert!(t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "A", &[]).is_none());
        t.link(0x8000_1000);
        let mut n = 0;
        let mut a = t.child(t.child(0));
        while a != 0 {
            n += 1;
            a = t.peer(a);
        }
        assert_eq!(n, MAX_NODES - 1, "every adapter is reachable through the sibling links");
    }

    #[test]
    fn the_cache_key_is_arcs_log2_size_line_and_refill() {
        assert_eq!(cache_key(32 << 10, 32), 1 << 24 | 5 << 16 | 3);
    }

    #[test]
    fn a_resource_list_carries_ports_then_device_data() {
        let mut b = [0u8; 64];
        let n = resource_list(&mut b, &[(1, [0x100, 0, 8])], &[7, 8]);
        assert_eq!(n, 8 + 16 + 16 + 8);
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(b[12..16].try_into().unwrap()), 0x100);
    }
}
