//! The ARC memory descriptor list, with ARC 1.2 type numbers (not SGI's, whose "free" is NT's "bad").
pub const EXCEPTION_BLOCK: u32 = 0;
pub const SYSTEM_PARAMETER_BLOCK: u32 = 1;
pub const FREE_MEMORY: u32 = 2;
pub const LOADED_PROGRAM: u32 = 4;
pub const FIRMWARE_TEMPORARY: u32 = 5;
pub const FIRMWARE_PERMANENT: u32 = 6;

/// What a machine offers by default: the first 256 MiB of RAM.
pub const RAM_CAP_PAGES: u32 = 256 << 8;
/// The most NT can use through KSEG0 (512 MiB); RAM above it is unknown ground and never offered.
pub const KSEG0_CAP_PAGES: u32 = 512 << 8;
const MAX: usize = 24;

/// MEMORY_DESCRIPTOR: type, base page, page count (4 KiB pages).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desc {
    pub typ: u32,
    pub base: u32,
    pub pages: u32,
}

const EMPTY: Desc = Desc { typ: 0, base: 0, pages: 0 };

/// The machine's fixed regions (sorted, not overlapping, first page 0) and RAM size; everything
/// between them is free.
pub struct MemMap {
    list: [Desc; MAX],
    n: usize,
    /// Guest address of `list`, set by `link`.
    base: u32,
}

impl MemMap {
    pub const fn new() -> MemMap {
        MemMap { list: [EMPTY; MAX], n: 0, base: 0 }
    }

    /// Fix the guest address of this structure, for the pointers `next` returns.
    pub fn link(&mut self, self_addr: u32) {
        self.base = self_addr + core::mem::offset_of!(MemMap, list) as u32;
    }

    /// Rebuild: RAM past `cap_pages` is not offered; `fixed` is `(first page, end page, type)`; `loaded` the pages a program was loaded
    /// into, which carve out of free memory; `extra` is `(first page, pages)` of RAM far above the
    /// rest (another node's), all free.
    pub fn rebuild(&mut self, ram_pages: u32, cap_pages: u32, fixed: &[(u32, u32, u32)], loaded: Option<(u32, u32)>, extra: (u32, u32)) {
        self.n = 0;
        let end = ram_pages.min(cap_pages);
        let mut at = 0;
        for &(lo, hi, typ) in fixed {
            if lo > at {
                self.free(at, lo, loaded);
            }
            self.push(typ, lo, hi);
            at = hi;
        }
        if end > at {
            self.free(at, end, loaded);
        }
        if extra.1 > 0 && extra.0 >= end {
            self.push(FREE_MEMORY, extra.0, extra.0 + extra.1);
        }
    }

    fn free(&mut self, lo: u32, hi: u32, loaded: Option<(u32, u32)>) {
        match loaded {
            Some((a, b)) if a < hi && b > lo => {
                let (a, b) = (a.max(lo), b.min(hi));
                self.push(FREE_MEMORY, lo, a);
                self.push(LOADED_PROGRAM, a, b);
                self.push(FREE_MEMORY, b, hi);
            }
            _ => self.push(FREE_MEMORY, lo, hi),
        }
    }

    fn push(&mut self, typ: u32, lo: u32, hi: u32) {
        if hi > lo && self.n < MAX {
            self.list[self.n] = Desc { typ, base: lo, pages: hi - lo };
            self.n += 1;
        }
    }

    pub fn list(&self) -> &[Desc] {
        &self.list[..self.n]
    }

    /// GetMemoryDescriptor: null starts, a descriptor continues, the last returns null.
    pub fn next(&self, cur: u32) -> u32 {
        let size = core::mem::size_of::<Desc>() as u32;
        let i = if cur == 0 {
            0
        } else if cur >= self.base && (cur - self.base) % size == 0 {
            (cur - self.base) / size + 1
        } else {
            return 0;
        };
        if (i as usize) < self.n { self.base + i * size } else { 0 }
    }
}

impl Default for MemMap {
    fn default() -> Self {
        MemMap::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXED: &[(u32, u32, u32)] = &[(0, 1, EXCEPTION_BLOCK), (1, 2, SYSTEM_PARAMETER_BLOCK), (2, 0x60, FIRMWARE_TEMPORARY), (0x7f00, 0x8000, FIRMWARE_PERMANENT)];

    #[test]
    fn gaps_are_free_memory_in_arc_numbers() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0, 0));
        assert_eq!(m.list()[3], Desc { typ: FREE_MEMORY, base: 0x60, pages: 0x7f00 - 0x60 });
        assert_eq!(m.list()[4].typ, FIRMWARE_PERMANENT);
    }

    #[test]
    fn a_loaded_program_splits_the_free_block() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, Some((0x600, 0x700)), (0, 0));
        let t: [u32; 7] = core::array::from_fn(|i| m.list()[i].typ);
        assert_eq!(t, [0, 1, 5, 2, 4, 2, 6]);
        assert_eq!(m.list()[4], Desc { typ: LOADED_PROGRAM, base: 0x600, pages: 0x100 });
    }

    #[test]
    fn ram_past_256_mib_is_not_offered() {
        let mut m = MemMap::new();
        m.rebuild(0x10_0000, RAM_CAP_PAGES, &FIXED[..3], None, (0, 0));
        assert_eq!(m.list().last().unwrap().base + m.list().last().unwrap().pages, RAM_CAP_PAGES);
    }

    #[test]
    fn the_cap_is_a_parameter_and_a_larger_one_describes_more_ram() {
        let mut m = MemMap::new();
        m.rebuild(0x10_0000, KSEG0_CAP_PAGES, &FIXED[..3], None, (0, 0));
        let last = m.list().last().unwrap();
        assert_eq!((last.typ, last.base + last.pages), (FREE_MEMORY, KSEG0_CAP_PAGES));
        m.rebuild(0x10_0000, RAM_CAP_PAGES, &FIXED[..3], None, (0, 0));
        let last = m.list().last().unwrap();
        assert_eq!(last.base + last.pages, RAM_CAP_PAGES, "the default cap is unchanged");
    }

    #[test]
    fn ram_below_the_cap_is_all_described() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, KSEG0_CAP_PAGES, &FIXED[..3], None, (0, 0));
        let last = m.list().last().unwrap();
        assert_eq!(last.base + last.pages, 0x8000);
    }

    #[test]
    fn another_nodes_ram_is_free_memory_after_the_first_nodes() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0x10_0000, 0x8000));
        assert_eq!(*m.list().last().unwrap(), Desc { typ: FREE_MEMORY, base: 0x10_0000, pages: 0x8000 });
        assert_eq!(m.list().len(), 6);
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0x4000, 0x8000));
        assert_eq!(m.list().len(), 5, "a block that overlaps the first is not offered");
    }

    #[test]
    fn next_walks_the_list_and_refuses_a_foreign_pointer() {
        let mut m = MemMap::new();
        m.rebuild(0x8000, RAM_CAP_PAGES, FIXED, None, (0, 0));
        m.link(0x8000_2000);
        let a = m.next(0);
        assert_eq!(a, m.base);
        assert_eq!(m.next(a), m.base + 12);
        assert_eq!(m.next(a + 1), 0);
        let mut c = a;
        let mut k = 0;
        while c != 0 {
            c = m.next(c);
            k += 1;
        }
        assert_eq!(k, m.list().len());
    }
}
