//! QEMU's `VGA` card (PCI 1234:1111), driven through the Bochs VBE interface ("DISPI"): the mode table, the register
//! sequences and the palette load behind `bochsvga.sys`. The card is an emulated device, not an SGI product, and the
//! register facts are QEMU's own (docs/specs/standard-vga.rst and include/hw/display/bochs-vbe.h of `sgi-origami`
//! e0d843e71cdb): established for this model, with nothing to say about any real card.
//!
//! The frame buffer is BAR0 (16 MiB by default); BAR2 is 4 KiB of registers: the VGA ports 0x3c0 to 0x3df at 0x400, the
//! 16-bit DISPI registers at 0x500 (register n at 0x500 + 2n) and the QEMU extension at 0x600.
#![no_std]

#[cfg(test)]
extern crate std;
#[cfg(test)]
mod tests;

pub const VENDOR: u16 = 0x1234;
pub const DEVICE: u16 = 0x1111;
/// What BAR2 spans.
pub const REGS_LEN: u32 = 0x1000;

/// BAR2 offsets.
pub mod bar2 {
    /// VGA port 0x3c0, the attribute controller's index and data port.
    pub const VGA_AR: u32 = 0x400;
    /// VGA port 0x3c6, 0x3c8 and 0x3c9: the DAC mask, the DAC's write index and its data.
    pub const DAC_MASK: u32 = 0x406;
    pub const DAC_WRITE_INDEX: u32 = 0x408;
    pub const DAC_DATA: u32 = 0x409;
    /// VGA port 0x3da, input status 1; reading it resets the attribute controller's flip-flop.
    pub const VGA_STATUS: u32 = 0x41a;
    /// DISPI register `n` is the 16-bit value at `DISPI + 2 * n`.
    pub const DISPI: u32 = 0x500;
    /// QEMU extension: a size word (8), then the byte order of 16-bit and wider pixels.
    pub const QEXT_SIZE: u32 = 0x600;
    pub const QEXT_BYTE_ORDER: u32 = 0x604;
}

pub const QEXT_SIZE: u32 = 8;
pub const QEXT_LITTLE_ENDIAN: u32 = 0x1e1e_1e1e;
/// QEMU draws nothing until the attribute index has bit 5 (video enable) set; a PC's BIOS does it.
pub const AR_VIDEO_ON: u8 = 0x20;

/// DISPI register numbers.
pub mod dispi {
    pub const ID: u32 = 0;
    pub const XRES: u32 = 1;
    pub const YRES: u32 = 2;
    pub const BPP: u32 = 3;
    pub const ENABLE: u32 = 4;
    pub const VIRT_WIDTH: u32 = 6;
    /// Read only: the memory in 64 KiB units.
    pub const VIDEO_MEMORY_64K: u32 = 0xa;

    pub const ID0: u16 = 0xb0c0;
    pub const ID5: u16 = 0xb0c5;

    pub const ENABLED: u16 = 0x01;
    /// While set, XRES, YRES and BPP read as the card's maxima.
    pub const GETCAPS: u16 = 0x02;
    pub const DAC_8BIT: u16 = 0x20;
    pub const LFB: u16 = 0x40;
    /// Enable without clearing the frame buffer.
    pub const NOCLEARMEM: u16 = 0x80;
}

/// BAR2 as the miniport reaches it: byte, 16-bit and 32-bit accesses at an offset.
pub trait Bus {
    fn read8(&mut self, off: u32) -> u8;
    fn write8(&mut self, off: u32, v: u8);
    fn read16(&mut self, off: u32) -> u16;
    fn write16(&mut self, off: u32, v: u16);
    fn read32(&mut self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
}

fn rd<B: Bus>(b: &mut B, reg: u32) -> u16 {
    b.read16(bar2::DISPI + 2 * reg)
}

fn wr<B: Bus>(b: &mut B, reg: u32, v: u16) {
    b.write16(bar2::DISPI + 2 * reg, v)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The ID register is not a DISPI version.
    NotDispi,
    /// The card clamped the mode to something else.
    Rejected,
}

/// What the card says it can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub id: u16,
    /// Video memory in bytes.
    pub memory: u32,
    pub max_width: u16,
    pub max_height: u16,
    pub max_bpp: u16,
}

