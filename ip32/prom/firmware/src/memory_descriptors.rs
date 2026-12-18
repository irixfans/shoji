//! The ARCS memory descriptor list, sorted by base page. A node is 20 bytes: type, base page
//! and page count (the ARCS descriptor), then a private magic and next pointer.

#[cfg(target_arch = "mips")]
use crate::rt::Global;

pub const EXCEPTION_BLOCK: u32 = 0;
pub const SYSTEM_PARAMETER_BLOCK: u32 = 1;
pub const FREE_CONTIGUOUS: u32 = 2;
pub const FREE_MEMORY: u32 = 3;
pub const BAD_MEMORY: u32 = 4;
pub const LOADED_PROGRAM: u32 = 5;
pub const FIRMWARE_TEMPORARY: u32 = 6;
pub const FIRMWARE_PERMANENT: u32 = 7;

/// Stored in a node so GetMemoryDescriptor can refuse a pointer it did not hand out.
pub const NODE_MAGIC: u32 = u32::from_be_bytes(*b"KEV^");
pub const NODE_BYTES: u32 = 20;
const TYPE: u32 = 0;
const BASE: u32 = 4;
const COUNT: u32 = 8;
const MAGIC: u32 = 12;
const NEXT: u32 = 16;

// 0x8104c6f0 and 0x8104c728 (one text, used by both range routines)
pub const NOT_IN_DESCRIPTOR: &[u8] = b"0x%x does not fall within a valid memory descriptor\n\0";

/// The head of the list.
#[cfg(target_arch = "mips")]
pub static MEMORY_DESCRIPTOR_HEAD: Global<u32> = Global::new(0);

/// What the list code needs from its surroundings: node memory, the heap, the list head, the
/// diagnostic and, on a restart, the previous list.
pub trait Heap {
    fn read(&self, a: u32) -> u32;
    fn write(&mut self, a: u32, v: u32);
    fn head(&self) -> u32;
    fn set_head(&mut self, v: u32);
    /// `bytes` of heap, or 0.
    fn alloc(&mut self, bytes: u32) -> u32;
    fn free(&mut self, a: u32);
    fn not_in_descriptor(&mut self, addr: u32);
    /// The next descriptor of the list a restart finds in place, the first for 0.
    fn old_next(&mut self, prev: u32) -> u32;
}

const fn page_addr(page: u32) -> u32 {
    page << 12
}

/// GetMemoryDescriptor: the head for 0, else the node after a node carrying the magic.
pub fn get_descriptor<M: Heap>(m: &M, prev: u32) -> u32 {
    if prev == 0 {
        m.head()
    } else if m.read(prev + MAGIC) == NODE_MAGIC {
        m.read(prev + NEXT)
    } else {
        0
    }
}

/// The type, base page and page count of the `index`th node, or None past the last.
pub fn nth_descriptor<M: Heap>(m: &M, index: u32) -> Option<[u32; 3]> {
    let mut node = get_descriptor(m, 0);
    for _ in 0..index {
        if node == 0 {
            break;
        }
        node = get_descriptor(m, node);
    }
    (node != 0).then(|| [m.read(node + TYPE), m.read(node + BASE), m.read(node + COUNT)])
}

/// The node whose pages hold `addr`, or 0.
fn find_node<M: Heap>(m: &M, addr: u32) -> u32 {
    let mut node = m.head();
    while node != 0 {
        let base = m.read(node + BASE);
        if addr >= page_addr(base) && addr < page_addr(base.wrapping_add(m.read(node + COUNT))) {
            break;
        }
        node = m.read(node + NEXT);
    }
    node
}

/// Insert a node of `pages` pages from `addr` rounded up, in base order; 0 for no pages or no
/// heap. A failed allocation past the head leaves the preceding node's next pointer 0.
pub fn add_descriptor<M: Heap>(m: &mut M, addr: u32, pages: u32, ty: u32) -> u32 {
    if pages == 0 {
        return 0;
    }
    let page = addr.wrapping_add(4095) >> 12;
    let head = m.head();
    let node;
    if head == 0 {
        node = m.alloc(NODE_BYTES);
        if node == 0 {
            return 0;
        }
        m.set_head(node);
        m.write(node + NEXT, 0);
    } else if page < m.read(head + BASE) {
        node = m.alloc(NODE_BYTES);
        if node == 0 {
            return 0;
        }
        m.write(node + NEXT, head);
        m.set_head(node);
    } else {
        let mut cur = head;
        let mut next = m.read(head + NEXT);
        while next != 0 {
            if m.read(cur + BASE) < page && page < m.read(next + BASE) {
                break;
            }
            cur = next;
            next = m.read(next + NEXT);
        }
        node = m.alloc(NODE_BYTES);
        m.write(cur + NEXT, node);
        if node == 0 {
            return 0;
        }
        m.write(node + NEXT, next);
    }
    m.write(node + MAGIC, NODE_MAGIC);
    m.write(node + BASE, page);
    m.write(node + TYPE, ty);
    m.write(node + COUNT, pages);
    node
}

