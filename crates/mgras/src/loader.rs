//! The miniport's microcode request: the wire layout, and the whole load from the user's files with every check done before the first
//! store. The caller supplies the file reader and the buffers, so this runs on the host double and the miniport only adds NT file calls.
use cmd_core::Stall;
use mmio::{Io, Lane};

use crate::download::{download, start, Download};
use crate::ucode::*;

/// `CTL_CODE(FILE_DEVICE_VIDEO, 0x805, METHOD_BUFFERED, FILE_WRITE_ACCESS)`: reprogramming the board needs a handle opened for write.
pub const IOCTL_LOAD_UCODE: u32 = 0x0023_a014;
pub const REQUEST_VERSION: u32 = 1;
/// The longest directory name, in UTF-16 units.
pub const MAX_DIR_CHARS: usize = 260;
/// Room for the directory, a backslash and the longest file name.
pub const PATH_CHARS: usize = MAX_DIR_CHARS + 32;
const HEADER_BYTES: usize = 12;

/// Buffer sizes the caller provides: one byte more than a valid file, so an over-long file reads as too long.
pub const HQ_BUFFER_BYTES: usize = HQ_IMAGE_BYTES + 1;
pub const GE_BUFFER_BYTES: usize = GE_IMAGE_BYTES + 1;
pub const LISTING_BUFFER_BYTES: usize = LISTING_HEADER_BYTES;

/// The request: a version word, the GE revision (`u32::MAX` for unknown) and the microcode directory as UTF-16 (`\SystemRoot\...`
/// style, no terminator), counted in bytes. All little-endian, as NT writes them.
#[derive(Clone, Debug)]
pub struct Request {
    pub ge_revision: u32,
    dir: [u16; MAX_DIR_CHARS],
    dir_len: usize,
}

impl Request {
    pub fn parse(input: &[u8]) -> Result<Request, Outcome> {
        if input.len() < HEADER_BYTES {
            return Err(Outcome::BadRequest);
        }
        let word = |at: usize| u32::from_le_bytes([input[at], input[at + 1], input[at + 2], input[at + 3]]);
        let dir_bytes = word(8) as usize;
        if word(0) != REQUEST_VERSION || dir_bytes % 2 != 0 || dir_bytes == 0 || dir_bytes / 2 > MAX_DIR_CHARS || input.len() - HEADER_BYTES < dir_bytes {
            return Err(Outcome::BadRequest);
        }
        let mut dir = [0u16; MAX_DIR_CHARS];
        for (i, c) in input[HEADER_BYTES..HEADER_BYTES + dir_bytes].chunks_exact(2).enumerate() {
            dir[i] = u16::from_le_bytes([c[0], c[1]]);
        }
        Ok(Request { ge_revision: word(4), dir, dir_len: dir_bytes / 2 })
    }

    /// Writes a request for a caller to send; `None` when the directory is empty or too long or `out` is too small.
    pub fn encode(dir: &[u16], ge_revision: u32, out: &mut [u8]) -> Option<usize> {
        let n = HEADER_BYTES + 2 * dir.len();
        if dir.is_empty() || dir.len() > MAX_DIR_CHARS || out.len() < n {
            return None;
        }
        out[0..4].copy_from_slice(&REQUEST_VERSION.to_le_bytes());
        out[4..8].copy_from_slice(&ge_revision.to_le_bytes());
        out[8..12].copy_from_slice(&(2 * dir.len() as u32).to_le_bytes());
        for (i, c) in dir.iter().enumerate() {
            out[HEADER_BYTES + 2 * i..HEADER_BYTES + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        Some(n)
    }

    pub fn dir(&self) -> &[u16] {
        &self.dir[..self.dir_len]
    }
}

/// The reply: `outcome` is an [`Outcome`] value; the rest is set for what it describes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadReply {
    pub outcome: u32,
    /// An NT status for `FileUnreadable`, the mismatch count for `HqVerify`.
    pub detail: u32,
    /// Which file a file outcome is about: 1 host-interface image, 2 GE11 image, 3 listing.
    pub file: u32,
    pub hq_words: u32,
    pub ge_lines: u32,
    pub context_base: u32,
    pub context_size: u32,
    pub contexts: u32,
    /// Nonzero when the GE read-back check ran; it is never run (see `download`).
    pub ge_verified: u32,
}

impl LoadReply {
    pub fn refused(outcome: Outcome) -> LoadReply {
        LoadReply { outcome: outcome as u32, ..LoadReply::default() }
    }

    fn file_failed(outcome: Outcome, file: u32, detail: u32) -> LoadReply {
        LoadReply { outcome: outcome as u32, file, detail, ..LoadReply::default() }
    }
}

/// Reads a whole file by NT object path into `buf`, returning the length read (at most `buf.len()`) or the NT status.
pub trait Files {
    fn read(&mut self, path: &[u16], buf: &mut [u8]) -> Result<usize, u32>;
}

pub struct Buffers<'a> {
    pub hq: &'a mut [u8],
    pub ge: &'a mut [u8],
    pub listing: &'a mut [u8],
}

fn fetch<'b, F: Files>(files: &mut F, dir: &[u16], name: &str, buf: &'b mut [u8], which: u32) -> Result<&'b [u8], LoadReply> {
    let mut path = [0u16; PATH_CHARS];
    let n = join_path(dir, name, &mut path).ok_or(LoadReply::refused(Outcome::BadRequest))?;
    let got = files.read(&path[..n], buf).map_err(|status| LoadReply::file_failed(Outcome::FileUnreadable, which, status))?;
    Ok(&buf[..got.min(buf.len())])
}

/// The whole load: read the board's words, choose and read the three files, check them, and only then download and start. Anything
/// refused before the download has written nothing to the board. The caller has already refused a busy board and a second load.
pub fn load_ucode<B: Io + Stall, F: Files>(b: &mut B, lane: Lane, base: u64, files: &mut F, bufs: Buffers, req: &Request) -> LoadReply {
    let info = match read_info(b, lane, base) {
        Ok(i) => i,
        Err(o) => return LoadReply::refused(o),
    };
    let Some(revision) = known_revision(req.ge_revision) else { return LoadReply::refused(Outcome::GeRevisionUnknown) };
    let names = select(&info, revision);
    let hq = match fetch(files, req.dir(), names.hq, bufs.hq, 1).and_then(|f| HqImage::parse(f).map_err(LoadReply::refused)) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let ge = match fetch(files, req.dir(), names.ge11, bufs.ge, 2).and_then(|f| GeImage::parse(f).map_err(LoadReply::refused)) {
        Ok(i) => i,
        Err(r) => return r,
    };
    let listing = match fetch(files, req.dir(), names.listing, bufs.listing, 3).and_then(|f| Listing::parse(f).map_err(LoadReply::refused)) {
        Ok(l) => l,
        Err(r) => return r,
    };
    let d = Download { hq, ge, ge_count: info.ge_count, trim: ge_trim(revision) };
    match download(b, lane, base, &d) {
        Ok(done) => {
            start(b, lane, base, info.ge_count);
            LoadReply {
                outcome: Outcome::Loaded as u32,
                hq_words: done.hq_words,
                ge_lines: done.ge_lines,
                context_base: listing.context_base,
                context_size: listing.context_size,
                contexts: listing.contexts,
                ge_verified: done.ge_verified as u32,
                ..LoadReply::default()
            }
        }
        Err(f) => LoadReply { outcome: f.outcome as u32, detail: f.detail, ..LoadReply::default() },
    }
}