/// Selects the newest interface version and reads the card's memory size and maxima.
pub fn probe<B: Bus>(b: &mut B) -> Result<Caps, Error> {
    if rd(b, dispi::ID) & 0xfff0 != dispi::ID0 {
        return Err(Error::NotDispi);
    }
    wr(b, dispi::ID, dispi::ID5);
    let id = rd(b, dispi::ID);
    let memory = u32::from(rd(b, dispi::VIDEO_MEMORY_64K)) << 16;
    wr(b, dispi::ENABLE, dispi::GETCAPS);
    let caps = Caps { id, memory, max_width: rd(b, dispi::XRES), max_height: rd(b, dispi::YRES), max_bpp: rd(b, dispi::BPP) };
    wr(b, dispi::ENABLE, 0);
    Ok(caps)
}

/// Pixel formats of the linear frame buffer, in the byte order the miniport selects (little-endian).
/// 4 bits is planar and 15 bits is a second 16-bit layout NT's Display applet cannot tell from 565: neither is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Depth {
    Bits8,
    Bits16,
    Bits24,
    Bits32,
}

/// The colour fields of a pixel as a VideoPort mode reports them: masks, then the bit counts. A palette mode has no masks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    pub red: u32,
    pub green: u32,
    pub blue: u32,
    pub bits: [u32; 3],
}

impl Depth {
    pub const ALL: [Depth; 4] = [Depth::Bits8, Depth::Bits16, Depth::Bits24, Depth::Bits32];

    pub const fn bits(self) -> u32 {
        match self {
            Depth::Bits8 => 8,
            Depth::Bits16 => 16,
            Depth::Bits24 => 24,
            Depth::Bits32 => 32,
        }
    }

    pub const fn bytes(self) -> u32 {
        self.bits() / 8
    }

    /// 16 bits is 5-6-5 and the 24- and 32-bit ones are 0x00RRGGBB, as QEMU draws them from little-endian memory.
    pub const fn fields(self) -> Fields {
        match self {
            Depth::Bits8 => Fields { red: 0, green: 0, blue: 0, bits: [8, 8, 8] },
            Depth::Bits16 => Fields { red: 0xf800, green: 0x07e0, blue: 0x001f, bits: [5, 6, 5] },
            Depth::Bits24 | Depth::Bits32 => Fields { red: 0xff_0000, green: 0xff00, blue: 0xff, bits: [8, 8, 8] },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u16,
    pub height: u16,
    pub depth: Depth,
}

impl Mode {
    pub const fn stride(self) -> u32 {
        self.width as u32 * self.depth.bytes()
    }

    /// Frame buffer bytes the mode uses.
    pub const fn bytes(self) -> u32 {
        self.stride() * self.height as u32
    }
}

/// The resolutions offered, each a multiple of 8 wide (the card rounds a width down to one). The card takes any size that fits
/// its memory; these are the ones a display applet can sensibly list.
pub const RESOLUTIONS: [(u16, u16); 18] = [
    (640, 480), (800, 600), (1024, 768), (1152, 864), (1280, 720), (1280, 800), (1280, 960), (1280, 1024), (1360, 768),
    (1400, 1050), (1440, 900), (1600, 900), (1600, 1200), (1680, 1050), (1920, 1080), (1920, 1200), (2560, 1440), (2560, 1600),
];

/// The first mode, and so the one a caller that takes mode 0 gets: what the Setup answer files ask for.
pub const DEFAULT_MODE: Mode = Mode { width: 800, height: 600, depth: Depth::Bits16 };

/// The smallest mode, and so the least frame buffer a card can have and still be driven.
pub const FB_MIN: u32 = Mode { width: 640, height: 480, depth: Depth::Bits8 }.bytes();

/// The modes this card offers: every resolution and depth above that fits the memory and the frame buffer window and is within
/// the card's maxima, the default first and the rest by resolution, then depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    limit: u32,
    max_width: u16,
    max_height: u16,
    max_bpp: u16,
}

impl Table {
    /// `window` is the length of the frame buffer BAR the miniport can map.
    pub fn new(caps: &Caps, window: u32) -> Table {
        Table { limit: caps.memory.min(window), max_width: caps.max_width, max_height: caps.max_height, max_bpp: caps.max_bpp }
    }

