//! DMA addresses (design 6). HEART is I/O coherent as far as anyone has shown (unknown after the
//! PROM), so the HAL flushes around DMA as the cache module says. The Bridge maps PCI `0x8000_0000`
//! and up to widget 8 through its 32-bit direct map, whose offset the firmware stage set so the
//! window reaches RAM from physical 0 (the emulator-only bank wrap, see `heart::bank`).
use crate::cache::KSEG0;
use mmio::Backend;

/// A bus-master address for RAM at physical `p`, or `None` if it is more than 2 GiB up the direct
/// map's window. Scatter/gather and common buffers must stay inside.
pub fn logical(p: u64) -> Option<u32> {
    (p < 1 << 31).then(|| bridge::PCI_DIRECT_BASE + p as u32)
}

/// Unmapped cached memory is physically contiguous from `va` whatever an MDL says.
fn unmapped_run(va: u32, want: u32) -> Option<(u64, u32)> {
    const KSEG0_END: u64 = KSEG0 as u64 + (1 << 29);
    let end = (va as u64 + want as u64).checked_sub(1)?;
    (KSEG0 as u64..KSEG0_END).contains(&(va as u64)).then_some(())?;
    (end < KSEG0_END).then(|| ((va - KSEG0) as u64, want))
}

/// The bus address and length of the run at `va`: its MDL's pages, through the direct map. `None` when `va` is not in the MDL or
/// the run lies outside the direct map's window.
pub fn map(m: &Mdl, va: u32, want: u32) -> Option<(u32, u32)> {
    map_run(m, va, want).and_then(|(p, n)| logical(p).map(|l| (l, n)))
}

/// `map` for the crash dump path, whose sense request passes an MDL that does not describe `va`: an unmapped cached
/// address outside the MDL is mapped by the address itself. Only a dump may do this; elsewhere it would hide an overrun.
pub fn map_crash_dump(m: &Mdl, va: u32, want: u32) -> Option<(u32, u32)> {
    let (p, n) = map_run(m, va, want).or_else(|| unmapped_run(va, want))?;
    logical(p).map(|l| (l, n))
}

pub fn read_direct_map<B: Backend>(b: &mut B, widget: u8) -> u32 {
    bridge::bridge32(b, widget, bridge::DIRECT_MAP)
}

pub use hal_common::dma::{map_registers, map_run, Mdl, PAGE};

/// The one bus-master adapter: a scatter/gather master needs no state, and slave DMA does not
/// exist on the Origin. Its address is all `HalGetAdapter` has to return.
#[repr(C)]
pub struct Adapter {
    pub magic: u32,
    pub map_registers: u32,
}

pub const ADAPTER_MAGIC: u32 = 0x4f52_4144; // "ORAD"

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn a_page_below_2_gib_is_at_0x80000000_plus_its_address() {
        assert_eq!(logical(0x0010_0000), Some(0x8010_0000));
        assert_eq!(logical(0x7fff_f000), Some(0xffff_f000));
        assert_eq!(logical(0x8000_0000), None);
    }

    fn mdl(offset: u32, count: u32, pages: &[u32]) -> Mdl<'_> {
        Mdl { start_va: 0x80a3_b000, byte_offset: offset, byte_count: count, pages }
    }

    #[test]
    fn outside_a_dump_an_address_the_mdl_does_not_cover_is_refused_even_in_unmapped_memory() {
        // a driver that overruns its buffer must stop the machine, not DMA to whatever lies there
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x80a4_0000, 0x12), None);
    }

    #[test]
    fn in_a_dump_an_unmapped_address_the_mdl_does_not_cover_is_mapped_by_the_address_itself() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map_crash_dump(&m, 0x80a4_0000, 0x12), Some((0x80a4_0000, 0x12)));
    }

    #[test]
    fn a_dump_still_maps_an_address_the_mdl_covers_through_the_mdl() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map_crash_dump(&m, 0x80a3_b008, 0x12), Some((0x8010_0008, 0x12)));
    }

    #[test]
    fn an_address_outside_the_mdl_that_is_not_unmapped_memory_is_refused_in_a_dump() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map_crash_dump(&m, 0x0050_0000, 0x12), None);
        assert_eq!(map_crash_dump(&m, 0xc000_1000, 0x12), None, "mapped kernel space needs its MDL");
        assert_eq!(map_crash_dump(&m, 0x9fff_fff8, 0x12), None, "a run off the end of KSEG0");
    }

    #[test]
    fn the_register_is_read_from_the_bridge() {
        let mut r = Recorder::new();
        r.regs.insert(0x1f00_0080, 0x80_0008);
        assert_eq!(read_direct_map(&mut r, 15), 0x80_0008);
    }
}
