//! The pipe's firmware load, from the four files of the user's IRIX install (`usr/gfx/ucode/KONA/`), in the order IRIX's
//! `gfxinit` uses (kona `platforms/ir/non-irix-driver.md` section 1, `devices/hip/README.md` "Firmware load into the pipe's
//! memories"). Nothing here carries firmware: `plan` checks every file and reads each section through once before
//! `load` writes a register, so a missing or damaged file leaves the pipe in its textport.
use crate::attach::Pipe;
use crate::xg::hip;
use kona_defs::hip::{
    armspace_icu_ctrl, host_arm_address, host_arm_ctrl, host_arm_data, host_arm_data_incr, host_arm_unstall, host_reset, host_tfifo_hi,
};
use kona_defs::ucode as u;
use mmio::Io;

/// The four files, in the loader's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Arm1,
    Geif,
    Ged1b,
    Ge11,
}

impl File {
    pub const ALL: [File; 4] = [File::Arm1, File::Geif, File::Ged1b, File::Ge11];

    /// The name IRIX ships it under.
    pub const fn name(self) -> &'static str {
        match self {
            File::Arm1 => "arm1.u",
            File::Geif => "geif.u",
            File::Ged1b => "ged1b.u",
            File::Ge11 => "ge11.u",
        }
    }
}

/// The user's files. A host provides one implementation (the miniport's is over the kernel's file calls); `read_at` fills
/// `buf` or fails whole.
pub trait Files {
    fn len(&mut self, f: File) -> u32;
    fn read_at(&mut self, f: File, off: u32, buf: &mut [u8]) -> Result<(), ReadFault>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadFault;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is shorter than its header or its declared parts.
    Short(File),
    /// A header word is not the one the loader expects.
    Header(File),
    /// A chunk of an engine file runs off its code area, is not whole words, or has no terminator.
    Chunk(File),
    /// The sections do not fit the directory's ten records or the ARM's 256 MiB address range.
    Layout,
    Read(File),
}

/// Why a load did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Refused while checking the files: no register was written, the pipe keeps its textport.
    Refused(Error),
    /// A file failed to read mid-load: the ARM is left stalled with host access on, as IRIX's loader leaves it on a failure.
    Aborted(Error),
}

/// What IRIX's `KONA_OCCMASK` and `KONA_LEATHER` set; the defaults are its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The geometry-engine occupancy mask the firmware ANDs with the engines it finds.
    pub occmask: u32,
    /// The flags word; bit 5 sets the byte at ARM 0xcf9 (`init_ged`).
    pub flags: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { occmask: 15, flags: 0x82 }
    }
}

pub const DIR_WORDS: usize = (u::DIRECTORY_BYTES / 4) as usize;
const DIR_HEADER_WORDS: usize = 16;
pub const DIR_RECORDS: usize = u::DIRECTORY_RECORDS_MAX as usize;
/// Section directory records are tagged by the engine file magic's high half.
const TAG_GED1B: u32 = u::TAG_DISTRIBUTOR;
const TAG_GEIF: u32 = u::TAG_SLOT_TABLE;
const TAG_GE11: u32 = u::TAG_ENGINE;
const MAGIC_LOW: u32 = 0x0003;

const AIF_HEADER: u32 = u::AIF_HEADER_BYTES;
/// The ARM's reset code: the first 0x2c bytes of `arm1.u`, loaded at ARM 0.
const RESET_CODE: u32 = u::CONTAINER_HEADER_BYTES;
/// The AIF image base the read-only part is linked at; its load address (the alias without bit 27) is the table's, not derived.
const AIF_IMAGE_BASE: u32 = 0x0c00_0000;
const ARM_RO_BASE: u32 = u::LOAD_RO_ARM_ADDR;
const ARM_LIMIT: u32 = 0x1000_0000;
const GEIF_BYTES: u32 = 2048;
const ARM_SPACE: u32 = 0x20_0000;
const TFIFO_HI: u32 = u::LOAD_TFIFO_HI;
const MAX_SECTIONS: usize = 4 + DIR_RECORDS;
const BUF: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// Bytes of the file from `src`.
    File,
    /// Zeros (the zero-initialised area has no bytes in the file).
    Zero,
}

/// One run of words stored through the auto-increment port after an address store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub file: File,
    pub fill: Fill,
    pub src: u32,
    pub len: u32,
    pub arm: u32,
}

const EMPTY: Section = Section { file: File::Arm1, fill: Fill::File, src: 0, len: 0, arm: 0 };

/// What `load` will write, in order: the sections, then the directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    sections: [Section; MAX_SECTIONS],
    n: usize,
    pub directory: [u32; DIR_WORDS],
    pub directory_arm: u32,
}

impl Plan {
    pub fn sections(&self) -> &[Section] {
        &self.sections[..self.n]
    }
}

fn be32<F: Files>(files: &mut F, f: File, off: u32) -> Result<u32, Error> {
    let mut w = [0u8; 4];
    if off.checked_add(4).map_or(true, |e| e > files.len(f)) {
        return Err(Error::Short(f));
    }
    files.read_at(f, off, &mut w).map_err(|_| Error::Read(f))?;
    Ok(u32::from_be_bytes(w))
}

