//! Main memory and the MC registers as a little-endian CPU sees them, for the big-endian code that
//! writes what little-endian code reads. Indy and Indigo2 memory is doubleword-invariant: the bits a
//! big-endian access reaches at `a` are reached by a little-endian byte at `a ^ 7`, halfword at
//! `a ^ 6`, word at `a ^ 4` and doubleword at `a`. Established at specification level only, not
//! observed on hardware (chips `cfd642ee`, platforms/ip22/reset-byte-order.md section 7.2). Devices
//! do not follow this: word registers keep their address and 8-bit ones sit at word offset +0
//! (design section 3).
//!
//! The stub (`chainload/ip22`) includes this file, so it stays free of `std` outside the tests.

/// The word slot a big-endian store must fill for a little-endian word load at word index `i`.
pub const fn le_word_slot(i: usize) -> usize {
    i ^ 1
}

/// The words to store, in place, for a doubleword of a file that a big-endian DMA left byte for
/// byte: `be_lo` at `A` and `be_hi` at `A + 4`. Little-endian loads then read the file's bytes
/// as a little-endian image, whatever their width.
pub const fn le_image_pair(be_lo: u32, be_hi: u32) -> (u32, u32) {
    (be_hi.swap_bytes(), be_lo.swap_bytes())
}

/// The word of the MC register at `off` that a big-endian CPU reaches. Each register answers at two
/// word addresses four apart: the odd one for a big-endian CPU, the even one for a little-endian
/// CPU (established; MC specification 5).
pub const fn mc_big_endian_word(off: u32) -> u32 {
    0x1fa0_0000 + (off & !4) + 4
}

/// CPUCTRL0 as a big-endian CPU stores it to restart little-endian: the value read, `LITTLE` and
/// `WR_ST` set, `SIN` and `WRST` clear.
pub const fn restart_little(cpuctrl0: u32) -> u32 {
    const SIN: u32 = 1 << 9;
    const WRST: u32 = 1 << 19;
    cpuctrl0 & !(SIN | WRST) | 1 << 18 | 1 << 16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memory in the big-endian view: byte `n` of a little-endian access at `a` is the byte a
    /// big-endian CPU reaches at `(a + n) ^ 7`.
    struct Dram([u8; 64]);

    impl Dram {
        fn be_store32(&mut self, a: usize, v: u32) {
            self.0[a..a + 4].copy_from_slice(&v.to_be_bytes());
        }
        fn be_load32(&self, a: usize) -> u32 {
            u32::from_be_bytes(self.0[a..a + 4].try_into().unwrap())
        }
        fn le_load(&self, a: usize, size: usize) -> u64 {
            (0..size).fold(0, |v, n| v | u64::from(self.0[(a + n) ^ 7]) << (8 * n))
        }
    }

    #[test]
    fn the_model_is_the_discriminating_case_of_the_chips_page() {
        let mut m = Dram([0; 64]);
        m.be_store32(8, 0x1122_3344);
        m.be_store32(12, 0x5566_7788);
        assert_eq!(m.le_load(8, 4), 0x5566_7788, "a word-invariant memory would read 0x11223344");
        assert_eq!((m.le_load(8, 1), m.le_load(15, 1)), (0x88, 0x11));
    }

    /// A file as the PROM's big-endian DMA leaves it: byte `i` at address `i`.
    fn dma(file: &[u8]) -> Dram {
        let mut m = Dram([0; 64]);
        m.0[..file.len()].copy_from_slice(file);
        m
    }

    fn swap_in_place(m: &mut Dram, len: usize) {
        for a in (0..len.next_multiple_of(8)).step_by(8) {
            let (lo, hi) = le_image_pair(m.be_load32(a), m.be_load32(a + 4));
            m.be_store32(a, lo);
            m.be_store32(a + 4, hi);
        }
    }

    #[test]
    fn a_staged_image_reads_as_the_file_at_every_width() {
        let file: [u8; 24] = core::array::from_fn(|i| 0x10 + 7 * i as u8);
        let mut m = dma(&file);
        swap_in_place(&mut m, file.len());
        for a in (0..24).step_by(8) {
            assert_eq!(m.le_load(a, 8), u64::from_le_bytes(file[a..a + 8].try_into().unwrap()));
        }
        for a in (0..24).step_by(4) {
            assert_eq!(m.le_load(a, 4), u64::from(u32::from_le_bytes(file[a..a + 4].try_into().unwrap())));
        }
        for a in (0..24).step_by(2) {
            assert_eq!(m.le_load(a, 2), u64::from(u16::from_le_bytes(file[a..a + 2].try_into().unwrap())));
        }
        for (a, b) in file.iter().enumerate() {
            assert_eq!(m.le_load(a, 1), u64::from(*b));
        }
    }

    #[test]
    fn a_word_swap_alone_is_not_enough() {
        let file: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut m = dma(&file);
        for a in [0, 4] {
            m.be_store32(a, m.be_load32(a).swap_bytes());
        }
        assert_eq!(m.le_load(0, 4), 0x0807_0605, "the first word reads the second");
    }

    #[test]
    fn a_file_that_ends_inside_a_doubleword_is_read_up_to_its_end() {
        let file = *b"NAME=ntenv";
        let mut m = dma(&file);
        swap_in_place(&mut m, file.len());
        let read: std::vec::Vec<u8> = (0..file.len()).map(|a| m.le_load(a, 1) as u8).collect();
        assert_eq!(read, file);
    }

    #[test]
    fn a_hand_off_block_reads_back_word_for_word() {
        let block = [0x1e11_f00d, 0xa002_0000, 1, 2, 3, 0xa006_0000, 0x2000_0000, 4, 7];
        let mut m = Dram([0; 64]);
        for (i, w) in block.iter().enumerate() {
            m.be_store32(4 * le_word_slot(i), *w);
        }
        for (i, w) in block.iter().enumerate() {
            assert_eq!(m.le_load(4 * i, 4), u64::from(*w), "word {i}");
        }
        assert!(4 * le_word_slot(8) + 4 <= 40, "the last word stays in the block's five doublewords");
    }

    #[test]
    fn a_big_endian_cpu_reaches_the_odd_word_of_the_registers_the_stub_uses() {
        assert_eq!(mc_big_endian_word(mc::CPUCTRL0), 0x1fa0_0004);
        assert_eq!((mc_big_endian_word(0xc0), mc_big_endian_word(0xc8)), (0x1fa0_00c4, 0x1fa0_00cc));
        assert_eq!(mc_big_endian_word(0xc4), mc_big_endian_word(0xc0), "an offset already odd names the same register");
        assert_eq!(mc_big_endian_word(mc::CPUCTRL0) - 4, mc::MC, "the little-endian view is the even word");
    }

    #[test]
    fn the_restart_value_is_the_read_value_with_little_and_wr_st_and_no_other_request() {
        use mc::cpuctrl0::*;
        let read = INT_EN | 0x40 | SIN | WRST;
        assert_eq!(restart_little(read), mc::with_little(read) | WR_ST);
        assert_eq!(restart_little(read), INT_EN | 0x40 | LITTLE | WR_ST);
    }
}
