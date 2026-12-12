//! PCI configuration through the MACE bridge and slot resources (design 3.8).
use crate::Backend;
/// Devices 7 and up have no IDSEL line behind the bridge: the HAL answers for them.
pub const LAST_DEVICE: u32 = 6;
pub const NO_DEVICE: u32 = 0xffff_ffff;

pub const COMMAND: u32 = 0x04;
pub const BAR0: u32 = 0x10;
pub const CACHE_LINE: u32 = 0x0c;
const COMMAND_ENABLES: u32 = 0x7; // I/O, memory, bus master

/// Slot numbers as NT packs them: device in bits 4:0, function in bits 7:5.
pub fn split_slot(slot: u32) -> (u32, u32) {
    (slot & 0x1f, (slot >> 5) & 7)
}

fn address(dev: u32, func: u32, reg: u32) -> u32 {
    (dev << 11) | (func << 8) | (reg & 0xfc)
}

pub fn read32<B: Backend>(b: &mut B, dev: u32, func: u32, reg: u32) -> u32 {
    if dev > LAST_DEVICE || func > 7 {
        return NO_DEVICE;
    }
    mace::pci::set_config_address(b, address(dev, func, reg));
    mace::pci::config_data(b)
}

pub fn write32<B: Backend>(b: &mut B, dev: u32, func: u32, reg: u32, v: u32) {
    if dev > LAST_DEVICE || func > 7 {
        return;
    }
    mace::pci::set_config_address(b, address(dev, func, reg));
    mace::pci::set_config_data(b, v);
}

pub fn present<B: Backend>(b: &mut B, dev: u32, func: u32) -> bool {
    let id = read32(b, dev, func, 0);
    id & 0xffff != 0xffff && id != 0
}

/// Reads `buf.len()` bytes of configuration space from `offset`, a word at a time.
pub fn read_bytes<B: Backend>(b: &mut B, dev: u32, func: u32, offset: u32, buf: &mut [u8]) {
    for (i, out) in buf.iter_mut().enumerate() {
        let at = offset + i as u32;
        *out = (read32(b, dev, func, at & !3) >> ((at & 3) * 8)) as u8;
    }
}

