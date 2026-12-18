//! The full reflash: a whole image over the code area (14 sectors on the IP27, up to 2 MiB on the IP35), for the dual-order
//! firmware that replaces SGI's payload instead of patching sector 0. The steps are `install`'s and `commit`'s: `reflash` leaves the
//! mode word big-endian with the credit armed, `commit_image` clears bit 15 with no erase, `restore_all` puts the saved stock area back.
use alloc::vec;
use alloc::vec::Vec;

use super::{clear_bit15, identify, payload_sum, read_sector, stock_sector0, Error, Layout, Result};
use crate::driver::{self, Bus};
use crate::image;

/// The configuration record (`0x60` to `0xaf`): board data, kept from the flash and never taken from an image.
const RECORD_LEN: usize = 0x50;

/// What a write of the code area did, in sectors.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Reflashed {
    pub erased: Vec<u32>,
    pub programmed: Vec<u32>,
}

fn area_bytes(l: &Layout) -> usize {
    (l.code_sectors * l.part.sector_bytes) as usize
}

fn read_area<B: Bus>(b: &mut B, l: &Layout) -> Result<Vec<u8>> {
    let mut v = vec![0u8; area_bytes(l)];
    driver::read(b, &l.part, 0, &mut v)?;
    Ok(v)
}

/// The code area a reflash of `image` leaves: the image, erased flash after it, and the board's own record from
/// `current_sector0` in place of the image's, so a node keeps its own mode word and clocks. The credit is armed and the
/// balance byte keeps the image's byte sum (zero) over its length.
pub fn armed_image(l: &Layout, current_sector0: &[u8], image: &[u8]) -> Result<Vec<u8>> {
    let (sb, area) = (l.part.sector_bytes as usize, area_bytes(l));
    if image.len() < sb || image.len() % l.part.unit.bytes() as usize != 0 || !image::has_record(&image[..sb]) || image::byte_sum(image) != 0 {
        return Err(Error::BadImage);
    }
    if image.len() > area {
        return Err(Error::NoRoom { need: image.len() as u32, have: area as u32 });
    }
    if !image::has_record(current_sector0) || current_sector0.len() != sb {
        return Err(Error::NotAStockImage);
    }
    let mut new = vec![0xffu8; area];
    new[..image.len()].copy_from_slice(image);
    let r = image::RECORD..image::RECORD + RECORD_LEN;
    new[r.clone()].copy_from_slice(&current_sector0[r]);
    image::arm_commit(&mut new[..sb], image::byte_sum(&image[..sb]));
    debug_assert_eq!(image::byte_sum(&new[..image.len()]), 0);
    Ok(new)
}

/// Rewrites every sector of the code area that differs, back to back: the other sectors first and sector 0 last, so the
/// reset code and the record stay as they were until the rest is in place. A sector that needs no erase is only programmed.
fn write_area<B: Bus>(b: &mut B, l: &Layout, old: &[u8], new: &[u8]) -> Result<Reflashed> {
    let sb = l.part.sector_bytes as usize;
    let mut done = Reflashed::default();
    for s in (1..l.code_sectors).chain([0]) {
        let r = s as usize * sb..(s as usize + 1) * sb;
        if old[r.clone()] == new[r.clone()] {
            continue;
        }
        if driver::rewrite_sector(b, &l.part, s, &old[r.clone()], &new[r])?.erased {
            done.erased.push(s);
        }
        done.programmed.push(s);
    }
    driver::verify(b, &l.part, 0, new)?;
    Ok(done)
}

/// Step 2 for a full image. `before_erase` gets the whole current code area, which the caller must have saved somewhere that
/// survives (a file on the boot disk) before the first erase; a refusal stops the operation with the flash untouched. The
/// flash must be a stock payload as `l` describes it, still big-endian. An interrupted rewrite leaves a node that cannot boot
/// until [`restore_all`] runs from another node or a programmer (D-0032).
pub fn reflash<B: Bus>(b: &mut B, l: &Layout, image: &[u8], before_erase: &mut dyn FnMut(&[u8]) -> bool) -> Result<Reflashed> {
    identify(b, l)?;
    let old = read_area(b, l)?;
    let sb = l.part.sector_bytes as usize;
    stock_sector0(&old[..sb], l)?;
    if !image::is_big_endian(&old[..sb]) {
        return Err(Error::AlreadyLittleEndian);
    }
    if image::byte_sum(&old[..l.payload_len as usize]) != 0 {
        return Err(Error::NotAStockImage);
    }
    let new = armed_image(l, &old[..sb], image)?;
    if !before_erase(&old) {
        return Err(Error::NotInstalled);
    }
    write_area(b, l, &old, &new)
}

/// Step 3 for a full image: clears mode-word bit 15 and the credit, program-only. Refused unless the whole code area reads
/// as `reflash` of `image` left it and the byte sum over the image's length is zero.
pub fn commit_image<B: Bus>(b: &mut B, l: &Layout, image: &[u8]) -> Result<()> {
    identify(b, l)?;
    let s0 = read_sector(b, l, 0)?;
    stock_sector0(&s0, l)?;
    if !image::is_big_endian(&s0) {
        return Err(Error::AlreadyLittleEndian);
    }
    if !image::commit_ready(&s0) {
        return Err(Error::NotInstalled);
    }
    let new = armed_image(l, &s0, image)?;
    driver::verify(b, &l.part, 0, &new)?;
    clear_bit15(b, &Layout { payload_len: image.len() as u32, ..*l }, &s0)
}

/// Steps 2 and 3 in one run, for an image with no big-endian half: a reset between them would start the processor
/// big-endian on little-endian code. The caller resets afterwards. Refusals are `reflash`'s and `commit_image`'s.
pub fn reflash_commit<B: Bus>(b: &mut B, l: &Layout, image: &[u8], before_erase: &mut dyn FnMut(&[u8]) -> bool) -> Result<Reflashed> {
    let done = reflash(b, l, image, before_erase)?;
    commit_image(b, l, image)?;
    Ok(done)
}

/// The way back from a full image: writes the saved stock code area over the flash, whatever state an interrupted reflash
/// left it in. The saved area must be a stock one for this layout, big-endian, with the payload sum zero.
pub fn restore_all<B: Bus>(b: &mut B, l: &Layout, saved: &[u8]) -> Result<Reflashed> {
    identify(b, l)?;
    let sb = l.part.sector_bytes as usize;
    if saved.len() != area_bytes(l) || !image::has_record(&saved[..sb]) || !image::is_big_endian(&saved[..sb]) || image::byte_sum(&saved[..l.payload_len as usize]) != 0 {
        return Err(Error::BadRestoreImage);
    }
    let cur = read_area(b, l)?;
    let done = write_area(b, l, &cur, saved)?;
    if payload_sum(b, l)? != 0 {
        return Err(Error::NotAStockImage);
    }
    Ok(done)
}

#[cfg(test)]
#[path = "full_tests.rs"]
mod tests;
