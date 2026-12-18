//! The chain loader's flash steps: `stage` (program-only into the erased tail), `install` (the one
//! erase, of sector 0, mode word still big-endian), `commit` (program-only, clears bit 15),
//! `switch_to_irix` (the way back that keeps the block, from the stock copy in the tail) and
//! `restore` (the way back from a copy on disk). `full` writes the whole code area. Design: docs/designs/chain-load.md.
use alloc::vec;
use alloc::vec::Vec;

use crate::bootblock::{apply_template, encode_stub, template_present, Entries, Lane, TemplateError};
use crate::driver::{self, Bus, Error as FlashError, Part};
use crate::image;

mod full;
pub use full::{armed_image, commit_image, reflash, reflash_commit, restore_all, Reflashed};

/// Where things sit in one board's flash.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub part: Part,
    /// The byte-sum range of the stock payload; bytes past it are free.
    pub payload_len: u32,
    /// Sectors that hold the PROM code; the log sectors after them are never touched.
    pub code_sectors: u32,
    /// Flash offset of the stock reset code.
    pub stock_entry: u32,
    /// Flash offset of the little-endian stub (a doubleword boundary past the payload).
    pub stub_at: u32,
    /// Flash offset of the saved-data record, after the stub.
    pub saved_at: u32,
    /// Where the 64 KiB copy of the stock sector 0 sits in the tail, on a layout with room for it.
    pub stock_copy_at: Option<u32>,
    pub lane: Lane,
    /// How the stock PROM identifies the part.
    pub probe: Probe,
    /// The two sectors of NT's boot-variable log (arcfw `flashlog`), outside the code area; `None` where no pair is known to be free.
    pub log: Option<[u32; 2]>,
}

#[derive(Clone, Copy, Debug)]
pub enum Probe {
    /// Autoselect, with the manufacturer and device identifiers the PROM's probe accepts (IP27).
    Ids(&'static [(u16, u16)]),
    /// A CFI query that names the AMD command set (IP35).
    Cfi,
}

/// IP27 6.156: 14 code sectors of 64 KiB, payload `0xdddd0` bytes (flash `0xdddd0` to `0xdffff` free).
pub const IP27: Layout = Layout {
    part: driver::IP27_NODE,
    payload_len: 0xd_ddd0,
    code_sectors: 14,
    stock_entry: 0x800,
    stub_at: 0xd_de00,
    saved_at: 0xd_df80,
    stock_copy_at: None,
    lane: Lane::Either,
    probe: Probe::Ids(&[(0x01, 0xd5), (0x01, 0xad), (0x01, 0x22da)]),
    // unknown: sectors 14 and 15 are SGI's own variable log, and sectors 0 to 13 hold the payload, so no pair is free to show
    log: None,
};

/// IP35 6.210: the code area is the first 2 MiB of position 0; the payload is 1,476,264 bytes and 620,888 are free for
/// the record, the layer and the stock sector's copy (a sector of its own, past the record and layer's 256 KiB). The
/// stub is in sector 0 over unused vector-table slots, inside the reset view.
pub const IP35: Layout = Layout {
    part: driver::IP35_POSITION,
    payload_len: 1_476_264,
    code_sectors: 32,
    stock_entry: 0x400,
    stub_at: 0x110,
    saved_at: 0x168_800,
    stock_copy_at: Some(0x1b_0000),
    lane: Lane::Bytes,
    probe: Probe::Cfi,
    // the last two 64 KiB sectors of position 0: past the code area (the stock flasher refuses more than 2 MiB) and not in
    // position 1, where the PROM keeps its variables. Inferred; the fitted part's sector map is unknown.
    log: Some([0x7e_0000, 0x7f_0000]),
};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    Flash(FlashError),
    Template(TemplateError),
    /// Autoselect returned an identifier the stock PROM would not accept.
    UnknownPart(u16, u16),
    /// Sector 0 has no `ip27conf` record, or its byte sum is not zero.
    NotAStockImage,
    /// The mode word is already little-endian: nothing to install or commit.
    AlreadyLittleEndian,
    /// The tail of the code area is not erased where the stub and record go.
    TailNotErased(u32),
    /// The stub and record do not fit between the payload and the end of the code area.
    NoRoom { need: u32, have: u32 },
    /// Commit before install: sector 0 does not carry the template and the armed credit.
    NotInstalled,
    /// The stub in the flash is not the one the commit was asked to start.
    StubMismatch,
    /// The saved sector 0 is not a stock image, or does not match the part.
    BadRestoreImage,
    /// The slots the stub would replace are not the table's unused entries.
    StubSlotsInUse(u32),
    /// The layout keeps no copy of the stock sector 0 in the flash.
    NoStockCopy,
    /// The copy in the tail is not the stock sector 0 this flash was installed from.
    BadStockCopy,
    /// The mode word is already big-endian: nothing to switch.
    AlreadyBigEndian,
    /// A full-reflash image with no record in its first sector, a length off a unit, or a byte sum that is not zero.
    BadImage,
}