/// Re-type `pages` pages from `addr` inside one node, the rest of it staying the old type;
/// 0 (after printing `addr`) when no node holds it. The range is not checked against the node.
pub fn split_type<M: Heap>(m: &mut M, addr: u32, pages: u32, ty: u32) -> u32 {
    let node = find_node(m, addr);
    if node == 0 {
        m.not_in_descriptor(addr);
        return 0;
    }
    let base_addr = page_addr(m.read(node + BASE));
    let count = m.read(node + COUNT);
    let old_ty = m.read(node + TYPE);
    let after = addr.wrapping_add(page_addr(pages));
    if addr == base_addr {
        add_descriptor(m, after, count.wrapping_sub(pages), old_ty);
        m.write(node + COUNT, pages);
        m.write(node + TYPE, ty);
        return node;
    }
    let lead = (addr.wrapping_sub(base_addr).wrapping_add(4095)) >> 12;
    add_descriptor(m, after, count.wrapping_sub(pages).wrapping_sub(lead), old_ty);
    let mid = add_descriptor(m, addr, pages, ty);
    let base_addr = page_addr(m.read(node + BASE));
    m.write(node + COUNT, addr.wrapping_sub(base_addr).wrapping_add(4095) >> 12);
    mid
}

/// Make the node holding `page` FreeMemory, then merge every run of neighbouring FreeMemory
/// nodes, contiguous or not. 1 when no node holds the page.
pub fn free_range<M: Heap>(m: &mut M, page: u32) -> u32 {
    let node = find_node(m, page_addr(page));
    if node == 0 {
        m.not_in_descriptor(page_addr(page));
        return 1;
    }
    m.write(node + TYPE, FREE_MEMORY);
    let mut cur = m.head();
    while cur != 0 {
        let mut next = m.read(cur + NEXT);
        if next != 0 && m.read(cur + TYPE) == FREE_MEMORY && m.read(next + TYPE) == FREE_MEMORY {
            loop {
                let sum = m.read(cur + COUNT).wrapping_add(m.read(next + COUNT));
                m.write(cur + COUNT, sum);
                let after = m.read(next + NEXT);
                m.write(cur + NEXT, after);
                m.free(next);
                next = m.read(cur + NEXT);
                if next == 0 || m.read(cur + TYPE) != FREE_MEMORY || m.read(next + TYPE) != FREE_MEMORY {
                    break;
                }
            }
        }
        cur = next;
    }
    0
}

/// First start: `create_initial` builds the FreeMemory, then the exception and parameter
/// blocks are cut out. A restart copies the list it finds in place into one array of nodes.
pub fn init<M: Heap>(m: &mut M, first_start: bool, create_initial: impl FnOnce(&mut M)) {
    if first_start {
        m.set_head(0);
        create_initial(m);
        split_type(m, 0x1000, 1, SYSTEM_PARAMETER_BLOCK);
        split_type(m, 0, 1, EXCEPTION_BLOCK);
        return;
    }
    let mut count = 0u32;
    let mut d = m.old_next(0);
    while d != 0 {
        count += 1;
        d = m.old_next(d);
    }
    let mut left = count * NODE_BYTES;
    let array = m.alloc(left);
    m.set_head(array);
    let mut node = array;
    let mut d = m.old_next(0);
    while d != 0 {
        for off in [TYPE, BASE, COUNT] {
            let v = m.read(d + off);
            m.write(node + off, v);
        }
        m.write(node + MAGIC, NODE_MAGIC);
        left -= NODE_BYTES;
        m.write(node + NEXT, if left != 0 { node + NODE_BYTES } else { 0 });
        d = m.old_next(d);
        node += NODE_BYTES;
    }
}

/// The firmware's heap, and the list a restart finds through the system parameter block.
#[cfg(target_arch = "mips")]
struct Firmware;

