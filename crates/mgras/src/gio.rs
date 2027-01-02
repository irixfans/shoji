//! Cold start of an Indigo2 (HQ3, GIO64) board for a 1280 x 1024 text console, with the PROM's writes.
//! Unverified on hardware: what is not done or not known is in the README's Host layouts section.
use cmd_core::{Accounting, Error, Stall};
use hal_display::{Fault, Head, Rgb};
use mmio::{Io, Lane};

use crate::fifo::Fifo;
use crate::head::TextHead;
use crate::layout::Host;
use crate::packet::packet;
use crate::start::{MAIN_MODE_RGB, RASTER_STATE};
use crate::raster::Raster;
use crate::variant::read_variant;

/// The machine around the board.
pub trait Bus: Io + Stall {
    /// Pulses the slot's reset line and makes the slot a 64-bit device to the memory controller, as the PROM does.
    fn board_reset(&mut self);
}

/// Halfwords of the VC3 line sequences and of its frame table in the PROM's 1280 x 1024 60 Hz record.
pub const LINE_HALFWORDS: usize = 342;
pub const FRAME_HALFWORDS: usize = 38;
pub const TIMING_BYTES: usize = 2 * (LINE_HALFWORDS + FRAME_HALFWORDS);
/// Where the frame table goes in the VC3's SRAM; the line sequences go at 0.
const FRAME_SRAM: u32 = 0x380;

/// Where the IP22 5.3 Rev E PROM image holds the two tables, and their FNV-1a digest there.
pub const REVE_TIMING_AT: u32 = 0x7_79d4;
pub const REVE_TIMING_DIGEST: u32 = 0x838a_36df;

pub fn digest(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// The PROM's two tables as it stores them: big-endian halfwords, line sequences then the frame table.
#[derive(Clone, Copy, Debug)]
pub struct Timing<'a>(&'a [u8; TIMING_BYTES]);

