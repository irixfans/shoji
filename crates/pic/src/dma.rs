//! The 32-bit direct DMA window: PCI `0x8000_0000` to `0xffff_ffff` reaches the node's memory
//! from the direct-map register's offset. It does not exist in PCI-X mode (SGI's SN2 Linux and
//! IRIX both return no 32-bit window there).
use crate::{BusMode, DIRECT_ADD_512MB, DIRECT_OFFSET, PCI_DIRECT_BASE};

/// The RAM address PCI `0x8000_0000` reaches.
pub fn direct_base(direct_map: u64) -> u64 {
    let off = (direct_map & DIRECT_OFFSET) << 31;
    if direct_map & DIRECT_OFFSET == 0 && direct_map & DIRECT_ADD_512MB != 0 { off + (512 << 20) } else { off }
}

/// The bus address of RAM at `phys`, or `None` outside the window or on a PCI-X head.
pub fn logical(phys: u64, direct_map: u64, mode: BusMode) -> Option<u32> {
    if mode == BusMode::PciX {
        return None;
    }
    let rel = phys.checked_sub(direct_base(direct_map))?;
    (rel < 1 << 31).then(|| PCI_DIRECT_BASE + rel as u32)
}
