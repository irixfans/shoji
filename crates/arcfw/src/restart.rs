//! ARC restart blocks, one per CPU, chained from the SPB. NT's `HalStartNextProcessor` finds a
//! block with ProcessorReady set, fills its save area and sets ProcessorStart.

/// The SPB's address through KSEG0, where the HAL reads it and the first restart block's pointer at word 3.
pub const SPB_KSEG0: u32 = 0x8000_1000;
pub const SIGNATURE: u32 = 0x4254_5352;
pub const WORDS: usize = 16;
const HEADER_WORDS: usize = 10;
/// QEMU's Origin 2000 and Onyx2 take up to eight processors.
pub const MAX_CPUS: usize = 8;
pub const BYTES: u32 = (WORDS * 4) as u32;
pub const BOOT_STATUS: usize = 7;
pub const READY: u32 = 0x40;
/// ProcessorStart, which the HAL sets in a ready block to release its parked processor.
pub const START: u32 = 0x100;

/// Whether `p` can be a restart block's address: KSEG0 or KSEG1, doubleword aligned.
pub fn block_address(p: u32) -> bool {
    (0x8000_0000..0xc000_0000).contains(&p) && p % 8 == 0
}
pub const STARTED_AND_FINISHED: u32 = 0x3;

/// Processor positions a node has: two interfaces, slots A and B.
pub const POSITIONS: usize = 4;

/// Whether a processor sits in a position, from its CPU_PRESENT register as a little-endian processor reads it (byte-reversed).
pub fn present(le_read: u64) -> bool {
    le_read.swap_bytes() & 1 != 0
}

/// Processors a node can start: those fitted, at least the boot processor and at most `MAX_CPUS`.
pub fn fitted(le_reads: [u64; POSITIONS]) -> u32 {
    (le_reads.iter().filter(|&&r| present(r)).count() as u32).clamp(1, MAX_CPUS as u32)
}

/// The restart block a parked processor in `position` takes: its place among the fitted positions, the boot processor's being 0.
/// The parking code in devarc's ip35 stage computes the same count from the same registers.
pub fn rank(le_reads: [u64; POSITIONS], position: usize) -> usize {
    le_reads[..position].iter().filter(|&&r| present(r)).count()
}

/// 8-aligned so a restart can rewrite a block's id and status as one doubleword.
#[repr(align(8))]
pub struct Blocks {
    pub b: [[u32; WORDS]; MAX_CPUS],
    /// Guest address of `b`, set by `link`.
    base: u32,
}

fn checksum(b: &[u32; WORDS]) -> u32 {
    b.iter().fold(0u32, |s, w| s.wrapping_add(*w)).wrapping_neg()
}

impl Blocks {
    pub const fn new() -> Blocks {
        Blocks { b: [[0; WORDS]; MAX_CPUS], base: 0 }
    }

    pub fn link(&mut self, self_addr: u32) {
        self.base = self_addr + core::mem::offset_of!(Blocks, b) as u32;
    }

    pub fn addr(&self, i: usize) -> u32 {
        self.base + i as u32 * BYTES
    }

    /// Build the block for processor `id` (index `i`) and link it after block `i - 1`.
    pub fn chain(&mut self, i: usize, id: u32, ready: bool) {
        let b = &mut self.b[i];
        *b = [0; WORDS];
        b[0] = SIGNATURE;
        b[1] = BYTES;
        b[2] = 1 | (2 << 16); // Version 1, Revision 2 (two halfwords)
        b[5] = 0; // BootMasterId
        b[6] = id;
        b[BOOT_STATUS] = if ready { READY } else { 0 };
        b[9] = ((WORDS - HEADER_WORDS) * 4) as u32; // SaveAreaLength
        b[8] = checksum(b);
        if i > 0 {
            let next = self.addr(i);
            let p = &mut self.b[i - 1];
            p[3] = next;
            p[8] = 0;
            p[8] = checksum(p);
        }
    }

    /// BootStarted and BootFinished are set just before control goes to the loader.
    pub fn boot_started(&mut self, i: usize) {
        let b = &mut self.b[i];
        b[BOOT_STATUS] |= STARTED_AND_FINISHED;
        b[8] = 0;
        b[8] = checksum(b);
    }
}

