//! DMA addresses (design 6). HEART is I/O coherent as far as anyone has shown (unknown after the
//! PROM), so the HAL flushes around DMA as the cache module says. The Bridge maps PCI `0x8000_0000`
//! and up to widget 8 through its 32-bit direct map, whose offset the firmware stage set so the
//! window reaches RAM from physical 0 (the emulator-only bank wrap, see `heart::bank`).
use mmio::Backend;

/// A bus-master address for RAM at physical `p`, or `None` if it is more than 2 GiB up the direct
/// map's window. Scatter/gather and common buffers must stay inside.
pub fn logical(p: u64) -> Option<u32> {
    (p < 1 << 31).then(|| bridge::PCI_DIRECT_BASE + p as u32)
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

    #[test]
    fn the_register_is_read_from_the_bridge() {
        let mut r = Recorder::new();
        r.regs.insert(0x1f00_0080, 0x80_0008);
        assert_eq!(read_direct_map(&mut r, 15), 0x80_0008);
    }
}
