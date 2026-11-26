//! The ARC configuration tree, with ARC 1.2 class and type numbers (what NT
//! matches on), built at start-up from a board's flat description.
use crate::cpu::Global;
use crate::mem;

pub const MAX_NODES: usize = 24;

// Classes.
pub const SYSTEM: u32 = 0;
pub const PROCESSOR: u32 = 1;
pub const CACHE_CLASS: u32 = 2;
pub const ADAPTER: u32 = 3;
pub const CONTROLLER: u32 = 4;
pub const PERIPHERAL: u32 = 5;
// Types.
pub const ARC_SYSTEM: u32 = 0;
pub const CPU: u32 = 1;
pub const FPU: u32 = 2;
pub const PRIMARY_ICACHE: u32 = 3;
pub const PRIMARY_DCACHE: u32 = 4;
pub const SECONDARY_CACHE: u32 = 7;
pub const SCSI_ADAPTER: u32 = 10;
pub const MULTI_ADAPTER: u32 = 12;
pub const DISK_CONTROLLER: u32 = 13;
pub const SERIAL_CONTROLLER: u32 = 17;
pub const DISPLAY_CONTROLLER: u32 = 19;
pub const POINTER_CONTROLLER: u32 = 21;
pub const KEYBOARD_CONTROLLER: u32 = 22;
pub const DISK_PERIPHERAL: u32 = 25;
pub const POINTER_PERIPHERAL: u32 = 31;
pub const KEYBOARD_PERIPHERAL: u32 = 32;
// Flags.
pub const READ_ONLY: u32 = 2;
pub const CONSOLE_IN: u32 = 8;
pub const CONSOLE_OUT: u32 = 16;
pub const INPUT: u32 = 32;
pub const OUTPUT: u32 = 64;

/// One tree node as the board describes it. `id` ends in a NUL, which the
/// identifier length counts: NT's loader copies that many bytes and adds no terminator.
pub struct Spec {
    pub parent: i8,
    pub class: u32,
    pub typ: u32,
    pub flags: u32,
    pub key: u32,
    pub id: &'static str,
    pub cfg: &'static [u8],
}

/// ARC cache key: log2 of the size in 4 KiB pages, log2 of the line size, and
/// lines per refill (one).
pub const fn cache_key(size_bytes: u32, line_bytes: u32) -> u32 {
    (1 << 24) | (line_bytes.trailing_zeros() << 16) | (size_bytes / 4096).trailing_zeros()
}

/// A serial controller's configuration data as the HAL reads it for the
/// debug port: a CM_PARTIAL_RESOURCE_LIST (version 1, revision 2) with the
/// port, an interrupt and the device-specific clock, 64 bytes as the Jazz
/// firmware reports for COM1. `port` is the address the HAL should use.
pub const fn serial_config(port: u32, level: u32, vector: u32, clock: u32) -> [u8; 64] {
    let words: [u32; 16] = [
        0x0002_0001, // Version 1, Revision 2
        3,           // three descriptors
        0x0003_0001, // CmResourceTypePort, ShareDisposition 3
        port, 0, 0x1000,
        0x0003_0002, // CmResourceTypeInterrupt
        level, vector, 0xffff_ffff,
        0x0003_0005, // CmResourceTypeDeviceSpecific
        8,           // DataSize
        0, 0,
        0x0002_0001, // the data: version 1, revision 2, then the clock
        clock,
    ];
    let mut b = [0u8; 64];
    let mut i = 0;
    while i < 16 {
        let w = words[i].to_le_bytes();
        b[4 * i] = w[0];
        b[4 * i + 1] = w[1];
        b[4 * i + 2] = w[2];
        b[4 * i + 3] = w[3];
        i += 1;
    }
    b
}

/// CM_PARTIAL_RESOURCE_DESCRIPTORs as four words each (type, share and flags,
/// then the 12-byte union), shared device-exclusive as the Jazz firmware does.
pub const fn port(start: u32, len: u32) -> [u32; 4] {
    [1 | 1 << 8, start, 0, len]
}
pub const fn memory(start: u32, len: u32) -> [u32; 4] {
    [3 | 1 << 8, start, 0, len]
}
pub const fn interrupt(level: u32, vector: u32) -> [u32; 4] {
    [2 | 1 << 8, level, vector, 0]
}

