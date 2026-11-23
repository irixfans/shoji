//! What the DMA exports of a HAL for a scatter/gather bus master share: no map registers
//! exist, so a transfer map is the physical run behind a virtual address.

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

/// The map-register count reported for a master that can move `max_bytes`: bookkeeping only,
/// as the hardware has none, but it must cover the longest transfer, one page extra for a
/// start that is not page aligned.
pub fn map_registers(max_bytes: u32) -> u32 {
    (max_bytes / PAGE).saturating_add(2)
}

#[cfg(test)]
mod tests {
    use super::*;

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
