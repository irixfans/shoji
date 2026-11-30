//! The PsiTech RAD4 board: what its kernel driver (release 1.3k for IRIX 6.5) writes to bring up a mode and the
//! RGB561 RAMDAC, from the psitech repository's reading of that driver, the PLX 9060 and IBM RGB561 data sheets.
//! Everything is a 32-bit load or store to BAR0 (the bus interface) or BAR2 (frame buffer and board registers);
//! the RAMDAC ports take the low eight bits of a store. The driver's DMA, interrupt, EEPROM and keyboard paths are
//! not here: a polled frame buffer needs none of them.
#![no_std]

#[cfg(test)]
extern crate std;
#[cfg(test)]
mod tests;
pub mod display;
pub mod gdi;

pub const VENDOR: u16 = 0x12d1;
pub const DEVICE: u16 = 0x0104;
pub const DEVICE_KM: u16 = 0x0105;

/// The two BARs the miniport maps: BAR0 holds 128 bytes of bus interface registers, BAR2 16 MiB of frame buffer
/// and board registers.
pub const BAR0_LEN: u32 = 0x80;
pub const BAR2_LEN: u32 = 16 << 20;
/// The frame buffer is the bottom 8 MiB of BAR2.
pub const FB_LEN: u32 = 8 << 20;

pub mod bar0 {
    /// Local bus region descriptor; the driver writes `LOCAL_BUS_32` at attach (a 32-bit local bus).
    pub const LOCAL_BUS: u32 = 0x18;
    pub const LOCAL_BUS_32: u32 = 0xf843_03c3;
    /// Serial EEPROM control; its low nibble is the PCI read command of the DMA engines.
    pub const EEPROM_CTL: u32 = 0x6c;
    pub const DMA_READ_COMMAND: u32 = 0xc;
}

pub mod bar2 {
    pub const RAMDAC_INDEX_LOW: u32 = 0x90_0000;
    pub const RAMDAC_INDEX_HIGH: u32 = 0x91_0000;
    /// Single-cycle data: the index advances after each access.
    pub const RAMDAC_DATA: u32 = 0x92_0000;
    /// Multi-cycle data: window attribute, gamma, colour and cursor tables take two or three cycles per entry.
    pub const RAMDAC_MULTI: u32 = 0x93_0000;
    /// The three horizontal timing banks the mode loader writes (a fourth, 0xa02000, it never does).
    pub const H_BANK: [u32; 3] = [0xa0_0000, 0xa0_1000, 0xa0_3000];
    pub const V_BANK: u32 = 0xb0_0000;
    pub const PLANE_MASK: u32 = 0xd0_0000;
    pub const BOARD_CONTROL: u32 = 0xf0_0000;
    /// Cleared while a mode is programmed and set afterwards.
    pub const CONTROL_RUN: u32 = 0x20;
}

/// A mode record of the driver's table: all modes are four bytes a pixel with a row stride of four times the width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// The refresh label in Hz (never programmed into the board).
    pub hz: u32,
    /// Horizontal total, blank, front porch and sync end in words of four pixels.
    pub h: [u32; 4],
    /// Vertical total, blank, front porch and sync width in lines.
    pub v: [u32; 4],
    /// RGB561 PLL bytes: the index 0x21 value (M and range code) and the index 0x22 value (N).
    pub pll: [u8; 2],
}

const fn m(width: u32, height: u32, hz: u32, h: [u32; 4], v: [u32; 4], pll: [u8; 2]) -> Mode {
    Mode { width, height, hz, h, v, pll }
}

pub const MODES: [Mode; 13] = [
    m(1280, 1024, 60, [422, 102, 12, 40], [1065, 41, 1, 3], [0x87, 0x0b]),
    m(1280, 1024, 72, [424, 104, 8, 48], [1063, 39, 3, 3], [0xee, 0x1c]),
    m(1600, 1200, 60, [500, 100, 5, 46], [1237, 37, 0, 3], [0xc7, 0x10]),
    m(1600, 1200, 72, [500, 100, 5, 46], [1237, 37, 0, 3], [0xd0, 0x0f]),
    m(2048, 1000, 60, [781, 269, 6, 46], [1061, 61, 0, 3], [0xe6, 0x11]),
    m(1200, 1600, 76, [368, 68, 26, 47], [1656, 56, 3, 3], [0xfb, 0x16]),
    m(1600, 1200, 79, [468, 68, 26, 47], [1256, 56, 3, 3], [0xfb, 0x16]),
    m(640, 480, 72, [212, 52, 7, 17], [523, 43, 9, 3], [0x1c, 0x0c]),
    m(800, 600, 56, [256, 56, 6, 24], [625, 25, 2, 2], [0x5f, 0x16]),
    m(1024, 768, 60, [332, 76, 12, 28], [799, 31, 1, 4], [0xac, 0x1c]),
    m(1024, 768, 70, [332, 76, 6, 40], [806, 38, 3, 6], [0xa3, 0x16]),
    m(1920, 1080, 75, [591, 111, 8, 43], [1125, 45, 3, 3], [0xe6, 0x11]),
    m(1024, 1024, 60, [332, 76, 6, 14], [1064, 40, 4, 3], [0xa6, 0x14]),
];