impl Default for Blocks {
    fn default() -> Self {
        Blocks::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(b: &[u32; WORDS]) -> bool {
        b.iter().fold(0u32, |s, w| s.wrapping_add(*w)) == 0
    }

    #[test]
    fn blocks_chain_and_every_checksum_sums_to_zero() {
        let mut r = Blocks::new();
        r.link(0x1000);
        r.chain(0, 0, false);
        r.chain(1, 1, true);
        assert_eq!(r.b[0][3], r.addr(1));
        assert!(valid(&r.b[0]) && valid(&r.b[1]));
        r.boot_started(0);
        assert_eq!(r.b[0][BOOT_STATUS] & 3, 3);
        assert!(valid(&r.b[0]));
    }

    #[test]
    fn a_block_pair_of_id_and_status_is_one_aligned_doubleword() {
        assert_eq!(core::mem::align_of::<Blocks>(), 8);
        assert_eq!(core::mem::offset_of!(Blocks, b), 0);
        assert_eq!((6 * 4) % 8, 0, "ProcessorId is on a doubleword with BootStatus");
        assert_eq!(BOOT_STATUS, 7);
    }

    #[test]
    fn only_aligned_kernel_addresses_can_be_blocks() {
        assert!(block_address(0xa000_2000) && block_address(0x8000_2040));
        assert!(!block_address(0) && !block_address(0xa000_2004) && !block_address(0x0000_2000) && !block_address(0xc000_2000));
    }

    /// CPU_PRESENT as a little-endian processor reads it: bit 0 lands in the top byte.
    const IN: u64 = 1 << 56;

    #[test]
    fn the_count_comes_from_the_presence_registers_byte_reversed() {
        assert_eq!(fitted([IN, 0, IN, 0]), 2, "the Origin 300: slices A and C");
        assert_eq!(fitted([IN, IN, IN, IN]), 4);
        assert_eq!(fitted([IN, IN, IN, 0]), 3);
        assert_eq!(fitted([IN, 0, 0, IN]), 2);
        assert_eq!(fitted([0, 0, 0, 0]), 1, "the boot processor is always there");
        assert_eq!(fitted([1, 1, 1, 1]), 1, "the unswapped bit is not the presence bit");
        assert!(present(IN | 0xff00) && !present(0xff00));
    }

    #[test]
    fn a_parked_processor_takes_the_block_of_its_place_among_the_fitted() {
        let a_c = [IN, 0, IN, 0];
        assert_eq!((rank(a_c, 0), rank(a_c, 2)), (0, 1));
        let all = [IN; 4];
        assert_eq!((1..4).map(|p| rank(all, p)).collect::<std::vec::Vec<_>>(), [1, 2, 3]);
        assert_eq!(rank([IN, 0, IN, IN], 3), 2, "a gap does not leave a hole in the chain");
    }

    #[test]
    fn eight_blocks_chain_and_the_last_ends_the_list() {
        let mut r = Blocks::new();
        r.link(0x1000);
        assert_eq!(r.b.len(), 8);
        for i in 0..MAX_CPUS {
            r.chain(i, i as u32, false);
        }
        let mut at = r.addr(0);
        for i in 0..MAX_CPUS {
            assert_eq!(at, r.addr(i));
            assert!(valid(&r.b[i]));
            at = r.b[i][3];
        }
        assert_eq!(at, 0);
        assert_eq!(r.addr(7), r.addr(0) + 7 * BYTES, "the blocks are contiguous, as the parking code indexes them");
    }

    #[test]
    fn more_processors_than_a_node_has_positions_are_not_invented() {
        assert_eq!(fitted([IN; POSITIONS]), POSITIONS as u32);
        assert!(MAX_CPUS >= POSITIONS);
    }

    #[test]
    fn four_blocks_chain_in_order_and_each_parked_processor_readies_only_its_own() {
        let mut r = Blocks::new();
        r.link(0x1000);
        for i in 0..4 {
            r.chain(i, i as u32, false);
        }
        let mut at = r.addr(0);
        for i in 0..4 {
            assert_eq!(at, r.addr(i));
            assert!(valid(&r.b[i]));
            assert_eq!(r.b[i][6], i as u32);
            at = r.b[i][3];
        }
        assert_eq!(at, 0, "the last block ends the list");
        let reads = [IN; 4];
        for p in [3, 1, 2] {
            r.b[rank(reads, p)][BOOT_STATUS] |= READY;
        }
        let ready: std::vec::Vec<bool> = r.b[..4].iter().map(|b| b[BOOT_STATUS] & READY != 0).collect();
        assert_eq!(ready, [false, true, true, true]);
        r.boot_started(0);
        assert_eq!(r.b[0][BOOT_STATUS], STARTED_AND_FINISHED);
    }
}