/// A resource list (version 1, revision 2) of `res`, plus the words `data` as a
/// device-specific descriptor when there are any. `B` is the byte length.
pub const fn resource_list<const N: usize, const D: usize, const B: usize>(res: [[u32; 4]; N], data: [u32; D]) -> [u8; B] {
    let n = N + (D > 0) as usize;
    assert!(B == 8 + 16 * n + 4 * D);
    let mut b = [0u8; B];
    put(&mut b, 0, 0x0002_0001);
    put(&mut b, 4, n as u32);
    let mut i = 0;
    while i < N {
        let mut j = 0;
        while j < 4 {
            put(&mut b, 8 + 16 * i + 4 * j, res[i][j]);
            j += 1;
        }
        i += 1;
    }
    if D > 0 {
        let at = 8 + 16 * N;
        put(&mut b, at, 5 | 1 << 8);
        put(&mut b, at + 4, 4 * D as u32);
        let mut j = 0;
        while j < D {
            put(&mut b, at + 16 + 4 * j, data[j]);
            j += 1;
        }
    }
    b
}

const fn put<const B: usize>(b: &mut [u8; B], at: usize, v: u32) {
    let w = v.to_le_bytes();
    b[at] = w[0];
    b[at + 1] = w[1];
    b[at + 2] = w[2];
    b[at + 3] = w[3];
}

pub const fn node(parent: i8, class: u32, typ: u32, flags: u32, key: u32, id: &'static str, cfg: &'static [u8]) -> Spec {
    Spec { parent, class, typ, flags, key, id, cfg }
}

/// ARC COMPONENT (0x24 bytes) followed by this loader's links.
#[repr(C)]
pub struct Node {
    class: u32,
    typ: u32,
    flags: u32,
    version: u16,
    revision: u16,
    key: u32,
    affinity: u32,
    cfg_size: u32,
    id_len: u32,
    id: u32,
    parent: u32,
    child: u32,
    peer: u32,
    cfg: u32,
}

const ZERO: Node = Node {
    class: 0, typ: 0, flags: 0, version: 0, revision: 0, key: 0, affinity: 0,
    cfg_size: 0, id_len: 0, id: 0, parent: 0, child: 0, peer: 0, cfg: 0,
};
static NODES: Global<[Node; MAX_NODES]> = Global::new([ZERO; MAX_NODES]);
static COUNT: Global<usize> = Global::new(0);

fn nodes() -> &'static mut [Node] {
    &mut NODES.m()[..*COUNT.m()]
}

pub fn build(specs: &[Spec]) {
    let n = specs.len();
    assert!(n <= MAX_NODES);
    *COUNT.m() = n;
    let all = nodes();
    let base = all.as_ptr() as u32;
    let size = core::mem::size_of::<Node>() as u32;
    let addr = |i: usize| base + i as u32 * size;
    for (i, s) in specs.iter().enumerate() {
        let nd = &mut all[i];
        nd.class = s.class;
        nd.typ = s.typ;
        nd.flags = s.flags;
        nd.version = 1;
        nd.revision = 2;
        nd.key = s.key;
        nd.affinity = 0xffff_ffff;
        nd.cfg_size = s.cfg.len() as u32;
        nd.id_len = if s.id.len() > 1 { s.id.len() as u32 } else { 0 };
        nd.id = s.id.as_ptr() as u32;
        nd.cfg = s.cfg.as_ptr() as u32;
        nd.parent = if s.parent < 0 { 0 } else { addr(s.parent as usize) };
        nd.child = specs[i + 1..]
            .iter()
            .position(|c| c.parent == i as i8)
            .map_or(0, |j| addr(i + 1 + j));
        nd.peer = specs[i + 1..]
            .iter()
            .position(|c| c.parent == s.parent)
            .map_or(0, |j| addr(i + 1 + j));
    }
}

fn index(p: u32) -> Option<usize> {
    let all = nodes();
    let base = all.as_ptr() as u32;
    let size = core::mem::size_of::<Node>() as u32;
    (p >= base && (p - base) % size == 0 && ((p - base) / size) < all.len() as u32)
        .then(|| ((p - base) / size) as usize)
}