/// The mode the firmware stage programs and the HAL's text screen draws in: index 0, 1280x1024 at 60 Hz.
pub const BOOT_MODE: usize = 0;

impl Mode {
    pub const fn stride(&self) -> u32 {
        4 * self.width
    }
    pub const fn bytes(&self) -> u32 {
        self.stride() * self.height
    }
}

/// The three option fields of the driver's mode word: horizontal and vertical sync polarity (0 negative, 1 positive)
/// and the sync type (0 separate, 1 composite, 2 sync on green). `rad4setres` defaults to negative and sync on green.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sync {
    pub hp: u8,
    pub vp: u8,
    pub sel: u8,
}

pub const DEFAULT_SYNC: Sync = Sync { hp: 0, vp: 0, sel: 2 };

impl Sync {
    /// The value written to RGB561 index 0x20.
    pub const fn register(&self) -> u8 {
        if self.sel == 2 { 0x23 } else { 1 }
    }
}

/// One word of a horizontal bank for position `i` of the line (`bank` is 0, 1 or 2 for 0xa00000, 0xa01000, 0xa03000).
pub fn h_word(bank: usize, i: u32, mode: &Mode, s: Sync) -> u32 {
    let [t, b, front, end] = mode.h;
    let first = bank == 0;
    let third = bank == 2;
    let mut w = 0;
    if first && i >= b {
        w |= 1 << 3;
    }
    if first && i + 2 >= b && i + 2 < t {
        w |= 1 << 1;
    }
    if i + 2 == t {
        w |= 1 << 0 | 1 << 2;
    }
    let in_sync = i >= front && i < end;
    if !third && !in_sync {
        w |= 1 << 6;
    }
    if third && in_sync {
        w |= 1 << 6;
    }
    // the sync output, five words after the window
    let delayed = i >= front + 5 && i < end + 5;
    let (sel, hp) = (s.sel, s.hp);
    let bit7 = if third {
        if delayed { sel == 1 || sel == 2 || hp == 1 } else { sel == 0 && hp == 0 }
    } else if delayed {
        sel == 0 && hp == 1
    } else {
        sel == 1 || sel == 2 || hp == 0
    };
    if bit7 {
        w |= 1 << 7;
    }
    w
}

/// One word of the vertical bank for line `i` of the frame.
pub fn v_word(i: u32, mode: &Mode, s: Sync) -> u32 {
    let [t, b, front, width] = mode.v;
    let mut w = 0;
    if i + front < b || i + front >= t {
        w |= 1 << 6;
    }
    let pulse = i < width;
    if pulse {
        w |= 1 << 1;
    }
    let bit7 = if pulse { s.sel == 1 || s.sel == 0 && s.vp == 1 } else { !(s.sel == 0 && s.vp == 1) };
    if bit7 {
        w |= 1 << 7;
    }
    if i + 1 == t {
        w |= 1 << 0;
    }
    w
}

/// Register access: 32-bit loads and stores to the two mapped BARs.
pub trait Bus {
    fn bar0_read(&mut self, off: u32) -> u32;
    fn bar0_write(&mut self, off: u32, v: u32);
    fn bar2_write(&mut self, off: u32, v: u32);
    fn bar2_read(&mut self, off: u32) -> u32;
}

fn index<B: Bus>(b: &mut B, i: u16) {
    b.bar2_write(bar2::RAMDAC_INDEX_LOW, i as u32 & 0xff);
    b.bar2_write(bar2::RAMDAC_INDEX_HIGH, i as u32 >> 8);
}

/// RAMDAC registers from `at` on, the index advancing, through the single-cycle port.
fn run<B: Bus>(b: &mut B, at: u16, values: &[u8]) {
    index(b, at);
    for &v in values {
        b.bar2_write(bar2::RAMDAC_DATA, v as u32);
    }
}

/// One byte per cycle through the multi-cycle port, from `at`.
fn multi<B: Bus>(b: &mut B, at: u16, bytes: &[u8]) {
    index(b, at);
    for &v in bytes {
        b.bar2_write(bar2::RAMDAC_MULTI, v as u32);
    }
}

