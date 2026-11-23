//! DMA addresses (design 4.7). The Origin is cache coherent, so there is no cache work here
//! (see `cache::DMA_COHERENCY`); Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit
//! direct map, whose offset the firmware set.
use ip27hw::map::bridge;
use ip27hw::{rule, Backend};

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

pub fn read_direct_map<B: Backend>(b: &mut B, widget: u8) -> u32 {
    rule::bridge32(b, widget, bridge::DIRECT_MAP)
}

/// The part of an MDL a transfer map needs.
pub struct Mdl<'a> {
    pub start_va: u32,
    pub byte_offset: u32,
    pub byte_count: u32,
    /// Page frame numbers, one per page the buffer touches.
    pub pages: &'a [u32],
}

pub const PAGE: u32 = 4096;

/// `IoMapTransfer` for a scatter/gather bus master (no map registers, design 4.7): the physical
/// address of `current_va` and how much of `want` is physically contiguous from there, so the
/// driver builds one scatter entry per run. `None` if `current_va` is outside the buffer.
pub fn map_run(m: &Mdl, current_va: u32, want: u32) -> Option<(u64, u32)> {
    let first = m.start_va.wrapping_add(m.byte_offset);
    let into = current_va.checked_sub(first)?;
    let left = m.byte_count.checked_sub(into)?;
    if left == 0 {
        return None;
    }
    let from_start = into + m.byte_offset;
    let idx = (from_start / PAGE) as usize;
    let pfn = *m.pages.get(idx)?;
    let phys = (pfn as u64) << 12 | (from_start % PAGE) as u64;
    let want = want.min(left);
    let mut len = want.min(PAGE - from_start % PAGE);
    let mut next = idx + 1;
    while len < want {
        if m.pages.get(next).copied() != Some(pfn + (next - idx) as u32) {
            break;
        }
        len += (want - len).min(PAGE);
        next += 1;
    }
    Some((phys, len))
}

/// The one bus-master adapter: a scatter/gather master needs no state, and slave DMA does not
/// exist on the Origin. Its address is all `HalGetAdapter` has to return.
#[repr(C)]
pub struct Adapter {
    pub magic: u32,
    pub map_registers: u32,
}

pub const ADAPTER_MAGIC: u32 = 0x4f52_4144; // "ORAD"

/// The map-register count reported for a master that can move `max_bytes`: bookkeeping only,
/// as the hardware has none, but it must cover the longest transfer, one page extra for a
/// start that is not page aligned.
pub fn map_registers(max_bytes: u32) -> u32 {
    (max_bytes / PAGE).saturating_add(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip27hw::rec::Recorder;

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
    fn the_register_is_read_from_the_bridge() {
        let mut r = Recorder::new();
        r.regs.insert(0x0800_0080, 0x1_0000 | 7);
        assert_eq!(read_direct_map(&mut r, 8), 0x1_0007);
    }

    fn mdl<'a>(offset: u32, count: u32, pages: &'a [u32]) -> Mdl<'a> {
        Mdl { start_va: 0x0040_0000, byte_offset: offset, byte_count: count, pages }
    }

    #[test]
    fn a_run_stops_where_the_pages_stop_being_contiguous() {
        let m = mdl(0x200, 0x2800, &[10, 11, 20]);
        // from the start: 0xe00 left in page 10, then page 11 is next door, then 20 is not
        assert_eq!(map_run(&m, 0x0040_0200, 0x2800), Some((10 << 12 | 0x200, 0x1e00)));
        assert_eq!(map_run(&m, 0x0040_2000, 0x2800), Some((20 << 12, 0xa00)), "capped by what is left");
        assert_eq!(map_run(&m, 0x0040_0200, 0x100), Some((10 << 12 | 0x200, 0x100)));
    }

    #[test]
    fn a_run_in_the_middle_of_a_page_starts_at_its_offset() {
        let m = mdl(0, 0x3000, &[4, 5, 6]);
        assert_eq!(map_run(&m, 0x0040_1800, 0x4000), Some((5 << 12 | 0x800, 0x1800)));
    }

    #[test]
    fn three_scattered_pages_make_three_runs() {
        let m = mdl(0, 0x3000, &[100, 7, 55]);
        let (mut va, mut left, mut runs) = (0x0040_0000u32, 0x3000u32, std::vec::Vec::new());
        while left > 0 {
            let (phys, len) = map_run(&m, va, left).unwrap();
            runs.push((phys, len));
            va += len;
            left -= len;
        }
        assert_eq!(runs, [(100 << 12, 0x1000), (7 << 12, 0x1000), (55 << 12, 0x1000)]);
    }

    #[test]
    fn an_address_outside_the_buffer_has_no_run() {
        let m = mdl(0x100, 0x200, &[1]);
        assert_eq!(map_run(&m, 0x0040_00ff, 1), None);
        assert_eq!(map_run(&m, 0x0040_0300, 1), None);
    }

    #[test]
    fn map_registers_cover_the_longest_transfer() {
        assert_eq!(map_registers(0x1_0000), 18);
        assert_eq!(map_registers(0), 2);
    }
}
