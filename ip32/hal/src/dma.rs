//! Scatter/gather runs for a bus master that sees RAM through the DMA view (design 3.7), and the
//! adapter object and crash dump mapping that go with them.
use crate::cache::{self, Geometry, IoBuf};
use crate::Backend;

pub use hal_common::dma::{map_registers, map_run, Mdl, PAGE};

/// First address of KSEG0, the unmapped cached window.
const KSEG0: u32 = 0x8000_0000;
/// KSEG0 reaches RAM only through the low alias, the first 256 MiB: a crash dump's unmapped cached address above it is not RAM.
/// The DMA view is not the limit: MACE reaches all 1 GiB ([spec] table 3-4, chips `mace-base.md`), so an MDL page above
/// 256 MiB maps through `bus::dma_logical`.
const DMA_LIMIT: u64 = 0x1000_0000;

/// Map registers reported to the driver: bookkeeping only, the hardware has none.
pub const MAP_REGISTERS: u32 = 0x100;
pub const ADAPTER_MAGIC: u32 = 0x4f32_4144; // "O2AD"

/// The pool block `HalGetAdapter` returns. The kernel never reads it; the HAL checks the magic
/// before it trusts a pointer a driver hands back.
#[repr(C)]
pub struct Adapter {
    pub magic: u32,
    pub map_registers: u32,
}

impl Adapter {
    pub const fn new() -> Adapter {
        Adapter { magic: ADAPTER_MAGIC, map_registers: MAP_REGISTERS }
    }

    pub fn is_ours(&self) -> bool {
        self.magic == ADAPTER_MAGIC
    }
}

/// A stretch of physical memory a device can be given in one piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub phys: u64,
    pub len: u32,
    /// False for memory the MDL does not describe (a crash dump's unmapped cached address).
    pub in_mdl: bool,
}

/// What `IoMapTransfer` hands the device for `want` bytes at `va`, or `None` when `va` is not in the
/// MDL's buffer. A crash dump may also name unmapped cached memory the MDL does not describe: its sense
/// request reuses a stale MDL. Elsewhere that would hide a driver overrun, so it stays refused.
pub fn map(m: &Mdl, va: u32, want: u32, dump: bool) -> Option<Run> {
    if let Some((phys, len)) = map_run(m, va, want) {
        return Some(Run { phys, len, in_mdl: true });
    }
    // KSEG0 is physical memory from 0, so the address itself says where it is
    let end = (va as u64).checked_add(want as u64)?;
    let phys = (va as u64).checked_sub(KSEG0 as u64)?;
    (dump && want != 0 && end - KSEG0 as u64 <= DMA_LIMIT).then_some(Run { phys, len: want, in_mdl: false })
}

