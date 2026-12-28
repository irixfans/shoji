//! The IP35 part of the chain loader: where the record and layer sit in the flash tail and in RAM, the Bedrock's
//! memory configuration and the reset stores. The stub, the shim and the layer share these values.
use crate::ip27::{LAYER_MAX, MEMORY_FREE, RECORD_MAX};

pub use crate::ip27::{LAYER_PHYS, RECORD_PHYS, STAGING_PAGES};

/// The node's own Bedrock register window (physical `0x0100_0000`).
pub const HUB_PHYS: u32 = 0x0100_0000;
/// The memory configuration doubleword (bank enables and sizes by lane, swap selector in bits 33:32). The PROM's alias
/// `+0x1f80008` is this window's `+0x780008`.
pub const MD_MEMORY_CONFIG: u32 = HUB_PHYS + 0x78_0008;
/// Network interface reset enable and port reset: the stock PROM's and IRIX 6.5.30's restart stores 1, then 6.
pub const NI_RESET_ENABLE: u32 = HUB_PHYS + 0x68_0010;
pub const NI_PORT_RESET: u32 = HUB_PHYS + 0x68_0008;
pub const RESET_ENABLE: u64 = 1;
pub const PORT_RESET_LOCAL: u64 = 6;

/// The record and layer in the flash tail (past the 6.210 payload), and the bytes the stub copies to RAM at `RECORD_PHYS`.
pub const BLOB_FLASH: u32 = 0x16_8800;
pub const BLOB_BYTES: u32 = RECORD_MAX + LAYER_MAX;
/// The layer's entry in RAM, uncached.
pub const LAYER_ENTRY: u32 = 0xa000_0000 | LAYER_PHYS;
/// The PROM's restart parameter block; a stale signature would send a second processor to a dead restart block.
pub const SPB_PHYS: u32 = 0x1000;

/// The node's own number (the stock PROM's waiter reads bits 38:32) and the processor-interface registers, by node alias:
/// interface 0, and interface 1 `PI1_OFFSET` on; slot B is `+8`.
pub const NODE_ID: u32 = HUB_PHYS + 0x60_0000;
pub const PI_CPU_NUM: u32 = HUB_PHYS + 0x20;
pub const NODE_PI: u32 = 0x0180_0000;
pub const PI1_OFFSET: u32 = 0x20_0000;
pub const CPU_PRESENT_A: u32 = 0x40;
pub const CPU_ENABLE_A: u32 = 0x50;
/// The stock PROM's launch routine (chips `platforms/ip35/prom-restart-blocks.md`): `(nasid, slice, entry, arg, sp, gp)`.
pub const PROM_LAUNCH: u64 = 0xffff_ffff_bfc0_0038;

/// The node directory's launch entry (offset of the blocks at `+8`, stride at `+40`), and the magic a processor in the PROM's
/// wait loop keeps at the start of its block (chips `platforms/ip35/prom-restart-blocks.md`).
pub const LAUNCH_DIR: u32 = 0x2000;
pub const LAUNCH_MAGIC: u64 = 0xaddb_ead2_addb_ead3;

/// What parking the other processors needs of the node: the Bedrock's registers and the PROM's launch routine.
pub trait Park {
    fn hub(&mut self, pa: u32) -> u64;
    /// The doubleword at node-local `offset` of `nasid`'s memory, read uncached.
    fn node_word(&mut self, nasid: u64, offset: u32) -> u64;
    /// Hands `slice` a RAM spin loop through the PROM's launch routine; the loop sets the slice's flag on arrival.
    fn launch(&mut self, nasid: u64, slice: u32);
    fn parked(&mut self, slice: u32) -> bool;
    fn delay_us(&mut self, us: u32);
}

/// How long a launched processor has to arrive: its wait loop looks for a launch every 20,000 interface reads.
const PARK_WAIT_MS: u32 = 5000;
/// How long a processor still in the PROM's boot has to reach the wait loop; only a stuck one runs this out.
const ENTER_WAIT_MS: u32 = 30_000;

/// Why a processor could not be parked.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Stuck {
    /// Never reached the PROM's wait loop: its boot is not finished (or hung), so a launch to it would be wiped.
    NotWaiting(u32),
    /// Was launched while in the wait loop and did not take the launch.
    NoArrival(u32),
}

