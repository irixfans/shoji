//! Which of the user's IRIX microcode files an IMPACT board takes and the checks a file passes before anything is written to the
//! board (gr4 `software/kernel/microcode-download.md`). Holds none of SGI's bytes.
use mgras_defs::mgras::bdvers2;
use mmio::{Io, Lane};

/// Every shipped host-interface image: 5,120 big-endian words, 24 bits of each used (established).
pub const HQ_IMAGE_BYTES: usize = 20_480;
/// Every shipped GE11 image: 0xE800 twelve-byte lines (established).
pub const GE_IMAGE_LINES: usize = 0xE800;
pub const GE_LINE_BYTES: usize = 12;
pub const GE_IMAGE_BYTES: usize = GE_IMAGE_LINES * GE_LINE_BYTES;
/// What the loader reads of the `.u` listing: 11 header words and the 512-entry token table (established).
pub const LISTING_HEADER_BYTES: usize = 11 * 4 + 512 * 4;

/// The board-version word that carries the product and the GE count, as an offset into the board window (inferred: the
/// kernel's window arithmetic puts the board registers 0x10000 into the aperture, not measured).
pub const BDVERS2_OFFSET: u32 = 0x72488;

/// The listing's first word, read the same in three builds (retools `hq_ucode_disasm.py`).
const LISTING_TAG: u32 = 0x0003_0003;
/// Token-table entries the loader reads for context sizing, as byte offsets into the listing: 44 + 4 * entry 213 and 214.
const CONTEXT_BASE_AT: usize = 896;
const CONTEXT_SIZE_AT: usize = 900;
/// The end of the host-interface data space the context count is computed against (gfxinit's `glContextMax`).
const CONTEXT_SPACE_END: u32 = 0xc000;

/// The trim word the GE start writes, and the one for an engine revision above 2 (established; its meaning is unknown).
const GE_TRIM: u32 = 0x9b61;
const GE_TRIM_REV_ABOVE_2: u32 = 0x493;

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
    if ge_revision > 2 { GE_TRIM_REV_ABOVE_2 } else { GE_TRIM }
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
        self.0.chunks_exact(GE_LINE_BYTES).map(|l| {
            let w = |i: usize| u32::from_be_bytes([l[i], l[i + 1], l[i + 2], l[i + 3]]);
            [w(0), w(4), w(8)]
        })
    }
}

/// What the `.u` listing's token table says about the host-interface program's context area: the base and size in words of one
/// context, and how many fit below `0xc000`. A driver that sizes its own contexts needs these; loading does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    pub context_base: u32,
    pub context_size: u32,
    pub contexts: u32,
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
        Ok(Listing { context_base, context_size, contexts })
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