impl From<FlashError> for Error {
    fn from(e: FlashError) -> Self {
        Error::Flash(e)
    }
}
impl From<TemplateError> for Error {
    fn from(e: TemplateError) -> Self {
        Error::Template(e)
    }
}
pub type Result<T> = core::result::Result<T, Error>;

fn read_sector<B: Bus>(b: &mut B, l: &Layout, sector: u32) -> Result<Vec<u8>> {
    let mut v = vec![0u8; l.part.sector_bytes as usize];
    driver::read(b, &l.part, sector * l.part.sector_bytes, &mut v)?;
    Ok(v)
}

pub(crate) fn identify<B: Bus>(b: &mut B, l: &Layout) -> Result<()> {
    match l.probe {
        Probe::Ids(ids) => {
            let id = driver::autoselect(b, &l.part);
            if ids.contains(&id) { Ok(()) } else { Err(Error::UnknownPart(id.0, id.1)) }
        }
        Probe::Cfi if driver::cfi_is_amd(b) => Ok(()),
        Probe::Cfi => Err(Error::UnknownPart(0, 0)),
    }
}

/// The checks every operation starts with, on the sector 0 it read.
fn stock_sector0(s0: &[u8], l: &Layout) -> Result<()> {
    if !image::has_record(s0) || s0.len() as u32 != l.part.sector_bytes {
        return Err(Error::NotAStockImage);
    }
    Ok(())
}

/// The byte sum of the PROM's payload as it sits in the flash (all code sectors up to `payload_len`).
pub fn payload_sum<B: Bus>(b: &mut B, l: &Layout) -> Result<u8> {
    let mut sum = 0u8;
    let mut off = 0;
    let mut buf = vec![0u8; 4096];
    while off < l.payload_len {
        let n = (l.payload_len - off).min(buf.len() as u32) as usize;
        driver::read(b, &l.part, off, &mut buf[..n])?;
        sum = buf[..n].iter().fold(sum, |s, x| s.wrapping_add(*x));
        off += n as u32;
    }
    Ok(sum)
}

/// The stub's words, encoded for the lane the board reads, padded to a doubleword.
pub fn stub_bytes(l: &Layout, words: &[u32]) -> Vec<u8> {
    encode_stub(words, l.lane, l.stock_entry)
}

/// Step 1. Programs `stub` at `stub_at` and `saved` (empty when the layer's data stays in RAM) at
/// `saved_at`, after checking that the flash there reads erased. Idempotent: a tail that already
/// holds the same bytes is accepted.
pub fn stage<B: Bus>(b: &mut B, l: &Layout, stub: &[u8], saved: &[u8]) -> Result<()> {
    identify(b, l)?;
    let tail_end = l.code_sectors * l.part.sector_bytes;
    let need = (l.saved_at - l.stub_at).max(stub.len() as u32) + saved.len() as u32;
    if stub.len() as u32 > l.saved_at - l.stub_at || l.stub_at + need > tail_end {
        return Err(Error::NoRoom { need, have: tail_end - l.stub_at });
    }
    for (at, data) in [(l.stub_at, stub), (l.saved_at, saved)] {
        let mut cur = vec![0u8; data.len()];
        driver::read(b, &l.part, at, &mut cur)?;
        if cur != data && cur.iter().any(|x| *x != 0xff) {
            return Err(Error::TailNotErased(at));
        }
    }
    driver::program(b, &l.part, l.stub_at, stub)?;
    driver::program(b, &l.part, l.saved_at, saved)?;
    driver::verify(b, &l.part, l.stub_at, stub)?;
    driver::verify(b, &l.part, l.saved_at, saved)?;
    Ok(())
}

/// What [`install`] built, for the caller to log and for tests.
pub struct Installed {
    pub erased_sector0: bool,
    pub stock_sector0: Vec<u8>,
}

/// Step 2. Rewrites sector 0 with the template and the armed credit; the mode word stays
/// big-endian. Returns the stock sector 0 it replaced, which the caller must have saved somewhere
/// that survives (the volume header) before the erase is issued: `before_erase` is called with it
/// and a refusal from it stops the operation with the flash untouched.
pub fn install<B: Bus>(b: &mut B, l: &Layout, before_erase: &mut dyn FnMut(&[u8]) -> bool) -> Result<Installed> {
    install_with_stub(b, l, &[], before_erase)
}