impl<'a> Timing<'a> {
    pub fn new(bytes: &'a [u8]) -> Option<Timing<'a>> {
        bytes.try_into().ok().map(Timing)
    }

    fn half(&self, i: usize) -> u16 {
        u16::from_be_bytes([self.0[2 * i], self.0[2 * i + 1]])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BringUpError {
    /// No byte-lane rule, or both, made the flag set and clear registers behave; the flag word each rule in [`LANES`] read after the
    /// set and after the clear.
    NoLane([[u32; 2]; 2]),
    /// The FIFO marks, as read, are not the two written: loads do not follow the rule stores do.
    Loads([u32; 2]),
    /// The board-version words name no board the set-up handles.
    Variant,
    /// The command FIFO stopped draining.
    Fifo(Error),
    /// The two pixel processors report different revisions.
    PixelProcessors,
    /// The RDRAMs are not all of one kind.
    Rdram,
}

/// The DCB device control words for devices 3 to 9, at `0x068000 + 4n`.
const DCB_CONTROL: [u32; 7] = [0x108c, 0x108c, 0x108c, 0x1084, 0x318c, 0x210a, 0x1090];

/// Host-interface words after the reset, in the PROM's order: configuration with the stall bit and no geometry engine, the GIO
/// word, the FIFO marks and delays, then the flag and interrupt state cleared.
const HOST_INTERFACE: [(u32, u32); 18] = [
    (0x5_0000, 0x8c),
    (0x5_0114, 0x765b_900f),
    MARKS[0],
    MARKS[1],
    (0x5_0028, 0x64),
    (0x5_002c, 0x28),
    (0x5_0030, 0x14),
    (0x5_0034, 0x64),
    (0x5_0108, 6),
    (0x5_010c, 2),
    (0x5_0110, 0x8c),
    (0x5_000c, !0),
    (0x5_0014, !0),
    (0x5_0010, 0x0011_000f),
    (0x5_001c, !0),
    (0x5_0008, 0),
    (0x5_0010, 0),
    (0x5_0018, 0),
];

/// The formatter mode command and its canonical value, sent as two words as the PROM sends it.
const FORMATTER_MODE: [u32; 2] = [0x000c_0004, 0x0e00];

/// DAC registers after the mode port's reset pulse: the address halfword (register number byte-swapped) and the byte.
const DAC_SETUP: [(u16, u8); 7] = [(0x0d00, 0x40), (0x0400, 0xff), (0x0500, 0x89), (0x0600, 0xec), (0x0700, 0xc0), (0x0800, 0x06), (0x0402, 0x01)];
/// PLL reference divider, feedback divider and control for 107.25 MHz.
const PLL: [(u8, u8); 3] = [(0x0c, 2), (0x0f, 4), (0x09, 0x91)];
/// The pixel-clock doubler's serial program for up to 133 MHz.
const DOUBLER: [u8; 7] = [0x00, 0x00, 0x00, 0x25, 0x05, 0x00, 0x06];

const DCB_ROOM: u32 = 0x7_0100;
const BOARD_CONFIG: u32 = 0x6_2408;
const VC3_INDEX: u32 = 0x6_2038;
const VC3_SRAM: u32 = 0x6_2190;
const DOUBLER_PORT: u32 = 0x6_0400;
const DAC_ADDR: u32 = 0x6_1810;
const DAC_GAMMA: u32 = 0x6_1890;
const DAC_DATA: u32 = 0x6_1910;
const DAC_MODE: u32 = 0x6_1988;
const PP1_SELECT: u32 = 0x6_1c08;
const XMAP_INDEX: u32 = 0x6_1c88;
const XMAP_CONFIG: u32 = 0x6_1d00;
const XMAP_CONFIG_HIGH: u32 = 0x6_1d08;
const XMAP_BUFFER_SELECT: u32 = 0x6_1d80;
const XMAP_MAIN_MODE: u32 = 0x6_1e00;
const XMAP_OVERLAY_MODE: u32 = 0x6_1e80;
const XMAP_DIB: u32 = 0x6_1f00;
const RE_SELECT: u32 = 0x2_c448;

/// The byte-lane rules an HQ3 may follow (gr4 `byte-order.md`): the GIO bus's little-endian bit, or a big-endian host's fixed lanes.
pub const LANES: [Lane; 2] = [Lane::Through, Lane::Xor4];
/// Privileged flag set and clear: reading the first gives the flags. They share a doubleword, so the wrong rule swaps them.
const FLAG_SET: u64 = 0x5_0008;
const FLAG_CLEAR: u64 = 0x5_000c;
/// In the 25 bits SGI's diagnostic writes and reads back, and above the 23 its interrupt handler serves.
const PROBE_FLAG: u32 = 1 << 24;
/// The command FIFO's high and low marks, two read-write registers in one doubleword.
const MARKS: [(u32, u32); 2] = [(0x5_0020, 30), (0x5_0024, 0x14)];

/// Finds the byte-lane rule from what the flag registers do, and leaves the flag clear. The wrong rule clears where it means to set, so
/// it reads 0 then 1, or the same twice if the clear register does not read as the flags. An inverted read passes both rules: refused.
/// Leaves the FIFO marks at their start-up values.
pub fn probe_lane<B: Io>(b: &mut B, base: u64) -> Result<Lane, BringUpError> {
    let reads = LANES.map(|lane| {
        [FLAG_SET, FLAG_CLEAR].map(|off| {
            lane.write32(b, base + off, PROBE_FLAG);
            b.sync();
            lane.read32(b, base + FLAG_SET)
        })
    });
    let lane = match reads.map(|[set, clear]| set & PROBE_FLAG != 0 && clear & PROBE_FLAG == 0) {
        [true, false] => LANES[0],
        [false, true] => LANES[1],
        _ => return Err(BringUpError::NoLane(reads)),
    };
    // the other rule's turn left it set
    lane.write32(b, base + FLAG_CLEAR, PROBE_FLAG);
    // a rule that is right for stores only passes above if the clear register reads as the flags, and then loads swap these two
    for (off, v) in MARKS {
        lane.write32(b, base + off as u64, v);
    }
    b.sync();
    let marks = MARKS.map(|(off, _)| lane.read32(b, base + off as u64));
    if marks != MARKS.map(|(_, v)| v) {
        return Err(BringUpError::Loads(marks));
    }
    Ok(lane)
}

/// Where a little-endian processor issues an access of `bytes` (1, 2 or 4) to the board's big-endian address `pa`. Under
/// `Through` a byte or halfword sits at the other end of its word.
pub(crate) const fn address(lane: Lane, pa: u64, bytes: u8) -> u64 {
    match lane {
        Lane::Xor4 => lane.addr(pa, bytes),
        Lane::Through | Lane::Reversed => pa ^ (4 - bytes as u64),
    }
}

/// The board's registers by their Indigo2 offset.
pub(crate) struct Regs<'b, B: Bus> {
    pub(crate) b: &'b mut B,
    pub(crate) base: u64,
    pub(crate) lane: Lane,
}

impl<B: Bus> Regs<'_, B> {
    fn at(&self, off: u32, bytes: u8) -> u64 {
        address(self.lane, self.base + off as u64, bytes)
    }
    pub(crate) fn r32(&mut self, off: u32) -> u32 {
        self.b.read32(self.at(off, 4))
    }
    pub(crate) fn r8(&mut self, off: u32) -> u8 {
        self.b.read8(self.at(off, 1))
    }
    pub(crate) fn w32(&mut self, off: u32, v: u32) {
        self.b.write32(self.at(off, 4), v);
    }
    fn w16(&mut self, off: u32, v: u16) {
        self.b.write16(self.at(off, 2), v);
    }
    pub(crate) fn w8(&mut self, off: u32, v: u8) {
        self.b.write8(self.at(off, 1), v);
    }

    /// Waits for the display-bus FIFO to have room, as the PROM does before a batch, and as it does with no deadline.
    fn room(&mut self, below: u32) {
        while ((self.r32(DCB_ROOM) & 0x1f) + 1) >> 1 >= below {
            self.b.stall_us(10);
        }
    }

    fn vc3(&mut self, reg: u32, v: u32) {
        self.w32(VC3_INDEX, reg << 24 | (v & 0xffff) << 8);
    }

    fn sram(&mut self, at: u32, words: impl Iterator<Item = u16>) {
        self.vc3(0x07, at);
        for (i, w) in words.enumerate() {
            if i % 8 == 0 {
                self.room(6);
            }
            self.w16(VC3_SRAM, w);
        }
    }

    fn xmap(&mut self, index: u8, off: u32, v: u32) {
        self.w8(XMAP_INDEX, index);
        self.w32(off, v);
    }

    fn host_interface(&mut self) {
        for (off, v) in HOST_INTERFACE {
            self.w32(off, v);
        }
    }

    fn dac(&mut self) {
        for v in [3, 2, 3] {
            self.w8(DAC_MODE, v);
        }
        self.w8(DAC_ADDR + 1, 0x05);
        self.w8(DAC_DATA, 0x89);
        for (addr, v) in DAC_SETUP {
            self.w16(DAC_ADDR, addr);
            self.w8(DAC_DATA, v);
        }
        self.w16(DAC_ADDR, 0);
        for i in 0..256u16 {
            for _ in 0..3 {
                self.w16(DAC_GAMMA, i << 8 | 2);
            }
        }
    }

    fn timing(&mut self, t: &Timing<'_>) {
        self.room(5);
        for index in [0x20, 0x0c] {
            self.xmap(index, XMAP_DIB, 0);
        }
        self.w32(BOARD_CONFIG, 0xc800_0000);
        self.room(3);
        for (reg, v) in PLL {
            self.w8(DAC_ADDR + 1, reg);
            self.w8(DAC_DATA, v);
        }
        self.b.stall_us(101_000);
        for (n, byte) in DOUBLER.into_iter().enumerate() {
            self.room(1);
            for bit in 0..8 {
                let last = n == DOUBLER.len() - 1 && bit == 7;
                self.w8(DOUBLER_PORT, byte >> bit & 1 | if last { 2 } else { 0 });
            }
        }
        self.room(7);
        self.w32(BOARD_CONFIG, 0xe800_0000);
        self.vc3(0x1f, 0x0001);
        self.vc3(0x1f, 0x0001);
        self.sram(0, (0..LINE_HALFWORDS).map(|i| t.half(i)));
        self.vc3(0x00, FRAME_SRAM);
        self.sram(FRAME_SRAM, (0..FRAME_HALFWORDS).map(|i| t.half(LINE_HALFWORDS + i)));
        self.vc3(0x06, 1280 << 5);
        self.vc3(0x04, 0x0500);
        self.vc3(0x05, 0x093e);
        self.vc3(0x1e, 0x001e);
    }

    /// The display ID tables give every pixel window ID 0, and the cursor is cleared and off.
    fn vc3_tables(&mut self) {
        self.sram(0x0500, (0..1024).map(|_| 0x0d7c).chain([0xffff]));
        self.sram(0x093e, (0..1024).map(|_| 0x46be).chain([0xffff]));
        for at in [0x0d7c, 0x46be] {
            self.sram(at, [0x0000, 0xffe0].into_iter());
        }
        self.sram(0x400, (0..128).map(|_| 0));
        for (reg, v) in [(0x01, 0x400), (0x02, 0x280), (0x03, 0x200), (0x1d, 0x0001)] {
            self.vc3(reg, v);
        }
    }

    /// The pixel processors: every one selected, the scan-out words for the timing, and every window 12-bit RGB but window 0.
    fn xmap_setup(&mut self, re_count: u32) {
        self.w8(PP1_SELECT, 1);
        self.w8(XMAP_INDEX, 1);
        self.w8(XMAP_CONFIG_HIGH, 0x48);
        let config = 0x0008_073f | (re_count - 1) << 20;
        self.xmap(0, XMAP_CONFIG, config | 1 << 22);
        for index in [0, 4] {
            self.xmap(index, XMAP_BUFFER_SELECT, 0);
        }
        self.w8(XMAP_INDEX, 0);
        for i in 0..32 {
            self.w32(XMAP_MAIN_MODE, if i == 0 { MAIN_MODE_RGB } else { 8 });
        }
        self.w8(XMAP_INDEX, 0);
        for _ in 0..8 {
            self.w32(XMAP_OVERLAY_MODE, 0);
        }
        // the 1280 x 1024 record's refresh, page and scan-out words
        for (index, v) in [(0x20, 0x013f_f801), (0x08, 0x003f_ffff), (0x00, 0x1c0c_8240), (0x04, 0x3ff), (0x0c, 0x1bb), (0x10, 0x37bd), (0x14, 0x124), (0x18, 0x140)] {
            self.xmap(index, XMAP_DIB, v);
        }
        self.xmap(0, XMAP_CONFIG, config);
    }
}

/// Resets the board and leaves it showing a 1280 x 1024 60 Hz RGB frame with its raster state ready for fills. The picture is
/// whatever the frame buffer held: the caller clears it. `fifo` gets the byte-lane rule the board follows.
pub fn bring_up<B: Bus>(b: &mut B, fifo: &mut Fifo, acct: &mut Accounting, timing: &Timing<'_>) -> Result<(), BringUpError> {
    debug_assert!(fifo.host == Host::Gio);
    b.board_reset();
    *acct = Accounting::new();
    let base = fifo.base;
    fifo.lane = probe_lane(b, base)?;
    // both configuration words hold bits named for the host's byte order, so ask again after each
    for &(off, v) in &HOST_INTERFACE[..2] {
        fifo.lane.write32(b, base + off as u64, v);
        fifo.lane = probe_lane(b, base)?;
    }
    let variant = read_variant(b, Host::Gio, fifo.lane, base).map_err(|_| BringUpError::Variant)?;
    let re_count = variant.re_count;
    let mut r = Regs { b, base, lane: fifo.lane };
    for (n, word) in DCB_CONTROL.into_iter().enumerate() {
        r.w32(0x6_8000 + 4 * (n as u32 + 3), word);
    }
    r.room(8);
    r.w32(BOARD_CONFIG, 0x4000_0000);
    r.host_interface();
    for word in FORMATTER_MODE {
        r.w32(fifo.layout().fifo_port, word);
    }
    r.dac();
    let mut raster = Raster { r: &mut r, fifo, acct };
    raster.sync_repps(re_count)?;
    raster.sync_rdrams(re_count)?;
    r.timing(timing);
    r.vc3_tables();
    r.xmap_setup(re_count);
    let mut raster = Raster { r: &mut r, fifo, acct };
    raster.calibrate(re_count)?;
    raster.init_registers(&variant, 1280, 1024)?;
    if re_count == 2 {
        r.w32(RE_SELECT, 4);
    }
    r.b.sync();
    // the draw-buffer size and pointer for the raster engines, then the drawing state
    let size = if re_count == 2 { 0x25e } else { 0x31e };
    fifo.send(r.b, acct, &[packet(0x16e, size, false), packet(0x16d, 0x240, false)]).map_err(BringUpError::Fifo)?;
    let state: [u64; 8] = core::array::from_fn(|i| packet(RASTER_STATE[i].0, RASTER_STATE[i].1, false));
    fifo.send(r.b, acct, &state).map_err(BringUpError::Fifo)?;
    // the DAC's pixel mask open (unblank)
    r.w8(DAC_ADDR + 1, 0x04);
    r.w8(DAC_DATA, 0xff);
    r.w8(0x6_0d88, 3);
    r.b.sync();
    Ok(())
}

/// The text head on a GIO board: [`TextHead`] that starts the board again from cold after a driver had it.
pub struct GioHead<B: Bus> {
    head: TextHead<B>,
    timing: Timing<'static>,
}

impl<B: Bus> GioHead<B> {
    /// Starts the board at `base`; the screen shows what the frame buffer held until the first [`Head::reset`].
    pub fn new(bus: B, base: u64, timing: Timing<'static>, width: u32, height: u32) -> Result<Self, BringUpError> {
        let mut head = TextHead::for_host(bus, Host::Gio, base, LANES[0], width, height);
        let (b, fifo, acct) = head.parts();
        bring_up(b, fifo, acct, &timing)?;
        Ok(GioHead { head, timing })
    }

    /// The byte-lane rule the board was found to follow.
    pub fn lane(&self) -> Lane {
        self.head.lane()
    }

    #[cfg(test)]
    pub(crate) fn bus(&self) -> &B {
        self.head.bus()
    }
}

impl<B: Bus> Head for GioHead<B> {
    fn size(&self) -> (u32, u32) {
        self.head.size()
    }
    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault> {
        self.head.reset(back, fore)
    }
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault> {
        self.head.fill(x, y, w, h)
    }
    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault> {
        self.head.glyph(x, y, w, rows)
    }
    fn copy_up(&mut self, y: u32, w: u32, h: u32, by: u32) -> Result<bool, Fault> {
        self.head.copy_up(y, w, h, by)
    }
    fn driver_ran(&mut self) {
        let (b, fifo, acct) = self.head.parts();
        // a board that fails to start again is dead for every later draw
        if bring_up(b, fifo, acct, &self.timing).is_err() {
            acct.dead = 1;
        }
    }
}
