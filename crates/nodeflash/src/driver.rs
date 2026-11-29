//! The AMD-style command set the shipped IP27 and IP35 PROMs drive their node flash with.
//! Reset is `0xf0`; autoselect, program and sector erase start with the two unlock cycles; a
//! program or erase is finished when a read returns the data written (erased reads all ones),
//! and a set DQ5 with a different read is a failure.

/// How wide one cycle on the part is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    /// One byte per cycle, addressed by byte (the IP27 node flash).
    Byte,
    /// One big-endian 16-bit word per cycle, addressed by word (the IP35 positions).
    Word16,
}

impl Unit {
    pub const fn bytes(self) -> u32 {
        match self {
            Unit::Byte => 1,
            Unit::Word16 => 2,
        }
    }
}

/// One flash part: its cycle width, the two unlock addresses (in units) and its sectors.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub unit: Unit,
    pub unlock0: u32,
    pub unlock1: u32,
    pub sector_bytes: u32,
    pub sectors: u32,
}

/// IP27 node flash: 1 MiB in sixteen 64 KiB sectors. The unlock addresses `0x5555` and `0x2aaa` and
/// the autoselect, program and erase sequences are read from PROM 6.156 (`0x1fc0a4ec`, `0x1fc0a888`,
/// `0x1fc09ec8`). The fitted part's number is unknown.
pub const IP27_NODE: Part = Part { unit: Unit::Byte, unlock0: 0x5555, unlock1: 0x2aaa, sector_bytes: 0x1_0000, sectors: 16 };
/// IP35 boot flash position: 16-bit parts with unlock `0x555` and `0x2aa`, read from PROM 6.210
/// (`0x1fc12fc8`, `0x1fc128a8`). 128 sectors of 64 KiB per 8 MiB position is QEMU's model; the
/// patent says two 8 MB parts.
pub const IP35_POSITION: Part = Part { unit: Unit::Word16, unlock0: 0x555, unlock1: 0x2aa, sector_bytes: 0x1_0000, sectors: 128 };

/// The cycle-level access to one part. Addresses are in units; values carry one unit.
pub trait Bus {
    fn write(&mut self, unit_addr: u32, value: u16);
    fn read(&mut self, unit_addr: u32) -> u16;
    fn delay_us(&mut self, us: u32);
}

/// The IP35 boot window as a CPU drives it: a word is the low half of a doubleword store at eight times its unit address,
/// a read is the 16-bit unit at twice it. Values are the CPU's register values.
pub trait Window {
    fn store64(&mut self, offset: u32, value: u64);
    fn load16(&mut self, offset: u32) -> u16;
    fn delay_us(&mut self, us: u32);
}

/// A little-endian CPU on the big-endian device: store and read are both byte-reversed (QEMU's reading; the hardware's is
/// unknown).
pub struct Little<W>(pub W);

impl<W: Window> Bus for Little<W> {
    fn write(&mut self, unit_addr: u32, value: u16) {
        self.0.store64(8 * unit_addr, u64::from(value).swap_bytes());
    }
    fn read(&mut self, unit_addr: u32) -> u16 {
        self.0.load16(2 * unit_addr).swap_bytes()
    }
    fn delay_us(&mut self, us: u32) {
        self.0.delay_us(us);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// Autoselect returned an identifier the driver does not know.
    UnknownPart(u16, u16),
    /// The part did not finish, or set its time-out flag.
    Timeout(u32),
    /// A unit would need a 0 turned into a 1, which only an erase does (the PROM's own message).
    ZeroIntoOne(u32),
    VerifyFailed(u32),
    /// Offset or length not on a unit boundary, or outside the part.
    Range,
}

pub type Result<T> = core::result::Result<T, Error>;

const PROGRAM_TIMEOUT_US: u32 = 5_000;
const ERASE_TIMEOUT_US: u32 = 30_000_000;
const DQ5: u16 = 0x20;

impl Part {
    pub const fn size(&self) -> u32 {
        self.sector_bytes * self.sectors
    }

    fn unit_mask(&self) -> u16 {
        match self.unit {
            Unit::Byte => 0xff,
            Unit::Word16 => 0xffff,
        }
    }

    fn unit_of(&self, offset: u32) -> u32 {
        offset / self.unit.bytes()
    }

    fn unlock<B: Bus>(&self, b: &mut B, command: u16) {
        b.write(self.unlock0, 0xaa);
        b.write(self.unlock1, 0x55);
        b.write(self.unlock0, command);
    }