#[cfg(target_arch = "mips")]
impl Heap for Firmware {
    fn read(&self, a: u32) -> u32 {
        crate::be::Be::be(unsafe { (a as *const u32).read() })
    }
    fn write(&mut self, a: u32, v: u32) {
        unsafe { (a as *mut u32).write(crate::be::Be::be(v)) }
    }
    fn head(&self) -> u32 {
        *MEMORY_DESCRIPTOR_HEAD.get()
    }
    fn set_head(&mut self, v: u32) {
        *MEMORY_DESCRIPTOR_HEAD.get() = v;
    }
    fn alloc(&mut self, bytes: u32) -> u32 {
        crate::malloc_heap::malloc(bytes) as u32
    }
    fn free(&mut self, a: u32) {
        crate::malloc_heap::free(a as *mut u8);
    }
    fn not_in_descriptor(&mut self, addr: u32) {
        unsafe { crate::libc_stdio::printf_console(NOT_IN_DESCRIPTOR.as_ptr(), addr) };
    }
    fn old_next(&mut self, prev: u32) -> u32 {
        // ARCS vector entry 18, the pointer table the system parameter block names.
        let vector = crate::hw::r32(crate::spb_vectors_regs::SPB_BASE + 0x20);
        let entry = crate::hw::r32(vector + 18 * 4);
        let f: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(entry as usize) };
        f(prev)
    }
}

/// ARCS vector 18.
#[cfg(target_arch = "mips")]
#[allow(non_snake_case)]
pub extern "C" fn GetMemoryDescriptor(prev: u32) -> u32 {
    get_descriptor(&Firmware, prev)
}

/// The `index`th node of the firmware's own list, as `nth_descriptor` gives it.
#[cfg(all(target_arch = "mips", feature = "arcfw"))]
pub fn descriptor_at(index: u32) -> Option<[u32; 3]> {
    nth_descriptor(&Firmware, index)
}

#[cfg(target_arch = "mips")]
pub fn init_memory_descriptors() {
    let first = *crate::start::FIRST_START.get() != 0;
    init(&mut Firmware, first, |_| crate::memory_sizing::create_initial_free_memory());
}

#[cfg(target_arch = "mips")]
pub fn split_descriptor_type(addr: u32, pages: u32, ty: u32) -> u32 {
    split_type(&mut Firmware, addr, pages, ty)
}

/// SGI's second argument, the page count, is not used.
#[cfg(target_arch = "mips")]
pub fn free_descriptor_range(page: u32, _pages: u32) -> u32 {
    free_range(&mut Firmware, page)
}