    fn offers(&self, m: Mode) -> bool {
        m.bytes() <= self.limit && m.width <= self.max_width && m.height <= self.max_height && m.depth.bits() <= u32::from(self.max_bpp)
    }

    fn all() -> impl Iterator<Item = Mode> {
        RESOLUTIONS.iter().flat_map(|&(width, height)| Depth::ALL.iter().map(move |&depth| Mode { width, height, depth }))
    }

    pub fn iter(&self) -> impl Iterator<Item = Mode> {
        let t = *self;
        Some(DEFAULT_MODE).into_iter().chain(Table::all().filter(|&m| m != DEFAULT_MODE)).filter(move |&m| t.offers(m))
    }

    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, index: usize) -> Option<Mode> {
        self.iter().nth(index)
    }
}

/// Programs `mode` and turns the display on. The card is disabled first because an enabled card clamps each register as it
/// is written; `keep_contents` leaves the frame buffer as it is instead of clearing it. A mode the card changed in
/// the clamping (its memory or maxima are less than the table said) is refused and left disabled.
pub fn set_mode<B: Bus>(b: &mut B, mode: Mode, keep_contents: bool) -> Result<(), Error> {
    wr(b, dispi::ENABLE, 0);
    if b.read32(bar2::QEXT_SIZE) == QEXT_SIZE {
        b.write32(bar2::QEXT_BYTE_ORDER, QEXT_LITTLE_ENDIAN);
    }
    wr(b, dispi::XRES, mode.width);
    wr(b, dispi::YRES, mode.height);
    wr(b, dispi::BPP, mode.depth.bits() as u16);
    let dac = if mode.depth == Depth::Bits8 { dispi::DAC_8BIT } else { 0 };
    let keep = if keep_contents { dispi::NOCLEARMEM } else { 0 };
    wr(b, dispi::ENABLE, dispi::ENABLED | dispi::LFB | dac | keep);
    let took = rd(b, dispi::XRES) == mode.width
        && rd(b, dispi::YRES) == mode.height
        && u32::from(rd(b, dispi::BPP)) == mode.depth.bits()
        && rd(b, dispi::VIRT_WIDTH) == mode.width;
    if !took {
        wr(b, dispi::ENABLE, 0);
        return Err(Error::Rejected);
    }
    // reading the status port resets the attribute controller's index/data flip-flop
    b.read8(bar2::VGA_STATUS);
    b.write8(bar2::VGA_AR, AR_VIDEO_ON);
    Ok(())
}

/// Turns the display off.
pub fn reset<B: Bus>(b: &mut B) {
    wr(b, dispi::ENABLE, 0);
}

/// Loads `entries` into the DAC from index `first`, 8 bits a colour as `set_mode` selects for the 8-bit mode.
pub fn load_palette<B: Bus>(b: &mut B, first: u8, entries: impl Iterator<Item = [u8; 3]>) {
    b.write8(bar2::DAC_WRITE_INDEX, first);
    for [r, g, bl] in entries {
        b.write8(bar2::DAC_DATA, r);
        b.write8(bar2::DAC_DATA, g);
        b.write8(bar2::DAC_DATA, bl);
    }
}