    fn check(&self, offset: u32, len: usize) -> Result<()> {
        let n = self.unit.bytes();
        if offset % n != 0 || len as u32 % n != 0 || offset as u64 + len as u64 > self.size() as u64 {
            return Err(Error::Range);
        }
        Ok(())
    }
}

/// The CFI query the IP35 PROM identifies its flash with: `0x98` at unit `0x55`, then the letters Q, R, Y at units
/// `0x10` to `0x12`, the primary command set (2, AMD) at `0x13` and zero after it. The part is left in read mode.
pub fn cfi_is_amd<B: Bus>(b: &mut B) -> bool {
    reset(b);
    b.write(0x55, 0x98);
    let ok = (b.read(0x10), b.read(0x11), b.read(0x12), b.read(0x13), b.read(0x14)) == (0x51, 0x52, 0x59, 2, 0);
    reset(b);
    ok
}

/// Puts the part back in read mode.
pub fn reset<B: Bus>(b: &mut B) {
    b.write(0, 0xf0);
}

/// The manufacturer and device identifiers, with the part left in read mode.
pub fn autoselect<B: Bus>(b: &mut B, part: &Part) -> (u16, u16) {
    reset(b);
    part.unlock(b, 0x90);
    let id = (b.read(0), b.read(1));
    reset(b);
    id
}

fn poll<B: Bus>(b: &mut B, part: &Part, addr: u32, expect: u16, timeout_us: u32) -> Result<()> {
    let mask = part.unit_mask();
    let mut waited = 0;
    loop {
        let v = b.read(addr) & mask;
        if v == expect {
            return Ok(());
        }
        if v & DQ5 != 0 && b.read(addr) & mask == expect {
            return Ok(());
        }
        if v & DQ5 != 0 || waited >= timeout_us {
            reset(b);
            return Err(Error::Timeout(addr));
        }
        b.delay_us(1);
        waited += 1;
    }
}

/// Erases one sector: unlock, `0x80`, unlock, `0x30` at the sector, then wait for it to read erased.
pub fn erase_sector<B: Bus>(b: &mut B, part: &Part, sector: u32) -> Result<()> {
    if sector >= part.sectors {
        return Err(Error::Range);
    }
    part.unlock(b, 0x80);
    b.write(part.unlock0, 0xaa);
    b.write(part.unlock1, 0x55);
    let addr = part.unit_of(sector * part.sector_bytes);
    b.write(addr, 0x30);
    poll(b, part, addr, part.unit_mask(), ERASE_TIMEOUT_US)
}

/// Reads `out.len()` bytes from `offset`.
pub fn read<B: Bus>(b: &mut B, part: &Part, offset: u32, out: &mut [u8]) -> Result<()> {
    part.check(offset, out.len())?;
    let n = part.unit.bytes() as usize;
    for (i, chunk) in out.chunks_mut(n).enumerate() {
        let v = b.read(part.unit_of(offset) + i as u32);
        match part.unit {
            Unit::Byte => chunk[0] = v as u8,
            Unit::Word16 => chunk.copy_from_slice(&v.to_be_bytes()),
        }
    }
    Ok(())
}

fn unit_value(part: &Part, bytes: &[u8]) -> u16 {
    match part.unit {
        Unit::Byte => bytes[0] as u16,
        Unit::Word16 => u16::from_be_bytes([bytes[0], bytes[1]]),
    }
}

/// Programs `data` at `offset`. A unit already holding its value is skipped, as the PROM does; a
/// unit that would need a 0 turned into a 1 is refused before any cycle is issued for it.
pub fn program<B: Bus>(b: &mut B, part: &Part, offset: u32, data: &[u8]) -> Result<()> {
    part.check(offset, data.len())?;
    let n = part.unit.bytes() as usize;
    for (i, chunk) in data.chunks(n).enumerate() {
        let addr = part.unit_of(offset) + i as u32;
        let want = unit_value(part, chunk);
        let cur = b.read(addr) & part.unit_mask();
        if cur == want {
            continue;
        }
        if want & !cur != 0 {
            return Err(Error::ZeroIntoOne(offset + (i * n) as u32));
        }
        part.unlock(b, 0xa0);
        b.write(addr, want);
        poll(b, part, addr, want, PROGRAM_TIMEOUT_US)?;
    }
    Ok(())
}

/// Compares the part with `data` from `offset`.
pub fn verify<B: Bus>(b: &mut B, part: &Part, offset: u32, data: &[u8]) -> Result<()> {
    part.check(offset, data.len())?;
    let n = part.unit.bytes() as usize;
    for (i, chunk) in data.chunks(n).enumerate() {
        let addr = part.unit_of(offset) + i as u32;
        if b.read(addr) & part.unit_mask() != unit_value(part, chunk) {
            return Err(Error::VerifyFailed(offset + (i * n) as u32));
        }
    }
    Ok(())
}

/// What a rewrite did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rewrite {
    pub erased: bool,
}

/// Replaces one sector's contents with `new`. When no unit needs a 0 turned into a 1 the sector is
/// only programmed; otherwise it is erased first, and that is the one step that leaves the part
/// unbootable if it is interrupted. The caller has read the sector into `old` already.
pub fn rewrite_sector<B: Bus>(b: &mut B, part: &Part, sector: u32, old: &[u8], new: &[u8]) -> Result<Rewrite> {
    if old.len() != new.len() || new.len() as u32 != part.sector_bytes || sector >= part.sectors {
        return Err(Error::Range);
    }
    let base = sector * part.sector_bytes;
    let erase = old.iter().zip(new).any(|(o, n)| n & !o != 0);
    if erase {
        erase_sector(b, part, sector)?;
    }
    program(b, part, base, new)?;
    verify(b, part, base, new)?;
    Ok(Rewrite { erased: erase })
}