/// Calls `sink` with the run's bytes, a whole number of words at a time.
fn stream<F: Files>(files: &mut F, f: File, src: u32, len: u32, mut sink: impl FnMut(&[u8])) -> Result<(), Error> {
    let mut buf = [0u8; BUF];
    let mut done = 0;
    while done < len {
        let n = (len - done).min(BUF as u32) as usize;
        files.read_at(f, src + done, &mut buf[..n]).map_err(|_| Error::Read(f))?;
        sink(&buf[..n]);
        done += n as u32;
    }
    Ok(())
}

struct Builder {
    sections: [Section; MAX_SECTIONS],
    n: usize,
    records: [[u32; 4]; DIR_RECORDS],
    r: usize,
    /// Next free ARM address for engine data, after the directory.
    cursor: u32,
}

impl Builder {
    fn section(&mut self, s: Section) {
        self.sections[self.n] = s;
        self.n += 1;
    }

    /// A section that has a directory record, at the cursor.
    fn record(&mut self, file: File, src: u32, len: u32, tag: u32, value: u32) -> Result<(), Error> {
        let end = self.cursor.checked_add(len).filter(|&e| e <= ARM_LIMIT).ok_or(Error::Layout)?;
        if self.r == DIR_RECORDS {
            return Err(Error::Layout);
        }
        self.records[self.r] = [tag, self.cursor, value, len];
        self.r += 1;
        self.section(Section { file, fill: Fill::File, src, len, arm: self.cursor });
        self.cursor = end;
        Ok(())
    }
}

/// An engine file: a header whose first word is `magic`, whose word at +12 is where the chunks start and whose word at +16 is
/// the length of that code area; chunks are {ARM-side address word, byte length, bytes} ending at a zero length.
fn chunks<F: Files>(files: &mut F, f: File, magic: u32, b: &mut Builder, tag: u32, divide: u32) -> Result<(), Error> {
    let total = files.len(f);
    if be32(files, f, 0)? != magic {
        return Err(Error::Header(f));
    }
    let (start, size) = (be32(files, f, 12)?, be32(files, f, 16)?);
    let end = start.checked_add(size).filter(|&e| e <= total).ok_or(Error::Short(f))?;
    let (mut pos, mut count) = (start, 0);
    loop {
        if pos.checked_add(8).map_or(true, |p| p > end) {
            return Err(Error::Chunk(f));
        }
        let (a, len) = (be32(files, f, pos)?, be32(files, f, pos + 4)?);
        pos += 8;
        if len == 0 {
            break;
        }
        if len % 4 != 0 || pos.checked_add(len).map_or(true, |p| p > end) || a % divide != 0 {
            return Err(Error::Chunk(f));
        }
        b.record(f, pos, len, tag, a / divide)?;
        pos += len;
        count += 1;
    }
    if count == 0 {
        return Err(Error::Chunk(f));
    }
    Ok(())
}

/// Checks all four files, lays the sections out and reads each one through once. Writes nothing.
pub fn plan<F: Files>(files: &mut F, opts: Options) -> Result<Plan, Error> {
    let mut b = Builder { sections: [EMPTY; MAX_SECTIONS], n: 0, records: [[0; 4]; DIR_RECORDS], r: 0, cursor: 0 };

    // arm1.u: an AIF image whose 128-byte header is not loaded (kona `software/ucode/arm1.md` Container)
    let f = File::Arm1;
    if files.len(f) < AIF_HEADER {
        return Err(Error::Short(f));
    }
    let (ro, rw, zi) = (be32(files, f, 20)?, be32(files, f, 24)?, be32(files, f, 32)?);
    let (base, data) = (be32(files, f, 40)?, be32(files, f, 52)?);
    let whole = ro % 4 == 0 && rw % 4 == 0 && zi % 4 == 0 && data % 4 == 0;
    if base != AIF_IMAGE_BASE || !whole || data < ARM_RO_BASE || ro > data - ARM_RO_BASE {
        return Err(Error::Header(f));
    }
    let image = (AIF_HEADER as u64) + ro as u64 + rw as u64;
    if image > files.len(f) as u64 {
        return Err(Error::Short(f));
    }
    let zi_base = data.checked_add(rw).ok_or(Error::Layout)?;
    let directory_arm = zi_base.checked_add(zi).filter(|&e| e <= ARM_LIMIT).ok_or(Error::Layout)?;
    let file = |src, len, arm| Section { file: f, fill: Fill::File, src, len, arm };
    b.section(file(AIF_HEADER, ro, ARM_RO_BASE));
    b.section(file(AIF_HEADER + ro, rw, data));
    b.section(Section { file: f, fill: Fill::Zero, src: 0, len: zi, arm: zi_base });
    b.section(file(0, RESET_CODE, 0));

    // the files' sections follow the 56-word directory, each at the end of the one before
    b.cursor = directory_arm + 4 * DIR_WORDS as u32;
    if files.len(File::Geif) != GEIF_BYTES {
        return Err(if files.len(File::Geif) < GEIF_BYTES { Error::Short(File::Geif) } else { Error::Header(File::Geif) });
    }
    b.record(File::Geif, 0, GEIF_BYTES, TAG_GEIF, 0)?;
    // the record value is the chunk's own first word for the distributor and a third of it for the engines (ARM adds 0x200000)
    chunks(files, File::Ged1b, TAG_GED1B << 16 | MAGIC_LOW, &mut b, TAG_GED1B, 1)?;
    chunks(files, File::Ge11, TAG_GE11 << 16 | MAGIC_LOW, &mut b, TAG_GE11, 3)?;

    let mut directory = [0u32; DIR_WORDS];
    directory[1] = opts.occmask;
    directory[2] = b.r as u32;
    directory[3] = opts.flags;
    for (i, r) in b.records[..b.r].iter().enumerate() {
        directory[DIR_HEADER_WORDS + 4 * i..][..4].copy_from_slice(r);
    }
    let plan = Plan { sections: b.sections, n: b.n, directory, directory_arm };
    for s in plan.sections() {
        if s.fill == Fill::File {
            stream(files, s.file, s.src, s.len, |_| {})?;
        }
    }
    Ok(plan)
}

