use super::*;
use std::vec::Vec;

const NONE: Bar = Bar { size: 0, io: false, kind: 0 };

/// One implemented base address register: its size and the type bits it reads back.
#[derive(Clone, Copy)]
struct Bar {
    size: u32,
    io: bool,
    /// Bits 3:0 for a memory BAR (2 below 1 MiB, 4 64-bit, 8 prefetchable).
    kind: u32,
}

const fn io(size: u32) -> Bar {
    Bar { size, io: true, kind: 1 }
}

const fn mem(size: u32) -> Bar {
    Bar { size, io: false, kind: 0 }
}

const fn mem64(size: u32) -> Bar {
    Bar { size, io: false, kind: 4 }
}

const fn below_1m(size: u32) -> Bar {
    Bar { size, io: false, kind: 2 }
}

#[derive(Clone)]
struct Card {
    id: u32,
    bars: [Bar; 6],
    rom: u32,
    regs: std::collections::BTreeMap<u32, u32>,
}

impl Card {
    fn new(id: u32, bars: [Bar; 6], rom: u32) -> Card {
        Card { id, bars, rom, regs: Default::default() }
    }

    fn get(&self, reg: u32) -> u32 {
        self.regs.get(&reg).copied().unwrap_or(0)
    }
}

/// Eight slots of cards with writable base registers, a write log and the Device registers.
struct Fake {
    cards: [Option<Card>; 8],
    device: [Option<u32>; 8],
    reads: Vec<(u32, u32)>,
    writes: Vec<(u32, u32, u32)>,
}

impl Fake {
    fn new() -> Fake {
        Fake { cards: Default::default(), device: [None; 8], reads: Vec::new(), writes: Vec::new() }
    }
}

impl Bridge for Fake {
    fn cfg_read(&mut self, slot: u32, reg: u32) -> u32 {
        self.reads.push((slot, reg));
        let Some(c) = self.cards[slot as usize].as_ref() else { return u32::MAX };
        match reg {
            0 => c.id,
            0x10..=0x24 => {
                let bar = c.bars[((reg - 0x10) / 4) as usize];
                if bar.size == 0 {
                    return 0;
                }
                let keep = if bar.io { 3 } else { 0xf };
                (c.get(reg) & !(bar.size - 1) & !keep) | bar.kind
            }
            0x30 if c.rom == 0 => 0,
            0x30 => c.get(reg) & !(c.rom - 1) & 0xffff_f000,
            _ => c.get(reg),
        }
    }

    fn cfg_write(&mut self, slot: u32, reg: u32, v: u32) {
        self.writes.push((slot, reg, v));
        self.cards[slot as usize].as_mut().expect("a card").regs.insert(reg, v);
    }

    fn set_device(&mut self, slot: u32, v: u32) {
        self.device[slot as usize] = Some(v);
    }
}

fn run(f: &mut Fake) -> Vec<Placed> {
    let mut seen = Vec::new();
    let present = (0..8).filter(|s| f.cards[*s as usize].is_some()).fold(0, |m, s| m | 1 << s);
    assign(f, present, |p| seen.push(p));
    seen
}

/// The layout chips `platforms/ip30/prom-pci-assignment.md` works through: a 256-byte I/O BAR 0, a 64-bit 4 KiB memory BAR 1,
/// a 256-byte I/O BAR 3 and a 64 KiB ROM.
fn aic1160() -> Card {
    Card::new(0x1160_9004, [io(0x100), mem64(0x1000), NONE, io(0x100), NONE, NONE], 0x1_0000)
}

fn addr(f: &Fake, slot: usize, reg: u32) -> u32 {
    f.cards[slot].as_ref().unwrap().get(reg)
}

#[test]
fn a_card_with_the_pages_layout_lands_where_the_page_computes_it() {
    let mut f = Fake::new();
    f.cards[0] = Some(aic1160());
    run(&mut f);
    assert_eq!(addr(&f, 0, 0x10), 0x20_0000, "I/O BAR 0 at the slot's 2 MiB granule");
    assert_eq!(addr(&f, 0, 0x14), 0x20_0000, "memory space is a pool of its own");
    assert_eq!(addr(&f, 0, 0x18), 0, "the upper dword of the 64-bit BAR is written zero and never sized");
    assert_eq!(addr(&f, 0, 0x1c), 0x20_4000, "the next I/O BAR starts on 0x4000 after the first one's 0x100 bytes");
    assert_eq!(addr(&f, 0, 0x30), 0x21_0000, "the ROM after the memory BAR, aligned to its size, enable bit clear");
}

#[test]
fn slot_1_starts_a_2_mib_granule_further_on_and_slot_2_a_1_mib_one() {
    let mut f = Fake::new();
    for s in 0..3 {
        f.cards[s] = Some(aic1160());
    }
    run(&mut f);
    assert_eq!([addr(&f, 0, 0x10), addr(&f, 1, 0x10)], [0x20_0000, 0x40_0000]);
    assert_eq!([addr(&f, 0, 0x14), addr(&f, 1, 0x14)], [0x20_0000, 0x40_0000]);
    assert_eq!(addr(&f, 1, 0x1c), 0x40_4000);
    assert_eq!(addr(&f, 1, 0x30), 0x41_0000);
    assert_eq!(addr(&f, 2, 0x10), 0x50_0000, "1 MiB granules from slot 2: the next megabyte past slot 1's last I/O BAR");
    assert_eq!(addr(&f, 2, 0x14), 0x50_0000, "and past slot 1's ROM");
}

