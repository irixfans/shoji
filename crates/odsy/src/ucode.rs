//! The user's microcode, checked before any of it reaches the board: the kernel's array ([`check`]) and the 6.5.30 library image
//! `buzz_xform.bin` ([`check_xform`]). The files are SGI's and never ship here: the disk-preparation step takes them from the
//! user's IRIX media and hands the bytes to these checks, whose records go to [`crate::startup::start`] as `ucode`.
//!
//! Sources: odsy `software/firmware/firmware-images.md` (the `buzz_ucode` array is 27,196 bytes, byte-identical in the IP30
//! and IP35 kernels of 6.5.22 and 6.5.30m; established) and `software/kernel/driver-functions.md` (the load sends the first
//! 2,048 12-byte records only; established) and `software/ucode/driver-supplied-data.md` (`buzz_xform.bin` is 33,528 bytes, the
//! array plus 99 records at 792 and 429 at the end; established). The digests are in odsy `software/ucode/buzz_ucode.md` and
//! `tools/config/inventory-root.sha256`.
use crate::{startup, Window};
use file_core::blob::{digest, Blob, CheckError, Location};
use file_core::sha256::DIGEST_LEN;
use mmio::Io;

/// Bytes in the array: 2,266 records of 12 bytes and a four-byte trailer.
pub const ARRAY_LEN: usize = 27_196;
/// Records the board's load sends.
pub const LOADED_RECORDS: usize = 2048;
/// Bytes in `buzz_xform.bin`: 2,794 records of 12 bytes, no trailer.
pub const XFORM_LEN: usize = 33_528;
/// Both files' SHA-256, as the odsy repository records them (established: read from the shipped files).
const ARRAY_SHA256: [u8; DIGEST_LEN] = digest("9955bc1bad614a4d28bc3a56914b2037cb1ab45bcb7e8bc2432d9d31804d9133");
const XFORM_SHA256: [u8; DIGEST_LEN] = digest("a0201d88cf23752cd35ac60c25f2c1b05cfab3253e5991db09006bd1b85b0375");

/// Where the disk-preparation step leaves the array. The kernel names it by its symbol alone (no registry value, digest string or
/// file name in any shipped binary), so this path is the miniport's own and nothing is configurable.
pub const PATH: &str = "\\SystemRoot\\System32\\ucode\\buzz_ucode.bin";
/// The read buffer: one byte over the array, so a longer file is seen as one.
pub const READ_LEN: usize = ARRAY_LEN + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Length { got: usize },
    Hash,
}

fn verify(file: &[u8], name: &'static str, size: usize, sha256: [u8; DIGEST_LEN]) -> Result<(), Error> {
    match (Blob { name, size: size as u32, sha256, location: Location::File(name) }).check(file) {
        Ok(()) => Ok(()),
        Err(CheckError::SizeMismatch { got, .. }) => Err(Error::Length { got }),
        Err(_) => Err(Error::Hash),
    }
}

/// The records the board loads from `file`, which must be exactly the kernel's array. Anything else is refused whole.
pub fn check(file: &[u8]) -> Result<&[[u8; 12]], Error> {
    Ok(&records(file, "buzz_ucode", ARRAY_LEN, ARRAY_SHA256)?[..LOADED_RECORDS])
}

/// Every record of `buzz_xform.bin`, which must be exactly the 6.5.30 image. IRIX installs it over the array before any GL client runs
/// (inferred: the load order is established, which of the two GL needs is not stated), so a GL path loads this and the textport alone can
/// run on [`check`]'s records. Anything else is refused whole.
pub fn check_xform(file: &[u8]) -> Result<&[[u8; 12]], Error> {
    records(file, "buzz_xform.bin", XFORM_LEN, XFORM_SHA256)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// `read` found no file or failed.
    Unreadable,
    /// The file is not the kernel's array, and nothing was sent to the board.
    Refused(Error),
}

/// Loads the user's array into a board the stage started without one: `read` fills the buffer from [`PATH`] and returns the bytes it
/// got. The board then runs the first [`LOADED_RECORDS`] records, as the console install's load does.
pub fn load<B: Io>(b: &mut B, win: &Window, buf: &mut [u8; READ_LEN], read: impl FnOnce(&mut [u8]) -> Option<usize>) -> Result<(), LoadError> {
    load_checked(b, win, buf, read, check)
}

fn load_checked<'a, B: Io>(
    b: &mut B,
    win: &Window,
    buf: &'a mut [u8; READ_LEN],
    read: impl FnOnce(&mut [u8]) -> Option<usize>,
    verify: impl FnOnce(&'a [u8]) -> Result<&'a [[u8; 12]], Error>,
) -> Result<(), LoadError> {
    let got = read(&mut buf[..]).ok_or(LoadError::Unreadable)?;
    let records = verify(&buf[..got.min(READ_LEN)]).map_err(LoadError::Refused)?;
    startup::load_microcode(b, win, records);
    Ok(())
}

