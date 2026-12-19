//! `os_type`, the byte-order mode the next start should run (design `docs/designs/os-type.md`): one byte of the PROM's settings block, 0 for irix and 1 for nt,
//! kept under the block's checksum so the stock PROM does not reinitialise it. The Indy keeps the block in battery RAM, the Indigo2 in the HPC3's 93CS56.
use crate::nvram::{self, BATTERY_RAM, LEN};
use arcfw::status::{EINVAL, EIO, ENOMEM, ESUCCESS};
use eeprom::HALF_CLOCK;
use ioc2::ioc::Board;
use mips_cpu::Cp0;
use mmio::Io;

pub const NAME: &[u8] = b"os_type";
/// Offset in the block, the first of eight bytes (242 to 249) the IP22 kernel header marks free, inside the checksummed area. A
/// raw use of them by a shipped binary is unchecked (chips platforms/ip22/prom-environment.md).
pub const OFFSET: usize = 242;

pub fn is_name(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(NAME)
}

fn byte_addr(n: usize) -> u32 {
    BATTERY_RAM + 4 * n as u32
}

/// The HPC3's EEPROM register and its pins, as the PROM's `ostype.rs` drives them (opcodes and pins: established, chips platforms/ip22/prom-environment.md and
/// reset-byte-order.md section 2).
const EEPROM: u32 = hpc3::PHYS + 0x30008;
const CS: u32 = 0x02;
const SCK: u32 = 0x04;
const SO: u32 = 0x08;
const SI: u32 = 0x10;
const COMMAND_BITS: u32 = 11;
const READ: u16 = 0xc000;
const EWEN: u16 = 0x9800;
const WRITE: u16 = 0xa000;
const EWDS: u16 = 0x8000;
/// The stock write wait has none; the chips page puts the worst write at about 10 ms, and each wait here is at least a microsecond.
const WRITE_POLLS: u32 = 50_000;

fn pause<B: Cp0>(b: &mut B) {
    let t0 = b.count();
    while b.count().wrapping_sub(t0) < HALF_CLOCK {}
}

fn put<B: Io + Cp0>(b: &mut B, v: u32) {
    b.write32(EEPROM, v);
    pause(b);
}

fn select<B: Io + Cp0>(b: &mut B) {
    put(b, 0);
    put(b, CS);
    put(b, CS | SCK);
}

fn deselect<B: Io + Cp0>(b: &mut B) {
    let mut v = b.read32(EEPROM);
    v &= !SCK;
    put(b, v);
    v &= !CS;
    put(b, v);
    v |= SCK;
    put(b, v);
}

/// The top `bits` of `word`, most significant first, each on a rising clock edge.
fn shift_out<B: Io + Cp0>(b: &mut B, bits: u32, word: u16) {
    let mut v = b.read32(EEPROM);
    for i in 0..bits {
        v = if word & (0x8000 >> i) != 0 { v | SO } else { v & !SO };
        put(b, v);
        put(b, v & !SCK);
        put(b, v | SCK);
    }
    put(b, v & !SO);
}

fn command<B: Io + Cp0>(b: &mut B, op: u16, word: u32) {
    shift_out(b, COMMAND_BITS, op | (word << 5) as u16);
}

fn read_word<B: Io + Cp0>(b: &mut B, word: u32) -> u16 {
    select(b);
    command(b, READ, word);
    let mut v = 0u16;
    for _ in 0..16 {
        let reg = b.read32(EEPROM);
        put(b, reg & !SCK);
        put(b, reg | SCK);
        v = v << 1 | (b.read32(EEPROM) & SI != 0) as u16;
    }
    deselect(b);
    v
}

fn bare<B: Io + Cp0>(b: &mut B, op: u16) {
    select(b);
    command(b, op, 0);
    deselect(b);
}

/// Writes one word and waits for the part to say it is done. `false` when it never does; writing is enabled only for the write.
fn write_word<B: Io + Cp0>(b: &mut B, word: u32, value: u16) -> bool {
    bare(b, EWEN);
    select(b);
    command(b, WRITE, word);
    shift_out(b, 16, value);
    deselect(b);
    select(b);
    let mut done = false;
    for _ in 0..WRITE_POLLS {
        if b.read32(EEPROM) & SI != 0 {
            done = true;
            break;
        }
        pause(b);
    }
    deselect(b);
    bare(b, EWDS);
    done
}