/// Whether `slice` is in the PROM's wait loop: the loop keeps its magic at the start of the slice's launch block.
fn in_wait_loop<P: Park>(p: &mut P, nasid: u64, slice: u32) -> bool {
    let first = p.node_word(nasid, LAUNCH_DIR + 8);
    let stride = p.node_word(nasid, LAUNCH_DIR + 40);
    p.node_word(nasid, (first + stride * u64::from(slice)) as u32) == LAUNCH_MAGIC
}

/// Moves every other present, enabled processor out of the stock PROM's wait loop, which runs from the flash the shim
/// erases, into a spin in RAM. Each is launched only once it is in that loop, and returns their slice mask once each has
/// arrived; `Err` names the first that did not and how far it got.
pub fn park_others<P: Park>(p: &mut P) -> Result<u32, Stuck> {
    let me = p.hub(PI_CPU_NUM) as u32 & 3;
    let nasid = p.hub(NODE_ID) >> 32 & 0x7f;
    let reg = |slice: u32, r: u32| NODE_PI + (slice >> 1) * PI1_OFFSET + r + 8 * (slice & 1);
    let mut mask = 0;
    for slice in (0..4).filter(|&s| s != me) {
        if p.hub(reg(slice, CPU_PRESENT_A)) & 1 != 0 && p.hub(reg(slice, CPU_ENABLE_A)) & 1 != 0 {
            for _ in 0..ENTER_WAIT_MS {
                if in_wait_loop(p, nasid, slice) {
                    break;
                }
                p.delay_us(1000);
            }
            if !in_wait_loop(p, nasid, slice) {
                return Err(Stuck::NotWaiting(slice));
            }
            p.launch(nasid, slice);
            mask |= 1 << slice;
        }
    }
    for slice in (0..4).filter(|&s| mask >> s & 1 != 0) {
        for _ in 0..PARK_WAIT_MS {
            if p.parked(slice) {
                break;
            }
            p.delay_us(1000);
        }
        if !p.parked(slice) {
            return Err(Stuck::NoArrival(slice));
        }
    }
    Ok(mask)
}

/// ARC memory type the saved ranges carry for usable RAM.
pub const MEMORY_FREE_KIND: u8 = MEMORY_FREE;

/// Size of one populated bank from its lane's code: 32 MiB shifted left by the code, 0 meaning none.
pub const fn bank_bytes(code: u64) -> u64 {
    if code == 0 { 0 } else { 32 << 20 << code }
}

/// The `(first page, pages)` of each enabled bank: lane `l` holds its size code in bits `8l+7:8l+4` and the enables of banks
/// `2l` and `2l+1` below; a bank starts at its number << 30, address bits 31:30 xor the swap (PROM 6.210, chips `prom-md-config`).
pub fn banks(config: u64) -> impl Iterator<Item = (u32, u32)> {
    let swap = (config >> 32) & 3;
    (0..8u64).filter_map(move |b| {
        let lane = config >> (8 * (b >> 1));
        let bytes = bank_bytes(lane >> 4 & 15);
        if lane >> (b & 1) & 1 == 0 || bytes == 0 {
            return None;
        }
        let number = (b & 4) | ((b & 3) ^ swap);
        Some((((number << 30) >> 12) as u32, (bytes >> 12) as u32))
    })
}

/// Every bank enabled at 1 GiB (size code 5), as the PROM's own default word has them while it sizes.
pub const SIZING_CONFIG: u64 = 0x5353_5353;

/// Data memory as `bank_code` reaches it: `read` is `None` where nothing answers.
pub trait BankMemory {
    fn read(&mut self, pa: u64) -> Option<u32>;
    fn write(&mut self, pa: u64, value: u32);
}

/// The size code of the bank at `base`, 0 if none: a pattern at each size's last word, written from the top down, so that
/// on a smaller bank the larger ones alias onto it and are overwritten. Needs the bank enabled at code 5.
pub fn bank_code(m: &mut impl BankMemory, base: u64) -> u64 {
    let last = |code: u64| base + bank_bytes(code) - 4;
    let pattern = |code: u64| 0x5a5a_0000 | code as u32;
    for code in (1..=5).rev() {
        if m.read(last(code)).is_some() {
            m.write(last(code), pattern(code));
        }
    }
    (1..=5).take_while(|&c| m.read(last(c)) == Some(pattern(c))).last().unwrap_or(0)
}