/// The RGB561 general initialisation, in the order the driver does it: configuration, chroma keys, cursor control,
/// DAC control, then the tables (auxiliary window attributes, window attribute entries, cursor colours) and the
/// three gamma ramps the driver loads when no firmware initialiser ran.
pub fn init_ramdac<B: Bus>(b: &mut B) {
    // configuration 1 to 4: 4:1 serializer, 8 overlay bits, 8 window ID bits; RGB outputs, on-chip PLL, reference
    // clock; non-interlaced, serial clock on, RGB order; split window IDs, 8 frame buffer window ID bits
    run(b, 0x01, &[0x2c, 0x19, 0x41, 0x45]);
    // interleave control and the four window attribute segment registers: off
    run(b, 0x05, &[0; 5]);
    // overlay chroma keys 0 and masks 0x0f
    run(b, 0x10, &[0, 0, 0x0f, 0x0f]);
    // cursor control (separate cursor and cross-hair, cursor on top, none enabled), then cross-hair, blink, hot spot and
    // location registers, scissor and pattern registers and the VRAM bit masks: all zero
    run(b, 0x30, &[0x60]);
    run(b, 0x31, &[0; 9]);
    run(b, 0x40, &[0; 15]);
    run(b, 0x50, &[0; 7]);
    // DAC control: 10-bit DAC, normal output current, fast slew; dot clock output disabled
    run(b, 0x5f, &[0x04]);
    run(b, 0x82, &[0]);
    // auxiliary window attribute tables: frame buffer (gamma used), overlay (0x28: enabled, gamma used, key 0)
    multi(b, 0x0e00, &[0; 16]);
    multi(b, 0x0f00, &[0x28; 16]);
    // frame buffer window attribute entries: two cycles each, which make the entry 0x36 (24-bit true colour, buffer A,
    // opaque); overlay entries 0x31
    index(b, 0x1000);
    for _ in 0..256 {
        b.bar2_write(bar2::RAMDAC_MULTI, 0x0d);
        b.bar2_write(bar2::RAMDAC_MULTI, 0x80);
    }
    index(b, 0x1400);
    for _ in 0..256 {
        b.bar2_write(bar2::RAMDAC_MULTI, 0x0c);
        b.bar2_write(bar2::RAMDAC_MULTI, 0x40);
    }
    // cursor colours 1 and 2 (black, white), three cycles each
    multi(b, 0x0a11, &[0, 0, 0, 255, 255, 255]);
    // gamma: the entry's index on the first cycle and zero on the second, an identity ramp of 10-bit values
    for base in [0x3000u16, 0x3400, 0x3800] {
        index(b, base);
        for i in 0..=255u32 {
            b.bar2_write(bar2::RAMDAC_MULTI, i);
            b.bar2_write(bar2::RAMDAC_MULTI, 0);
        }
    }
}

/// Programs the mode's PLL and timing banks, bracketed by board control bit 5 as the driver's mode routine is.
pub fn program_mode<B: Bus>(b: &mut B, m: &Mode, s: Sync) {
    b.bar2_write(bar2::BOARD_CONTROL, 0);
    run(b, 0x21, &m.pll);
    for i in 0..m.v[0] {
        b.bar2_write(bar2::V_BANK + 4 * i, v_word(i, m, s));
    }
    for (bank, &base) in bar2::H_BANK.iter().enumerate() {
        for i in 0..m.h[0] {
            b.bar2_write(base + 4 * i, h_word(bank, i, m, s));
        }
    }
    run(b, 0x20, &[s.register()]);
    b.bar2_write(bar2::BOARD_CONTROL, bar2::CONTROL_RUN);
}

/// The bus interface at attach: a 32-bit local bus and the DMA read command.
pub fn init_bus<B: Bus>(b: &mut B) {
    b.bar0_write(bar0::LOCAL_BUS, bar0::LOCAL_BUS_32);
    let v = b.bar0_read(bar0::EEPROM_CTL);
    b.bar0_write(bar0::EEPROM_CTL, v & !0xf | bar0::DMA_READ_COMMAND);
}

/// Opens the plane mask, clears the visible frame buffer and then masks the top byte (overlay and window type),
/// which framebuf.dll's pixels leave alone.
pub fn clear<B: Bus>(b: &mut B, m: &Mode) {
    b.bar2_write(bar2::PLANE_MASK, 0xffff_ffff);
    for off in (0..m.bytes()).step_by(4) {
        b.bar2_write(off, 0);
    }
    open_mask(b);
}

/// The plane mask for drawing: colour only, the overlay and window-type byte left alone.
pub fn open_mask<B: Bus>(b: &mut B) {
    b.bar2_write(bar2::PLANE_MASK, 0x00ff_ffff);
}

/// Everything the driver does for one mode at attach, in its order.
pub fn start<B: Bus>(b: &mut B, m: &Mode, s: Sync) {
    init_bus(b);
    init_ramdac(b);
    b.bar2_write(bar2::PLANE_MASK, 0xffff_ffff);
    program_mode(b, m, s);
    clear(b, m);
}
