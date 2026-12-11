//! The user's microcode, checked before any of it reaches the board: the kernel's array ([`check`]) and the 6.5.30 library image
//! `buzz_xform.bin` ([`check_xform`]). The files are SGI's and never ship here: the disk-preparation step takes them from the
//! user's IRIX media and hands the bytes to these checks, whose records go to [`crate::startup::start`] as `ucode`.
//!
//! Sources: odsy `software/firmware/firmware-images.md` (the `buzz_ucode` array is 27,196 bytes, byte-identical in the IP30
//! and IP35 kernels of 6.5.22 and 6.5.30m; established) and `software/kernel/driver-functions.md` (the load sends the first
//! 2,048 12-byte records only; established) and `software/ucode/driver-supplied-data.md` (`buzz_xform.bin` is 33,528 bytes, the
//! array plus 99 records at 792 and 429 at the end; established). The digests are in odsy `software/ucode/buzz_ucode.md` and
//! `tools/config/inventory-root.sha256`.
use file_core::blob::{digest, Blob, CheckError, Location};
use file_core::sha256::DIGEST_LEN;

/// Bytes in the array: 2,266 records of 12 bytes and a four-byte trailer.
pub const ARRAY_LEN: usize = 27_196;
/// Records the board's load sends.
pub const LOADED_RECORDS: usize = 2048;
/// Bytes in `buzz_xform.bin`: 2,794 records of 12 bytes, no trailer.
pub const XFORM_LEN: usize = 33_528;
/// Both files' SHA-256, as the odsy repository records them (established: read from the shipped files).
const ARRAY_SHA256: [u8; DIGEST_LEN] = digest("9955bc1bad614a4d28bc3a56914b2037cb1ab45bcb7e8bc2432d9d31804d9133");
const XFORM_SHA256: [u8; DIGEST_LEN] = digest("a0201d88cf23752cd35ac60c25f2c1b05cfab3253e5991db09006bd1b85b0375");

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

fn records<'a>(file: &'a [u8], name: &'static str, size: usize, sha256: [u8; DIGEST_LEN]) -> Result<&'a [[u8; 12]], Error> {
    verify(file, name, size, sha256)?;
    Ok(file.as_chunks::<12>().0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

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
