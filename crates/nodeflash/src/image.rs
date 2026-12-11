//! The first sector of an IP27 or IP35 boot flash: the 80-byte configuration record at `0x60`, its
//! mode word, and the byte sum the PROM checks. All words are big-endian, as SGI stores them.

/// Offset of the configuration record, and of the fields this crate touches in it.
pub const RECORD: usize = 0x60;
pub const MODE_WORD: usize = 0x64;
/// "ip27conf", the record's signature (IP35 keeps the same text).
pub const SIGNATURE_AT: usize = 0x68;
pub const SIGNATURE: &[u8; 8] = b"ip27conf";
/// The record's checksum-adjust word (record `+0x34`); the flash tools set it so the byte sum of
/// the PROM stays zero. Its low two bytes are used here: the third holds the commit credit and
/// the fourth balances.
pub const ADJUST: usize = 0x94;
const CREDIT: usize = ADJUST + 2;
const BALANCE: usize = ADJUST + 3;
/// Mode-word bit 15 (`MemEnd`): set is big-endian, clear is little-endian.
pub const MODE_BIG_ENDIAN: u32 = 1 << 15;

pub fn be32(img: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(img[off..off + 4].try_into().unwrap())
}

pub fn put_be32(img: &mut [u8], off: usize, v: u32) {
    img[off..off + 4].copy_from_slice(&v.to_be_bytes());
}

/// The byte sum the PROM checks: the payload's must be a multiple of 256.
pub fn byte_sum(img: &[u8]) -> u8 {
    img.iter().fold(0u8, |s, b| s.wrapping_add(*b))
}

pub fn has_record(sector0: &[u8]) -> bool {
    sector0.len() > ADJUST + 4 && &sector0[SIGNATURE_AT..SIGNATURE_AT + 8] == SIGNATURE
}

pub fn mode_word(sector0: &[u8]) -> u32 {
    be32(sector0, MODE_WORD)
}

pub fn is_big_endian(sector0: &[u8]) -> bool {
    mode_word(sector0) & MODE_BIG_ENDIAN != 0
}

/// Sets the byte-sum balance byte so the image's sum equals `target`.
pub fn rebalance(img: &mut [u8], target: u8) {
    let have = byte_sum(img);
    img[BALANCE] = img[BALANCE].wrapping_add(target.wrapping_sub(have));
}

/// Arms the commit: sets the credit bit (`0x80` in the adjust word's third byte) that a later
/// program-only commit clears to pay for clearing mode-word bit 15, then rebalances to `target`.
/// This needs an erase (it sets bits), so it belongs to a rewrite, not a commit.
pub fn arm_commit(img: &mut [u8], target: u8) {
    img[CREDIT] |= 0x80;
    rebalance(img, target);
}

/// Whether [`commit_little_endian`] can run: bit 15 set and the credit armed.
pub fn commit_ready(sector0: &[u8]) -> bool {
    is_big_endian(sector0) && sector0[CREDIT] & 0x80 != 0
}

/// Clears mode-word bit 15 and the credit bit. Every changed bit goes from 1 to 0, so the part can
/// be programmed with no erase, and the two clears cancel in the byte sum (`0x80` each).
pub fn commit_little_endian(sector0: &mut [u8]) {
    debug_assert!(commit_ready(sector0));
    sector0[MODE_WORD + 2] &= !0x80;
    sector0[CREDIT] &= !0x80;
}

/// Sets bit 15 again, re-arms the credit and rebalances to `target`. Sets bits, so it needs an erase.
pub fn restore_big_endian(sector0: &mut [u8], target: u8) {
    sector0[MODE_WORD + 2] |= 0x80;
    arm_commit(sector0, target);
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    /// A sector that looks like the head of the 6.156 payload: jump table, record, filler.
    pub fn stock_sector() -> Vec<u8> {
        let mut s = vec![0u8; 0x1_0000];
        put_be32(&mut s, 0, 0x0bf0_0200);
        for i in 1..11 {
            put_be32(&mut s, i * 8, 0x0bf0_0700 + 3 * i as u32);
        }
        s[RECORD..RECORD + 4].copy_from_slice(&[0, 0, 0, 0x0b]);
        put_be32(&mut s, MODE_WORD, 0x1211_a785);
        s[SIGNATURE_AT..SIGNATURE_AT + 8].copy_from_slice(SIGNATURE);
        for (i, b) in s[0x100..].iter_mut().enumerate() {
            *b = (i as u32).wrapping_mul(2654435761).to_be_bytes()[0];
        }
        let sum = byte_sum(&s);
        s[0xff00] = s[0xff00].wrapping_sub(sum);
        assert_eq!(byte_sum(&s), 0);
        s
    }

    /// The word a real Fuel prints from `flash -f` (800 MHz, 200 MHz bus, 4 MB cache): the PROM's cold reset replays it from the record at
    /// 0x64, so clearing bit 15 must leave every other bit as the part has it.
    #[test]
    fn the_fuels_observed_mode_word_reads_big_endian_and_commits_with_only_bit_15_cleared() {
        let mut s = stock_sector();
        put_be32(&mut s, MODE_WORD, 0x549b_af85);
        arm_commit(&mut s, 0);
        assert!(is_big_endian(&s) && commit_ready(&s));
        commit_little_endian(&mut s);
        assert_eq!(mode_word(&s), 0x549b_2f85);
        assert!(!is_big_endian(&s));
        assert_eq!(byte_sum(&s), 0);
    }

    #[test]
    fn commit_keeps_the_sum_and_needs_no_erase() {
        let mut s = stock_sector();
        arm_commit(&mut s, 0);
        assert_eq!(byte_sum(&s), 0);
        assert!(commit_ready(&s));
        let before = s.clone();
        commit_little_endian(&mut s);
        assert_eq!(byte_sum(&s), 0);
        assert!(!is_big_endian(&s));
        // only 1 to 0 transitions
        assert!(before.iter().zip(&s).all(|(o, n)| n & !o == 0));
        assert_eq!(before.iter().zip(&s).filter(|(o, n)| o != n).count(), 2);
    }

    #[test]
    fn restore_is_an_erase_and_re_arms() {
        let mut s = stock_sector();
        arm_commit(&mut s, 0);
        commit_little_endian(&mut s);
        let before = s.clone();
        restore_big_endian(&mut s, 0);
        assert_eq!(byte_sum(&s), 0);
        assert!(is_big_endian(&s) && commit_ready(&s));
        assert!(before.iter().zip(&s).any(|(o, n)| n & !o != 0));
    }

    #[test]
    fn rebalance_is_exact_for_any_change() {
        let mut s = stock_sector();
        for k in 0..40usize {
            s[0x200 + k] ^= 0x5a;
            rebalance(&mut s, 0);
            assert_eq!(byte_sum(&s), 0);
        }
    }
}

#[cfg(test)]
pub(crate) use tests::stock_sector;
