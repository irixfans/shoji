//! DMA adapters and transfer maps (design 4.7). The HPC3 masters physical memory, so a map is the
//! physical run behind a virtual address and there are no map registers to hand out.
use hal_common::dma::{map_run, Mdl};

pub const ADAPTER_MAGIC: u32 = 0x4950_3232; // "IP22"
const ADAPTERS: usize = 16;

/// What `HalGetAdapter` returns: the map registers it reported, which bound the crash dump's ask.
#[repr(C)]
pub struct Adapter {
    pub magic: u32,
    pub count: u32,
}

pub struct Adapters {
    slots: [Adapter; ADAPTERS],
}

impl Adapters {
    pub const fn new() -> Adapters {
        Adapters { slots: [const { Adapter { magic: 0, count: 0 } }; ADAPTERS] }
    }

    /// An adapter reporting `count` registers. Adapters hold no state, so drivers asking for the same count share one.
    pub fn get(&mut self, count: u32) -> Option<&mut Adapter> {
        let at = self.slots.iter().position(|a| a.magic == ADAPTER_MAGIC && a.count == count).or_else(|| self.slots.iter().position(|a| a.magic == 0))?;
        self.slots[at] = Adapter { magic: ADAPTER_MAGIC, count };
        Some(&mut self.slots[at])
    }

    /// The adapter at `p`, if `p` is one of ours: the crash dump path must not trust a pointer inside a bug check.
    pub fn lookup(&self, p: *const Adapter) -> Option<&Adapter> {
        self.slots.iter().find(|a| core::ptr::eq(*a, p)).filter(|a| a.magic == ADAPTER_MAGIC)
    }
}

/// Registers the crash dump may use: what it asked for, held to what its adapter reported; 0 for no adapter of ours.
pub fn dump_registers(adapter: Option<&Adapter>, wanted: u32) -> u32 {
    adapter.map_or(0, |a| wanted.min(a.count))
}

/// How the physical run was found.
#[derive(Debug, PartialEq, Eq)]
pub enum How {
    Mdl,
    /// An address in KSEG0 (cached) or KSEG1 that is its own physical address, outside the MDL.
    Kseg0,
    Kseg1,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    pub phys: u64,
    pub len: u32,
    pub how: How,
}

const KSEG0: u32 = 0x8000_0000;
const KSEG1: u32 = 0xa000_0000;
const KSEG2: u32 = 0xc000_0000;
/// KSEG0 and KSEG1 each map the low 512 MiB.
const KSEG_PHYS: u32 = (1 << 29) - 1;