#[test]
fn the_device_register_names_bar_0s_window_and_whether_it_is_memory() {
    let mut f = Fake::new();
    f.cards[0] = Some(aic1160());
    f.cards[1] = Some(Card::new(0x1234_1000, [mem(0x1000), NONE, NONE, NONE, NONE, NONE], 0));
    f.cards[3] = Some(aic1160());
    let seen = run(&mut f);
    assert_eq!(f.device[0], Some(0x1001_0002), "I/O BAR 0 at 0x200000: megabyte 2, no memory bit");
    assert_eq!(f.device[1], Some(0x1001_1000 | 4), "memory BAR 0 at 0x400000: megabyte 4 and the memory bit");
    assert_eq!(f.device[3], Some(0x1001_0004), "slot 1 rounded the I/O cursor to 4 MiB though it placed no I/O BAR");
    assert!(seen.contains(&Placed::Device { slot: 0, value: 0x1001_0002 }));
    assert_eq!(f.device[2], None, "an empty slot is not written");
}

#[test]
fn the_walk_stops_at_the_first_bar_that_sizes_to_zero_and_the_rest_stay_unplaced() {
    let mut f = Fake::new();
    f.cards[0] = Some(Card::new(0x1111_2222, [io(0x100), NONE, NONE, io(0x100), mem(0x1000), NONE], 0));
    run(&mut f);
    assert_eq!(addr(&f, 0, 0x10), 0x20_0000);
    assert_eq!(addr(&f, 0, 0x1c), 0, "BAR 3 follows an absent BAR 1, so it is never reached");
    assert_eq!(addr(&f, 0, 0x20), 0);
}

#[test]
fn a_small_bar_takes_a_4_kib_aligned_address_and_advances_the_cursor_by_its_own_size() {
    let mut f = Fake::new();
    f.cards[2] = Some(Card::new(0x1111_2222, [mem(0x10), mem(0x10), io(4), io(4), NONE, NONE], 0));
    run(&mut f);
    assert_eq!(addr(&f, 2, 0x10), 0x10_0000);
    assert_eq!(addr(&f, 2, 0x14), 0x10_4000, "aligned to 0x4000 even though the BAR is 16 bytes");
    assert_eq!(addr(&f, 2, 0x18), 0x10_0000, "the I/O pool is separate and its cursor starts at 0x10, rounded to the granule");
    assert_eq!(addr(&f, 2, 0x1c), 0x10_4000);
}

#[test]
fn a_below_1_mib_bar_comes_from_the_low_pool_and_one_that_does_not_fit_ends_the_walk() {
    let mut f = Fake::new();
    f.cards[2] = Some(Card::new(0x1111_2222, [below_1m(0x8000), below_1m(0x20_0000), mem(0x1000), NONE, NONE, NONE], 0));
    run(&mut f);
    assert_eq!(addr(&f, 2, 0x10), 0x8000, "the low pool's cursor starts at 0x10 and rounds up to the BAR's size");
    assert_eq!(addr(&f, 2, 0x14), 0, "2 MiB cannot fit below 1 MiB: the BAR stays unplaced");
    assert_eq!(addr(&f, 2, 0x18), 0, "and the walk ends there");
}

#[test]
fn the_ioc3_gets_bar_0_and_no_other_bar_and_no_rom() {
    let mut f = Fake::new();
    let mut c = Card::new(IOC3_ID, [mem(0x10_0000), mem(0x1000), NONE, NONE, NONE, NONE], 0x1_0000);
    c.regs.insert(0x30, 0x1234_0000);
    f.cards[2] = Some(c);
    let seen = run(&mut f);
    assert_eq!(addr(&f, 2, 0x10), 0x10_0000);
    assert_eq!(addr(&f, 2, 0x14), 0);
    assert_eq!(addr(&f, 2, 0x30), 0x1234_0000, "the expansion ROM register is never written");
    assert_eq!(addr(&f, 2, 0x04), 7);
    assert_eq!(seen.len(), 2, "one BAR and the Device register");
}

#[test]
fn the_command_word_is_cleared_before_any_bar_is_touched_and_ends_with_7_ored_in() {
    let mut f = Fake::new();
    let mut c = aic1160();
    c.regs.insert(0x04, 0x0140);
    f.cards[0] = Some(c);
    run(&mut f);
    assert_eq!(f.writes[0], (0, 0x04, 0), "before the first BAR is written");
    let last = f.writes.last().unwrap();
    assert_eq!(*last, (0, 0x04, 7), "the word read back was the cleared one");
    assert!(f.writes.iter().position(|w| w.1 == 0x10).unwrap() > 0);
}

#[test]
fn an_empty_slot_a_zero_id_and_a_slot_not_offered_are_left_alone() {
    let mut f = Fake::new();
    f.cards[0] = Some(Card::new(0, [io(0x100), NONE, NONE, NONE, NONE, NONE], 0));
    f.cards[1] = Some(aic1160());
    f.cards[2] = Some(aic1160());
    assign(&mut f, 0b011, |_| {});
    assert_eq!(addr(&f, 0, 0x10), 0, "a zero identification word");
    assert_eq!(addr(&f, 2, 0x10), 0, "slot 2 was not offered");
    assert!(f.reads.iter().all(|(s, _)| *s != 2), "never read");
    assert_eq!(addr(&f, 1, 0x10), 0x20_0000, "no card before it, so the cursors start fresh");
    assert_eq!(f.device[0], None);
}

#[test]
fn the_pass_runs_for_an_xbridge_and_for_a_bridge_in_pci_mode() {
    assert!(runs_for(0x3d00_2049, 0), "an XBridge, part 0xd002 in bits 27:12");
    assert!(runs_for(0x3c00_206d, 0x20), "a Bridge (0xc002) with PCI mode in Status");
    assert!(runs_for(0x3c00_206d, 0x62), "the Octane2's Status, strap bit included");
    assert!(!runs_for(0x3c00_206d, 0x40), "a Bridge not in PCI mode is left alone");
}
