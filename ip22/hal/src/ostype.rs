//! `os_type`, the byte-order mode the next start should run (design `docs/designs/os-type.md`): one byte of the Indy's settings
//! block in battery RAM, 0 for irix and 1 for nt, kept under the block's checksum so the stock PROM does not reinitialise it.
use crate::nvram::{self, BATTERY_RAM, LEN};
use arcfw::status::{EINVAL, EIO, ENOENT, ENOMEM, ESUCCESS};
use ioc2::ioc::Board;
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

fn read_block<B: Io>(b: &mut B) -> [u8; LEN] {
    let mut blk = [0u8; LEN];
    for (n, x) in blk.iter_mut().enumerate() {
        *x = b.read32(byte_addr(n)) as u8;
    }
    blk
}

/// Copy the mode and a NUL into `out`. `ENOENT` on the Indigo2: its block is in the HPC3's 93CS56 (the same bytes are free there)
/// and no write path to that part is built here, so there is nowhere to keep the byte. `EIO`
/// when the block is not one the PROM accepts, which is never reinitialised from here.
pub fn read<B: Io>(b: &mut B, board: Board, out: &mut [u8]) -> u32 {
    if board != Board::Indy {
        return ENOENT;
    }
    let blk = read_block(b);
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

/// Store `irix` or `nt` (any case) and the new checksum. `EINVAL` for other text, `ENOENT` on the Indigo2, and `EIO` for an
/// invalid block or a store that does not keep the write; the first three leave the block as it was.
pub fn write<B: Io>(b: &mut B, board: Board, value: &[u8]) -> u32 {
    if board != Board::Indy {
        return ENOENT;
    }
    let mode = if value.eq_ignore_ascii_case(b"irix") {
        0
    } else if value.eq_ignore_ascii_case(b"nt") {
        1
    } else {
        return EINVAL;
    };
    let mut blk = read_block(b);
    if !nvram::is_valid(&blk) {
        return EIO;
    }
    blk[OFFSET] = mode;
    blk[0] = nvram::checksum(&blk);
    b.write32(byte_addr(OFFSET), mode as u32);
    b.write32(byte_addr(0), blk[0] as u32);
    b.sync();
    if b.read32(byte_addr(OFFSET)) as u8 == mode && b.read32(byte_addr(0)) as u8 == blk[0] { ESUCCESS } else { EIO }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// Battery RAM on the host: the block's bytes at one per word, reads and writes by 32-bit word, the byte in bits 7:0.
    struct Batt {
        blk: [u8; LEN],
        keeps: bool,
        writes: Vec<usize>,
    }

    impl Batt {
        fn valid() -> Batt {
            let mut blk = [0u8; LEN];
            blk[1] = nvram::REV_IP22;
            blk[250..].copy_from_slice(&[0x08, 0x00, 0x69, 0x12, 0x34, 0x56]);
            blk[0] = nvram::checksum(&blk);
            Batt { blk, keeps: true, writes: Vec::new() }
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
            u64::from(self.blk[Batt::index(pa)])
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 4);
            let i = Batt::index(pa);
            self.writes.push(i);
            if self.keeps {
                self.blk[i] = v as u8;
            }
        }
        fn sync(&mut self) {}
    }

    fn mode(b: &mut Batt) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 8];
        let st = read(b, Board::Indy, &mut out);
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
    }

    #[test]
    fn the_mode_reads_back_in_any_case_and_a_byte_other_than_1_is_irix() {
        let mut b = Batt::valid();
        assert_eq!(mode(&mut b), (ESUCCESS, b"irix".to_vec()), "the default");
        assert_eq!(write(&mut b, Board::Indy, b"Nt"), ESUCCESS);
        assert_eq!(mode(&mut b), (ESUCCESS, b"nt".to_vec()));
        for x in [0u8, 2, 0xff] {
            b.blk[OFFSET] = x;
            b.blk[0] = nvram::checksum(&b.blk);
            assert_eq!(mode(&mut b), (ESUCCESS, b"irix".to_vec()), "{x:#x}");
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
            let mut b = Batt::valid();
            f(&mut b.blk);
            let before = b.blk;
            assert_eq!(write(&mut b, Board::Indy, b"nt"), EIO);
            assert!(b.writes.is_empty() && b.blk == before);
            assert_eq!(read(&mut b, Board::Indy, &mut [0u8; 8]), EIO);
        }
    }

    #[test]
    fn other_text_is_einval_and_touches_nothing() {
        let mut b = Batt::valid();
        for v in [&b"linux"[..], b"", b"ntt", b"irix ", b"1", b"nt\0"] {
            assert_eq!(write(&mut b, Board::Indy, v), EINVAL, "{v:?}");
        }
        assert!(b.writes.is_empty());
    }

    #[test]
    fn a_store_that_drops_the_write_is_eio() {
        let mut b = Batt::valid();
        b.keeps = false;
        assert_eq!(write(&mut b, Board::Indy, b"nt"), EIO);
    }

    #[test]
    fn the_indigo2_is_refused_without_touching_the_hardware() {
        let mut b = Batt::valid();
        assert_eq!(write(&mut b, Board::Indigo2, b"nt"), ENOENT);
        assert_eq!(read(&mut b, Board::Indigo2, &mut [0u8; 8]), ENOENT);
        assert!(b.writes.is_empty());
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
}