fn addr_of(i: usize) -> u32 {
    &nodes()[i] as *const Node as u32
}

pub fn count() -> usize {
    nodes().len()
}

/// GetChild: NULL names the root.
pub fn child(p: u32) -> u32 {
    if p == 0 {
        return if nodes().is_empty() { 0 } else { addr_of(0) };
    }
    index(p).map_or(0, |i| nodes()[i].child)
}
pub fn peer(p: u32) -> u32 {
    index(p).map_or(0, |i| nodes()[i].peer)
}
pub fn parent(p: u32) -> u32 {
    index(p).map_or(0, |i| nodes()[i].parent)
}

/// Give node `i` its configuration data after `build`, for data only known at run time.
pub fn set_config(i: usize, data: &'static [u8]) {
    nodes()[i].cfg_size = data.len() as u32;
    nodes()[i].cfg = data.as_ptr() as u32;
}

/// GetConfigurationData: copy a component's data to `buf`.
pub fn config_data(p: u32, buf: u32) -> Option<usize> {
    let i = index(p)?;
    let (n, src) = (nodes()[i].cfg_size as usize, nodes()[i].cfg);
    if n != 0 {
        unsafe { core::ptr::copy_nonoverlapping(src as *const u8, buf as *mut u8, n) };
    }
    Some(n)
}

fn mnemonic(class: u32, typ: u32) -> Option<&'static [u8]> {
    Some(match (class, typ) {
        (ADAPTER, SCSI_ADAPTER) => b"scsi",
        (ADAPTER, MULTI_ADAPTER) => b"multi",
        (ADAPTER, 8) => b"eisa",
        (CONTROLLER, DISK_CONTROLLER) => b"disk",
        (CONTROLLER, 15) => b"cdrom",
        (CONTROLLER, SERIAL_CONTROLLER) => b"serial",
        (CONTROLLER, 19) => b"video",
        (CONTROLLER, 21) => b"pointer",
        (CONTROLLER, 22) => b"keyboard",
        (PERIPHERAL, DISK_PERIPHERAL) => b"rdisk",
        (PERIPHERAL, 26) => b"fdisk",
        (PERIPHERAL, 29) => b"monitor",
        _ => return None,
    })
}

/// GetComponent and device lookup: walk `name(key)name(key)...` down the tree;
/// returns the deepest matched node and the number of path bytes consumed.
/// An empty key `()` matches any node of that name.
pub fn resolve(path: &[u8]) -> (u32, usize) {
    let mut cur = child(0); // paths start below the system node
    let mut used = 0;
    loop {
        let rest = &path[used..];
        let Some(open) = rest.iter().position(|&c| c == b'(') else { break };
        let Some(close) = rest.iter().position(|&c| c == b')') else { break };
        let (name, keytxt) = (&rest[..open], &rest[open + 1..close]);
        let key = mem::parse_dec(keytxt);
        let mut c = child(cur);
        let mut hit = 0;
        while c != 0 {
            let nd = &nodes()[index(c).unwrap()];
            if mnemonic(nd.class, nd.typ).is_some_and(|m| mem::eq_nocase(m, name))
                && key.is_none_or(|k| k == nd.key)
            {
                hit = c;
                break;
            }
            c = nd.peer;
        }
        if hit == 0 {
            break;
        }
        cur = hit;
        used += close + 1;
    }
    (if used == 0 { 0 } else { cur }, used)
}

pub fn is_disk(p: u32) -> bool {
    index(p).is_some_and(|i| nodes()[i].class == PERIPHERAL && nodes()[i].typ == DISK_PERIPHERAL)
}

pub fn dump() {
    fn walk(p: u32, depth: usize) {
        let mut c = p;
        while c != 0 {
            let nd = &nodes()[index(c).unwrap()];
            let id = unsafe { mem::cstr(nd.id) };
            crate::p!(
                "  {:w$}class {} type {} key {} flags {:#x} cfg {} id '{}'\n",
                "", nd.class, nd.typ, nd.key, nd.flags, nd.cfg_size,
                core::str::from_utf8(id).unwrap_or("?"), w = depth * 2
            );
            walk(nd.child, depth + 1);
            c = nd.peer;
        }
    }
    walk(child(0), 0);
}
