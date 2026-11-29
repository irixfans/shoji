//! The byte-lane rule a little-endian CPU sees a big-endian chip through: where a register access
//! lands and what the bytes read as. Each chip crate finds its rule with its own probe and holds the result.
use crate::Io;

/// How a little-endian CPU reaches a big-endian register block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    /// Same address, same value: the bus does the work.
    Through,
    /// The value passes, a narrow access sits in the mirror position of its doubleword: address
    /// `pa ^ (8 - bytes)`, so a word goes to `pa ^ 4` and a doubleword stays.
    Xor4,
    /// The address stays and every value is byte-reversed.
    Reversed,
}

impl Lane {
    /// Where an access of `bytes` (1, 2, 4 or 8) to the big-endian address `pa` is issued.
    pub const fn addr(self, pa: u64, bytes: u8) -> u64 {
        match self {
            Lane::Xor4 => pa ^ (8 - bytes as u64),
            Lane::Through | Lane::Reversed => pa,
        }
    }

    /// A word as the CPU sees it on the bus (the same conversion both ways).
    pub const fn wire32(self, v: u32) -> u32 {
        match self {
            Lane::Reversed => v.swap_bytes(),
            Lane::Through | Lane::Xor4 => v,
        }
    }

    pub const fn wire64(self, v: u64) -> u64 {
        match self {
            Lane::Reversed => v.swap_bytes(),
            Lane::Through | Lane::Xor4 => v,
        }
    }

    /// The two word accesses that make up a 64-bit store to `pa`, in address order: the address
    /// issued and the word. Reversed puts the high half at the lower address; the other rules the low half.
    pub const fn halves64(self, pa: u64, v: u64) -> [(u64, u32); 2] {
        let (hi, lo) = ((v >> 32) as u32, v as u32);
        match self {
            Lane::Reversed => [(pa, hi.swap_bytes()), (pa + 4, lo.swap_bytes())],
            Lane::Through | Lane::Xor4 => [(pa, lo), (pa + 4, hi)],
        }
    }

    pub fn read32<B: Io>(self, b: &mut B, pa: u64) -> u32 {
        self.wire32(b.read32(self.addr(pa, 4)))
    }

    pub fn write32<B: Io>(self, b: &mut B, pa: u64, v: u32) {
        b.write32(self.addr(pa, 4), self.wire32(v))
    }

    pub fn read64<B: Io>(self, b: &mut B, pa: u64) -> u64 {
        self.wire64(b.read64(self.addr(pa, 8)))
    }

    pub fn write64<B: Io>(self, b: &mut B, pa: u64, v: u64) {
        b.write64(self.addr(pa, 8), self.wire64(v))
    }
}

#[cfg(test)]
mod tests {
    use super::Lane;
    use crate::rec::Recorder;

    const ALL: [Lane; 3] = [Lane::Through, Lane::Xor4, Lane::Reversed];

    #[test]
    fn addresses_follow_each_rule() {
        for (bytes, xor) in [(1u8, 7u64), (2, 6), (4, 4), (8, 0)] {
            assert_eq!(Lane::Through.addr(0x1000, bytes), 0x1000);
            assert_eq!(Lane::Reversed.addr(0x1000, bytes), 0x1000);
            assert_eq!(Lane::Xor4.addr(0x1000, bytes), 0x1000 ^ xor);
        }
    }

    #[test]
    fn values_follow_each_rule() {
        assert_eq!(Lane::Through.wire32(0x1122_3344), 0x1122_3344);
        assert_eq!(Lane::Xor4.wire32(0x1122_3344), 0x1122_3344);
        assert_eq!(Lane::Reversed.wire32(0x1122_3344), 0x4433_2211);
        assert_eq!(Lane::Through.wire64(0x0102_0304_0506_0708), 0x0102_0304_0506_0708);
        assert_eq!(Lane::Xor4.wire64(0x0102_0304_0506_0708), 0x0102_0304_0506_0708);
        assert_eq!(Lane::Reversed.wire64(0x0102_0304_0506_0708), 0x0807_0605_0403_0201);
    }

    #[test]
    fn word_accesses_reach_the_recorder_as_each_rule_issues_them() {
        for (lane, w_pa, w_v) in [(Lane::Through, 0x1000, 0x1122_3344), (Lane::Xor4, 0x1004, 0x1122_3344), (Lane::Reversed, 0x1000, 0x4433_2211)] {
            let mut r = Recorder::new();
            lane.write32(&mut r, 0x1000, 0x1122_3344);
            assert_eq!(r.io_writes(), [(w_pa, 4, w_v as u64)], "{lane:?}");
            r.regs.insert(w_pa, w_v as u64);
            assert_eq!(lane.read32(&mut r, 0x1000), 0x1122_3344, "{lane:?}");
            assert_eq!(r.io_reads(), [(w_pa, 4)], "{lane:?}");
        }
    }

    #[test]
    fn doubleword_accesses_reach_the_recorder_as_each_rule_issues_them() {
        for (lane, v) in [(Lane::Through, 0x0102_0304_0506_0708u64), (Lane::Xor4, 0x0102_0304_0506_0708), (Lane::Reversed, 0x0807_0605_0403_0201)] {
            let mut r = Recorder::new();
            lane.write64(&mut r, 0x2000, 0x0102_0304_0506_0708);
            assert_eq!(r.io_writes(), [(0x2000, 8, v)], "{lane:?}");
            assert_eq!(lane.read64(&mut r, 0x2000), 0x0102_0304_0506_0708, "{lane:?}");
            assert_eq!(r.io_reads(), [(0x2000, 8)], "{lane:?}");
        }
    }

    #[test]
    fn the_halves_of_a_doubleword_are_ordered_by_address() {
        let v = 0x0102_0304_0506_0708u64;
        assert_eq!(Lane::Through.halves64(0x2000, v), [(0x2000, 0x0506_0708), (0x2004, 0x0102_0304)]);
        assert_eq!(Lane::Xor4.halves64(0x2000, v), [(0x2000, 0x0506_0708), (0x2004, 0x0102_0304)]);
        assert_eq!(Lane::Reversed.halves64(0x2000, v), [(0x2000, 0x0403_0201), (0x2004, 0x0807_0605)]);
    }

    #[test]
    fn two_word_stores_equal_the_doubleword_store() {
        // the bytes a doubleword store leaves, as the two word stores would
        for lane in ALL {
            let v = 0x0102_0304_0506_0708u64;
            let mut one = [0u8; 8];
            one.copy_from_slice(&lane.wire64(v).to_le_bytes());
            let mut two = [0u8; 8];
            for (i, (pa, w)) in lane.halves64(0, v).into_iter().enumerate() {
                assert_eq!(pa, 4 * i as u64);
                two[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
            }
            assert_eq!(one, two, "{lane:?}");
        }
    }
}
