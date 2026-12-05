//! `os_type`, the byte-order mode NT's HAL stores for the next start (design `docs/designs/os-type.md`): one byte at
//! offset 0x7c00 of the Origin's Timekeeper NVRAM, 0 for irix and 1 for nt. The byte is inside the table's checksummed
//! range, so a write keeps the checksum right and a PROM that checks it does not reinitialise the table.
use crate::env::{ByteMem, Ip27Nvram};
use crate::status::{EINVAL, ENOMEM, ESUCCESS};

pub const NAME: &[u8] = b"os_type";
pub const OFFSET: u32 = 0x7c00;
/// The table's checksum byte (`SUM` in `env.rs`).
const SUM: u32 = 0x04bc;

pub fn is_name(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(NAME)
}

/// The mode the store names: `nt` for a 1 in a valid table, `irix` for anything else.
pub fn get<M: ByteMem>(nv: &mut Ip27Nvram<M>) -> &'static [u8] {
    if nv.valid() && nv.m.rd(OFFSET) == 1 { b"nt" } else { b"irix" }
}

/// Store `irix` or `nt` (any case). False, and nothing written, for any other text.
pub fn set<M: ByteMem>(nv: &mut Ip27Nvram<M>, value: &[u8]) -> bool {
    let byte = if value.eq_ignore_ascii_case(b"irix") {
        0
    } else if value.eq_ignore_ascii_case(b"nt") {
        1
    } else {
        return false;
    };
    if !nv.valid() {
        nv.reinit();
    }
    nv.m.wr(OFFSET, byte);
    let sum = nv.checksum();
    nv.m.wr(SUM, sum);
    true
}

/// A HAL's answer to a get: the value and a NUL in `out`; a buffer too short cuts the value and gets `ENOMEM`.
pub fn read<M: ByteMem>(nv: &mut Ip27Nvram<M>, out: &mut [u8]) -> u32 {
    let v = get(nv);
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// A HAL's answer to a set: `EINVAL` for a value that is neither mode.
pub fn write<M: ByteMem>(nv: &mut Ip27Nvram<M>, value: &[u8]) -> u32 {
    if set(nv, value) { ESUCCESS } else { EINVAL }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mem(std::vec::Vec<u8>);
    impl ByteMem for Mem {
        fn rd(&mut self, off: u32) -> u8 {
            self.0[off as usize]
        }
        fn wr(&mut self, off: u32, v: u8) {
            self.0[off as usize] = v;
        }
    }

    fn table() -> Ip27Nvram<Mem> {
        let mut n = Ip27Nvram { m: Mem(std::vec![0; 0x8000]) };
        n.reinit();
        n
    }

    #[test]
    fn a_set_changes_the_byte_and_the_checksum_and_nothing_else() {
        let mut n = table();
        let before = n.m.0.clone();
        assert!(set(&mut n, b"nt"));
        assert!(n.valid(), "the PROM's checksum loop disagrees");
        let changed: std::vec::Vec<usize> = (0..0x8000).filter(|&i| n.m.0[i] != before[i]).collect();
        assert_eq!(changed, [SUM as usize, OFFSET as usize]);
        assert_eq!(n.m.0[OFFSET as usize], 1);
        assert!(set(&mut n, b"IRIX"));
        assert!(n.valid());
        assert_eq!(n.m.0[OFFSET as usize], 0);
        assert_eq!(n.m.0[SUM as usize], before[SUM as usize], "back to the table it was");
    }

    #[test]
    fn the_mode_reads_back_whatever_the_case_it_was_set_in() {
        let mut n = table();
        assert_eq!(get(&mut n), b"irix", "the default");
        assert!(set(&mut n, b"Nt"));
        assert_eq!(get(&mut n), b"nt");
        assert!(set(&mut n, b"iRiX"));
        assert_eq!(get(&mut n), b"irix");
    }

    #[test]
    fn other_text_is_refused_and_leaves_the_store_as_it_was() {
        let mut n = table();
        assert!(set(&mut n, b"nt"));
        let before = n.m.0.clone();
        for v in [&b"linux"[..], b"", b"ntt", b"irix ", b"1", b"nt\0"] {
            assert!(!set(&mut n, v), "{v:?}");
        }
        assert_eq!(n.m.0, before);
    }

    #[test]
    fn a_byte_other_than_0_or_1_reads_as_irix() {
        let mut n = table();
        for b in [2u8, 0x7f, 0xff] {
            n.m.0[OFFSET as usize] = b;
            let c = n.checksum();
            n.m.0[SUM as usize] = c;
            assert_eq!(get(&mut n), b"irix", "{b:#x}");
        }
    }

    #[test]
    fn a_table_that_is_not_valid_reads_as_irix_and_is_not_touched_by_a_read() {
        let mut n = Ip27Nvram { m: Mem(std::vec![0; 0x8000]) };
        n.m.0[OFFSET as usize] = 1;
        let before = n.m.0.clone();
        assert_eq!(get(&mut n), b"irix");
        assert_eq!(n.m.0, before);
    }

    #[test]
    fn a_set_on_a_blank_store_starts_the_table_as_the_prom_does_first() {
        let mut n = Ip27Nvram { m: Mem(std::vec![0; 0x8000]) };
        n.m.0[OFFSET as usize] = 1;
        assert!(set(&mut n, b"irix"));
        assert!(n.valid());
        assert_eq!(n.m.0[OFFSET as usize], 0);
        assert_eq!(n.m.0[0x7fcb], 0xff, "the table's own defaults are in");
    }

    #[test]
    fn the_hal_calls_answer_with_arc_statuses() {
        let mut n = table();
        assert_eq!(write(&mut n, b"nt"), ESUCCESS);
        assert_eq!(write(&mut n, b"linux"), EINVAL);
        let mut out = [0xaau8; 8];
        assert_eq!(read(&mut n, &mut out), ESUCCESS);
        assert_eq!(&out[..3], b"nt\0");
        let mut small = [0xaau8; 2];
        assert_eq!(read(&mut n, &mut small), ENOMEM);
        assert_eq!(small, *b"n\0");
        assert_eq!(read(&mut n, &mut []), ENOMEM);
    }

    #[test]
    fn the_name_matches_in_any_case() {
        assert!(is_name(b"os_type") && is_name(b"OS_TYPE") && is_name(b"Os_Type"));
        assert!(!is_name(b"os_typ") && !is_name(b"os_types") && !is_name(b"OSMODE"));
    }
}