fn get<B: Io + Cp0>(b: &mut B, board: Board, n: usize) -> u8 {
    match board {
        Board::Indy => b.read32(byte_addr(n)) as u8,
        Board::Indigo2 => read_word(b, n as u32 / 2).to_be_bytes()[n & 1],
    }
}

/// Stores one byte of the block; the Indigo2's part keeps whole words, so the other byte of the word is kept as read. `false` for a write the part never finished.
fn put_byte<B: Io + Cp0>(b: &mut B, board: Board, n: usize, v: u8) -> bool {
    match board {
        Board::Indy => {
            b.write32(byte_addr(n), v as u32);
            true
        }
        Board::Indigo2 => {
            let old = read_word(b, n as u32 / 2);
            let mut w = old.to_be_bytes();
            w[n & 1] = v;
            let new = u16::from_be_bytes(w);
            old == new || write_word(b, n as u32 / 2, new)
        }
    }
}

fn read_block<B: Io + Cp0>(b: &mut B, board: Board) -> [u8; LEN] {
    let mut blk = [0u8; LEN];
    match board {
        Board::Indy => {
            for (n, x) in blk.iter_mut().enumerate() {
                *x = get(b, board, n);
            }
        }
        Board::Indigo2 => {
            for (n, pair) in blk.chunks_exact_mut(2).enumerate() {
                pair.copy_from_slice(&read_word(b, n as u32).to_be_bytes());
            }
        }
    }
    blk
}

