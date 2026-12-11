//! Which of the user's IRIX microcode files an IMPACT board takes and the checks a file passes before anything is written to the
//! board (gr4 `software/kernel/microcode-download.md`). Holds none of SGI's bytes.
use mgras_defs::ge11::{UCODE_IMAGE_LINES, UCODE_LINE_BYTES, UCODE_START_TRIM, UCODE_START_TRIM_REV_ABOVE_2};
use mgras_defs::hq3::{UCODE_IMAGE_WORDS, UCODE_LISTING_CONTEXT_BASE_OFFSET, UCODE_LISTING_CONTEXT_SIZE_OFFSET, UCODE_LISTING_READ_BYTES};
use mgras_defs::mgras::bdvers2;
use mmio::{Io, Lane};

/// Every shipped host-interface image: 5,120 big-endian words, 24 bits of each used (established).
pub const HQ_IMAGE_BYTES: usize = UCODE_IMAGE_WORDS as usize * 4;
/// Every shipped GE11 image: 0xE800 twelve-byte lines (established).
pub const GE_IMAGE_LINES: usize = UCODE_IMAGE_LINES as usize;
pub const GE_LINE_BYTES: usize = UCODE_LINE_BYTES as usize;
pub const GE_IMAGE_BYTES: usize = GE_IMAGE_LINES * GE_LINE_BYTES;
/// What the loader reads of the `.u` listing: 11 header words and the 512-entry token table (established).
pub const LISTING_HEADER_BYTES: usize = UCODE_LISTING_READ_BYTES as usize;

/// The board-version word that carries the product and the GE count, as an offset into the board window (inferred: the
/// kernel's window arithmetic puts the board registers 0x10000 into the aperture, not measured).
pub const BDVERS2_OFFSET: u32 = 0x72488;

/// The listing's first word, read the same in three builds (retools `hq_ucode_disasm.py`).
const LISTING_TAG: u32 = 0x0003_0003;
/// Token-table entries the loader reads for context sizing, as byte offsets into the listing: 44 + 4 * entry 213 and 214.
const CONTEXT_BASE_AT: usize = UCODE_LISTING_CONTEXT_BASE_OFFSET as usize;
const CONTEXT_SIZE_AT: usize = UCODE_LISTING_CONTEXT_SIZE_OFFSET as usize;
/// The destination words of the five geometry-engine table loads, as byte offsets into the listing: 44 + 4 * entries 194, 195, 245, 246
/// and 247 (gr4 `software/ucode/microcode-files.md`, established for the offsets and values; what a value addresses is inferred).
const TABLE_DEST_AT: [usize; 5] = [820, 824, 1024, 1028, 1032];
/// The end of the host-interface data space the context count is computed against (gfxinit's `glContextMax`).
const CONTEXT_SPACE_END: u32 = 0xc000;

/// The trim word the GE start writes, and the one for an engine revision above 2 (established; its meaning is unknown).

/// Why a request was refused or what stopped it. The value is what `LoadReply` carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Outcome {
    Loaded = 0,
    BadRequest = 1,
    /// The board reports no geometry engine: IRIX downloads nothing then, not even the host-interface program.
    NoGeometryEngine = 2,
    /// More than the two engines the load sequence names.
    TooManyEngines = 3,
    /// Product 0 is the Indigo2's GIO board, whose register group is not the XIO one this loader writes.
    GioBoard = 4,
    /// The engine revision picks the trim word, and the board's own probe needs a program this crate does not have.
    GeRevisionUnknown = 5,
    FileUnreadable = 6,
    HqImageSize = 7,
    HqImageBlank = 8,
    GeImageSize = 9,
    GeImageBlank = 10,
    ListingShort = 11,
    ListingTag = 12,
    ListingContext = 13,
    AlreadyLoaded = 14,
    BoardBusy = 15,
    /// The host-interface RAM read back differently from what was written; `detail` counts the words.
    HqVerify = 16,
    /// The synchronising FIFO never emptied.
    Timeout = 17,
    OutOfMemory = 18,
    WrongIrql = 19,
    /// The revision-probe program is not the file the loader was written against (wrong size or digest).
    ProbeProgram = 20,
}

/// The board's own words, as `read_info` takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardInfo {
    pub product: u32,
    pub ge_count: u32,
    pub re_count: u32,
}

/// One read of the board-version word. The RE count follows from the product (board-identity: 1 for product 1, the GE count for
/// 2 and 3; product 0's needs another word and is refused).
pub fn read_info<B: Io>(b: &mut B, lane: Lane, base: u64) -> Result<BoardInfo, Outcome> {
    let word = lane.read32(b, base + BDVERS2_OFFSET as u64);
    info_from(word)
}

