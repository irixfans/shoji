//! DMA addresses (design 4.7). The Origin is cache coherent, so there is no cache work here
//! (see `cache::DMA_COHERENCY`); Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit
//! direct map, whose offset the firmware set.
use crate::platform::Platform;
use mmio::Backend;

/// Direct map register fields (Bridge spec Table 36): bit 17 adds 512 MiB when the offset is
/// zero (it resets set); bits 16:0 are the RAM offset in 2 GiB units.
const DIRECT_ADD_512MB: u32 = 1 << 17;
const DIRECT_OFFSET: u32 = 0x1ffff;
const GIB2_SHIFT: u32 = 31;

/// RAM address that PCI address 0x8000_0000 reaches.
pub fn direct_base(reg: u32) -> u64 {
    let off = ((reg & DIRECT_OFFSET) as u64) << GIB2_SHIFT;
    if reg & DIRECT_OFFSET == 0 && reg & DIRECT_ADD_512MB != 0 { off + (512 << 20) } else { off }
}

/// A bus-master address for RAM at physical `p`, or `None` if it is below the direct map's
/// base or more than 2 GiB above it. Scatter/gather and common buffers must stay inside.
pub fn logical(p: u64, direct_reg: u32) -> Option<u32> {
    let rel = p.checked_sub(direct_base(direct_reg))?;
    (rel < 1 << 31).then(|| bridge::PCI_DIRECT_BASE + rel as u32)
}

/// The direct map register of the PCI head (a PIC's is 64 bits wide; the fields used are in the low word).
pub fn read_direct_map<B: Backend>(b: &mut B, p: &Platform) -> u32 {
    if p.board.is_pic() {
        pic::Head::new(p.bridge_widget, 0).read(b, pic::DIRECT_MAP) as u32
    } else {
        bridge::bridge32(b, p.bridge_widget, bridge::DIRECT_MAP)
    }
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
    fn a_page_below_2_gib_is_at_0x80000000_plus_its_address_when_the_offset_is_zero() {
        assert_eq!(logical(0x0010_0000, 0), Some(0x8010_0000));
        assert_eq!(logical(0x7fff_f000, 0), Some(0xffff_f000));
        assert_eq!(logical(0x8000_0000, 0), None);
    }

    #[test]
    fn the_reset_value_adds_512_mib() {
        assert_eq!(direct_base(1 << 17), 512 << 20);
        assert_eq!(logical(0x2000_0000, 1 << 17), Some(0x8000_0000));
        assert_eq!(logical(0x1fff_f000, 1 << 17), None, "RAM below the base is unreachable");
        assert_eq!(logical(0x0010_0000, 1 << 17), None);
    }

    #[test]
    fn a_nonzero_offset_replaces_the_512_mib() {
        assert_eq!(direct_base((1 << 17) | 1), 1 << 31);
        assert_eq!(logical(0x8000_1000, 1), Some(0x8000_1000));
    }

    #[test]
    fn the_register_is_read_from_the_bridge_or_the_pics_first_head() {
        let mut r = Recorder::new();
        r.regs.insert(0x0800_0080, 0x1_0000 | 7);
        let xbridge = Platform { bridge_widget: 8, ..Platform::ORIGIN300 };
        assert_eq!(read_direct_map(&mut r, &xbridge), 0x1_0007);
        r.regs.insert(0x0f00_0080, 0x2_0001);
        r.regs.insert(0x0f80_0080, 0x1_0000);
        let pic = Platform { board: crate::platform::Board::Origin350, bridge_widget: 15, ..Platform::ORIGIN300 };
        assert_eq!(read_direct_map(&mut r, &pic), 0x2_0001, "head 0's");
    }

}