/// [`install`] for a layout whose stub lies inside sector 0 (IP35): the stub goes into the same rewrite, over
/// the table's unused slots, so it needs no other erase. An empty `stub` is [`install`].
pub fn install_with_stub<B: Bus>(b: &mut B, l: &Layout, stub: &[u8], before_erase: &mut dyn FnMut(&[u8]) -> bool) -> Result<Installed> {
    identify(b, l)?;
    let old = read_sector(b, l, 0)?;
    stock_sector0(&old, l)?;
    if !image::is_big_endian(&old) {
        return Err(Error::AlreadyLittleEndian);
    }
    if payload_sum(b, l)? != 0 {
        return Err(Error::NotAStockImage);
    }
    let new = installed_image(&old, l, stub)?;
    if !before_erase(&old) {
        return Err(Error::NotInstalled);
    }
    // the copy goes in first, program-only, so the erase window opens only on a flash that holds the way back
    stage_stock_copy(b, l, &old)?;
    let r = driver::rewrite_sector(b, &l.part, 0, &old, &new)?;
    Ok(Installed { erased_sector0: r.erased, stock_sector0: old })
}

/// Sector 0 as an install leaves it: the template, the stub and the armed credit, with the byte sum of `stock`.
fn installed_image(stock: &[u8], l: &Layout, stub: &[u8]) -> Result<Vec<u8>> {
    let mut new = stock.to_vec();
    apply_template(&mut new, l.lane, Entries { stock: l.stock_entry, stub: l.stub_at })?;
    if !stub.is_empty() {
        place_stub(&mut new, stock, l, stub)?;
    }
    // the sector's byte sum must end where it began: the balance byte absorbs the template and the credit
    image::arm_commit(&mut new, image::byte_sum(stock));
    debug_assert_eq!(image::byte_sum(&new), image::byte_sum(stock));
    Ok(new)
}

/// Programs the copy of the stock sector 0 into the tail. A copy a power loss cut short is finished in place; anything
/// else already there is refused.
fn stage_stock_copy<B: Bus>(b: &mut B, l: &Layout, stock: &[u8]) -> Result<()> {
    let Some(at) = l.stock_copy_at else { return Ok(()) };
    let tail_end = l.code_sectors * l.part.sector_bytes;
    if at < l.payload_len || at + stock.len() as u32 > tail_end {
        return Err(Error::NoRoom { need: stock.len() as u32, have: tail_end.saturating_sub(at) });
    }
    let mut cur = vec![0u8; stock.len()];
    driver::read(b, &l.part, at, &mut cur)?;
    if cur.iter().zip(stock).any(|(c, s)| s & !c != 0) {
        return Err(Error::TailNotErased(at));
    }
    driver::program(b, &l.part, at, stock)?;
    driver::verify(b, &l.part, at, stock)?;
    Ok(())
}

/// What the flash's tail holds where the stock sector's copy goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StockCopy {
    /// The layout keeps none.
    Unused,
    /// Erased: not installed yet.
    Missing,
    /// A big-endian stock sector 0 with no block in it and the byte sum of the sector 0 in the flash.
    Valid,
    /// Anything else, including a copy cut short.
    Invalid,
}

/// Judges the copy against the sector 0 now in the flash, whose byte sum an install and a commit both keep.
pub fn stock_copy<B: Bus>(b: &mut B, l: &Layout) -> Result<StockCopy> {
    let Some(at) = l.stock_copy_at else { return Ok(StockCopy::Unused) };
    let mut copy = vec![0u8; l.part.sector_bytes as usize];
    driver::read(b, &l.part, at, &mut copy)?;
    if copy.iter().all(|x| *x == 0xff) {
        return Ok(StockCopy::Missing);
    }
    let cur = read_sector(b, l, 0)?;
    let entries = Entries { stock: l.stock_entry, stub: l.stub_at };
    let good = image::has_record(&copy) && image::is_big_endian(&copy) && !template_present(&copy, l.lane, entries) && image::byte_sum(&copy) == image::byte_sum(&cur);
    Ok(if good { StockCopy::Valid } else { StockCopy::Invalid })
}

/// Copies the stub over the vector table's unused entries: runs of one repeated `j` and `nop` slot, clear of the
/// template's words and of the configuration record.
fn place_stub(new: &mut [u8], old: &[u8], l: &Layout, stub: &[u8]) -> Result<()> {
    let (at, end) = (l.stub_at as usize, l.stub_at as usize + stub.len().next_multiple_of(8));
    let slots = &old[at.min(old.len())..end.min(old.len())];
    let unused = end <= new.len() && at >= image::RECORD + 0x50 && slots.chunks(8).all(|c| c[4..] == [0; 4] && c == &slots[..8]);
    if !unused {
        return Err(Error::StubSlotsInUse(l.stub_at));
    }
    new[at..at + stub.len()].copy_from_slice(stub);
    Ok(())
}

