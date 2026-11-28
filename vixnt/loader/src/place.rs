//! Where the loader puts images. Free memory is what the PROM's descriptor list calls free; images are written and run
//! through their KSEG0 address (0x80000000 | physical), so a page is only used if the PROM's page tables map that alias.
use crate::arc;

pub const KSEG0: u32 = 0x8000_0000;
pub const PAGE: u32 = 4096;
/// Pages of the KSEG0 alias the PROM maps: 32 MB (observed on the model, spec appendix C); `alias_mapped` checks it.
const ALIAS_PAGES: u32 = 0x2000;
/// First fit starts at the loader's own base (0x300000), above the PROM's low-memory areas.
const FIT_FROM: u32 = 0x300;
/// Free memory between the kernel's base and 16 MB: XP builds its initial pool above the highest page the loader used, so images
/// go above 16 MB instead (as SGI's loader does) once the space below the kernel is full.
const POOL_ZONE: (u32, u32) = (0x400, 0x1000);
const MAX_RUNS: usize = 32;
const MAX_TAKEN: usize = 64;

/// The loader's number for free memory; 7 is ARC's "free contiguous", which the PROM does not use (spec section 4).
fn is_free(kind: u32) -> bool {
    kind == 2 || kind == 7
}

/// Free page runs (`start`, `end` in pages), and what the loader has taken from them.
pub struct Placer {
    runs: [(u32, u32); MAX_RUNS],
    nruns: usize,
    /// (first page, end page, memory descriptor type)
    taken: [(u32, u32, u32); MAX_TAKEN],
    ntaken: usize,
}

impl Placer {
    /// Read the PROM's list: free descriptors, merged where they touch, cut at the end of the alias window.
    pub fn new() -> Self {
        let mut p = Placer { runs: [(0, 0); MAX_RUNS], nruns: 0, taken: [(0, 0, 0); MAX_TAKEN], ntaken: 0 };
        for d in arc::memory_descriptors().filter(|d| is_free(d.kind)) {
            let (start, end) = (d.base_page.min(ALIAS_PAGES), d.base_page.saturating_add(d.pages).min(ALIAS_PAGES));
            if start == end {
                continue;
            }
            match p.runs[..p.nruns].last_mut() {
                Some(last) if last.1 == start => last.1 = end,
                _ if p.nruns < MAX_RUNS => {
                    p.runs[p.nruns] = (start, end);
                    p.nruns += 1;
                }
                _ => {}
            }
        }
        p
    }

    /// What has been allocated: first page, page count, descriptor type; in the order it was taken.
    pub fn allocations(&self) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
        self.taken[..self.ntaken].iter().map(|t| (t.0, t.1 - t.0, t.2))
    }

    pub fn runs(&self) -> &[(u32, u32)] {
        &self.runs[..self.nruns]
    }

    fn taken_overlap(&self, start: u32, end: u32) -> Option<u32> {
        self.taken[..self.ntaken].iter().find(|t| t.0 < end && start < t.1).map(|t| t.1)
    }

    pub fn fits(&self, start: u32, pages: u32) -> bool {
        let end = start + pages;
        self.runs().iter().any(|r| r.0 <= start && end <= r.1) && self.taken_overlap(start, end).is_none()
    }

    fn first_fit(&self, pages: u32, avoid_zone: bool) -> Option<u32> {
        for r in self.runs() {
            let mut s = r.0.max(FIT_FROM);
            while s + pages <= r.1 {
                if avoid_zone && s < POOL_ZONE.1 && POOL_ZONE.0 < s + pages {
                    s = POOL_ZONE.1;
                    continue;
                }
                match self.taken_overlap(s, s + pages) {
                    Some(next) => s = next,
                    None => return Some(s),
                }
            }
        }
        None
    }

    /// `pages` pages of descriptor type `kind`, as a first page number: at `preferred` if that range is free, else the first
    /// free range above `FIT_FROM`.
    pub fn alloc(&mut self, preferred: u32, pages: u32, kind: u32) -> Option<u32> {
        if self.ntaken == MAX_TAKEN {
            return None;
        }
        let start = if self.fits(preferred, pages) {
            preferred
        } else {
            // outside the pool zone first, inside it only when nothing else is left
            self.first_fit(pages, true).or_else(|| self.first_fit(pages, false))?
        };
        self.taken[self.ntaken] = (start, start + pages, kind);
        self.ntaken += 1;
        Some(start)
    }
}

/// True if the PROM's page tables map each page of `pages` from `first` at its KSEG0 alias, writable, to that very frame.
/// The tables are read through the identity map the PROM keeps of low memory.
pub fn alias_mapped(first: u32, pages: u32) -> bool {
    let cr3: u32;
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack)) };
    let entry = |table: u32, i: u32| unsafe { core::ptr::read_volatile((table as *const u32).add(i as usize)) };
    (first..first + pages).all(|page| {
        let va = KSEG0 + page * PAGE;
        let pde = entry(cr3 & !0xfff, va >> 22);
        // CR4.PSE is clear at entry, so a directory entry always names a page table
        if pde & 3 != 3 || pde & 0x80 != 0 {
            return false;
        }
        let pte = entry(pde & !0xfff, (va >> 12) & 0x3ff);
        pte & 3 == 3 && pte & !0xfff == page * PAGE
    })
}