#[cfg(target_arch = "mips")]
pub fn add_free_descriptor(addr: u32, pages: u32, ty: u32) -> u32 {
    add_descriptor(&mut Firmware, addr, pages, ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory_sizing::{free_memory_pages, size_from_banks};
    use std::collections::HashMap;

    /// Node memory and a bump heap; `old` is the descriptors a restart finds in place.
    #[derive(Default)]
    struct Arena {
        mem: HashMap<u32, u32>,
        head: u32,
        next_alloc: u32,
        freed: Vec<u32>,
        reported: Vec<u32>,
        old: Vec<[u32; 3]>,
        fail_allocs_after: Option<u32>,
        allocs: u32,
    }

    impl Arena {
        fn new() -> Self {
            Arena { next_alloc: 0x4000_0000, ..Default::default() }
        }
        fn at(heap: u32) -> Self {
            Arena { next_alloc: heap, ..Default::default() }
        }
        fn nodes(&self) -> String {
            let mut v = vec![];
            let mut n = self.head;
            while n != 0 {
                let w: Vec<_> = (0..5).map(|i| format!("{:x}", self.read(n + 4 * i))).collect();
                v.push(w.join(","));
                n = self.read(n + NEXT);
            }
            v.join(";")
        }
        fn list(&self) -> Vec<[u32; 3]> {
            let mut v = vec![];
            let mut n = self.head;
            while n != 0 {
                v.push([self.read(n), self.read(n + BASE), self.read(n + COUNT)]);
                n = self.read(n + NEXT);
            }
            v
        }
    }

    impl Heap for Arena {
        fn read(&self, a: u32) -> u32 {
            *self.mem.get(&a).unwrap_or(&0)
        }
        fn write(&mut self, a: u32, v: u32) {
            self.mem.insert(a, v);
        }
        fn head(&self) -> u32 {
            self.head
        }
        fn set_head(&mut self, v: u32) {
            self.head = v;
        }
        fn alloc(&mut self, bytes: u32) -> u32 {
            self.allocs += 1;
            if self.fail_allocs_after.is_some_and(|n| self.allocs > n) {
                return 0;
            }
            let a = self.next_alloc;
            self.next_alloc += bytes.max(NODE_BYTES);
            a
        }
        fn free(&mut self, a: u32) {
            self.freed.push(a);
        }
        fn not_in_descriptor(&mut self, addr: u32) {
            self.reported.push(addr);
        }
        fn old_next(&mut self, prev: u32) -> u32 {
            // Old descriptors are addressed as 0x100 + 12 * index.
            let i = if prev == 0 { 0 } else { (prev - 0x100) / 12 + 1 };
            if (i as usize) < self.old.len() {
                let a = 0x100 + 12 * i;
                for (k, v) in self.old[i as usize].iter().enumerate() {
                    self.mem.insert(a + 4 * k as u32, *v);
                }
                a
            } else {
                0
            }
        }
    }

    /// What `create_initial_free_memory` does for a 1 GB machine.
    fn initial(m: &mut Arena) {
        add_descriptor(m, 0x2000, 0x10000 - 2, FREE_MEMORY);
        add_descriptor(m, 0, 2, FREE_MEMORY);
    }

    fn started() -> Arena {
        let mut m = Arena::new();
        init(&mut m, true, initial);
        m
    }

    #[test]
    fn first_start_cuts_exception_and_parameter_blocks_out_of_the_first_two_pages() {
        let m = started();
        assert_eq!(
            m.list(),
            [[EXCEPTION_BLOCK, 0, 1], [SYSTEM_PARAMETER_BLOCK, 1, 1], [FREE_MEMORY, 2, 0xfffe]]
        );
        let first = m.head;
        assert_eq!(m.read(first + MAGIC), NODE_MAGIC);
    }

    #[test]
    fn firmware_ranges_split_out_of_the_free_list() {
        let mut m = started();
        split_type(&mut m, 0x100_0000, 0x100, FIRMWARE_PERMANENT);
        split_type(&mut m, 0x110_0000, 0x300, FIRMWARE_TEMPORARY);
        split_type(&mut m, 0xd5_0000, 0x2b0, FIRMWARE_TEMPORARY);
        assert_eq!(
            m.list()[2..],
            [
                [FREE_MEMORY, 2, 0xd4e],
                [FIRMWARE_TEMPORARY, 0xd50, 0x2b0],
                [FIRMWARE_PERMANENT, 0x1000, 0x100],
                [FIRMWARE_TEMPORARY, 0x1100, 0x300],
                [FREE_MEMORY, 0x1400, 0x10000 - 0x1400],
            ]
        );
    }

    #[test]
    fn the_nth_descriptor_walks_the_list_by_index() {
        let mut m = started();
        split_type(&mut m, 0xd5_0000, 0x2b0, FIRMWARE_TEMPORARY);
        assert_eq!(nth_descriptor(&m, 0), Some([EXCEPTION_BLOCK, 0, 1]));
        assert_eq!(nth_descriptor(&m, 3), Some([FIRMWARE_TEMPORARY, 0xd50, 0x2b0]));
        assert_eq!(nth_descriptor(&m, 4), Some([FREE_MEMORY, 0x1000, 0x10000 - 0x1000]));
        assert_eq!(nth_descriptor(&m, 5), None);
        assert_eq!(nth_descriptor(&Arena::new(), 0), None);
    }

    #[test]
    fn get_descriptor_walks_and_refuses_a_stranger() {
        let m = started();
        let a = get_descriptor(&m, 0);
        assert_eq!(a, m.head);
        let b = get_descriptor(&m, a);
        assert_eq!(m.read(b + BASE), 1);
        assert_eq!(get_descriptor(&m, 0x1234), 0);
    }

    #[test]
    fn split_outside_every_node_reports_the_address() {
        let mut m = started();
        assert_eq!(split_type(&mut m, 0x2000_0000, 1, LOADED_PROGRAM), 0);
        assert_eq!(m.reported, [0x2000_0000]);
        assert_eq!(free_range(&mut m, 0x20000), 1);
        assert_eq!(m.reported, [0x2000_0000, 0x2000_0000]);
    }

    #[test]
    fn insertion_keeps_base_order_at_front_middle_and_end() {
        let mut m = Arena::new();
        add_descriptor(&mut m, 0x5000, 1, LOADED_PROGRAM);
        add_descriptor(&mut m, 0x1000, 1, LOADED_PROGRAM);
        add_descriptor(&mut m, 0x9000, 1, LOADED_PROGRAM);
        add_descriptor(&mut m, 0x7000, 1, LOADED_PROGRAM);
        // A base inside a page rounds up.
        add_descriptor(&mut m, 0x2001, 1, BAD_MEMORY);
        let bases: Vec<u32> = m.list().iter().map(|d| d[1]).collect();
        assert_eq!(bases, [1, 3, 5, 7, 9]);
        assert_eq!(add_descriptor(&mut m, 0x3000, 0, BAD_MEMORY), 0);
    }

    #[test]
    fn failed_allocation_in_the_middle_cuts_the_list_short() {
        let mut m = Arena::new();
        add_descriptor(&mut m, 0x1000, 1, FREE_MEMORY);
        add_descriptor(&mut m, 0x9000, 1, FREE_MEMORY);
        m.fail_allocs_after = Some(m.allocs);
        assert_eq!(add_descriptor(&mut m, 0x5000, 1, FREE_MEMORY), 0);
        assert_eq!(m.list().len(), 1);
    }

    #[test]
    fn freeing_a_range_merges_neighbouring_free_nodes() {
        let mut m = started();
        split_type(&mut m, 0x100_0000, 0x100, FIRMWARE_PERMANENT);
        split_type(&mut m, 0xd5_0000, 0x2b0, FIRMWARE_TEMPORARY);
        assert_eq!(free_range(&mut m, 0xd50), 0);
        assert_eq!(
            m.list()[2..],
            [[FREE_MEMORY, 2, 0xd4e + 0x2b0], [FIRMWARE_PERMANENT, 0x1000, 0x100], [FREE_MEMORY, 0x1100, 0x10000 - 0x1100]]
        );
        assert_eq!(m.freed.len(), 1);
    }

    #[test]
    fn restart_copies_the_old_list_into_one_array() {
        let mut m = Arena::new();
        m.old = vec![[0, 0, 1], [1, 1, 1], [3, 2, 0xfffe]];
        init(&mut m, false, |_| panic!("not on a restart"));
        assert_eq!(m.list(), m.old);
        let a = m.head;
        assert_eq!(m.read(a + NEXT), a + NODE_BYTES);
        assert_eq!(m.read(a + 2 * NODE_BYTES + NEXT), 0);
        assert_eq!(m.read(a + 2 * NODE_BYTES + MAGIC), NODE_MAGIC);
    }

    fn hex(s: &str) -> u32 {
        u32::from_str_radix(s, 16).unwrap()
    }

    fn hex_list(s: &str) -> Vec<u32> {
        if s == "-" { vec![] } else { s.split(',').map(hex).collect() }
    }

    /// A run of random operations recorded from SGI's routines under an emulator with a bump
    /// heap: every result, freed node, printed address and the whole list must match.
    #[test]
    fn replays_the_stock_routines() {
        let mut m = Arena::at(0x8140_0000);
        let mut ops = 0;
        for line in include_str!("../tests/descriptors_stock.txt").lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            match w[0] {
                "banks" => {}
                "size" => {
                    let banks = [0x100, 0x104, 0x108, 0x10c, 0x110, 0x114, 0x118, 0x11c];
                    assert_eq!(size_from_banks(&banks), hex(w[1]));
                }
                "init" => init(&mut m, true, |m| {
                    let size = size_from_banks(&[0x100, 0x104, 0x108, 0x10c, 0x110, 0x114, 0x118, 0x11c]);
                    let pages = free_memory_pages(size.min(0x1000_0000));
                    add_descriptor(m, 0x2000, pages, FREE_MEMORY);
                    add_descriptor(m, 0, 2, FREE_MEMORY);
                }),
                "fwdesc" => {
                    split_type(&mut m, 0x100_0000, 0x100, FIRMWARE_PERMANENT);
                    split_type(&mut m, 0x110_0000, 0x300, FIRMWARE_TEMPORARY);
                    split_type(&mut m, 0xd5_0000, 0x2b0, FIRMWARE_TEMPORARY);
                }
                "list" => assert_eq!(m.nodes(), w.get(1).copied().unwrap_or(""), "after op {ops}"),
                kind => {
                    let (a, b, c) = (hex(w[1]), hex(w[2]), hex(w[3]));
                    m.fail_allocs_after = (w[4] != "-").then(|| m.allocs + w[4].parse::<u32>().unwrap());
                    m.freed.clear();
                    m.reported.clear();
                    let ret = match kind {
                        "split" => split_type(&mut m, a, b, c),
                        "add" => add_descriptor(&mut m, a, b, c),
                        _ => free_range(&mut m, a),
                    };
                    assert_eq!(ret, hex(w[5]), "{line}");
                    assert_eq!(m.freed.clone(), hex_list(w[6]), "{line}");
                    assert_eq!(m.reported, hex_list(w[7]), "{line}");
                    ops += 1;
                }
            }
        }
        assert!(ops >= 80);
    }
}
