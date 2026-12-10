//! The user's microcode array, checked before any of it reaches the board. The file is SGI's and never ships here: the
//! disk-preparation step takes it from the user's IRIX media and hands the bytes to [`check`], whose records go to
//! [`crate::startup::start`] as `ucode`.
//!
//! Sources: odsy `software/firmware/firmware-images.md` (the `buzz_ucode` array is 27,196 bytes, byte-identical in the IP30
//! and IP35 kernels of 6.5.22 and 6.5.30m; established) and `software/kernel/driver-functions.md` (the load sends the first
//! 2,048 12-byte records only; established).
use file_core::sha256::sha256;

/// Bytes in the array: 2,266 records of 12 bytes and a four-byte trailer.
pub const ARRAY_LEN: usize = 27_196;
/// Records the board's load sends.
pub const LOADED_RECORDS: usize = 2048;
/// The first eight bytes of the array's SHA-256. Unknown: the odsy repository records only this prefix, so it is what is
/// compared; a full digest would go in a `file_core::blob::Blob`.
const SHA256_PREFIX: [u8; 8] = [0x99, 0x55, 0xbc, 0x1b, 0xad, 0x61, 0x4a, 0x4d];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Length { got: usize },
    Hash,
}

/// The records the board loads from `file`, which must be exactly the kernel's array. Anything else is refused whole.
pub fn check(file: &[u8]) -> Result<&[[u8; 12]], Error> {
    check_as(file, ARRAY_LEN, SHA256_PREFIX)
}

fn check_as(file: &[u8], len: usize, prefix: [u8; 8]) -> Result<&[[u8; 12]], Error> {
    if file.len() != len {
        return Err(Error::Length { got: file.len() });
    }
    if sha256(file)[..8] != prefix {
        return Err(Error::Hash);
    }
    Ok(&file.as_chunks::<12>().0[..LOADED_RECORDS])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn file() -> Vec<u8> {
        (0..ARRAY_LEN).map(|i| (i * 7) as u8).collect()
    }

    fn prefix(f: &[u8]) -> [u8; 8] {
        sha256(f)[..8].try_into().unwrap()
    }

    #[test]
    fn an_array_with_the_listed_length_and_hash_yields_its_first_2048_records() {
        let f = file();
        let r = check_as(&f, ARRAY_LEN, prefix(&f)).unwrap();
        assert_eq!(r.len(), LOADED_RECORDS);
        assert_eq!(r[0], f[..12]);
        assert_eq!(r[2047], f[2047 * 12..2048 * 12]);
    }

    #[test]
    fn a_file_of_another_length_is_refused_before_it_is_hashed() {
        for n in [0, 24_576, ARRAY_LEN - 1, ARRAY_LEN + 1, 33_528] {
            assert_eq!(check(&std::vec![0u8; n]), Err(Error::Length { got: n }));
        }
    }

    #[test]
    fn one_changed_byte_is_refused_and_so_is_a_file_that_is_not_the_listed_array() {
        let mut f = file();
        let p = prefix(&f);
        f[20_000] ^= 1;
        assert_eq!(check_as(&f, ARRAY_LEN, p), Err(Error::Hash));
        assert_eq!(check(&std::vec![0u8; ARRAY_LEN]), Err(Error::Hash));
    }
}