/// Whether sector 0 carries the template for this layout and the commit is armed.
pub fn is_installed<B: Bus>(b: &mut B, l: &Layout) -> Result<bool> {
    let s0 = read_sector(b, l, 0)?;
    Ok(stock_sector0(&s0, l).is_ok() && template_present(&s0, l.lane, Entries { stock: l.stock_entry, stub: l.stub_at }) && image::commit_ready(&s0))
}

/// Step 3. Clears mode-word bit 15 and the credit. Refused unless the stub in the flash is `stub`,
/// sector 0 is armed, and the payload sum reads zero. Program-only: no erase is issued.
pub fn commit<B: Bus>(b: &mut B, l: &Layout, stub: &[u8]) -> Result<()> {
    identify(b, l)?;
    let s0 = read_sector(b, l, 0)?;
    stock_sector0(&s0, l)?;
    if !image::is_big_endian(&s0) {
        return Err(Error::AlreadyLittleEndian);
    }
    if !image::commit_ready(&s0) {
        return Err(Error::NotInstalled);
    }
    let mut cur = vec![0u8; stub.len()];
    driver::read(b, &l.part, l.stub_at, &mut cur)?;
    if cur != stub {
        return Err(Error::StubMismatch);
    }
    clear_bit15(b, l, &s0)
}

/// The program-only half of a commit, on an armed sector 0 whose other checks the caller has made: the payload sum
/// reads zero before and after, and only the two units holding the changed bytes are programmed.
fn clear_bit15<B: Bus>(b: &mut B, l: &Layout, s0: &[u8]) -> Result<()> {
    if payload_sum(b, l)? != 0 {
        return Err(Error::NotAStockImage);
    }
    let mut new = s0.to_vec();
    image::commit_little_endian(&mut new);
    // only the units holding the two changed bytes are programmed, so the rest of the sector is never rewritten
    let n = l.part.unit.bytes() as usize;
    for off in [image::MODE_WORD + 2, image::ADJUST + 2] {
        let at = off & !(n - 1);
        driver::program(b, &l.part, at as u32, &new[at..at + n])?;
    }
    driver::verify(b, &l.part, 0, &new)?;
    if payload_sum(b, l)? != 0 {
        return Err(Error::NotAStockImage);
    }
    Ok(())
}

/// The way back from NT: rewrites sector 0 as an install leaves it, from the stock copy in the tail, so the next switch to
/// NT is program-only. All checks come before the erase (D-0032's window). Run it from RAM.
pub fn switch_to_irix<B: Bus>(b: &mut B, l: &Layout, stub: &[u8]) -> Result<()> {
    identify(b, l)?;
    let at = l.stock_copy_at.ok_or(Error::NoStockCopy)?;
    let cur = read_sector(b, l, 0)?;
    stock_sector0(&cur, l)?;
    if image::is_big_endian(&cur) {
        return Err(Error::AlreadyBigEndian);
    }
    if !template_present(&cur, l.lane, Entries { stock: l.stock_entry, stub: l.stub_at }) {
        return Err(Error::NotInstalled);
    }
    let mut now = vec![0u8; stub.len()];
    driver::read(b, &l.part, l.stub_at, &mut now)?;
    if now != stub {
        return Err(Error::StubMismatch);
    }
    if payload_sum(b, l)? != 0 {
        return Err(Error::NotAStockImage);
    }
    if stock_copy(b, l)? != StockCopy::Valid {
        return Err(Error::BadStockCopy);
    }
    let mut stock = vec![0u8; l.part.sector_bytes as usize];
    driver::read(b, &l.part, at, &mut stock)?;
    let new = installed_image(&stock, l, stub)?;
    driver::rewrite_sector(b, &l.part, 0, &cur, &new)?;
    if payload_sum(b, l)? != 0 || !is_installed(b, l)? {
        return Err(Error::NotAStockImage);
    }
    Ok(())
}

/// The way back. Erases sector 0 and programs the saved stock image over it, then checks it. The
/// image must be a stock sector 0 for this part whose mode word is big-endian.
pub fn restore<B: Bus>(b: &mut B, l: &Layout, saved_sector0: &[u8]) -> Result<()> {
    identify(b, l)?;
    if saved_sector0.len() as u32 != l.part.sector_bytes || !image::has_record(saved_sector0) || !image::is_big_endian(saved_sector0) {
        return Err(Error::BadRestoreImage);
    }
    let cur = read_sector(b, l, 0)?;
    driver::rewrite_sector(b, &l.part, 0, &cur, saved_sector0)?;
    if payload_sum(b, l)? != 0 {
        return Err(Error::NotAStockImage);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
