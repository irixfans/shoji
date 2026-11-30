//! The ARC configuration tree copied into the loader heap, and the disk-signature list the kernel finds the boot disk by. The
//! PROM's records and data are copied untouched.
use crate::arc::{self, Component};
use crate::heap::{get32, put32, Heap};
use crate::bootreg::Text;

const MAX_DEPTH: usize = 16;
pub const MAX_DISKS: usize = 8;

const CLASS_ADAPTER: u32 = 3;
const CLASS_CONTROLLER: u32 = 4;
const CLASS_PERIPHERAL: u32 = 5;
const TYPE_SCSI_ADAPTER: u32 = 10;
const TYPE_DISK_CONTROLLER: u32 = 13;
const TYPE_DISK_PERIPHERAL: u32 = 25;

/// Copy the whole tree below the root; returns the root node. `disks` collects the ARC name of each rigid disk (`scsi(a)disk(c)rdisk(d)`).
pub fn copy(heap: &mut Heap, disks: &mut [Option<Text<32>>; MAX_DISKS]) -> Option<u32> {
    // the ancestors of the node being copied: its copy and its PROM record
    let mut up: [Option<(u32, &'static Component)>; MAX_DEPTH] = [None; MAX_DEPTH];
    let mut depth = 0;
    let mut cur = arc::child(None)?;
    let (mut parent, mut prev, mut root) = (0u32, 0u32, 0u32);
    loop {
        let node = node(heap, cur, parent)?;
        if root == 0 {
            root = node;
        }
        if prev != 0 {
            put32(prev + 8, node);
        } else if parent != 0 {
            put32(parent + 4, node);
        }
        if cur.class == CLASS_PERIPHERAL && cur.kind == TYPE_DISK_PERIPHERAL {
            let key = |class: u32, kind: u32| up[..depth].iter().flatten().rev().find(|(_, c)| c.class == class && c.kind == kind).map(|(_, c)| c.key);
            if let (Some(a), Some(c)) = (key(CLASS_ADAPTER, TYPE_SCSI_ADAPTER), key(CLASS_CONTROLLER, TYPE_DISK_CONTROLLER)) {
                let mut s = DiskName::new();
                s.add("scsi(", a);
                s.add(")disk(", c);
                s.add(")rdisk(", cur.key);
                s.add(")", u32::MAX);
                if let Some(slot) = disks.iter_mut().find(|d| d.is_none()) {
                    *slot = Text::new(s.bytes()).ok();
                }
            }
        }
        if let Some(child) = arc::child(Some(cur)) {
            *up.get_mut(depth)? = Some((node, cur));
            depth += 1;
            (parent, prev, cur) = (node, 0, child);
            continue;
        }
        let (mut n, mut c) = (node, cur);
        loop {
            if let Some(p) = arc::peer(c) {
                (prev, cur) = (n, p);
                break;
            }
            if depth == 0 {
                return Some(root);
            }
            depth -= 1;
            (n, c) = up[depth]?;
            parent = if depth > 0 { up[depth - 1]?.0 } else { 0 };
        }
    }
}

/// One node: the links (child and sibling still empty), the record, and the data and identifier after it.
fn node(heap: &mut Heap, c: &Component, parent: u32) -> Option<u32> {
    let cfg = c.config_len;
    let id = if c.id.is_null() { 0 } else { c.id_len };
    let n = heap.alloc((0x34 + cfg + id + 7) & !7, 8)?;
    put32(n, parent);
    let words = [c.class, c.kind, c.flags, u32::from(c.version) | u32::from(c.revision) << 16, c.key, c.affinity, c.config_len, c.id_len];
    for (i, w) in words.iter().enumerate() {
        put32(n + 0x0c + 4 * i as u32, *w);
    }
    if cfg != 0 {
        put32(n + 0x30, n + 0x34);
        if arc::config_data(c, (n + 0x34) as *mut u8) != arc::ESUCCESS {
            return None;
        }
    }
    if id != 0 {
        put32(n + 0x2c, n + 0x34 + cfg);
        unsafe { core::ptr::copy_nonoverlapping(c.id, (n + 0x34 + cfg) as *mut u8, id as usize) };
    }
    Some(n)
}

struct DiskName {
    b: [u8; 32],
    n: usize,
}

impl DiskName {
    fn new() -> Self {
        DiskName { b: [0; 32], n: 0 }
    }

    fn add(&mut self, text: &str, num: u32) {
        for &c in text.as_bytes() {
            self.b[self.n] = c;
            self.n += 1;
        }
        if num != u32::MAX {
            let mut d = [0u8; 10];
            let mut i = d.len();
            let mut v = num;
            loop {
                i -= 1;
                d[i] = b'0' + (v % 10) as u8;
                v /= 10;
                if v == 0 {
                    break;
                }
            }
            for &c in &d[i..] {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
    }

    fn bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }
}

/// The disk-signature list: a list head and one node per disk. `read_mbr(name, buf)` fills the first sector of the disk
/// called `name`; a disk it cannot read is left out. Returns the head.
pub fn disk_list(heap: &mut Heap, names: &[Option<Text<32>>], mut read_mbr: impl FnMut(&[u8], &mut [u8; 512]) -> bool) -> Option<u32> {
    let head = heap.alloc(8, 8)?;
    put32(head, head);
    put32(head + 4, head);
    for name in names.iter().flatten() {
        let mut sector = [0u8; 512];
        if !read_mbr(name.bytes(), &mut sector) {
            continue;
        }
        let sum = sector.chunks_exact(4).fold(0u32, |a, w| a.wrapping_add(u32::from_le_bytes([w[0], w[1], w[2], w[3]])));
        let n = heap.alloc(0x18, 8)?;
        put32(n + 8, u32::from_le_bytes([sector[0x1b8], sector[0x1b9], sector[0x1ba], sector[0x1bb]]));
        put32(n + 0xc, heap.cstr(name.bytes())?);
        put32(n + 0x10, sum.wrapping_neg());
        // the first flag byte says the sector ends in the boot signature
        unsafe { *((n + 0x14) as *mut u8) = u8::from(sector[510] == 0x55 && sector[511] == 0xaa) };
        let tail = get32(head + 4);
        put32(n, head);
        put32(n + 4, tail);
        put32(tail, n);
        put32(head + 4, n);
    }
    Some(head)
}
