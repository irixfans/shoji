//! The settings table as far as the reset path reads it (chips `platforms/ip22/prom-environment.md`): 256 bytes, a checksum, a layout
//! revision, and one NUL-ended string filling each field. The Indy keeps it in battery RAM, the Indigo2 in a 93CS56 on the HPC3 (`read_eeprom`).
//! A table the stock PROM would reinitialise reads as defaults.
#![allow(dead_code)]

const LEN: u32 = 256;
const REV_AT: u32 = 1;
const REV_MASK: u8 = 0x3f;
const REV: u8 = 8;
const SUM_SEED: u8 = 0xa5;
const SCSI_HOST_ID_AT: u32 = 235;
const MONITOR_AT: u32 = 240;

/// What the reset path takes from the table.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Env {
    /// `scsihostid`, 0 to 7.
    pub host_id: u8,
    /// The first character of `monitor`.
    pub monitor: Option<u8>,
    /// The table passed its checksum and layout revision; `DEFAULTS` is what a table that did not reads as.
    pub valid: bool,
}

/// An empty store: no `monitor`, and no `scsihostid` reads as 0.
pub const DEFAULTS: Env = Env { host_id: 0, monitor: None, valid: false };

/// The table's checksum as the stock routine computes it over bytes 1 to 255: xor each in, rotate left after every odd one.
fn checksum(byte: &mut impl FnMut(u32) -> u8) -> u8 {
    let mut v = SUM_SEED;
    for i in 1..LEN {
        v ^= byte(i);
        if i & 1 == 1 {
            v = v.rotate_left(1);
        }
    }
    v
}

/// The variables of a table from its stored checksum byte, revision byte, the checksum computed over it and the first bytes of the two fields. A single
/// digit above 7 or a character that is no digit is not a SCSI id, so it reads as 0 (what the stock PROM does with one is unknown).
fn decode(stored: u8, rev: u8, computed: u8, host_id: u8, monitor: u8) -> Env {
    if rev & REV_MASK != REV || stored != computed {
        return DEFAULTS;
    }
    let host_id = match host_id {
        d @ b'0'..=b'7' => d - b'0',
        _ => 0,
    };
    let monitor = match monitor {
        0 => None,
        c => Some(c),
    };
    Env { host_id, monitor, valid: true }
}

/// The variables from a table whose `byte(i)` gives byte `i`.
pub fn read(mut byte: impl FnMut(u32) -> u8) -> Env {
    let computed = checksum(&mut byte);
    decode(byte(0), byte(REV_AT), computed, byte(SCSI_HOST_ID_AT), byte(MONITOR_AT))
}

/// The HPC3's EEPROM register (physical 0x1fbb0008) bits the 93CS56 hangs on: chip select, clock, data to the part and, read only, data
/// from it (chips `devices/hpc3/README.md`).
const CS: u32 = 1 << 1;
const SK: u32 = 1 << 2;
const DI: u32 = 1 << 3;
const DO: u32 = 1 << 4;

/// Word `n` of the 93CS56, which is organised as 128 big-endian 16-bit words. `reg` reads (`None`) or writes (`Some`) the register. The
/// cycle is the Indigo's (chips `devices/hpc1/README.md`, software expectation): a start bit and the READ opcode, the 8-bit address,
/// then 16 data bits, each taken after a clock pulse. Unknown: whether HPC3 register accesses alone meet the part's clock timing.
fn read_word(reg: &mut impl FnMut(Option<u32>) -> u32, n: u32) -> u16 {
    let mut wr = |v: u32| {
        reg(Some(v));
    };
    wr(0);
    wr(CS);
    let mut send = |bit: u32| {
        let di = if bit != 0 { DI } else { 0 };
        wr(CS | di);
        wr(CS | SK | di);
        wr(CS | di);
    };
    for bit in [1, 1, 0] {
        send(bit);
    }
    for i in (0..8).rev() {
        send(n >> i & 1);
    }
    let mut v = 0u16;
    for _ in 0..16 {
        reg(Some(CS | SK));
        reg(Some(CS));
        v = v << 1 | (reg(None) >> 4 & 1) as u16;
    }
    reg(Some(0));
    v
}