/// The physical run at `va` for `IoMapTransfer`. The crash dump's sense request passes an MDL that does not
/// describe `va`, so for a dump alone an unmapped address outside the MDL is its own physical address; elsewhere
/// that would hide a driver overrunning its buffer.
pub fn map(m: &Mdl, va: u32, want: u32, dump: bool) -> Option<Run> {
    // diskdump.sys passes `StartVa` plus the bytes already mapped and leaves the MDL's offset out
    let start_va = if dump { m.start_va.wrapping_sub(m.byte_offset) } else { m.start_va };
    if let Some((phys, len)) = map_run(&Mdl { start_va, ..*m }, va, want) {
        return Some(Run { phys, len, how: How::Mdl });
    }
    let end = va.checked_add(want.checked_sub(1)?)?;
    let how = match (va, end) {
        (KSEG0..KSEG1, ..KSEG1) => How::Kseg0,
        (KSEG1..KSEG2, ..KSEG2) => How::Kseg1,
        _ => return None,
    };
    dump.then_some(Run { phys: (va & KSEG_PHYS) as u64, len: want, how })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mdl(offset: u32, count: u32, pages: &[u32]) -> Mdl<'_> {
        Mdl { start_va: 0x0040_0000, byte_offset: offset, byte_count: count, pages }
    }

    #[test]
    fn a_run_inside_the_mdl_is_its_physical_page() {
        let m = mdl(0x10, 0x2000, &[0x100, 0x101, 0x102]);
        assert_eq!(map(&m, 0x0040_0010, 0x2000, false), Some(Run { phys: 0x10_0010, len: 0x2000, how: How::Mdl }));
    }

    #[test]
    fn outside_a_dump_an_address_the_mdl_does_not_cover_is_refused_even_in_unmapped_memory() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x80a3_b000, 0x12, false), None);
        assert_eq!(map(&m, 0xa0a3_b000, 0x12, false), None);
    }

    #[test]
    fn in_a_dump_an_unmapped_address_the_mdl_does_not_cover_is_its_own_physical_address() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x80a3_b000, 0x12, true), Some(Run { phys: 0xa3_b000, len: 0x12, how: How::Kseg0 }));
        assert_eq!(map(&m, 0xa0a3_b000, 0x12, true), Some(Run { phys: 0xa3_b000, len: 0x12, how: How::Kseg1 }));
    }

    #[test]
    fn a_dump_counts_from_the_mdls_start_whatever_its_offset() {
        // the write NT made after a piece of the pagefile that ends inside a page: its MDL's StartVa has the offset in it already
        let pages: [u32; 8] = core::array::from_fn(|i| 0x216f + i as u32);
        let m = Mdl { start_va: 0x0208_1c00, byte_offset: 0xc00, byte_count: 0x7400, pages: &pages };
        assert_eq!(map(&m, 0x0208_1c00, 0x7400, true), Some(Run { phys: 0x0216_fc00, len: 0x7400, how: How::Mdl }));
        // a transfer in two runs
        let m = Mdl { start_va: 0, byte_offset: 0xc00, byte_count: 0x1400, pages: &[0x100, 0x205, 0x206] };
        assert_eq!(map(&m, 0, 0x1400, true), Some(Run { phys: 0x10_0c00, len: 0x400, how: How::Mdl }));
        assert_eq!(map(&m, 0x400, 0x1000, true), Some(Run { phys: 0x20_5000, len: 0x1000, how: How::Mdl }));
        assert_eq!(map(&m, 0, 0x1400, false), None, "outside a dump that is before the buffer");
    }

    #[test]
    fn a_dump_still_needs_its_mdl_for_user_and_mapped_addresses() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x0050_0000, 0x12, true), None);
        assert_eq!(map(&m, 0xc000_1000, 0x12, true), None);
        assert_eq!(map(&m, 0x80a3_b000, 0, true), None, "an empty run maps nothing");
    }

    #[test]
    fn a_dump_run_may_not_cross_out_of_its_segment() {
        let m = mdl(0, 0x10, &[0x100]);
        assert!(map(&m, 0x9fff_f000, 0x1000, true).is_some());
        assert_eq!(map(&m, 0x9fff_f000, 0x1001, true), None);
        assert_eq!(map(&m, 0xbfff_f000, 0x1001, true), None);
        assert_eq!(map(&m, 0xffff_fff0, 0x20, true), None, "no wrap past the top");
    }

    #[test]
    fn adapters_with_the_same_count_are_one_and_others_get_their_own() {
        let mut p = Adapters::new();
        let a = p.get(18).map(|a| a as *const Adapter).unwrap();
        assert_eq!(p.get(18).map(|a| a as *const Adapter), Some(a));
        assert_ne!(p.get(34).map(|a| a as *const Adapter), Some(a));
        assert_eq!(p.lookup(a).map(|a| a.count), Some(18));
    }

    #[test]
    fn the_pool_refuses_when_every_slot_has_a_different_count() {
        let mut p = Adapters::new();
        for n in 0..ADAPTERS as u32 {
            assert!(p.get(n + 1).is_some());
        }
        assert!(p.get(100).is_none());
        assert!(p.get(3).is_some(), "an existing count still finds its adapter");
    }

    #[test]
    fn a_pointer_that_is_not_one_of_our_adapters_is_not_looked_up() {
        let mut p = Adapters::new();
        let live = p.get(8).map(|a| a as *const Adapter).unwrap();
        let foreign = Adapter { magic: ADAPTER_MAGIC, count: 99 };
        assert!(p.lookup(&foreign).is_none());
        assert!(p.lookup(core::ptr::null()).is_none());
        assert!(p.lookup(live).is_some());
        let unused = &p.slots[ADAPTERS - 1] as *const Adapter;
        assert!(p.lookup(unused).is_none(), "a slot no HalGetAdapter returned has no magic");
    }

    #[test]
    fn the_dump_gets_what_it_asked_for_up_to_the_adapters_count() {
        let a = Adapter { magic: ADAPTER_MAGIC, count: 16 };
        assert_eq!(dump_registers(Some(&a), 8), 8);
        assert_eq!(dump_registers(Some(&a), 64), 16);
        assert_eq!(dump_registers(Some(&a), 0), 0);
        assert_eq!(dump_registers(None, 8), 0);
    }
}
