//! DMA addresses (design 4.7). The Origin is cache coherent, so there is no cache work here
//! (see `cache::DMA_COHERENCY`); Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit
//! direct map, whose offset the firmware set.
use crate::cache::KSEG0;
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

/// The bus address of the run of `len` bytes at `p`, if the whole run is inside the direct window.
pub fn reachable(p: u64, len: u32, direct_reg: u32) -> Option<u32> {
    let first = logical(p, direct_reg)?;
    logical(p + len.saturating_sub(1) as u64, direct_reg).map(|_| first)
}

/// The crossbar widget the direct map aims at (bits 23:20), which a translation entry names too.
pub fn bedrock_widget(direct_reg: u32) -> u8 {
    (direct_reg >> 20 & 0xf) as u8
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
/// The adapter for a master that asked for 64-bit addresses: `IoMapTransfer` gives it a 64-bit direct address.
pub const ADAPTER64_MAGIC: u32 = u32::from_be_bytes(*b"ORA6");

/// Whether `desc` asks for 64-bit addresses: NT 4's `DEVICE_DESCRIPTION` has no such field, and the byte its header calls `Reserved1`
/// ("must be false") is the one later NT versions name `Dma64BitAddresses`. A driver that leaves it false keeps the 32-bit adapter.
pub const fn wants_64_bit(reserved1: u8) -> bool {
    reserved1 != 0
}

/// A bus address for RAM at physical `p` in the PIC's and the XBridge's 64-bit direct window: the target widget in bits 63:60 over the 48-bit
/// crosstalk address, which for memory is the physical address unchanged (established as the drivers' declaration, chips `devices/pic/README.md`
/// "DMA address attributes"). Bits 59:55 (prefetch, precise, virtual channel, barrier, swap) stay clear: their effect on a little-endian
/// transfer is unknown. `None` above 48 bits.
pub const fn logical64(p: u64, widget: u8) -> Option<u64> {
    if p >> 48 != 0 {
        return None;
    }
    Some((widget as u64 & 0xf) << 60 | p)
}

/// Map registers the crash dump path may use: no more than `HalGetAdapter` reported for the adapter, and none for an
/// adapter that was never handed out. The direct map needs no entries, so this is bookkeeping for the kernel's dump driver.
pub fn crash_dump_registers(a: &Adapter, wanted: u32) -> Option<u32> {
    (a.magic == ADAPTER_MAGIC || a.magic == ADAPTER64_MAGIC).then(|| wanted.min(a.map_registers)).filter(|&n| n != 0)
}

/// Unmapped cached memory is physically contiguous from `va` whatever an MDL says.
fn unmapped_run(va: u32, want: u32) -> Option<(u64, u32)> {
    const KSEG0_END: u64 = KSEG0 as u64 + (1 << 29);
    let end = (va as u64 + want as u64).checked_sub(1)?;
    (KSEG0 as u64..KSEG0_END).contains(&(va as u64)).then_some(())?;
    (end < KSEG0_END).then(|| ((va - KSEG0) as u64, want))
}

/// `IoMapTransfer`'s run: the MDL's own, or in a crash dump, for a `va` its MDL does not describe, an unmapped cached address
/// by itself. Elsewhere a miss stays a miss so an overrun is not turned into DMA.
pub fn transfer_run(m: &Mdl, va: u32, want: u32, crash_dump: bool) -> Option<(u64, u32)> {
    if !crash_dump {
        return map_run(m, va, want);
    }
    // diskdump.sys passes `StartVa` plus the bytes already mapped and leaves the MDL's offset out
    let from_start = Mdl { start_va: m.start_va.wrapping_sub(m.byte_offset), ..*m };
    map_run(&from_start, va, want).or_else(|| unmapped_run(va, want))
}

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
    fn a_run_is_reachable_only_if_both_ends_are_inside_the_window() {
        assert_eq!(reachable(0x7fff_f000, 0x1000, 0), Some(0xffff_f000));
        assert_eq!(reachable(0x7fff_f000, 0x2000, 0), None, "it runs off the top");
        assert_eq!(reachable(0x8000_0000, 0x1000, 0), None);
        assert_eq!(reachable(0x1000, 0, 0), Some(0x8000_1000));
    }

    #[test]
    fn the_translation_entries_name_the_widget_the_direct_map_aims_at() {
        assert_eq!(bedrock_widget(0x00a0_0001), 0xa);
        assert_eq!(bedrock_widget(0), 0);
    }

    #[test]
    fn a_64_bit_address_names_the_widget_over_the_physical_address_and_leaves_the_attributes_clear() {
        assert_eq!(logical64(0x1234_5000, 0xa), Some(0xa000_0000_1234_5000));
        assert_eq!(logical64(0x1_8000_0000, 0), Some(0x1_8000_0000));
        assert_eq!(logical64(0xffff_ffff_f000, 0xf), Some(0xf000_ffff_ffff_f000));
        assert_eq!(logical64(1 << 48, 0xa), None);
        assert_eq!(logical64(0x1000, 0x1a), Some(0xa000_0000_0000_1000), "four bits of widget");
        assert_eq!(logical64(0x1000, 0xa).unwrap() & 0x0ff8_0000_0000_0000, 0, "attributes 59:55 clear");
    }

    #[test]
    fn only_a_nonzero_reserved_byte_asks_for_64_bit_addresses_and_either_adapter_serves_the_dump() {
        assert!(!wants_64_bit(0) && wants_64_bit(1));
        assert_eq!(crash_dump_registers(&Adapter { magic: ADAPTER64_MAGIC, map_registers: 16 }, 8), Some(8));
    }

    fn adapter(registers: u32) -> Adapter {
        Adapter { magic: ADAPTER_MAGIC, map_registers: registers }
    }

    #[test]
    fn the_dump_path_is_held_to_the_registers_the_adapter_reported() {
        assert_eq!(crash_dump_registers(&adapter(16), 8), Some(8));
        assert_eq!(crash_dump_registers(&adapter(16), 64), Some(16));
    }

    #[test]
    fn the_dump_path_gets_no_registers_from_an_adapter_never_handed_out() {
        assert_eq!(crash_dump_registers(&adapter(0), 8), None);
        assert_eq!(crash_dump_registers(&adapter(16), 0), None);
        assert_eq!(crash_dump_registers(&Adapter { magic: 0, map_registers: 16 }, 8), None);
    }

    fn mdl(offset: u32, count: u32, pages: &[u32]) -> Mdl<'_> {
        Mdl { start_va: 0x0040_0000, byte_offset: offset, byte_count: count, pages }
    }

    #[test]
    fn outside_a_dump_an_address_the_mdl_does_not_cover_is_refused_even_in_unmapped_memory() {
        // a driver that overruns its buffer must stop the machine, not DMA to whatever lies there
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(transfer_run(&m, 0x80a3_b000, 0x12, false), None);
    }

    #[test]
    fn in_a_dump_an_unmapped_address_the_mdl_does_not_cover_is_mapped_by_the_address_itself() {
        // the dump path's sense request: an MDL left over from another buffer, and an address in another page
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(transfer_run(&m, 0x80a3_b000, 0x12, true), Some((0x00a3_b000, 0x12)));
    }

    #[test]
    fn a_dump_counts_from_the_mdls_start_whatever_its_offset() {
        // the write NT made after a piece of the pagefile that ends inside a page: its MDL's StartVa has the offset in it already
        let pages: [u32; 8] = core::array::from_fn(|i| 0x216f + i as u32);
        let m = Mdl { start_va: 0x0208_1c00, byte_offset: 0xc00, byte_count: 0x7400, pages: &pages };
        assert_eq!(transfer_run(&m, 0x0208_1c00, 0x7400, true), Some((0x0216_fc00, 0x7400)));
        // a transfer in two runs, and the header's MDL, whose StartVa is 0
        let m = Mdl { start_va: 0, byte_offset: 0xc00, byte_count: 0x1400, pages: &[0x100, 0x205, 0x206] };
        assert_eq!(transfer_run(&m, 0, 0x1400, true), Some((0x10_0c00, 0x400)));
        assert_eq!(transfer_run(&m, 0x400, 0x1000, true), Some((0x20_5000, 0x1000)));
        assert_eq!(transfer_run(&m, 0, 0x1400, false), None, "outside a dump that is before the buffer");
    }

    #[test]
    fn an_address_outside_the_mdl_that_is_not_unmapped_memory_is_refused_in_a_dump() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(transfer_run(&m, 0x0050_0000, 0x12, true), None);
        assert_eq!(transfer_run(&m, 0xc000_1000, 0x12, true), None, "mapped kernel space needs its MDL");
        assert_eq!(transfer_run(&m, 0xa000_1000, 0x12, true), None, "uncached space is not claimed either");
        assert_eq!(transfer_run(&m, 0x9fff_fff8, 0x12, true), None, "a run may not leave KSEG0");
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
