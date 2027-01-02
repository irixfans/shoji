//! Codecs sharing the unified 11-bit binary range coder in `prom-unpack`.
pub mod chime;
pub mod jbig;
pub mod reparse;
pub mod word_model;

pub use prom_unpack::{
    ChimeArgs, DecodeArgs, FLAG_FAR_DELTA, FLAG_FAST_RATE, FLAG_PREV_OP, JbigArgs, MODE_LZMA1,
    MODE_SHJP1, RC_OK, SHJP_PROBS_28,
};

/// Shared 11-bit carry-propagating binary range encoder matching `prom-unpack`.
pub struct RangeEnc {
    pub low: u64,
    pub range: u32,
    pub carry: u8,
    pub pending: usize,
    pub out: Vec<u8>,
}

impl Default for RangeEnc {
    fn default() -> Self {
        Self::new()
    }
}

impl RangeEnc {
    pub fn new() -> Self {
        Self { low: 0, range: u32::MAX, carry: 0, pending: 1, out: Vec::new() }
    }

    #[inline(always)]
    pub fn shift(&mut self) {
        let lo = self.low as u32;
        let high = (self.low >> 32) as u8;
        if lo < 0xff00_0000 || high != 0 {
            self.out.push(self.carry.wrapping_add(high));
            self.out.resize(self.out.len() + self.pending - 1, 255u8.wrapping_add(high));
            self.carry = (lo >> 24) as u8;
            self.pending = 0;
        }
        self.pending += 1;
        self.low = (lo << 8) as u64;
    }

    #[inline(always)]
    pub fn bit(&mut self, prob: &mut u16, bit: usize, rate: u32) {
        let p = *prob as u32;
        let bound = (self.range >> 11) * p;
        if bit == 0 {
            self.range = bound;
            *prob += (2048 - p as u16) >> rate;
        } else {
            self.range -= bound;
            self.low += bound as u64;
            *prob -= p as u16 >> rate;
        }
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
    }

    #[inline(always)]
    pub fn bit_mix2(&mut self, pa: &mut u16, pb: &mut u16, bit: usize, rate: u32) {
        let pv = (*pa as u32 + *pb as u32) >> 1;
        let bound = (self.range >> 11) * pv;
        if bit == 0 {
            self.range = bound;
            *pa += (2048 - *pa) >> rate;
            *pb += (2048 - *pb) >> rate;
        } else {
            self.range -= bound;
            self.low += bound as u64;
            *pa -= *pa >> rate;
            *pb -= *pb >> rate;
        }
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        for _ in 0..5 {
            self.shift();
        }
        self.out
    }
}