pub fn info_from(bdvers2_word: u32) -> Result<BoardInfo, Outcome> {
    let product = bdvers2::product::get(bdvers2_word);
    let ge_count = bdvers2::ge_count::get(bdvers2_word);
    if product == bdvers2::product::INDIGO2_GIO {
        return Err(Outcome::GioBoard);
    }
    match ge_count {
        0 => return Err(Outcome::NoGeometryEngine),
        1 | 2 => {}
        _ => return Err(Outcome::TooManyEngines),
    }
    let re_count = if product == bdvers2::product::SOLID_IMPACT { 1 } else { ge_count };
    Ok(BoardInfo { product, ge_count, re_count })
}

/// The three files gfxinit opens for a board, relative to the microcode directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    pub ge11: &'static str,
    pub hq: &'static str,
    pub listing: &'static str,
}

const FIRST_GENERATION: Names = Names { ge11: "ge11.bin", hq: "hq3.bin", listing: "MGRAS/hq3.u" };
const REV_B: Names = Names { ge11: "ge11_revB.bin", hq: "hq3_revB.bin", listing: "MGRAS/hq3_revB.u" };
const REV_B_HQ4: Names = Names { ge11: "ge11_revB_HQ4.bin", hq: "hq3_revB_HQ4.bin", listing: "MGRAS/hq3_revB_HQ4.u" };

/// gfxinit's choice (established in the 6.5 and 6.5.30 loaders). The `_DB` builds are for IRIX's trace tool and are never chosen.
pub const fn select(info: &BoardInfo, ge_revision: u32) -> Names {
    if info.product == 2 || info.product == 3 {
        REV_B_HQ4
    } else if ge_revision >= 2 && !(info.ge_count == 2 && info.re_count == 1) {
        REV_B
    } else {
        FIRST_GENERATION
    }
}

/// The GE revision the request names, or `None` for the "unknown" word and for the 0xff the IRIX probe stores on a failure.
pub const fn known_revision(word: u32) -> Option<u32> {
    if word >= 0xff { None } else { Some(word) }
}

pub const fn ge_trim(ge_revision: u32) -> u32 {
    if ge_revision > 2 { UCODE_START_TRIM_REV_ABOVE_2 } else { UCODE_START_TRIM }
}

/// A host-interface image that passed the size check, as the words the RAM takes.
#[derive(Clone, Copy, Debug)]
pub struct HqImage<'a>(&'a [u8]);

impl<'a> HqImage<'a> {
    /// Exactly the size every shipped image has, and not all zero. A short file would leave old program words in the RAM.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Outcome> {
        if bytes.len() != HQ_IMAGE_BYTES {
            return Err(Outcome::HqImageSize);
        }
        if bytes.iter().all(|&b| b == 0) {
            return Err(Outcome::HqImageBlank);
        }
        Ok(HqImage(bytes))
    }

    pub fn words(&self) -> impl Iterator<Item = u32> + 'a {
        self.0.chunks_exact(4).map(|w| u32::from_be_bytes([w[0], w[1], w[2], w[3]]))
    }
}

/// A GE11 image that passed the size check, as its lines of three words.
#[derive(Clone, Copy, Debug)]
pub struct GeImage<'a>(&'a [u8]);

impl<'a> GeImage<'a> {
    pub(crate) fn bytes(&self) -> &'a [u8] {
        self.0
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, Outcome> {
        if bytes.len() != GE_IMAGE_BYTES {
            return Err(Outcome::GeImageSize);
        }
        if bytes.iter().all(|&b| b == 0) {
            return Err(Outcome::GeImageBlank);
        }
        Ok(GeImage(bytes))
    }

    /// Each 12-byte line as its three words in file order (the order they are stored in).
    pub fn lines(&self) -> impl Iterator<Item = [u32; 3]> + 'a {
        ge_lines(self.0)
    }
}

pub(crate) fn ge_lines(bytes: &[u8]) -> impl Iterator<Item = [u32; 3]> + '_ {
    bytes.chunks_exact(GE_LINE_BYTES).map(|l| {
        let w = |i: usize| u32::from_be_bytes([l[i], l[i + 1], l[i + 2], l[i + 3]]);
        [w(0), w(4), w(8)]
    })
}