/// The MDL as the crash dump path means it: diskdump.sys names bytes as `StartVa` plus those already done and leaves the
/// offset out, so the buffer starts at `StartVa`. Its sense buffer starts inside that page.
pub fn view(m: Mdl<'_>, dump: bool) -> Mdl<'_> {
    let start_va = if dump { m.start_va.wrapping_sub(m.byte_offset) } else { m.start_va };
    Mdl { start_va, ..m }
}

/// Map registers granted to the dump path: what it asked for held to what the adapter reported, none
/// for a pointer that is not one of ours.
pub fn dump_registers(adapter: Option<&Adapter>, wanted: u32) -> u32 {
    adapter.filter(|a| a.is_ours()).map_or(0, |a| wanted.min(a.map_registers))
}

/// Writes back the cached lines of a KSEG0 range by address. The MDL cannot name its pages, but
/// KSEG0 needs no translation, so a hit operation on the address itself reaches the lines.
pub fn flush_kseg0<B: Backend>(b: &mut B, g: &Geometry, va: u32, len: u32) {
    crate::cache::flush_kseg0(b, g, va, len)
}

/// Cache work for `length` bytes at `va` inside the MDL's buffer.
pub fn flush_mdl<B: Backend>(b: &mut B, g: &Geometry, m: &Mdl, va: u32, length: u32, code: bool, read: bool, dma: bool) {
    let buffer = m.start_va.wrapping_add(m.byte_offset);
    let from_start = va.wrapping_sub(buffer) + m.byte_offset;
    let first = from_start / PAGE;
    let start_va = (buffer & !(PAGE - 1)).wrapping_add(first * PAGE);
    let buf = IoBuf { start_va, byte_offset: from_start % PAGE, byte_count: length, pages: &m.pages[first as usize..], code };
    cache::flush_io_buffers(b, g, &buf, read, dma);
}

/// `IoFlushAdapterBuffers`' cache work: as `IoMapTransfer` chose, by address for memory the MDL does not describe.
pub fn flush_adapter<B: Backend>(b: &mut B, g: &Geometry, m: &Mdl, va: u32, length: u32, code: bool, read: bool, dump: bool) {
    match map(m, va, length, dump) {
        Some(Run { in_mdl: false, .. }) => flush_kseg0(b, g, va, length),
        _ => flush_mdl(b, g, m, va, length, code, read, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use mips_cpu::cacheop::HIT_WRITEBACK_INVALIDATE_D;

    fn mdl<'a>(offset: u32, count: u32, pages: &'a [u32]) -> Mdl<'a> {
        Mdl { start_va: 0x0040_0000, byte_offset: offset, byte_count: count, pages }
    }

    #[test]
    fn a_transfer_inside_one_page_is_one_run() {
        let m = mdl(0x10, 0x20, &[0x100]);
        assert_eq!(map(&m, 0x0040_0010, 0x20, false), Some(Run { phys: 0x10_0010, len: 0x20, in_mdl: true }));
    }

    #[test]
    fn a_run_stops_at_the_end_of_a_page_that_is_followed_by_a_gap() {
        let m = mdl(0xf00, 0x500, &[0x100, 0x205]);
        assert_eq!(map(&m, 0x0040_0f00, 0x500, false), Some(Run { phys: 0x10_0f00, len: 0x100, in_mdl: true }));
        assert_eq!(map(&m, 0x0040_1000, 0x400, false), Some(Run { phys: 0x20_5000, len: 0x400, in_mdl: true }));
    }

    #[test]
    fn consecutive_frames_merge_into_one_run() {
        let m = mdl(0x800, 0x2000, &[0x100, 0x101, 0x102]);
        assert_eq!(map(&m, 0x0040_0800, 0x2000, false), Some(Run { phys: 0x10_0800, len: 0x2000, in_mdl: true }));
    }

    #[test]
    fn a_transfer_past_the_end_of_the_buffer_is_cut_to_the_buffer() {
        let m = mdl(0, 0x1800, &[0x100, 0x101]);
        assert_eq!(map(&m, 0x0040_1000, 0x1000, false), Some(Run { phys: 0x10_1000, len: 0x800, in_mdl: true }));
    }

    #[test]
    fn an_address_outside_the_buffer_is_refused_whatever_the_page_list_holds() {
        // a driver that overruns its MDL must stop the machine, not DMA to whatever follows
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x0040_0020, 0x10, false), None, "past the end");
        assert_eq!(map(&m, 0x003f_f000, 0x10, false), None, "before the start");
        assert_eq!(map(&m, 0x0040_1000, 0x10, false), None, "the next page");
        assert_eq!(map(&m, 0x8000_9000, 0x10, false), None, "unmapped memory outside a dump");
    }

    #[test]
    fn in_a_dump_unmapped_cached_memory_the_mdl_does_not_cover_is_mapped_by_its_address() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x80a3_b000, 0x12, true), Some(Run { phys: 0xa3_b000, len: 0x12, in_mdl: false }));
        assert_eq!(map(&m, 0x80a3_b000, 0x3000, true), Some(Run { phys: 0xa3_b000, len: 0x3000, in_mdl: false }));
    }

    #[test]
    fn a_dump_naming_a_buffer_by_its_page_maps_the_buffer() {
        // diskdump.sys's sense buffer, 0xe8 bytes into its page
        let m = Mdl { start_va: 0xa370_f000, byte_offset: 0xe8, byte_count: 0x12, pages: &[0x370f] };
        let v = view(m, true);
        assert_eq!(map(&v, 0xa370_f000, 0x12, true), Some(Run { phys: 0x0370_f0e8, len: 0x12, in_mdl: true }));
    }

    #[test]
    fn a_dump_still_prefers_the_mdl_where_it_covers_the_address() {
        let m = mdl(0, 0x1000, &[0x100]);
        assert_eq!(map(&m, 0x0040_0000, 0x1000, true), Some(Run { phys: 0x10_0000, len: 0x1000, in_mdl: true }));
    }

    #[test]
    fn a_dump_refuses_what_is_neither_in_the_mdl_nor_unmapped_cached_memory_below_256_mib() {
        let m = mdl(0x8, 0x12, &[0x100]);
        assert_eq!(map(&m, 0x0050_0000, 0x12, true), None, "user space");
        assert_eq!(map(&m, 0xc000_1000, 0x12, true), None, "mapped kernel space");
        assert_eq!(map(&m, 0xa000_1000, 0x12, true), None, "uncached KSEG1 is not a KSEG0 address");
        assert_eq!(map(&m, 0x8fff_f000, 0x1000, true), Some(Run { phys: 0x0fff_f000, len: 0x1000, in_mdl: false }));
        assert_eq!(map(&m, 0x8fff_f000, 0x1001, true), None, "ends past 256 MiB");
        assert_eq!(map(&m, 0x9000_0000, 0x10, true), None, "above 256 MiB");
        assert_eq!(map(&m, 0x8000_1000, 0, true), None, "nothing to map");
        assert_eq!(map(&m, 0xffff_fff0, 0x20, true), None, "runs past KSEG0");
    }

    #[test]
    fn the_map_register_count_is_the_one_the_adapter_reports() {
        let a = Adapter::new();
        assert!(a.is_ours());
        assert_eq!(a.map_registers, 0x100);
    }

    #[test]
    fn the_dump_path_is_held_to_what_the_adapter_reported() {
        let a = Adapter::new();
        assert_eq!(dump_registers(Some(&a), 16), 16);
        assert_eq!(dump_registers(Some(&a), 0x400), 0x100);
        assert_eq!(dump_registers(Some(&a), 0), 0);
    }

    #[test]
    fn the_dump_path_gets_no_registers_for_a_pointer_that_is_not_an_adapter() {
        assert_eq!(dump_registers(None, 16), 0);
        let stray = Adapter { magic: 0, map_registers: 0x100 };
        assert_eq!(dump_registers(Some(&stray), 16), 0);
    }

    #[test]
    fn a_dump_flush_writes_back_each_line_of_the_range_by_its_own_address() {
        let g = Geometry::R5000;
        let mut r = Recorder::new();
        flush_kseg0(&mut r, &g, 0x80a3_b010, 0x50);
        let want = [0x80a3_b000u32, 0x80a3_b020, 0x80a3_b040];
        assert_eq!(r.cache_ops(), want.map(|a| (HIT_WRITEBACK_INVALIDATE_D, a)));
    }

    /// The cache lines `flush_mdl` hits for `len` bytes at `va`.
    fn flushed(m: &Mdl, va: u32, len: u32) -> std::vec::Vec<u32> {
        let mut r = Recorder::new();
        flush_mdl(&mut r, &Geometry::R5000, m, va, len, false, false, true);
        r.cache_ops().iter().map(|&(_, a)| a).collect()
    }

    fn lines(from: u32, to: u32) -> std::vec::Vec<u32> {
        (from..to).step_by(0x20).collect()
    }

    #[test]
    fn a_dump_flushes_a_write_that_starts_inside_a_page_where_the_buffer_is() {
        // diskdump.sys's write after a pagefile piece that ends inside a page: StartVa already has the offset in it
        let v = view(Mdl { start_va: 0x0040_0c00, byte_offset: 0xc00, byte_count: 0x1400, pages: &[0x100, 0x205] }, true);
        assert_eq!(map(&v, 0x0040_0c00, 0x1400, true), Some(Run { phys: 0x10_0c00, len: 0x400, in_mdl: true }));
        assert_eq!(flushed(&v, 0x0040_0c00, 0x400), lines(0xfffe_0c00, 0xfffe_1000), "IoMapTransfer");
        // the next run, named as StartVa plus what is done
        assert_eq!(map(&v, 0x0040_1000, 0x1000, true), Some(Run { phys: 0x20_5000, len: 0x1000, in_mdl: true }));
        assert_eq!(flushed(&v, 0x0040_1000, 0x1000), lines(0xfffe_1000, 0xfffe_2000));
        // HalFlushIoBuffers takes the whole buffer
        assert_eq!(flushed(&v, v.start_va + v.byte_offset, v.byte_count), lines(0xfffe_0c00, 0xfffe_2000));
    }

    #[test]
    fn a_dump_flushes_its_sense_buffer_where_it_is_though_named_by_its_page() {
        let v = view(Mdl { start_va: 0x0040_0000, byte_offset: 0xe0, byte_count: 0x20, pages: &[0x100] }, true);
        assert_eq!(flushed(&v, 0x0040_0000, 0x20), lines(0xfffe_00e0, 0xfffe_0100));
    }

    #[test]
    fn outside_a_dump_a_flush_inside_a_page_starts_at_that_address() {
        let v = view(mdl(0xc00, 0x1400, &[0x100, 0x205]), false);
        assert_eq!(flushed(&v, 0x0040_0c00, 0x400), lines(0xfffe_0c00, 0xfffe_1000));
        assert_eq!(flushed(&v, 0x0040_1800, 0x100), lines(0xfffe_1800, 0xfffe_1900));
    }

    #[test]
    fn a_dump_completes_a_transfer_its_mdl_does_not_describe_by_its_address() {
        let m = mdl(0x8, 0x12, &[0x100]);
        let mut r = Recorder::new();
        flush_adapter(&mut r, &Geometry::R5000, &view(m, true), 0x80a3_b010, 0x50, false, true, true);
        assert_eq!(r.cache_ops().iter().map(|&(_, a)| a).collect::<std::vec::Vec<_>>(), lines(0x80a3_b000, 0x80a3_b060));
    }
}