/// The configuration word for eight measured banks; a pair shares its lane's code, the smaller of the two as in the PROM.
pub fn config_for(codes: [u64; 8]) -> u64 {
    (0..4).fold(0, |word, lane| {
        let (a, b) = (codes[2 * lane], codes[2 * lane + 1]);
        let code = if a == 0 || b == 0 { a | b } else { a.min(b) };
        word | (code << 4 | u64::from(a != 0) | u64::from(b != 0) << 1) << (8 * lane)
    })
}

/// The bytes of RAM `config`'s banks give contiguously from physical 0 (without a bank swap, they list in address order).
pub fn ram_from_zero(config: u64) -> u64 {
    banks(config).fold(0, |top, (first, pages)| if u64::from(first) <= top { u64::from(first + pages) } else { top }) << 12
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ip27::STAGING_PHYS;
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn the_stages_own_word_is_one_256_mib_bank() {
        // devarc's reset-vector stage writes 0x31: bank 0 on, size code 3
        assert_eq!(banks(0x31).collect::<Vec<_>>(), [(0, 0x1_0000)]);
    }

    #[test]
    fn a_pair_of_banks_in_one_lane_shares_the_code() {
        // 0x33: banks 0 and 1 of 256 MiB; bank 1 starts at 1 GiB
        assert_eq!(banks(0x33).collect::<Vec<_>>(), [(0, 0x1_0000), (0x4_0000, 0x1_0000)]);
    }

    #[test]
    fn size_codes_follow_the_32_mib_shift_and_five_is_a_gibibyte() {
        assert_eq!((bank_bytes(0), bank_bytes(1), bank_bytes(3), bank_bytes(5)), (0, 64 << 20, 256 << 20, 1 << 30));
    }

    #[test]
    fn a_disabled_or_unsized_bank_is_not_listed() {
        assert_eq!(banks(0x30).count(), 0);
        assert_eq!(banks(0x01).count(), 0);
        // the bits above the lanes (the PROM sets 7 << 56) change nothing
        assert_eq!(banks(0x0700_0000_0000_0031).collect::<Vec<_>>(), [(0, 0x1_0000)]);
    }

    #[test]
    fn the_swap_selector_moves_banks_within_their_four() {
        // bank 0 on with swap 1: it sits where bank 1 would
        assert_eq!(banks(1 << 32 | 0x31).collect::<Vec<_>>(), [(0x4_0000, 0x1_0000)]);
        assert_eq!(banks(0x31 | 0x31 << 16).collect::<Vec<_>>().len(), 2);
    }

    /// Banks of the given sizes, each decoded at `bank << 30`; a smaller bank's addresses wrap, as DIMMs do.
    struct Dimms([u64; 8], std::collections::BTreeMap<u64, u32>);

    impl BankMemory for Dimms {
        fn read(&mut self, pa: u64) -> Option<u32> {
            let size = self.0[(pa >> 30) as usize];
            (size != 0).then(|| *self.1.get(&((pa >> 30 << 30) + pa % (1 << 30) % size)).unwrap_or(&0))
        }
        fn write(&mut self, pa: u64, value: u32) {
            let size = self.0[(pa >> 30) as usize];
            self.1.insert((pa >> 30 << 30) + pa % (1 << 30) % size, value);
        }
    }

    #[test]
    fn each_bank_is_sized_by_where_its_addresses_wrap_and_the_word_maps_them() {
        let mut m = Dimms([256 << 20, 256 << 20, 1 << 30, 512 << 20, 0, 0, 64 << 20, 0], Default::default());
        let codes = core::array::from_fn(|b| bank_code(&mut m, (b as u64) << 30));
        assert_eq!(codes, [3, 3, 5, 4, 0, 0, 1, 0]);
        let word = config_for(codes);
        assert_eq!(word, 0x11_00_43_33, "lane 1's two banks take the smaller code");
        assert_eq!(ram_from_zero(word), 256 << 20, "bank 1 is a gigabyte up");
        assert_eq!(ram_from_zero(config_for([5, 5, 3, 0, 0, 0, 0, 0])), (2 << 30) + (256 << 20));
    }

    #[test]
    fn the_tail_holds_the_blob_and_the_stub_copies_whole_words() {
        assert!(BLOB_FLASH >= 0x16_86a8 && BLOB_FLASH + BLOB_BYTES <= 0x20_0000 && BLOB_BYTES % 4 == 0);
        assert_eq!(STAGING_PHYS, RECORD_PHYS);
    }


    /// Four processors: slices 0 (the caller), 1, 2 and 3; `arrive` is the slices that answer a launch.
    struct Node {
        launched: Vec<(u64, u32)>,
        flags: u32,
        arrive: u32,
        present: u64,
        enabled: u64,
        waited_us: u32,
        /// When each slice reaches the PROM's wait loop, in microseconds from the start of the wait.
        enters_at_us: [u32; 4],
    }

    impl Node {
        fn new(arrive: u32) -> Self {
            Node { launched: Vec::new(), flags: 0, arrive, present: 0b1111, enabled: 0b1111, waited_us: 0, enters_at_us: [0; 4] }
        }
        fn waiting(&self, slice: u32) -> bool {
            self.waited_us >= self.enters_at_us[slice as usize]
        }
    }

    impl Park for Node {
        fn hub(&mut self, pa: u32) -> u64 {
            match pa {
                PI_CPU_NUM => return 0,
                NODE_ID => return 5 << 32,
                _ => {}
            }
            let off = pa - NODE_PI;
            let slice = off / PI1_OFFSET * 2 + (off & 8) / 8;
            match off % PI1_OFFSET & !8 {
                CPU_PRESENT_A => self.present >> slice & 1,
                CPU_ENABLE_A => self.enabled >> slice & 1,
                r => panic!("unexpected register {r:#x}"),
            }
        }
        fn node_word(&mut self, _nasid: u64, offset: u32) -> u64 {
            let block = |slice: u32| 0x2400 + 0x100 * slice;
            match offset {
                o if o == LAUNCH_DIR + 8 => 0x2400,
                o if o == LAUNCH_DIR + 40 => 0x100,
                o => match (0..4).find(|&slice| o == block(slice)) {
                    Some(slice) if self.waiting(slice) => LAUNCH_MAGIC,
                    Some(_) => 0,
                    None => panic!("unexpected node word {o:#x}"),
                },
            }
        }
        fn launch(&mut self, nasid: u64, slice: u32) {
            self.launched.push((nasid, slice));
            // a launch posted before the loop starts is wiped when it does: the processor never arrives
            if self.waiting(slice) {
                self.flags |= self.arrive & 1 << slice;
            }
        }
        fn parked(&mut self, slice: u32) -> bool {
            self.flags >> slice & 1 != 0
        }
        fn delay_us(&mut self, us: u32) {
            self.waited_us += us;
        }
    }

    #[test]
    fn every_other_processor_is_launched_into_ram_and_waited_for() {
        let mut n = Node::new(0b1110);
        assert_eq!(park_others(&mut n), Ok(0b1110));
        assert_eq!(n.launched, [(5, 1), (5, 2), (5, 3)]);
    }

    #[test]
    fn a_missing_or_disabled_processor_is_left_alone() {
        let mut n = Node::new(0b1110);
        n.present = 0b0111;
        n.enabled = 0b1101;
        assert_eq!(park_others(&mut n), Ok(0b0100));
        assert_eq!(n.launched, [(5, 2)]);
    }

    #[test]
    fn a_processor_still_in_the_proms_boot_is_launched_once_it_waits() {
        let mut n = Node::new(0b1110);
        n.enters_at_us[2] = 20_000_000;
        assert_eq!(park_others(&mut n), Ok(0b1110));
        assert_eq!(n.launched, [(5, 1), (5, 2), (5, 3)]);
    }

    #[test]
    fn a_processor_that_never_arrives_is_named_after_a_bounded_wait() {
        let mut n = Node::new(0b0010);
        assert_eq!(park_others(&mut n), Err(Stuck::NoArrival(2)));
        assert_eq!(n.waited_us, PARK_WAIT_MS * 1000);
    }

    #[test]
    fn a_processor_that_never_reaches_the_wait_loop_is_named_and_not_launched() {
        let mut n = Node::new(0b1110);
        n.enters_at_us[2] = u32::MAX;
        assert_eq!(park_others(&mut n), Err(Stuck::NotWaiting(2)));
        assert_eq!(n.waited_us, ENTER_WAIT_MS * 1000);
        assert_eq!(n.launched, [(5, 1)]);
    }
}
