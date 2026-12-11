//! The node's big windows: 512 MiB views of a widget's memory space in the node's I/O space, set by the I/O interface's translation
//! entries. The shipped IP35 kernel's sequence is IRIX 6.5.30 `hub_piomap_alloc` (chips `platforms/ip35/pic-alias-big-window.md`).
use crate::{bedrock64, set_bedrock64, II, NASID_SHIFT, NODE, NODE_NAMED};
use mmio::Backend;

/// Entries 0 to 5 are allocatable; entry 6 stands in for widget 0's small window (public SN0 source, not traced on IP35).
pub const ENTRIES: usize = 6;
pub const WINDOW_SHIFT: u32 = 29;
pub const WINDOW_SIZE: u64 = 1 << WINDOW_SHIFT;
/// Node I/O offset of window 0; window `n` follows at `n * WINDOW_SIZE`.
pub const IO_BASE: u64 = 0x2000_0000;
/// The slice field of an entry: crosstalk address bits 33:29.
const SLICE_MASK: u64 = 0x1f;

/// Entry `n`'s address in node `nasid`'s I/O interface, by node address (the kernel's form).
pub const fn itte(nasid: u8, n: usize) -> u64 {
    ((nasid as u64) << NASID_SHIFT) + NODE_NAMED + (II - NODE) + 0x160 + 8 * n as u64
}

/// The entry that aims a window at the 512 MiB slice holding crosstalk address `xtalk` of `widget`'s memory space. Bit 12, the memory or I/O
/// space select, stays clear.
pub const fn entry(widget: u8, xtalk: u64) -> u64 {
    (widget as u64 & 0xf) << 8 | (xtalk >> WINDOW_SHIFT) & SLICE_MASK
}

/// The processor's physical address of byte `off` (below 512 MiB) of window `n` of node `nasid`.
pub const fn phys(nasid: u8, n: usize, off: u64) -> u64 {
    ((nasid as u64) << NASID_SHIFT) + IO_BASE + n as u64 * WINDOW_SIZE + off
}

/// The windows' state: which slice each serves and how many mappings hold it.
pub struct Table {
    nasid: u8,
    value: [u64; ENTRIES],
    held: [u16; ENTRIES],
}

impl Table {
    pub const fn new(nasid: u8) -> Table {
        Table { nasid, value: [0; ENTRIES], held: [0; ENTRIES] }
    }

    /// A window for `len` bytes at crosstalk address `xtalk` of `widget`: the one already aimed at that slice, else a free one, written and
    /// read back at once (the read is how software knows the entry landed). `None` for a range that crosses a slice or when none is free.
    pub fn acquire<B: Backend>(&mut self, b: &mut B, widget: u8, xtalk: u64, len: u64) -> Option<usize> {
        if len == 0 || xtalk >> WINDOW_SHIFT != (xtalk + len - 1) >> WINDOW_SHIFT {
            return None;
        }
        let want = entry(widget, xtalk);
        let n = (0..ENTRIES).find(|&n| self.held[n] > 0 && self.value[n] == want).or_else(|| (0..ENTRIES).find(|&n| self.held[n] == 0))?;
        if self.held[n] == 0 {
            set_bedrock64(b, itte(self.nasid, n), want);
            let _ = bedrock64(b, itte(self.nasid, n));
            self.value[n] = want;
        }
        self.held[n] += 1;
        Some(n)
    }

    /// Gives one hold on window `n` back.
    pub fn release(&mut self, n: usize) {
        self.held[n] = self.held[n].saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn the_entry_is_the_widget_over_the_slice_and_a_window_sits_512_mib_apart_in_the_io_space() {
        // the kernel's worked values for widget 15: head 0 memory at PCI 0x10_0000 is 0x4010_0000, head 1 at 0x20_0000 is 0xc020_0000
        assert_eq!(entry(15, 0x4010_0000), 0xf02);
        assert_eq!(entry(15, 0xc020_0000), 0xf06);
        assert_eq!((entry(15, 0x8000_0000), entry(15, 0x1_0000_0000), entry(15, 0x1_2000_0000)), (0xf04, 0xf08, 0xf09));
        assert_eq!(phys(0, 0, 0x10_0000), 0x2010_0000);
        assert_eq!(phys(0, 5, 0), 0xc000_0000);
        assert_eq!(phys(1, 0, 0), 0x2_2000_0000);
    }

    #[test]
    fn an_entry_is_in_the_node_addressed_io_interface_block() {
        assert_eq!(itte(0, 0), 0x01c0_0160);
        assert_eq!(itte(0, 5), 0x01c0_0188);
        assert_eq!(itte(1, 0), 0x2_01c0_0160);
    }

    #[test]
    fn a_window_is_written_and_read_back_and_a_second_request_for_its_slice_shares_it() {
        let mut r = Recorder::new();
        let mut t = Table::new(0);
        assert_eq!(t.acquire(&mut r, 15, 0x7000_0000, 16 << 20), Some(0));
        assert_eq!(r.io_writes(), [(0x01c0_0160, 8, entry(15, 0x7000_0000).swap_bytes())]);
        assert_eq!(r.io_reads(), [(0x01c0_0160, 8)]);
        let n = r.ops.len();
        assert_eq!(t.acquire(&mut r, 15, 0x7100_0000, 1 << 20), Some(0), "the same slice");
        assert_eq!(r.ops.len(), n, "no second write");
        assert_eq!(t.acquire(&mut r, 15, 0xc000_0000, 1 << 20), Some(1), "another slice, the next window");
        assert_eq!(t.acquire(&mut r, 14, 0x7000_0000, 1 << 20), Some(2), "another widget");
    }

    #[test]
    fn a_range_over_a_slice_boundary_and_a_seventh_window_are_refused() {
        let mut r = Recorder::new();
        let mut t = Table::new(0);
        assert_eq!(t.acquire(&mut r, 15, 0x5fff_f000, 0x2000), None);
        assert_eq!(t.acquire(&mut r, 15, 0x4000_0000, 0), None);
        for i in 0..ENTRIES as u64 {
            assert_eq!(t.acquire(&mut r, 15, 0x4000_0000 + i * WINDOW_SIZE, 4096), Some(i as usize));
        }
        assert_eq!(t.acquire(&mut r, 15, 0x4000_0000 + 6 * WINDOW_SIZE, 4096), None, "entry 6 is widget 0's");
        t.release(2);
        assert_eq!(t.acquire(&mut r, 14, 0x4000_0000, 4096), Some(2), "a released window is free again");
    }
}
