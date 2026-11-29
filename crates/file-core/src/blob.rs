//! The firmware blob list and its hash check. The lists are facts about SGI's files and are
//! committed; the files are not.

use crate::sha256::{sha256, DIGEST_LEN};

/// Where a blob's bytes are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    /// An address in the ARC display node's data.
    Arc(u64),
    /// A file in the driver's data directory.
    File(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blob {
    pub name: &'static str,
    pub size: u32,
    pub sha256: [u8; DIGEST_LEN],
    pub location: Location,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckError {
    NotListed,
    SizeMismatch { expected: u32, got: usize },
    HashMismatch,
}

/// Parses 64 hex digits at compile time, so a list can be written with the digests as published.
pub const fn digest(hex: &str) -> [u8; DIGEST_LEN] {
    let h = hex.as_bytes();
    assert!(h.len() == 2 * DIGEST_LEN, "a SHA-256 is 64 hex digits");
    let mut out = [0u8; DIGEST_LEN];
    let mut i = 0;
    while i < DIGEST_LEN {
        out[i] = nibble(h[2 * i]) << 4 | nibble(h[2 * i + 1]);
        i += 1;
    }
    out
}

const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => panic!("not a hex digit"),
    }
}

pub fn find<'a>(list: &'a [Blob], name: &str) -> Option<&'a Blob> {
    list.iter().find(|b| b.name == name)
}

impl Blob {
    /// Size first, then hash. A blob that fails must be refused whole.
    pub fn check(&self, data: &[u8]) -> Result<(), CheckError> {
        if data.len() != self.size as usize {
            return Err(CheckError::SizeMismatch { expected: self.size, got: data.len() });
        }
        // Not secret, so a plain compare is fine.
        if sha256(data) != self.sha256 {
            return Err(CheckError::HashMismatch);
        }
        Ok(())
    }
}

/// Looks `name` up in `list` and checks `data` against its record.
pub fn check<'a>(list: &'a [Blob], name: &str, data: &[u8]) -> Result<&'a Blob, CheckError> {
    let b = find(list, name).ok_or(CheckError::NotListed)?;
    b.check(data)?;
    Ok(b)
}