/// The client library's constant table for the three 156-word table loads: big-endian words, SGI's, so the install step copies it from
/// the user's media (as `gltable.bin`) and only these bytes are accepted (gr4 `software/opengl/gl-commands.md`, established).
pub const BLOCKS_BYTES: usize = 3 * 156 * 4;
/// SHA-256 of the 1,872 bytes in the IRIX 6.5.0 `IP28GR432` OpenGL library (file offset 0x1bf9d0). Their content is SGI's and is not
/// bundled; the install step copies them from the user's media and the loader accepts only these bytes.
pub const BLOCKS_SHA256: [u8; 32] = [
    0x73, 0x62, 0x03, 0xfa, 0x5b, 0x26, 0x41, 0xc4, 0xdc, 0xb0, 0x0a, 0x46, 0x1f, 0xdd, 0xc6, 0x69,
    0xd5, 0xf1, 0x58, 0xd5, 0x16, 0x0b, 0x71, 0x28, 0x49, 0x69, 0xdd, 0x09, 0xa8, 0xdd, 0xb8, 0x01,
];

/// The revision probe's program: 64 lines, SGI's, so the user's copy is checked against this digest and never bundled (gr4
/// `software/kernel/microcode-download.md`, established; the bytes are identical across the 6.5.22 and 6.5.30 objects).
pub const PROBE_BYTES: usize = 0x300;
pub const PROBE_SHA256: [u8; 32] = [
    0xcd, 0xc4, 0x47, 0xa0, 0xc7, 0x59, 0x06, 0x50, 0x91, 0xa0, 0xd5, 0xf8, 0x5e, 0xa0, 0x27, 0xf4,
    0x72, 0xa1, 0xd5, 0x82, 0x6b, 0x28, 0x03, 0xf6, 0xc7, 0x8c, 0xea, 0x97, 0x09, 0xb1, 0xb0, 0xc1,
];

/// A probe program that passed the size and digest check.
#[derive(Clone, Copy, Debug)]
pub struct ProbeProgram<'a>(&'a [u8]);

impl<'a> ProbeProgram<'a> {
    pub(crate) fn bytes(&self) -> &'a [u8] {
        self.0
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, Outcome> {
        Self::parse_with(bytes, &PROBE_SHA256)
    }

    /// `parse` against another digest, so a host test can use a synthetic program.
    pub fn parse_with(bytes: &'a [u8], digest: &[u8; 32]) -> Result<Self, Outcome> {
        if bytes.len() != PROBE_BYTES || &file_core::sha256::sha256(bytes) != digest {
            return Err(Outcome::ProbeProgram);
        }
        Ok(ProbeProgram(bytes))
    }
}

/// What the `.u` listing's token table says about the host-interface program's context area: the base and size in words of one
/// context, and how many fit below `0xc000`. A driver that sizes its own contexts needs these; loading does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    pub context_base: u32,
    pub context_size: u32,
    pub contexts: u32,
    /// Where the 128-word table, the 256-word table and the three 156-word blocks go; zero if the listing leaves one unset.
    pub tables: [u32; 5],
}

impl Listing {
    /// `header` is the listing's first `LISTING_HEADER_BYTES` bytes.
    pub fn parse(header: &[u8]) -> Result<Listing, Outcome> {
        if header.len() < LISTING_HEADER_BYTES {
            return Err(Outcome::ListingShort);
        }
        let word = |at: usize| u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        if word(0) != LISTING_TAG {
            return Err(Outcome::ListingTag);
        }
        let (context_base, context_size) = (word(CONTEXT_BASE_AT), word(CONTEXT_SIZE_AT));
        if context_size == 0 || context_base >= CONTEXT_SPACE_END {
            return Err(Outcome::ListingContext);
        }
        let contexts = (CONTEXT_SPACE_END - context_base) / context_size;
        if contexts == 0 {
            return Err(Outcome::ListingContext);
        }
        Ok(Listing { context_base, context_size, contexts, tables: TABLE_DEST_AT.map(word) })
    }
}

/// Appends `name` to the UTF-16 directory `dir` as `dir\name`, turning the names' `/` into `\`. `None` when it does not fit.
pub fn join_path(dir: &[u16], name: &str, out: &mut [u16]) -> Option<usize> {
    let trimmed = match dir.last() {
        Some(&c) if c == b'\\' as u16 => &dir[..dir.len() - 1],
        _ => dir,
    };
    let need = trimmed.len() + 1 + name.len();
    if trimmed.is_empty() || need > out.len() {
        return None;
    }
    out[..trimmed.len()].copy_from_slice(trimmed);
    out[trimmed.len()] = b'\\' as u16;
    for (i, c) in name.bytes().enumerate() {
        out[trimmed.len() + 1 + i] = if c == b'/' { b'\\' as u16 } else { c as u16 };
    }
    Some(need)
}
