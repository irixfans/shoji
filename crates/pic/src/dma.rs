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

/// The translated 32-bit window: PCI `0x4000_0000` upward, one entry per page. Bit 29 of a translated address would select byte
/// swap, which is only honoured for a device whose Device register has bit 19 set; the HAL leaves it clear.
pub const PCI_TRANSLATED_BASE: u32 = 0x4000_0000;
/// The internal translation RAM: 1024 eight-byte entries at this offset into each head.
pub const ATE_RAM: u64 = 0x1_0000;
pub const ATE_ENTRIES: u32 = 1024;
pub const ATE_PAGE: u32 = 4096;
const ATE_VALID: u64 = 1;
const ATE_COHERENT: u64 = 2;
const ATE_WIDGET_SHIFT: u32 = 8;
const ATE_ADDRESS: u64 = 0xffff_ffff_f000;

/// A translation entry for the page at `phys`, aimed at crossbar widget `widget` (the Bedrock): valid and coherent, address
/// bits 47:12, widget in 11:8. The widget field width is inferred from the address starting at bit 12.
pub fn ate(phys: u64, widget: u8) -> u64 {
    phys & ATE_ADDRESS | (widget as u64 & 0xf) << ATE_WIDGET_SHIFT | ATE_COHERENT | ATE_VALID
}

/// The bus address of byte `offset` of entry `index`'s page.
pub const fn translated_pci(index: u32, offset: u32) -> u32 {
    PCI_TRANSLATED_BASE + index * ATE_PAGE + offset
}

impl crate::Head {
    /// Writes translation entry `index` of this head (0 clears it).
    pub fn set_ate<B: mmio::Io>(self, b: &mut B, index: u32, entry: u64) {
        self.write(b, ATE_RAM + 8 * index as u64, entry);
    }

    /// Reads translation entry `index` back; the read follows the write in order, so it also waits for it.
    pub fn read_ate<B: mmio::Io>(self, b: &mut B, index: u32) -> u64 {
        self.read(b, ATE_RAM + 8 * index as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Head;
    use mmio::rec::Recorder;

    #[test]
    fn an_entry_holds_the_page_address_the_widget_and_the_valid_and_coherent_bits() {
        assert_eq!(ate(0x1_8000_1234, 0xa), 0x1_8000_1000 | 0xa00 | 3);
        assert_eq!(ate(0, 0) & 3, 3);
        assert_eq!(translated_pci(5, 0x234), 0x4000_5234);
    }

    #[test]
    fn an_entry_is_written_at_its_slot_of_the_heads_translation_ram() {
        let mut r = Recorder::new();
        let head = Head::new(15, 1);
        head.set_ate(&mut r, 7, ate(0x9000_0000, 10));
        assert_eq!(r.io_writes(), [(head.base() + ATE_RAM + 56, 8, ate(0x9000_0000, 10))]);
    }
}