fn records<'a>(file: &'a [u8], name: &'static str, size: usize, sha256: [u8; DIGEST_LEN]) -> Result<&'a [[u8; 12]], Error> {
    verify(file, name, size, sha256)?;
    Ok(file.as_chunks::<12>().0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    use crate::Window;
    use mmio::Io;

    #[test]
    fn the_listed_digests_are_the_published_ones() {
        assert_eq!(ARRAY_SHA256[..8], [0x99, 0x55, 0xbc, 0x1b, 0xad, 0x61, 0x4a, 0x4d], "the prefix the earlier check compared");
        assert_eq!(XFORM_SHA256[..4], [0xa0, 0x20, 0x1d, 0x88], "the prefix the documentation quotes");
        assert_eq!(XFORM_LEN % 12, 0);
        assert_eq!(ARRAY_LEN % 12, 4);
    }

    #[test]
    fn a_file_with_the_listed_length_and_hash_yields_its_whole_records() {
        let f: Vec<u8> = (0..ARRAY_LEN).map(|i| (i * 7) as u8).collect();
        let r = records(&f, "t", ARRAY_LEN, file_core::sha256::sha256(&f)).unwrap();
        assert_eq!((r.len(), r[0], r[2265]), (2266, f[..12].try_into().unwrap(), f[2265 * 12..2266 * 12].try_into().unwrap()), "the four-byte trailer is not a record");
    }

    struct Port(std::vec::Vec<(u32, u32)>);
    impl Io for Port {
        fn io_read(&mut self, _pa: u64, _bytes: u8) -> u64 {
            0
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            if pa == 0x110000 {
                // a doubleword store is its high word, then its low
                if bytes == 8 { self.0.push(((v >> 32) as u32, v as u32)) } else { self.0.push((v as u32, 0)) }
            }
        }
        fn sync(&mut self) {}
    }

    fn array() -> Vec<u8> {
        (0..ARRAY_LEN).map(|i| (i * 7) as u8).collect()
    }

    fn verify_synthetic(f: &[u8]) -> Result<&[[u8; 12]], Error> {
        Ok(&records(f, "t", ARRAY_LEN, file_core::sha256::sha256(&array()))?[..LOADED_RECORDS])
    }

    #[test]
    fn a_read_array_is_sent_as_the_program_then_the_closing_word() {
        let (mut b, win) = (Port(Vec::new()), Window { base: 0, lane: mmio::Lane::Through });
        let src = array();
        let mut buf = [0u8; READ_LEN];
        let r = load_checked(&mut b, &win, &mut buf, |o| { o[..ARRAY_LEN].copy_from_slice(&src); Some(ARRAY_LEN) }, verify_synthetic);
        assert_eq!(r, Ok(()));
        // three sequencer words, six words for each of the 2048 loaded records, and the word that closes the step
        assert_eq!(b.0.len(), 3 + 6 * LOADED_RECORDS + 1);
        assert_eq!(b.0[0].0, 0x2e00_8380);
        assert_eq!(b.0.last(), Some(&(0x7f0, 0x3b9a_ca00)));
        // the last record of the array is not sent
        let rec = |i: usize| u16::from_be_bytes([src[12 * i + 10], src[12 * i + 11]]) as u32;
        assert_eq!(b.0[3].0, 0x4000_8000 | (rec(0) & 0x3ff) | ((rec(0) >> 10) << 23));
    }

    #[test]
    fn a_file_that_is_missing_or_wrong_sends_nothing() {
        let (mut b, win) = (Port(Vec::new()), Window { base: 0, lane: mmio::Lane::Through });
        let mut buf = [0u8; READ_LEN];
        assert_eq!(load(&mut b, &win, &mut buf, |_| None), Err(LoadError::Unreadable));
        assert_eq!(load(&mut b, &win, &mut buf, |o| { o[..ARRAY_LEN].fill(1); Some(ARRAY_LEN) }), Err(LoadError::Refused(Error::Hash)));
        assert_eq!(load(&mut b, &win, &mut buf, |_| Some(100)), Err(LoadError::Refused(Error::Length { got: 100 })));
        // one byte more than the array is a different file
        assert_eq!(load(&mut b, &win, &mut buf, |_| Some(READ_LEN)), Err(LoadError::Refused(Error::Length { got: READ_LEN })));
        assert!(b.0.is_empty());
    }

    #[test]
    fn a_file_of_the_right_length_with_another_hash_is_refused() {
        let f: Vec<u8> = (0..ARRAY_LEN).map(|i| (i * 7) as u8).collect();
        assert_eq!(check(&f), Err(Error::Hash));
        assert_eq!(check(&std::vec![0u8; ARRAY_LEN]), Err(Error::Hash));
        assert_eq!(check_xform(&std::vec![0u8; XFORM_LEN]), Err(Error::Hash));
    }

    #[test]
    fn a_file_of_another_length_is_refused_before_it_is_hashed() {
        for n in [0, 24_576, ARRAY_LEN - 1, ARRAY_LEN + 1, XFORM_LEN] {
            assert_eq!(check(&std::vec![0u8; n]), if n == ARRAY_LEN { Err(Error::Hash) } else { Err(Error::Length { got: n }) });
        }
        for n in [0, ARRAY_LEN, XFORM_LEN - 1, XFORM_LEN + 1] {
            assert_eq!(check_xform(&std::vec![0u8; n]), Err(Error::Length { got: n }));
        }
    }
}