fn put<B: Io>(b: &mut B, p: &Pipe, off: u64, v: u32) {
    p.lanes.wr(b, p.base + hip(off), v);
}

/// Words go as the files hold them, a big-endian image read as numbers; the lane rule then does what it does for any register
/// (what the XG's `SYS_END` bit does to this path is unknown).
fn words<B: Io>(b: &mut B, p: &Pipe, bytes: &[u8]) {
    for w in bytes.chunks_exact(4) {
        put(b, p, host_arm_data_incr::OFFSET, u32::from_be_bytes([w[0], w[1], w[2], w[3]]));
    }
}

fn words_of<B: Io>(b: &mut B, p: &Pipe, v: &[u32]) {
    for &w in v {
        put(b, p, host_arm_data_incr::OFFSET, w);
    }
}

fn section<B: Io, F: Files>(b: &mut B, p: &Pipe, files: &mut F, s: &Section) -> Result<(), Error> {
    put(b, p, host_arm_address::OFFSET, s.arm);
    match s.fill {
        Fill::File => stream(files, s.file, s.src, s.len, |bytes| words(b, p, bytes))?,
        Fill::Zero => (0..s.len / 4).for_each(|_| put(b, p, host_arm_data_incr::OFFSET, 0)),
    }
    b.sync();
    Ok(())
}

/// Loads the firmware: checks the files, then pulses `HH_RESET`, opens the ARM to the host, stores the sections and the
/// directory, closes the ARM's access and unstalls it. Interrupts stay off in this driver, so the registers the pulse clears
/// need no rewrite. What holds the ARM between the pulse and the unstall is unknown, so the order is IRIX's.
pub fn load<B: Io, F: Files>(b: &mut B, pipe: &Pipe, files: &mut F, opts: Options) -> Result<(), LoadError> {
    let plan = plan(files, opts).map_err(LoadError::Refused)?;
    let icu_ctrl = ARM_SPACE + armspace_icu_ctrl::OFFSET as u32;

    put(b, pipe, host_reset::OFFSET, 1);
    b.sync();
    put(b, pipe, host_reset::OFFSET, 0);
    b.sync();
    put(b, pipe, host_arm_ctrl::OFFSET, host_arm_ctrl::host_access::set(0, 1));
    put(b, pipe, host_arm_address::OFFSET, icu_ctrl);
    put(b, pipe, host_arm_data::OFFSET, 1);
    b.sync();
    for s in plan.sections() {
        section(b, pipe, files, s).map_err(LoadError::Aborted)?;
    }
    put(b, pipe, host_arm_address::OFFSET, plan.directory_arm);
    words_of(b, pipe, &plan.directory);
    b.sync();
    put(b, pipe, host_tfifo_hi::OFFSET, TFIFO_HI);
    put(b, pipe, host_arm_address::OFFSET, icu_ctrl);
    put(b, pipe, host_arm_data::OFFSET, 0);
    put(b, pipe, host_arm_ctrl::OFFSET, 0);
    b.sync();
    put(b, pipe, host_arm_unstall::OFFSET, 1);
    b.sync();
    Ok(())
}

/// `dir`, a backslash unless it ends in one, and the file's name, as UTF-16 into `out`; `None` if it does not fit.
pub fn path(dir: &[u16], f: File, out: &mut [u16]) -> Option<usize> {
    let sep = !matches!(dir.last(), None | Some(&0x5c));
    let name = f.name();
    let n = dir.len() + sep as usize + name.len();
    if n > out.len() {
        return None;
    }
    out[..dir.len()].copy_from_slice(dir);
    let mut i = dir.len();
    if sep {
        out[i] = 0x5c;
        i += 1;
    }
    for c in name.bytes() {
        out[i] = c as u16;
        i += 1;
    }
    Some(n)
}