/// Writes bytes, merging into the words they fall in. The status half of the command register
/// is write-one-to-clear, so it is masked off.
pub fn write_bytes<B: Backend>(b: &mut B, dev: u32, func: u32, offset: u32, data: &[u8]) {
    let mut i = 0;
    while i < data.len() {
        let at = offset + i as u32;
        let word = at & !3;
        let mut v = read32(b, dev, func, word);
        while i < data.len() && (offset + i as u32) & !3 == word {
            let shift = ((offset + i as u32) & 3) * 8;
            v = (v & !(0xff << shift)) | ((data[i] as u32) << shift);
            i += 1;
        }
        if word == COMMAND {
            v &= 0x0000_ffff;
        }
        write32(b, dev, func, word, v);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Io,
    Memory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub kind: Kind,
    pub address: u32,
    pub len: u32,
}

/// Where new BARs go when the firmware left them unassigned: I/O ports from 0x1000, memory from
/// 0x8000_0000, the start of the PCI memory space.
pub struct Allocator {
    io: u32,
    mem: u32,
}

impl Allocator {
    pub const fn new() -> Self {
        Allocator { io: 0x1000, mem: 0x8000_0000 }
    }
    fn take(next: &mut u32, len: u32) -> u32 {
        let a = (*next + len - 1) & !(len - 1);
        *next = a + len;
        a
    }
}

/// Reads a device's BARs, assigning any the firmware did not, and turns on its I/O, memory and
/// bus-master enables. The PROM leaves an I/O BAR it skipped holding its all-ones probe (chips
/// `platforms/ip32/mace-base.md`), which counts as unassigned. Returns the BARs found; `out` holds at most six.
pub fn claim<B: Backend>(b: &mut B, dev: u32, func: u32, alloc: &mut Allocator, out: &mut [Bar; 6]) -> usize {
    let mut n = 0;
    for i in 0..6 {
        let reg = BAR0 + 4 * i;
        let old = read32(b, dev, func, reg);
        write32(b, dev, func, reg, 0xffff_ffff);
        let probe = read32(b, dev, func, reg);
        write32(b, dev, func, reg, old);
        let io = probe & 1 != 0;
        let mask = if io { !3u32 } else { !0xfu32 };
        if probe & mask == 0 {
            continue;
        }
        let size = (!(probe & mask)).wrapping_add(1);
        let mut addr = old & mask;
        if addr == 0 || addr == probe & mask {
            addr = Allocator::take(if io { &mut alloc.io } else { &mut alloc.mem }, size);
            write32(b, dev, func, reg, addr | (old & !mask));
        }
        out[n] = Bar { kind: if io { Kind::Io } else { Kind::Memory }, address: addr, len: size };
        n += 1;
    }
    let cmd = read32(b, dev, func, COMMAND);
    write32(b, dev, func, COMMAND, (cmd & 0xffff) | COMMAND_ENABLES);
    // the PROM's chip set-up leaves cache line 0x20 and latency 0x10; fill in only what it left at zero
    let line = read32(b, dev, func, CACHE_LINE);
    let (cache, latency) = (if line & 0xff == 0 { 8 } else { line & 0xff }, if line >> 8 & 0xff == 0 { 0x40 } else { line >> 8 & 0xff });
    write32(b, dev, func, CACHE_LINE, (line & !0xffff) | latency << 8 | cache);
    n
}

/// CRIME interrupt cause a device's INTA reaches: the SCSI controllers on devices 1 and 2 use
/// causes 8 and 9; the slots follow.
pub fn interrupt_bit(dev: u32) -> Option<u32> {
    match dev {
        1..=5 => Some(7 + dev),
        _ => None,
    }
}

const PORT: u8 = 1;
const INTERRUPT: u8 = 2;
const MEMORY: u8 = 3;
const SHARE_EXCLUSIVE: u8 = 1;
const SHARE_SHARED: u8 = 3;
const PCI_BUS: u32 = 5;

/// A CM_RESOURCE_LIST for one PCI device: its BARs as port and memory ranges, then its interrupt.
/// The layout is the DDK's, packed to four bytes. Returns the length written to `out`.
pub fn resource_list(bus: u32, bars: &[Bar], irq: Option<u32>, out: &mut [u8]) -> usize {
    let count = bars.len() + irq.is_some() as usize;
    let len = 4 + 8 + 8 + 16 * count;
    assert!(out.len() >= len);
    out[..len].fill(0);
    let w = |out: &mut [u8], at: usize, v: u32| out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    w(out, 0, 1); // one full descriptor
    w(out, 4, PCI_BUS);
    w(out, 8, bus);
    w(out, 12, 0); // version 0, revision 0
    w(out, 16, count as u32);
    let mut at = 20;
    for bar in bars {
        out[at] = if bar.kind == Kind::Io { PORT } else { MEMORY };
        out[at + 1] = SHARE_EXCLUSIVE;
        out[at + 2] = (bar.kind == Kind::Io) as u8; // CM_RESOURCE_PORT_IO
        w(out, at + 4, bar.address);
        w(out, at + 12, bar.len);
        at += 16;
    }
    if let Some(bit) = irq {
        out[at] = INTERRUPT;
        out[at + 1] = SHARE_SHARED;
        w(out, at + 4, bit);
        w(out, at + 8, bit);
        w(out, at + 12, 1);
    }
    len
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use crime::rule::wire32;
    use mace::pci::{CONFIG_ADDRESS, CONFIG_DATA};

    fn cfg_ops(r: &Recorder) -> std::vec::Vec<(u64, u32)> {
        writes(r, 4).into_iter().map(|(a, v)| (a, wire32(v as u32))).collect()
    }

    #[test]
    fn slot_numbers_split_into_device_and_function() {
        assert_eq!(split_slot(0x21), (1, 1));
        assert_eq!(split_slot(2), (2, 0));
    }

    #[test]
    fn a_read_writes_the_mechanism_one_address_then_reads_the_data_port() {
        let mut r = Recorder::new();
        set32(&mut r, CONFIG_DATA, 0x8078_9004);
        assert_eq!(read32(&mut r, 2, 0, 0), 0x8078_9004);
        assert_eq!(cfg_ops(&r), [(CONFIG_ADDRESS, 2 << 11)]);
        read32(&mut r, 1, 3, 0x45);
        assert_eq!(cfg_ops(&r)[1], (CONFIG_ADDRESS, (1 << 11) | (3 << 8) | 0x44));
    }

    #[test]
    fn devices_without_an_idsel_answer_all_ones_without_touching_the_bridge() {
        let mut r = Recorder::new();
        assert_eq!(read32(&mut r, 7, 0, 0), NO_DEVICE);
        assert_eq!(read32(&mut r, 31, 0, 0), NO_DEVICE);
        write32(&mut r, 9, 0, 4, 7);
        assert!(r.ops.is_empty());
        assert!(!present(&mut r, 3, 0)); // an empty slot reads all ones
    }

    #[test]
    fn byte_reads_pick_their_lane() {
        let mut r = Recorder::new();
        set32(&mut r, CONFIG_DATA, 0x4433_2211);
        let mut b = [0u8; 3];
        read_bytes(&mut r, 1, 0, 1, &mut b);
        assert_eq!(b, [0x22, 0x33, 0x44]);
    }

    #[test]
    fn partial_writes_merge_and_the_status_half_is_not_written_back() {
        let mut r = Recorder::new();
        set32(&mut r, CONFIG_DATA, 0xffff_0000);
        write_bytes(&mut r, 1, 0, COMMAND, &[0x07]);
        let last = *cfg_ops(&r).last().unwrap();
        assert_eq!(last, (CONFIG_DATA, 0x0000_0007));
    }

    /// A device whose BAR0 is a 256-byte I/O window (reset 1) and BAR1 a 4 KiB memory window.
    fn aic(r: &mut Recorder) {
        // probes read back the size mask; the one data register serves every BAR, so queue the
        // values for one BAR and let everything else read as zero (writes to it are not kept)
        set32(r, CONFIG_DATA, 0);
        r.masked.insert(CONFIG_DATA, (0, 0));
    }

    #[test]
    fn unassigned_bars_get_addresses_and_the_enables_go_on() {
        let mut r = Recorder::new();
        aic(&mut r);
        // BAR0 only: first read old (1), then 0xffffff01 probe, then old again
        r.queue(CONFIG_DATA, wire32(1) as u64); // old BAR0
        r.queue(CONFIG_DATA, wire32(0xffff_ff01) as u64); // probe
        let mut bars = [Bar { kind: Kind::Io, address: 0, len: 0 }; 6];
        let mut a = Allocator::new();
        let n = claim(&mut r, 1, 0, &mut a, &mut bars);
        assert_eq!(n, 1);
        assert_eq!(bars[0], Bar { kind: Kind::Io, address: 0x1000, len: 0x100 });
        let w = cfg_ops(&r);
        assert!(w.contains(&(CONFIG_DATA, 0x1001)), "BAR0 assigned: {w:x?}");
        assert!(w.iter().any(|&(a, v)| a == CONFIG_DATA && v & 7 == 7));
    }

    /// What the PROM leaves on an AIC-7880: BAR0 the all-ones probe of an I/O register, BAR1 memory at
    /// `mem`, command 0x46, cache line 0x20 and latency 0x10.
    fn as_the_prom_left_it(r: &mut Recorder, mem: u32) {
        aic(r);
        for v in [0xffff_ff01, 0xffff_ff01, mem, 0xffff_f000, 0, 0, 0, 0, 0, 0, 0, 0, 0x46, 0x1020] {
            r.queue(CONFIG_DATA, wire32(v) as u64);
        }
    }

    #[test]
    fn an_io_bar_the_prom_left_all_ones_is_assigned_and_the_memory_bar_kept() {
        let mut r = Recorder::new();
        as_the_prom_left_it(&mut r, 0x8000_2000);
        let mut bars = [Bar { kind: Kind::Io, address: 0, len: 0 }; 6];
        let n = claim(&mut r, 2, 0, &mut Allocator::new(), &mut bars);
        assert_eq!(n, 2);
        assert_eq!(bars[0], Bar { kind: Kind::Io, address: 0x1000, len: 0x100 });
        assert_eq!(bars[1], Bar { kind: Kind::Memory, address: 0x8000_2000, len: 0x1000 });
        let data: std::vec::Vec<u32> = cfg_ops(&r).into_iter().filter(|&(a, _)| a == CONFIG_DATA).map(|(_, v)| v).collect();
        assert_eq!(&data[..4], &[u32::MAX, 0xffff_ff01, 0x1001, u32::MAX], "BAR0 probed, restored, assigned; then BAR1 probed");
        assert_eq!(data[4], 0x8000_2000, "the firmware's memory base is written back as it was");
    }

    #[test]
    fn the_enables_go_on_and_the_proms_cache_line_and_latency_stay() {
        let mut r = Recorder::new();
        as_the_prom_left_it(&mut r, 0x8000_1000);
        let mut bars = [Bar { kind: Kind::Io, address: 0, len: 0 }; 6];
        claim(&mut r, 1, 0, &mut Allocator::new(), &mut bars);
        let data: std::vec::Vec<u32> = cfg_ops(&r).into_iter().filter(|&(a, _)| a == CONFIG_DATA).map(|(_, v)| v).collect();
        assert_eq!(data[data.len() - 2], 0x47, "command 0x46 with I/O decode added");
        assert_eq!(data[data.len() - 1] & 0xffff, 0x1020);
    }

    #[test]
    fn a_cache_line_and_latency_the_prom_left_at_zero_get_defaults() {
        let mut r = Recorder::new();
        aic(&mut r);
        for v in [0, 0xffff_ff01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x46, 0] {
            r.queue(CONFIG_DATA, wire32(v) as u64);
        }
        let mut bars = [Bar { kind: Kind::Io, address: 0, len: 0 }; 6];
        claim(&mut r, 1, 0, &mut Allocator::new(), &mut bars);
        let last = cfg_ops(&r).into_iter().filter(|&(a, _)| a == CONFIG_DATA).last().unwrap().1;
        assert_eq!(last & 0xffff, 0x4008);
    }

    #[test]
    fn allocations_do_not_overlap_and_align_to_their_size() {
        let mut a = Allocator::new();
        assert_eq!(Allocator::take(&mut a.mem, 0x1000), 0x8000_0000);
        assert_eq!(Allocator::take(&mut a.mem, 0x1000), 0x8000_1000);
        assert_eq!(Allocator::take(&mut a.io, 0x100), 0x1000);
        assert_eq!(Allocator::take(&mut a.io, 0x400), 0x1400);
    }

    #[test]
    fn controllers_one_and_two_interrupt_on_crime_8_and_9() {
        assert_eq!(interrupt_bit(1), Some(8));
        assert_eq!(interrupt_bit(2), Some(9));
        assert_eq!(interrupt_bit(0), None);
        assert_eq!(interrupt_bit(6), None);
    }

    #[test]
    fn the_resource_list_has_the_ddk_layout() {
        let bars = [Bar { kind: Kind::Io, address: 0x1000, len: 0x100 }, Bar { kind: Kind::Memory, address: 0x8000_0000, len: 0x1000 }];
        let mut out = [0u8; 128];
        let n = resource_list(0, &bars, Some(8), &mut out);
        assert_eq!(n, 4 + 8 + 8 + 48);
        let w = |at: usize| u32::from_le_bytes(out[at..at + 4].try_into().unwrap());
        assert_eq!((w(0), w(4), w(16)), (1, 5, 3)); // one list, PCIBus, three descriptors
        assert_eq!((out[20], out[21], out[22]), (1, 1, 1)); // port, exclusive, I/O
        assert_eq!((w(24), w(32)), (0x1000, 0x100));
        assert_eq!(out[36], 3); // memory
        assert_eq!((w(40), w(48)), (0x8000_0000, 0x1000));
        assert_eq!((out[52], out[53]), (2, 3)); // interrupt, shared
        assert_eq!((w(56), w(60), w(64)), (8, 8, 1));
    }
}