/// The Indigo2's table, all 128 words of it: the same bytes the Indy's battery RAM holds, high byte of each word first. The PROM build has
/// no `memcpy` or `memset`, so the bytes are folded into the checksum as they arrive rather than kept.
pub fn read_eeprom(mut reg: impl FnMut(Option<u32>) -> u32) -> Env {
    let (mut first, mut rev, mut host_id, mut monitor) = (0, 0, 0, 0);
    let mut sum = SUM_SEED;
    let mut n = 0;
    while n < LEN / 2 {
        let w = read_word(&mut reg, n);
        let mut half = 0;
        while half < 2 {
            let i = 2 * n + half;
            let b = (w >> (8 - 8 * half)) as u8;
            match i {
                0 => first = b,
                REV_AT => rev = b,
                SCSI_HOST_ID_AT => host_id = b,
                MONITOR_AT => monitor = b,
                _ => {}
            }
            if i != 0 {
                sum ^= b;
                if i & 1 == 1 {
                    sum = sum.rotate_left(1);
                }
            }
            half += 1;
        }
        n += 1;
    }
    decode(first, rev, sum, host_id, monitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(at: &[(u32, u8)]) -> [u8; 256] {
        let mut t = [0u8; 256];
        t[1] = REV;
        for &(i, v) in at {
            t[i as usize] = v;
        }
        t[0] = checksum(&mut |i| t[i as usize]);
        t
    }

    fn env(t: &[u8; 256]) -> Env {
        read(|i| t[i as usize])
    }

    #[test]
    fn the_checksum_matches_the_chips_page_s_worked_example() {
        // Words 1 to 127 xor both bytes and rotate once; word 0 only byte 1. A change of `console` (byte 2, word 1) by 3 changes the
        // sum by 3 rotated right once, 0x81, the page's worked example.
        let a = table(&[(2, b'g')]);
        let b = table(&[(2, b'd')]);
        assert_eq!(a[0] ^ b[0], 0x81);
    }

    #[test]
    fn host_id_and_monitor_come_from_their_fields() {
        let t = table(&[(235, b'5'), (240, b'h')]);
        assert_eq!(env(&t), Env { host_id: 5, monitor: Some(b'h'), valid: true });
    }

    #[test]
    fn a_valid_store_with_neither_variable_reads_as_the_defaults_but_valid() {
        assert_eq!(env(&table(&[])), Env { valid: true, ..DEFAULTS });
    }

    #[test]
    fn a_digit_outside_the_scsi_ids_or_a_letter_reads_as_zero() {
        for c in [b'8', b'9', b'x', 0xff] {
            assert_eq!(env(&table(&[(235, c)])).host_id, 0);
        }
    }

    #[test]
    fn a_table_that_fails_its_checksum_or_revision_is_ignored() {
        let mut t = table(&[(235, b'5'), (240, b'h')]);
        t[0] ^= 1;
        assert_eq!(env(&t), DEFAULTS);
        let mut t = table(&[(235, b'5')]);
        t[1] = 9;
        t[0] = checksum(&mut |i| t[i as usize]);
        assert_eq!(env(&t), DEFAULTS);
        assert_eq!(env(&[0xff; 256]), DEFAULTS, "an erased store");
    }

    #[test]
    fn the_stock_validity_check_compares_the_low_six_bits_of_the_revision() {
        let mut t = table(&[(235, b'3')]);
        t[1] = REV | 0x40;
        t[0] = checksum(&mut |i| t[i as usize]);
        assert_eq!(env(&t).host_id, 3);
    }

    /// A 93CS56 behind the HPC3's register, as the part's data sheet has it (chips `devices/hpc1/README.md`): selected, it takes a start
    /// bit, a 2-bit opcode and an 8-bit address on rising clock edges, then answers READ with a dummy zero and the word, most significant
    /// bit first, one bit on each following rising edge. Our stand-in, not the part.
    struct Part {
        words: [u16; 128],
        cs: bool,
        sk: bool,
        taken: Option<u32>,
        bits: u32,
        sent: u32,
        word: u16,
        pin: bool,
        selects: u32,
    }

    impl Part {
        fn new(table: &[u8; 256]) -> Part {
            let mut words = [0u16; 128];
            for (w, b) in words.iter_mut().zip(table.chunks(2)) {
                *w = u16::from(b[0]) << 8 | u16::from(b[1]);
            }
            Part { words, cs: false, sk: false, taken: None, bits: 0, sent: 0, word: 0, pin: true, selects: 0 }
        }

        fn access(&mut self, v: Option<u32>) -> u32 {
            let Some(v) = v else { return if self.pin { DO } else { 0 } };
            let (cs, sk) = (v & CS != 0, v & SK != 0);
            if !cs {
                (self.taken, self.bits, self.word, self.pin) = (None, 0, 0, true);
            } else if !self.cs {
                self.selects += 1;
                self.sent = 0;
            }
            if cs && sk && !self.sk {
                let di = v & DI != 0;
                match self.taken {
                    None if self.bits == 0 => {
                        if di {
                            self.taken = Some(0);
                        }
                    }
                    Some(cmd) if self.bits < 10 => {
                        let cmd = cmd << 1 | u32::from(di);
                        self.bits += 1;
                        self.taken = Some(cmd);
                        if self.bits == 10 {
                            assert_eq!(cmd >> 8, 0b10, "the READ opcode");
                            self.word = self.words[(cmd & 0x7f) as usize];
                            self.pin = false;
                        }
                    }
                    _ => {
                        self.pin = self.word >> (15 - self.sent) & 1 != 0;
                        self.sent += 1;
                    }
                }
            }
            (self.cs, self.sk) = (cs, sk);
            0
        }
    }

    fn eeprom_env(t: &[u8; 256]) -> (Env, u32) {
        let mut p = Part::new(t);
        let e = read_eeprom(|v| p.access(v));
        (e, p.selects)
    }

    #[test]
    fn the_eeprom_table_is_read_a_word_at_a_time_and_decodes_like_the_battery_rams() {
        let t = table(&[(235, b'5'), (240, b'h')]);
        let (e, selects) = eeprom_env(&t);
        assert_eq!(e, Env { host_id: 5, monitor: Some(b'h'), valid: true });
        assert_eq!(selects, 128, "one command a word");
    }

    #[test]
    fn an_eeprom_table_that_fails_its_checksum_or_is_erased_reads_as_the_defaults() {
        let mut t = table(&[(235, b'5')]);
        t[0] ^= 1;
        assert_eq!(eeprom_env(&t).0, DEFAULTS);
        assert_eq!(eeprom_env(&[0xff; 256]).0, DEFAULTS, "an erased part");
    }
}