/// Copy the mode and a NUL into `out`. `EIO` when the block is not one the PROM accepts, which is never reinitialised from here.
pub fn read<B: Io + Cp0>(b: &mut B, board: Board, out: &mut [u8]) -> u32 {
    let blk = read_block(b, board);
    if !nvram::is_valid(&blk) {
        return EIO;
    }
    let v: &[u8] = if blk[OFFSET] == 1 { b"nt" } else { b"irix" };
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// Store `irix` or `nt` (any case) and the new checksum, the byte first so a loss of power between the two leaves a block the stock PROM reinitialises. `EINVAL` for
/// other text, and `EIO` for an invalid block or a store that does not keep the write; the first two leave the block as it was.
pub fn write<B: Io + Cp0>(b: &mut B, board: Board, value: &[u8]) -> u32 {
    let mode = if value.eq_ignore_ascii_case(b"irix") {
        0
    } else if value.eq_ignore_ascii_case(b"nt") {
        1
    } else {
        return EINVAL;
    };
    let mut blk = read_block(b, board);
    if !nvram::is_valid(&blk) {
        return EIO;
    }
    blk[OFFSET] = mode;
    blk[0] = nvram::checksum(&blk);
    if !put_byte(b, board, OFFSET, mode) || !put_byte(b, board, 0, blk[0]) {
        return EIO;
    }
    b.sync();
    if get(b, board, OFFSET) == mode && get(b, board, 0) == blk[0] { ESUCCESS } else { EIO }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// The Indy's battery RAM and the Indigo2's 93CS56 on the host: the battery RAM holds the block's bytes at one per word, read and written by 32-bit word with the
    /// byte in bits 7:0; the 93CS56 sits behind the HPC3's EEPROM register and shifts bits on rising clock edges, as the PROM's `Chip` model does.
    struct Batt {
        blk: [u8; LEN],
        keeps: bool,
        writes: Vec<usize>,
        igo: Chip,
        ticks: u32,
    }

    struct Chip {
        words: [u16; 128],
        we: bool,
        cs: bool,
        sck: bool,
        /// Rising edges since the start bit, which is the first; 0 before it.
        count: u32,
        cmd: u32,
        data: u16,
        reg: u32,
        /// A write that reads busy for this many more reads of the register, and one that never finishes.
        busy: u32,
        hung: bool,
        /// A write is reported done but keeps nothing.
        dead: bool,
        written: Vec<usize>,
        ewds: u32,
        pending: bool,
    }

    impl Chip {
        fn new(blk: &[u8; LEN]) -> Chip {
            let mut words = [0u16; 128];
            for (w, p) in words.iter_mut().zip(blk.chunks(2)) {
                *w = u16::from_be_bytes([p[0], p[1]]);
            }
            Chip { words, we: false, cs: false, sck: false, count: 0, cmd: 0, data: 0, reg: 0, busy: 0, hung: false, dead: false, written: Vec::new(), ewds: 0, pending: false }
        }
        fn write(&mut self, v: u32) {
            let (cs, sck, di) = (v & CS != 0, v & SCK != 0, v & SO != 0);
            if cs && !self.cs {
                self.count = 0;
            }
            if !cs && self.cs {
                self.commit();
            }
            if cs && sck && !self.sck && !(self.count == 0 && !di) {
                if self.count == 0 {
                    self.pending = false;
                }
                self.count += 1;
                if self.count <= COMMAND_BITS {
                    self.cmd = if self.count == 1 { 1 } else { self.cmd << 1 | di as u32 };
                } else if self.count <= COMMAND_BITS + 16 {
                    self.data = self.data << 1 | di as u16;
                }
            }
            self.cs = cs;
            self.sck = sck;
            self.reg = v;
        }
        fn commit(&mut self) {
            let (op, addr) = (self.cmd >> 8, (self.cmd & 0xff) as usize);
            if self.count == COMMAND_BITS && op == 0b100 {
                match (self.cmd >> 6) & 3 {
                    0b11 => self.we = true,
                    0b00 => {
                        self.we = false;
                        self.ewds += 1;
                    }
                    other => panic!("sub-command {other} was not expected"),
                }
            } else if self.count == COMMAND_BITS + 16 && op == 0b101 && self.we {
                if !self.dead {
                    self.words[addr] = self.data;
                }
                self.written.push(addr);
                self.busy = if self.hung { u32::MAX } else { 3 };
                self.pending = true;
            }
        }
        fn read(&mut self) -> u32 {
            let ready = if self.cs && self.pending {
                if self.busy == 0 {
                    true
                } else {
                    self.busy -= 1;
                    false
                }
            } else {
                let (op, addr) = (self.cmd >> 8, (self.cmd & 0xff) as usize);
                self.cs && op == 0b110 && self.count > COMMAND_BITS && self.count <= COMMAND_BITS + 16 && self.words[addr] >> (15 - (self.count - COMMAND_BITS - 1)) & 1 != 0
            };
            self.reg & !SI | if ready { SI } else { 0 }
        }
    }

    impl Batt {
        fn valid() -> Batt {
            let mut blk = [0u8; LEN];
            blk[1] = nvram::REV_IP22;
            blk[250..].copy_from_slice(&[0x08, 0x00, 0x69, 0x12, 0x34, 0x56]);
            blk[0] = nvram::checksum(&blk);
            Batt { blk, keeps: true, writes: Vec::new(), igo: Chip::new(&blk), ticks: 0 }
        }
        /// The same block in an Indigo2's 93CS56.
        fn on_igo(mut self) -> Batt {
            self.igo = Chip::new(&self.blk);
            self
        }
        fn igo_block(&self) -> [u8; LEN] {
            nvram::block_from_words(&self.igo.words)
        }
        fn index(pa: u64) -> usize {
            let off = pa as u32 - BATTERY_RAM;
            assert_eq!(off & 3, 0, "one byte per word");
            (off / 4) as usize
        }
    }

    impl Io for Batt {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!(bytes, 4);
            if pa == EEPROM as u64 {
                return u64::from(self.igo.read());
            }
            u64::from(self.blk[Batt::index(pa)])
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 4);
            if pa == EEPROM as u64 {
                return self.igo.write(v as u32);
            }
            let i = Batt::index(pa);
            self.writes.push(i);
            if self.keeps {
                self.blk[i] = v as u8;
            }
        }
        fn sync(&mut self) {}
    }

    impl Cp0 for Batt {
        fn status(&mut self) -> u32 {
            0
        }
        fn set_status(&mut self, _: u32) {}
        fn prid(&mut self) -> u32 {
            0
        }
        fn wired(&mut self) -> u32 {
            0
        }
        fn set_wired(&mut self, _: u32) {}
        fn entry_hi(&mut self) -> u32 {
            0
        }
        /// Each read of Count is a bit more than a microsecond on.
        fn count(&mut self) -> u32 {
            self.ticks += HALF_CLOCK / 2;
            self.ticks
        }
        fn set_compare(&mut self, _: u32) {}
    }

    fn mode(b: &mut Batt, board: Board) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 8];
        let st = read(b, board, &mut out);
        (st, out.iter().copied().take_while(|&c| c != 0 && c != 0xaa).collect())
    }

    #[test]
    fn the_byte_is_at_offset_242_of_the_block_and_the_checksum_follows_it() {
        let mut b = Batt::valid();
        let before = b.blk;
        assert_eq!(write(&mut b, Board::Indy, b"nt"), ESUCCESS);
        assert_eq!(b.blk[242], 1);
        assert!(nvram::is_valid(&b.blk), "the PROM's checksum loop disagrees");
        let changed: Vec<usize> = (0..LEN).filter(|&i| b.blk[i] != before[i]).collect();
        assert_eq!(changed, [0, 242]);
        assert_eq!(nvram::station_address(&b.blk), Some([0x08, 0x00, 0x69, 0x12, 0x34, 0x56]));
        assert_eq!(write(&mut b, Board::Indy, b"IRIX"), ESUCCESS);
        assert_eq!(b.blk, before, "back to the block it was");
    }

    // The same two bytes are asserted against the PROM's reader in ip22/prom/src/ostype.rs: what `write` leaves is what the PROM's `stored` takes for nt.
    #[test]
    fn a_block_with_the_station_address_gets_checksum_0x44_at_nt_and_0xc4_at_irix() {
        let mut b = Batt::valid();
        assert_eq!(b.blk[0], 0xc4);
        assert_eq!(write(&mut b, Board::Indy, b"nt"), ESUCCESS);
        assert_eq!((b.blk[0], b.blk[242]), (0x44, 1));
        let mut b = Batt::valid().on_igo();
        assert_eq!(write(&mut b, Board::Indigo2, b"nt"), ESUCCESS);
        assert_eq!((b.igo_block()[0], b.igo_block()[242]), (0x44, 1), "the Indigo2's block is the same bytes");
    }

    #[test]
    fn the_mode_reads_back_in_any_case_and_a_byte_other_than_1_is_irix() {
        let mut b = Batt::valid();
        assert_eq!(mode(&mut b, Board::Indy), (ESUCCESS, b"irix".to_vec()), "the default");
        assert_eq!(write(&mut b, Board::Indy, b"Nt"), ESUCCESS);
        assert_eq!(mode(&mut b, Board::Indy), (ESUCCESS, b"nt".to_vec()));
        for x in [0u8, 2, 0xff] {
            b.blk[OFFSET] = x;
            b.blk[0] = nvram::checksum(&b.blk);
            assert_eq!(mode(&mut b, Board::Indy), (ESUCCESS, b"irix".to_vec()), "{x:#x}");
        }
    }

    #[test]
    fn an_invalid_block_is_eio_and_nothing_is_written() {
        let corrupt: [fn(&mut [u8; LEN]); 3] = [
            |b| b[100] ^= 1,
            |b| b.fill(0xff),
            // revision 9 is the Indigo2 Impact's layout, not the one the offset was picked in
            |b| {
                b[1] = 9;
                b[0] = nvram::checksum(b);
            },
        ];
        for f in corrupt {
            for board in [Board::Indy, Board::Indigo2] {
                let mut b = Batt::valid();
                f(&mut b.blk);
                let mut b = b.on_igo();
                let (before, igo_before) = (b.blk, b.igo.words);
                assert_eq!(write(&mut b, board, b"nt"), EIO);
                assert!(b.writes.is_empty() && b.blk == before && b.igo.written.is_empty() && b.igo.words == igo_before);
                assert_eq!(read(&mut b, board, &mut [0u8; 8]), EIO);
            }
        }
    }

    #[test]
    fn other_text_is_einval_and_touches_nothing() {
        for board in [Board::Indy, Board::Indigo2] {
            let mut b = Batt::valid().on_igo();
            for v in [&b"linux"[..], b"", b"ntt", b"irix ", b"1", b"nt\0"] {
                assert_eq!(write(&mut b, board, v), EINVAL, "{v:?}");
            }
            assert!(b.writes.is_empty() && b.igo.written.is_empty());
        }
    }

    #[test]
    fn a_store_that_drops_the_write_is_eio() {
        let mut b = Batt::valid();
        b.keeps = false;
        assert_eq!(write(&mut b, Board::Indy, b"nt"), EIO);
    }

    #[test]
    fn the_indigo2_keeps_the_byte_in_its_93cs56_and_reads_it_back() {
        let mut b = Batt::valid().on_igo();
        let before = b.igo_block();
        assert_eq!(mode(&mut b, Board::Indigo2), (ESUCCESS, b"irix".to_vec()));
        assert_eq!(write(&mut b, Board::Indigo2, b"nt"), ESUCCESS);
        assert_eq!(mode(&mut b, Board::Indigo2), (ESUCCESS, b"nt".to_vec()));
        let after = b.igo_block();
        let changed: Vec<usize> = (0..LEN).filter(|&i| after[i] != before[i]).collect();
        assert_eq!(changed, [0, 242]);
        assert!(nvram::is_valid(&after));
        assert_eq!(b.igo.written, [121, 0], "the byte's word, then the checksum's");
        assert_eq!((b.igo.ewds, b.igo.we), (2, false), "writing is disabled again after each word");
        assert!(b.writes.is_empty(), "the battery RAM is not touched");
        assert_eq!(write(&mut b, Board::Indigo2, b"irix"), ESUCCESS);
        assert_eq!(b.igo_block(), before);
    }

    #[test]
    fn a_word_that_already_holds_the_byte_is_not_written_again() {
        let mut b = Batt::valid().on_igo();
        assert_eq!(write(&mut b, Board::Indigo2, b"irix"), ESUCCESS);
        assert!(b.igo.written.is_empty());
    }

    #[test]
    fn a_93cs56_that_drops_the_write_or_never_finishes_it_is_eio() {
        let mut b = Batt::valid().on_igo();
        b.igo.dead = true;
        assert_eq!(write(&mut b, Board::Indigo2, b"nt"), EIO);
        let mut b = Batt::valid().on_igo();
        b.igo.hung = true;
        assert_eq!(write(&mut b, Board::Indigo2, b"nt"), EIO);
        assert!(!b.igo.we, "writing is disabled again");
        assert!(b.ticks / HALF_CLOCK >= WRITE_POLLS / 2, "the wait ran its course");
    }

    #[test]
    fn a_write_that_reads_busy_for_a_while_is_waited_for() {
        let mut b = Batt::valid().on_igo();
        b.igo.busy = 0;
        assert_eq!(write(&mut b, Board::Indigo2, b"nt"), ESUCCESS);
        assert_eq!(mode(&mut b, Board::Indigo2), (ESUCCESS, b"nt".to_vec()));
    }

    #[test]
    fn a_short_buffer_cuts_the_value_and_reports_it() {
        let mut b = Batt::valid();
        let mut small = [0xaau8; 3];
        assert_eq!(read(&mut b, Board::Indy, &mut small), ENOMEM);
        assert_eq!(small, *b"ir\0");
        assert_eq!(read(&mut b, Board::Indy, &mut []), ENOMEM);
    }

    #[test]
    fn the_name_matches_in_any_case() {
        assert!(is_name(b"os_type") && is_name(b"OS_TYPE") && is_name(b"Os_Type"));
        assert!(!is_name(b"os_typ") && !is_name(b"os_types") && !is_name(b"OSMODE"));
    }

    #[test]
    fn the_battery_ram_address_is_word_64_of_the_clock_window() {
        assert_eq!(BATTERY_RAM, ds1386::RTC + 4 * 64);
    }

    #[test]
    fn the_eeprom_register_is_the_hpc3s_at_physical_0x1fbb0008() {
        assert_eq!(EEPROM, 0x1fbb_0008);
    }
}
