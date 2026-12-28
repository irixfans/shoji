//! Newport from cold start to a lit screen, in the order of the newport repository's `platforms/newport/prom-bringup.md` at f5968138.
//! Timing records are read from flash, where `mkflash.py` copies them from the user's IP24 or IP22 image; each failure is one console line.
#![allow(dead_code)]

/// MC registers at the even word a little-endian CPU uses (see `mcinit::reg`).
mod mc {
    pub const CPUCTRL0: u32 = 0x00;
    pub const GIO64_ARB: u32 = 0x80;
    pub const RPSS_CTR: u32 = 0x1000;
}
/// CPUCTRL0 bit 10: clear holds the graphics boards in reset (step 3).
const GFX_RESET_N: u32 = 1 << 10;
/// GIO64_ARB bit 1 is the board 0 width bit, which REX3 CONFIG bit 1 sets; CONFIG's start value has it clear (steps 6 to 9).
const ARB_WIDTH: u32 = 1 << 1;
/// RPSS ticks are 100 ns (`mcinit`): a delay of `n` is taken as `n` microseconds.
const TICKS_PER_US: u32 = 10;

mod rex {
    pub const DRAWMODE1: u32 = 0x000;
    pub const DRAWMODE0: u32 = 0x004;
    pub const LSMODE: u32 = 0x008;
    pub const COLORBACK: u32 = 0x018;
    pub const COLORVRAM: u32 = 0x01c;
    pub const SMASK0X: u32 = 0x028;
    pub const SMASK0Y: u32 = 0x02c;
    pub const XSTART: u32 = 0x100;
    pub const XSAVE: u32 = 0x110;
    pub const XYMOVE: u32 = 0x114;
    pub const BRESRNDINC2: u32 = 0x124;
    pub const XSTARTI: u32 = 0x148;
    pub const XYSTARTI: u32 = 0x150;
    pub const XYENDI: u32 = 0x154;
    pub const COLORRED: u32 = 0x200;
    pub const COLORALPHA: u32 = 0x204;
    pub const COLORGRN: u32 = 0x208;
    pub const COLORBLUE: u32 = 0x20c;
    pub const WRMASK: u32 = 0x220;
    pub const COLORI: u32 = 0x224;
    pub const HOSTRW0: u32 = 0x230;
    pub const DCBMODE: u32 = 0x238;
    pub const DCBDATA0: u32 = 0x240;
    pub const TOPSCAN: u32 = 0x1320;
    pub const XYWIN: u32 = 0x1324;
    pub const CLIPMODE: u32 = 0x1328;
    pub const CONFIG: u32 = 0x1330;
    pub const STATUS: u32 = 0x1338;
    pub const USER_STATUS: u32 = 0x133c;
    pub const DCBRESET: u32 = 0x1340;
    /// OR into a register offset to start the primitive when it is written.
    pub const GO: u32 = 0x800;
    /// USER_STATUS bit 3 (draw engine) and the graphics FIFO level; bit 4 is the display bus.
    pub const GFX_BUSY: u32 = 1 << 3 | 0x3f << 7;
    pub const BACK_BUSY: u32 = 1 << 4;
}

/// REX3 CONFIG's start value: the VRAM refresh count (step 6). An Indigo2 sets EXTREGXCVR (bit 2) and bits 15:14 (step 7).
const CONFIG: u32 = 0x0002_0000;
const CONFIG_INDIGO2: u32 = ((CONFIG | 4) & !0x1_c000) | 0xc000;
/// The Indigo2's `PORT_CONFIG` byte (INT2 + 0x1c, 0x1fbd901f for a big-endian CPU) bits for the graphics slot: its board reset and, with
/// the second slot's, the retrace latch clears. All active low (chips `graphics-reset-and-retrace-latch.md`).
const PCON_SG_RESET_N: u8 = 0x02;
const PCON_CLR_RETRACE_N: u8 = 0x18;
/// What XSTART reads after XSTARTI is written 0x12348765, if a REX3 is there (step 13).
const PROBE_WRITE: u32 = 0x1234_8765;
const PROBE_READ: u32 = 0x043b_2800;

#[path = "newport_panel.rs"]
mod panel;

/// DCBMODE words of the page's table, as the stock PROM writes them.
mod dcbmode {
    pub const VC2_WRITE: u32 = 0x0084_100b;
    pub const VC2_INDEX: u32 = 0x0084_1009;
    pub const VC2_READ: u32 = 0x0084_101a;
    pub const VC2_RAM: u32 = 0x0084_1032;
    pub const BT_ADDR: u32 = 0x0084_6381;
    pub const BT_PALETTE: u32 = 0x0084_6393;
    pub const BT_CTRL: u32 = 0x0084_63a1;
    pub const BT_FORMAT: u32 = 0x0084_63d1;
    pub const BT_SETUP: u32 = 0x0084_63e1;
    pub const CLOCK_CHIP: u32 = 0x0084_4581;
    /// The flat panel's PCD8584, display-bus address 12: its data register and its control register.
    pub const I2C_DATA: u32 = 0x0099_b601;
    pub const I2C_CTRL: u32 = 0x0099_b611;
    /// The Indigo2's board register, display-bus address 10, one byte (steps 7 and 18).
    pub const BOARD: u32 = 0x0084_4501;
    pub const CMAP0_REV: u32 = 0x0084_8161;
    pub const CMAP1_REV: u32 = 0x0084_81e1;
    pub const CMAP0_STATUS: u32 = 0x0084_8141;
    pub const CMAP0_READ_END: u32 = 0x0084_8171;
    pub const CMAP1_READ_END: u32 = 0x0084_81f1;
    pub const CMAP_COMMAND: u32 = 0x0084_80b1;
    pub const CMAP_ADDR: u32 = 0x1084_808a;
    pub const CMAP_RGB: u32 = 0x0084_80a3;
    pub const XMAP0_CONFIG: u32 = 0x0104_0281;
    pub const XMAP1_CONFIG: u32 = 0x0104_0301;
    pub const XMAP_CURSOR_MSB: u32 = 0x0104_0231;
    pub const XMAP_POPUP_MSB: u32 = 0x0104_0241;
    pub const XMAP0_FIFO: u32 = 0x0104_62a1;
    /// XMAP9 chip 0, CRS 3, read and write: the lane probe's register (the driver's choice, as it is the one nothing else changes).
    pub const XMAP0_CURSOR_MSB_READ: u32 = 0x0104_62b1;
    pub const XMAP0_CURSOR_MSB_WRITE: u32 = 0x0104_02b1;
    /// The mode-table write, by pixel clock: 120 MHz and up, 60 to 119, below 60 (step 60).
    pub const XMAP_MODE_FAST: u32 = 0x0104_0250;
    pub const XMAP_MODE_MID: u32 = 0x0294_0250;
    pub const XMAP_MODE_SLOW: u32 = 0x0630_0250;
}

/// Where `mkflash.py` puts the user's tables: the offsets of the IP24 5.3 Rev B10 image, which holds 19 timing blocks, the three
/// lists of seven record pointers, and the page's two small tables. The first byte past the blocks is the first list.
pub const TABLES_START: u32 = 0x7_5e40;
pub const LISTS: [u32; 3] = [0x7_7abc, 0x7_7ad8, 0x7_7af4];
pub const TABLES_END: u32 = 0x7_7b50;
const RECORD_BYTES: u32 = 0x24;

/// Where a board's timing blocks, lists and base list lie in the flash.
#[derive(Clone, Copy)]
pub struct Tables {
    pub start: u32,
    pub lists: [u32; 3],
    pub end: u32,
}

pub const INDY_TABLES: Tables = Tables { start: TABLES_START, lists: LISTS, end: TABLES_END };
/// The IP22 5.3 Rev E image's, which holds 17 records in three lists of six pointers 0x18 bytes apart (the page's "IP22 Rev E against
/// IP24 Rev B10"); the span ends at the base list's first word.
pub const INDIGO2_TABLES: Tables = Tables { start: 0x7_1370, lists: [0x7_2f80, 0x7_2f98, 0x7_2fb0], end: 0x7_2fc8 };

/// Whether a flash offset is in the user's stock Newport tables, which the one-image flash keeps as SGI stored them (big-endian words).
pub const fn in_stock_tables(off: u32) -> bool {
    (off >= INDY_TABLES.start && off < INDY_TABLES.end) || (off >= INDIGO2_TABLES.start && off < INDIGO2_TABLES.end)
}

/// Why the board was left alone or half set up.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Skip {
    /// No REX3 answered at the first board's address.
    Absent,
    /// The two byte-lane readings of the display bus both stuck or neither did.
    Lanes,
    /// The flash holds no usable timing tables.
    Tables,
    /// A status poll ran out; the name says which.
    Timeout(&'static str),
}

/// What the display came up as.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Done {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub planes: u32,
}

/// Everything the sequence touches, so the host tests can stand in for it.
pub trait Hw {
    fn mc_read(&mut self, off: u32) -> u32;
    fn mc_write(&mut self, off: u32, v: u32);
    /// The IOC's system ID byte at 0xbfbd9858; bit 0 set is an Indigo2 (step 4).
    fn ioc_id(&mut self) -> u8;
    /// The Indigo2's `PORT_CONFIG` byte.
    fn port_config(&mut self) -> u8;
    fn set_port_config(&mut self, v: u8);
    /// A 32-bit access to the first REX3 (physical 0x1f0f0000), offset in bytes.
    fn rex_read(&mut self, off: u32) -> u32;
    fn rex_write(&mut self, off: u32, v: u32);
    /// A byte of the flash, by file offset.
    fn flash_byte(&mut self, off: u32) -> u8;
    fn say(&mut self, text: &str);
    fn say_hex(&mut self, v: u32);
    fn say_dec(&mut self, v: u32);
}

/// Which lanes of a word REX3 takes a display-bus transfer from on a little-endian CPU. The page leaves this unknown, so the
/// sequence finds it the way the NT driver does (`probe_lanes`) and uses the transfer's bytes first byte on top for both.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Lanes {
    /// The big-endian constants stand: the first byte of the transfer is bits 31:24.
    Fixed,
    /// The first byte of the transfer is bits 7:0.
    Numeric,
}

impl Lanes {
    const fn word(self, v: u32) -> u32 {
        match self {
            Lanes::Fixed => v,
            Lanes::Numeric => v.swap_bytes(),
        }
    }
}

/// Step 20 and the page's selection rule: the list from the board and Bt445 revisions, 0 for A, 1 for B and 2 for C.
pub const fn list_for(board_rev: u32, bt445_rev: u32) -> usize {
    if board_rev < 3 {
        0
    } else if board_rev >= 4 && bt445_rev >= 11 {
        2
    } else {
        1
    }
}

/// The Indigo2's board revision from the display-bus board register's bits 7:5 (step 18): 7 is revision 1, 0 is revision 2 and the
/// other values stand. Unknown: what the six other values mean.
pub const fn indigo2_board_rev(raw: u32) -> u32 {
    match raw {
        7 => 1,
        0 => 2,
        r => r,
    }
}

/// The list entry for a monitor ID (0 1024x768 at 70 Hz, 1 at 60, 2 1280x1024 at 60, 3 at 72, 4 at 76), or a flat panel's
/// (0x82, 0x83 at 5 and 6). An ID in the default group gives 1280 x 1024 at 60 Hz on an Indigo2, which never reads
/// `monitor`, and 1024 x 768 at 60 Hz on an Indy unless `monitor` says otherwise.
pub const fn entry_for(id: u32, board_rev: u32, monitor: Option<u8>, indigo2: bool) -> usize {
    // Index 4 is replaced by 3 on a board below revision 4.
    let fast = if board_rev < 4 { 3 } else { 4 };
    match id {
        0x82 => 5,
        0x83 => 6,
        6 => 0,
        10 | 12 | 13 => 2,
        9 => 3,
        1 | 2 | 11 => fast,
        _ if indigo2 => 2,
        _ => match monitor {
            Some(b'h' | b'H') => 2,
            Some(b'S') => fast,
            _ => 1,
        },
    }
}

/// A timing record, with its tables as flash offsets and halfword counts (the page's "Where the tables live").
#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub struct Timing {
    pub flags: u32,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub mhz: u32,
    pub frame: u32,
    pub frame_len: u32,
    pub line: u32,
    pub line_len: u32,
    pub clock: u32,
    pub chip: u32,
}

/// A pointer into the PROM through either alias, as a flash offset, when it lands in `lo..hi`.
const fn flash_ptr(p: u32, lo: u32, hi: u32) -> Option<u32> {
    let off = p & 0xf_ffff;
    if (p >> 20 == 0x9fc || p >> 20 == 0xbfc) && off >= lo && off < hi { Some(off) } else { None }
}

// No `memcpy` in the PROM build: inline so the record and result never move through memory.
/// The timing record at flash offset `rec` (0x24 bytes, big-endian); erased flash or a bad table pointer yields None.
#[inline(always)]
fn parse<H: Hw>(h: &mut H, t: &Tables, rec: u32) -> Option<Timing> {
    let w32 = |h: &mut H, o: u32| (0..4).fold(0u32, |a, i| a << 8 | u32::from(h.flash_byte(rec + o + i)));
    let w16 = |h: &mut H, o: u32| u32::from(be16(h, rec + o));
    let table = |h: &mut H, o: u32, len: u32| flash_ptr(w32(h, o), t.start, t.lists[0]).filter(|off| off + len <= t.lists[0]);
    let (frame_len, line_len) = (w16(h, 0x10), w16(h, 0x18));
    let timing = Timing {
        flags: w32(h, 0),
        width: w16(h, 4),
        height: w16(h, 6),
        hz: w16(h, 8),
        mhz: w16(h, 0xa),
        frame: table(h, 0x0c, 2 * frame_len)?,
        frame_len,
        line: table(h, 0x14, 2 * line_len)?,
        line_len,
        clock: table(h, 0x1c, 6)?,
        chip: table(h, 0x20, 7)?,
    };
    (timing.width != 0 && timing.height != 0 && timing.mhz != 0 && frame_len != 0 && line_len != 0).then_some(timing)
}

#[inline(always)]
fn read_timing<H: Hw>(h: &mut H, t: &Tables, list: usize, entry: usize) -> Result<Timing, Skip> {
    let at = t.lists[list] + 4 * entry as u32;
    let ptr = (0..4).fold(0u32, |a, i| a << 8 | u32::from(h.flash_byte(at + i)));
    let rec = flash_ptr(ptr, t.start, t.lists[0] - RECORD_BYTES + 1).ok_or(Skip::Tables)?;
    parse(h, t, rec).ok_or(Skip::Tables)
}

fn be16<H: Hw>(h: &mut H, off: u32) -> u16 {
    u16::from(h.flash_byte(off)) << 8 | u16::from(h.flash_byte(off + 1))
}

struct Newport<'a, H: Hw> {
    h: &'a mut H,
    lanes: Lanes,
    /// What REX3's CONFIG is loaded with: the PROM's RAM shadow of it.
    config: u32,
}

impl<H: Hw> Newport<'_, H> {
    fn set(&mut self, r: u32, v: u32) {
        self.h.rex_write(r, v)
    }
    fn go(&mut self, r: u32, v: u32) {
        self.h.rex_write(r | rex::GO, v)
    }
    fn get(&mut self, r: u32) -> u32 {
        self.h.rex_read(r)
    }

    /// Polls USER_STATUS (which a read does not disturb, unlike STATUS) until `mask` is clear.
    fn wait(&mut self, mask: u32, what: &'static str) -> Result<(), Skip> {
        // A hang guard only: a poll count ran out in 15 ms when a loaded host held an emulator's draw thread off.
        let t0 = self.h.mc_read(mc::RPSS_CTR);
        while self.h.mc_read(mc::RPSS_CTR).wrapping_sub(t0) < 1_000_000 * TICKS_PER_US {
            if self.get(rex::USER_STATUS) & mask == 0 {
                return Ok(());
            }
        }
        Err(Skip::Timeout(what))
    }
    fn back_idle(&mut self) -> Result<(), Skip> {
        self.wait(rex::BACK_BUSY, "display bus")
    }
    fn gfx_idle(&mut self) -> Result<(), Skip> {
        self.wait(rex::GFX_BUSY, "draw engine")
    }

    /// Microseconds, as the stock PROM's delay routine takes; counted in RPSS ticks.
    fn delay(&mut self, us: u32) {
        let t0 = self.h.mc_read(mc::RPSS_CTR);
        while self.h.mc_read(mc::RPSS_CTR).wrapping_sub(t0) < us * TICKS_PER_US {}
    }

    /// One display-bus write: `v` holds the transfer's bytes, first byte on top.
    fn dcb_write(&mut self, mode: u32, v: u32) {
        self.set(rex::DCBMODE, mode);
        let w = self.lanes.word(v);
        self.set(rex::DCBDATA0, w);
    }
    fn dcb_read(&mut self, mode: u32) -> u32 {
        self.set(rex::DCBMODE, mode);
        let w = self.get(rex::DCBDATA0);
        self.lanes.word(w)
    }

    /// Steps 11 to 13: CONFIG, a wait on STATUS (whose read the stock PROM makes here) and the XSTARTI test.
    fn probe_rex3(&mut self) -> bool {
        self.set(rex::CONFIG, self.config);
        let mut n = 0;
        while self.get(rex::STATUS) & 1 << 3 != 0 {
            n += 1;
            if n == 100_000 {
                return false;
            }
        }
        self.set(rex::XSTARTI, PROBE_WRITE);
        self.get(rex::XSTART) == PROBE_READ
    }

    /// A one-byte write of 0x5a to XMAP9's cursor colour-map MSB in each lane form: only the one REX3 takes sticks.
    fn probe_lanes(&mut self) -> Result<Lanes, Skip> {
        const PATTERN: u32 = 0x5a;
        let mut stuck = [0u32; 2];
        for (i, form) in [PATTERN, PATTERN << 24].into_iter().enumerate() {
            for v in [0, form] {
                self.back_idle()?;
                self.set(rex::DCBMODE, dcbmode::XMAP0_CURSOR_MSB_WRITE);
                self.set(rex::DCBDATA0, v);
            }
            self.back_idle()?;
            self.set(rex::DCBMODE, dcbmode::XMAP0_CURSOR_MSB_READ);
            stuck[i] = self.get(rex::DCBDATA0);
        }
        self.back_idle()?;
        self.set(rex::DCBMODE, dcbmode::XMAP0_CURSOR_MSB_WRITE);
        self.set(rex::DCBDATA0, 0);
        let numeric = stuck[0] & 0xff == PATTERN && stuck[1] & 0xff == 0;
        let fixed = stuck[1] >> 24 == PATTERN && stuck[0] >> 24 == 0;
        match (numeric, fixed) {
            (true, false) => Ok(Lanes::Numeric),
            (false, true) => Ok(Lanes::Fixed),
            _ => Err(Skip::Lanes),
        }
    }

    /// Bt445 register `reg` through the address register and the data port `crs_mode`.
    fn bt(&mut self, crs_mode: u32, reg: u32, v: u32) {
        self.dcb_write(dcbmode::BT_ADDR, reg << 24);
        self.dcb_write(crs_mode, v << 24);
    }
    fn bt_read(&mut self, reg: u32) -> u32 {
        self.dcb_write(dcbmode::BT_ADDR, reg << 24);
        self.dcb_read(dcbmode::BT_CTRL) >> 24
    }

    fn vc2(&mut self, idx: u32, v: u32) {
        self.dcb_write(dcbmode::VC2_WRITE, idx << 24 | (v & 0xffff) << 8);
    }
    fn vc2_read(&mut self, idx: u32) -> u32 {
        self.dcb_write(dcbmode::VC2_INDEX, idx << 24);
        self.dcb_read(dcbmode::VC2_READ) >> 16
    }

    /// Starts a VC2 RAM write at `addr`; `vc2_word` stores each halfword, with a wait for the bus every 16.
    fn vc2_ram(&mut self, addr: u32) -> Result<(), Skip> {
        self.back_idle()?;
        self.vc2(7, addr);
        self.back_idle()?;
        self.set(rex::DCBMODE, dcbmode::VC2_RAM);
        Ok(())
    }
    fn vc2_word(&mut self, i: u32, w: u32) -> Result<(), Skip> {
        if i != 0 && i % 16 == 0 {
            self.back_idle()?;
        }
        let v = self.lanes.word((w & 0xffff) << 16);
        self.set(rex::DCBDATA0, v);
        Ok(())
    }

    /// A table of the flash, a halfword at a time, into VC2 RAM at `addr`.
    fn vc2_table(&mut self, addr: u32, off: u32, halfwords: u32) -> Result<(), Skip> {
        self.vc2_ram(addr)?;
        let mut i = 0;
        while i < halfwords {
            let w = be16(self.h, off + 2 * i);
            self.vc2_word(i, u32::from(w))?;
            i += 1;
        }
        self.back_idle()
    }

    fn cmap_command(&mut self, v: u32) {
        self.dcb_write(dcbmode::CMAP_COMMAND, v << 24);
    }
    fn cmap_address(&mut self, a: u32) {
        self.dcb_write(dcbmode::CMAP_ADDR, a << 16);
    }
    fn cmap_rgb(&mut self, r: u32, g: u32, b: u32) {
        self.dcb_write(dcbmode::CMAP_RGB, r << 24 | g << 16 | b << 8);
    }

    /// Steps 34 to 46: the Bt445 and the pixel clock, with VC2 held in soft reset.
    fn clock(&mut self, t: &Timing, extra: u32) -> Result<(), Skip> {
        // The stock PROM's values; the newport page names each register from the Bt445 data sheet.
        self.vc2(0x1f, 0);
        self.bt(dcbmode::BT_CTRL, 6, 0x40);
        self.back_idle()?;
        for &(reg, v) in &[(0x0d, 0x20), (0x09, 0x00), (0x0e, 0x18), (0x0a, 0x82)] {
            self.bt(dcbmode::BT_SETUP, reg, v);
            self.back_idle()?;
        }
        // Registers 0 to 3, 8 to 0x0b, 0x10 to 0x13, 0x18 to 0x1b and 0x20 to 0x23, a wait after each four.
        static FORMAT: [(u32, u32); 20] = [
            (0x00, 0x07), (0x01, 0x08), (0x02, 0xff), (0x03, 0x00), (0x08, 0x0f), (0x09, 0x08), (0x0a, 0xff), (0x0b, 0x00),
            (0x10, 0x17), (0x11, 0x08), (0x12, 0xff), (0x13, 0x00), (0x18, 0x1c), (0x19, 0x04), (0x1a, 0x00), (0x1b, 0x00),
            (0x20, 0x1f), (0x21, 0x03), (0x22, 0x00), (0x23, 0x00),
        ];
        for (i, &(reg, v)) in FORMAT.iter().enumerate() {
            self.bt(dcbmode::BT_FORMAT, reg, v);
            if i % 4 == 3 {
                self.back_idle()?;
            }
        }
        let c0 = u32::from(be16(self.h, t.clock));
        let c1 = u32::from(be16(self.h, t.clock + 2));
        let c2 = u32::from(be16(self.h, t.clock + 4));
        self.bt(dcbmode::BT_SETUP, 5, c0);
        self.delay(100_000);
        self.bt(dcbmode::BT_SETUP, 5, c0);
        self.bt(dcbmode::BT_SETUP, 6, c1 | c2 << 6);
        self.delay(100_000);
        let v = t.mhz << c2;
        let word = (if v < 90 { 7 } else if v < 120 { 6 } else if v < 140 { 4 } else { 1 }) | extra;
        if word & 0x80 == 0 {
            // The clock chip at display-bus address 11 takes the seven bytes a bit at a time, byte 0 and bit 0 first; the last store
            // carries 2 more. The chip is an ICS1562; its bit fields are unknown.
            self.set(rex::DCBMODE, dcbmode::CLOCK_CHIP);
            let mut n = 0;
            while n < 56 {
                let byte = self.h.flash_byte(t.chip + n / 8);
                let bit = u32::from(byte >> (n % 8) & 1) | if n == 55 { 2 } else { 0 };
                let w = self.lanes.word(bit << 24);
                self.set(rex::DCBDATA0, w);
                n += 1;
            }
        }
        self.delay(100_000);
        self.bt(dcbmode::BT_SETUP, 7, word);
        self.delay(100_000);
        self.bt(dcbmode::BT_SETUP, 3, 1);
        self.back_idle()?;
        self.bt(dcbmode::BT_SETUP, 0x0b, 1);
        self.back_idle()?;
        self.delay(100_000);
        self.bt(dcbmode::BT_SETUP, 1, 0x00);
        self.back_idle()?;
        self.bt(dcbmode::BT_SETUP, 1, 0xc1);
        self.back_idle()?;
        self.bt(dcbmode::BT_SETUP, 8, 0x04);
        self.back_idle()?;
        self.vc2(0x1f, 1);
        Ok(())
    }

    /// Steps 47 to 55.
    fn vc2_tables(&mut self, t: &Timing, k: u32) -> Result<(), Skip> {
        self.vc2(0x1f, if t.mhz < 70 { 3 } else { 1 });
        self.vc2_table(0x000, t.line, t.line_len)?;
        self.vc2_table(0x400, t.frame, t.frame_len)?;
        self.vc2(0, 0x400);
        // The DID table: one 0x1000 a scanline and an end mark.
        self.vc2_ram(0x600)?;
        let mut i = 0;
        while i < t.height {
            self.vc2_word(i, 0x1000)?;
            i += 1;
        }
        self.vc2_word(i, 0xffff)?;
        self.back_idle()?;
        // Two words the stock PROM reads from its data: 0x0000 and 0xffe0.
        self.vc2_ram(0x1000)?;
        self.vc2_word(0, 0x0000)?;
        self.vc2_word(1, 0xffe0)?;
        self.back_idle()?;
        self.vc2(5, 0x600);
        self.vc2(6, (2 * k + t.width) << 5);
        self.vc2(0x10, 0x0004);
        self.back_idle()
    }

    /// Step 57: whether the frame buffer keeps 12-bit pixels, for a board whose colour map carries no depth bit.
    fn depth_probe(&mut self) -> Result<u32, Skip> {
        self.gfx_idle()?;
        self.set(rex::WRMASK, 0xfff);
        self.set(rex::XYSTARTI, 0);
        self.set(rex::XYENDI, 0x0001_0000);
        self.set(rex::DRAWMODE1, 0x3400_7291);
        self.set(rex::DRAWMODE0, 0x66);
        let pair = self.lanes.word(0x0abc_0def);
        self.go(rex::HOSTRW0, pair);
        self.gfx_idle()?;
        // The page names the read opcode but not its coordinates or address: these follow the NT driver's `probe::depth`.
        self.set(rex::XYSTARTI, 0);
        self.set(rex::XYENDI, 0x0001_0000);
        self.set(rex::DRAWMODE0, 0x65);
        let w = self.get(rex::HOSTRW0 | rex::GO);
        let back = self.lanes.word(w);
        self.gfx_idle()?;
        self.set(rex::CONFIG, self.config);
        Ok(if back & 0x0fff_0fff == 0x0abc_0def { 24 } else { 8 })
    }

    /// Steps 58 to 60.
    fn xmap(&mut self, t: &Timing, planes: u32, panel: bool) -> Result<(), Skip> {
        let (c0, c1) = if panel { (0xd5, 0xd7) } else if planes == 24 { (0x01, 0x03) } else { (0x05, 0x07) };
        self.dcb_write(dcbmode::XMAP0_CONFIG, c0 << 24);
        self.dcb_write(dcbmode::XMAP1_CONFIG, c1 << 24);
        self.dcb_write(dcbmode::XMAP_CURSOR_MSB, 0xe7 << 24);
        self.dcb_write(dcbmode::XMAP_POPUP_MSB, 0);
        let mode = if t.mhz >= 120 { dcbmode::XMAP_MODE_FAST } else if t.mhz >= 60 { dcbmode::XMAP_MODE_MID } else { dcbmode::XMAP_MODE_SLOW };
        let mut entry = 0;
        while entry < 32 {
            let mut n = 0;
            loop {
                self.back_idle()?;
                if self.dcb_read(dcbmode::XMAP0_FIFO) >> 24 & 3 == 2 {
                    break;
                }
                n += 1;
                if n == 400_000 {
                    return Err(Skip::Timeout("XMAP9 mode FIFO"));
                }
            }
            self.dcb_write(mode, entry << 24 | 0x400);
            entry += 1;
        }
        Ok(())
    }

    /// Steps 61 to 66.
    fn cmap(&mut self, cmap_rev: u32) -> Result<(), Skip> {
        if cmap_rev >= 2 {
            self.dcb_read(dcbmode::CMAP0_READ_END);
            self.dcb_read(dcbmode::CMAP1_READ_END);
        }
        self.cmap_command(7);
        self.cmap_address(0);
        self.cmap_rgb(0, 0, 0);
        self.cmap_command(3);
        let mut i = 0;
        while i < 0x300 {
            self.cmap_command(7);
            self.cmap_address(0x1d00 + i);
            self.cmap_rgb(i & 0xff, i & 0xff, i & 0xff);
            self.cmap_command(3);
            i += 1;
            if i % 16 == 0 {
                self.back_idle()?;
            }
            if i % 32 == 0 {
                // The colour map's FIFO half-full flag, status bit 3.
                let mut n = 0;
                while self.dcb_read(dcbmode::CMAP0_STATUS) >> 24 & 8 == 0 {
                    n += 1;
                    if n == 100_000 {
                        return Err(Skip::Timeout("colour map FIFO"));
                    }
                }
            }
        }
        self.dcb_write(dcbmode::BT_ADDR, 0);
        let mut i = 0;
        while i < 256 {
            self.dcb_write(dcbmode::BT_PALETTE, i << 24 | i << 16 | i << 8);
            i += 1;
            if i % 16 == 0 {
                self.back_idle()?;
            }
        }
        Ok(())
    }

    /// Steps 68 to 71: the REX3 draw state a clear and the first drawing assume.
    fn rex3_state(&mut self, k: u32) -> Result<(), Skip> {
        for r in [rex::LSMODE, 0x00c, 0x010, 0x014] {
            self.set(r, 0);
        }
        self.set(rex::COLORBACK, 0xdead_beef);
        self.set(rex::COLORVRAM, 0x00ff_ffff);
        for r in [rex::SMASK0X, rex::SMASK0Y, rex::XSAVE, rex::XYMOVE] {
            self.set(r, 0);
        }
        self.gfx_idle()?;
        let mut r = 0x118;
        while r <= 0x134 {
            self.set(r, if r == rex::BRESRNDINC2 { 0xff00_0000 } else { 0 });
            r += 4;
        }
        for r in [rex::COLORRED, rex::COLORGRN, rex::COLORBLUE, rex::COLORALPHA] {
            self.set(r, 0);
        }
        self.set(rex::WRMASK, 0xff);
        self.set(rex::XYWIN, 0x1000_1000 + (k << 16));
        self.set(rex::CLIPMODE, 0x0000_1e00);
        self.set(rex::TOPSCAN, 0x0000_03ff);
        Ok(())
    }

    /// Steps 72 to 80: blank, clear the control, pop-up, overlay and colour planes, unblank.
    fn clears(&mut self, height: u32, planes: u32) -> Result<(), Skip> {
        let v = self.vc2_read(0x10);
        self.vc2(0x10, v & !0x02);
        self.back_idle()?;
        let win = self.get(rex::XYWIN);
        self.set(rex::XYWIN, 0x1000_1000);
        self.set(rex::DRAWMODE0, 0x0326);
        let clear = |n: &mut Self, mask: u32, mode1: u32, colour: bool| -> Result<(), Skip> {
            n.set(rex::WRMASK, mask);
            n.set(rex::DRAWMODE1, mode1);
            if colour {
                n.set(rex::COLORI, 0);
            }
            n.set(rex::XYSTARTI, 0);
            n.go(rex::XYENDI, 0x053f_0000 | height);
            n.gfx_idle()
        };
        clear(self, 0x33, 0x3000_710e, true)?;
        clear(self, 0xcc, 0x3000_710d, false)?;
        if planes == 24 {
            clear(self, 0xff_ff00, 0x3000_710c, false)?;
            clear(self, 0xff_ffff, 0x3000_7319, true)?;
        } else {
            clear(self, 0xff, 0x3000_7109, true)?;
        }
        self.set(rex::DRAWMODE1, 0x3000_7109);
        self.set(rex::XYWIN, win);
        self.back_idle()?;
        let v = self.vc2_read(0x10);
        self.vc2(0x10, v | 0x02);
        Ok(())
    }

    /// Steps 83 to 85: the cursor's three colours at colour map entries 0x1ce0 to 0x1ce2, black, red and white.
    fn cursor_colours(&mut self) {
        self.cmap_command(7);
        self.cmap_address(0x1ce0);
        self.cmap_rgb(0, 0, 0);
        self.cmap_rgb(0xff, 0, 0);
        self.cmap_rgb(0xff, 0xff, 0xff);
        self.cmap_command(3);
    }
}

/// Step 3: the graphics reset pulse. The memory controller's bring-up leaves the bit clear, which holds the board in reset.
fn reset_pulse<H: Hw>(h: &mut H) {
    let v = h.mc_read(mc::CPUCTRL0);
    h.mc_write(mc::CPUCTRL0, v & !GFX_RESET_N);
    h.mc_read(mc::CPUCTRL0);
    let t0 = h.mc_read(mc::RPSS_CTR);
    while h.mc_read(mc::RPSS_CTR).wrapping_sub(t0) < 5 * TICKS_PER_US {}
    h.mc_write(mc::CPUCTRL0, v | GFX_RESET_N);
    h.mc_read(mc::CPUCTRL0);
}

/// The Indigo2 slot's reset line, pulsed low for `low_us` and released: a read-modify-write of one `PORT_CONFIG` bit (chips
/// `graphics-reset-and-retrace-latch.md`; the PROM's delays are in the unit its routine's arithmetic suggests, inferred microseconds).
fn slot_reset<H: Hw>(n: &mut Newport<'_, H>) {
    let v = n.h.port_config();
    n.h.set_port_config(v & !PCON_SG_RESET_N);
    n.delay(5);
    let v = n.h.port_config();
    n.h.set_port_config(v | PCON_SG_RESET_N);
}

/// Before the board is probed, the PROM clears the retrace latch of both slots with one low and high pair, on a board whose system ID
/// bits 7:5 are not 001, which asks for the discrete interrupt controller (`0xbfc1a810`; which retail boards read 001 is unknown).
fn clear_retrace_latch<H: Hw>(h: &mut H, sysid: u8) {
    if sysid >> 5 == 1 {
        return;
    }
    let v = h.port_config();
    h.set_port_config(v & !PCON_CLR_RETRACE_N);
    let v = h.port_config();
    h.set_port_config(v | PCON_CLR_RETRACE_N);
}

/// The whole sequence for the board at the first REX3 address. `monitor` is the PROM's `monitor` variable's first character, which an
/// Indigo2's PROM does not read. An Indigo2 differs in four places (the page's "IP22 Rev E against IP24 Rev B10" and steps 7, 18, 19, 23
/// and 39): the slot reset through `PORT_CONFIG`, REX3's CONFIG, the board register at display-bus address 10 that gives the board
/// revision, and the timing tables of its own image.
#[inline(always)]
pub fn bring_up<H: Hw>(h: &mut H, monitor: Option<u8>) -> Result<Done, Skip> {
    reset_pulse(h);
    let sysid = h.ioc_id();
    let indigo2 = sysid & 1 != 0;
    let tables = if indigo2 { &INDIGO2_TABLES } else { &INDY_TABLES };
    let mut n = Newport { h, lanes: Lanes::Fixed, config: if indigo2 { CONFIG_INDIGO2 } else { CONFIG } };
    if indigo2 {
        slot_reset(&mut n);
        clear_retrace_latch(n.h, sysid);
    }
    let arb = n.h.mc_read(mc::GIO64_ARB);
    n.h.mc_write(mc::GIO64_ARB, arb & !ARB_WIDTH);
    if !n.probe_rex3() {
        n.h.mc_write(mc::GIO64_ARB, arb);
        return Err(Skip::Absent);
    }
    n.lanes = n.probe_lanes()?;

    // On an Indigo2, the per-board entry: the slot reset again, then the board register read for its bits 7:5, written 4 and, after a
    // wait, 7.
    let indigo2_rev = if indigo2 {
        slot_reset(&mut n);
        n.delay(20_000);
        let raw = n.dcb_read(dcbmode::BOARD) >> 29 & 7;
        n.dcb_write(dcbmode::BOARD, 4 << 24);
        n.delay(10_000);
        n.dcb_write(dcbmode::BOARD, 7 << 24);
        Some(raw)
    } else {
        None
    };

    // Steps 15 to 22: the board, its depth bit and its monitor.
    n.back_idle()?;
    let bt_rev = n.bt_read(1) >> 4;
    n.back_idle()?;
    let cmap0 = n.dcb_read(dcbmode::CMAP0_REV) >> 24;
    let board_rev = match indigo2_rev {
        Some(raw) => indigo2_board_rev(raw),
        None => cmap0 >> 4 & 7,
    };
    n.back_idle()?;
    let cmap1 = n.dcb_read(dcbmode::CMAP1_REV) >> 24;
    // Step 21 on the Indy; the Indigo2's panel probe is not traced.
    let panel = if indigo2 { None } else { n.panel_id() };
    let id = panel.map_or(cmap1 >> 4 & 0xf, u32::from);
    let cmap_rev = (cmap0 & 7).min(cmap1 & 7);
    let t = read_timing(n.h, tables, list_for(board_rev, bt_rev), entry_for(id, board_rev, monitor, indigo2))?;
    // An Indigo2's depth always comes from the probe; an Indy board of revision 2 or later says it in its colour map.
    let mut planes = if !indigo2 && board_rev >= 2 { if cmap0 & 0x80 != 0 { 8 } else { 24 } } else { 0 };
    let k = (t.flags & 0xe0) >> 4;

    // Steps 23 to 25, then 29 to 46.
    n.delay(100_000);
    let clock_bit = match indigo2_rev {
        Some(raw) => raw == 7,
        None => board_rev == 0 || board_rev >= 6,
    };
    let word = 5 | if clock_bit { 0x80 } else { 0 };
    n.bt(dcbmode::BT_SETUP, 7, word);
    n.vc2(0x1f, 1);
    n.vc2(0x10, 0);
    n.clock(&t, if clock_bit { 0x80 } else { 0 })?;
    n.vc2_tables(&t, k)?;
    if panel.is_some() && !n.panel_power_up() {
        n.h.say("\nNewport: the flat panel did not take its power-up\n");
    }
    if planes == 0 {
        planes = n.depth_probe()?;
    }
    n.xmap(&t, planes, panel.is_some())?;
    n.cmap(cmap_rev)?;
    let v = n.vc2_read(0x10);
    n.vc2(0x10, v | 0x9b);
    n.rex3_state(k)?;
    n.clears(t.height, planes)?;
    n.cursor_colours();
    n.back_idle()?;
    Ok(Done { id, width: t.width, height: t.height, hz: t.hz, planes })
}

/// Brings the board up and says what happened on the console.
pub fn init<H: Hw>(h: &mut H, monitor: Option<u8>) {
    match bring_up(h, monitor) {
        Ok(d) => {
            h.say("\nNewport: monitor ID ");
            h.say_dec(d.id);
            h.say(", ");
            h.say_dec(d.width);
            h.say(" x ");
            h.say_dec(d.height);
            h.say(" at ");
            h.say_dec(d.hz);
            h.say(" Hz, ");
            h.say_dec(d.planes);
            h.say(" planes\n");
        }
        Err(Skip::Absent) => h.say("\nNewport: no REX3 at the first board's address, video not set up\n"),
        Err(Skip::Lanes) => h.say("\nNewport: the display bus's byte lanes are not known, video not set up\n"),
        Err(Skip::Tables) => h.say("\nNewport: no timing tables in the flash (mkflash.py takes them from the stock PROM image), video not set up\n"),
        Err(Skip::Timeout(what)) => {
            h.say("\nNewport: ");
            h.say(what);
            h.say(" did not go idle, video set-up stopped\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::string::String;
    use std::vec::Vec;

    /// A flash with the page's layout and 19 records, each tagged with a distinct refresh rate (`hz`), and the three lists pointing at
    /// them as the page's table has it: A, B and C each have five full-size entries and share the two panel records (A and B).
    struct Flash {
        bytes: BTreeMap<u32, u8>,
        say: String,
        tables: Tables,
        entries: usize,
    }

    /// The record tag of list `l` (0 A, 1 B, 2 C) entry `e`: 100 + 10 l + e, but the panel entries of A and B are the same record.
    fn tag(l: usize, e: usize) -> u32 {
        if (e == 5 || e == 6) && l < 2 { 100 + 10 + e as u32 } else { 100 + 10 * l as u32 + e as u32 }
    }

    impl Flash {
        fn new() -> Flash {
            Flash::with(INDY_TABLES, 7)
        }

        /// An Indigo2's: the same records in lists of six.
        fn indigo2() -> Flash {
            Flash::with(INDIGO2_TABLES, 6)
        }

        fn with(tables: Tables, entries: usize) -> Flash {
            let mut f = Flash { bytes: BTreeMap::new(), say: String::new(), tables, entries };
            let mut at = tables.start;
            let mut place = std::collections::BTreeMap::new();
            for l in 0..3 {
                for e in 0..entries {
                    let t = tag(l, e);
                    if place.contains_key(&t) {
                        continue;
                    }
                    // A clock block, the chip bytes, the two tables, then the record.
                    let (clock, chip, frame, line, rec) = (at, at + 8, at + 16, at + 24, at + 32);
                    let ptr = |o: u32| 0x9fc0_0000 + o;
                    let mut r = [0u8; 0x24];
                    r[0..4].copy_from_slice(&(0x20u32 * (l as u32 + 1)).to_be_bytes());
                    r[4..6].copy_from_slice(&1280u16.to_be_bytes());
                    r[6..8].copy_from_slice(&1024u16.to_be_bytes());
                    r[8..10].copy_from_slice(&(t as u16).to_be_bytes());
                    r[10..12].copy_from_slice(&100u16.to_be_bytes());
                    r[12..16].copy_from_slice(&ptr(frame).to_be_bytes());
                    r[16..18].copy_from_slice(&2u16.to_be_bytes());
                    r[20..24].copy_from_slice(&ptr(line).to_be_bytes());
                    r[24..26].copy_from_slice(&2u16.to_be_bytes());
                    r[28..32].copy_from_slice(&ptr(clock).to_be_bytes());
                    r[32..36].copy_from_slice(&ptr(chip).to_be_bytes());
                    for (i, b) in r.iter().enumerate() {
                        f.bytes.insert(rec + i as u32, *b);
                    }
                    place.insert(t, rec);
                    at += 32 + 0x24;
                    at = (at + 7) & !7;
                }
            }
            assert!(at <= tables.lists[0], "the synthetic records fit before the lists");
            for l in 0..3 {
                for e in 0..entries {
                    let p = 0x9fc0_0000 + place[&tag(l, e)];
                    for (i, b) in p.to_be_bytes().iter().enumerate() {
                        f.bytes.insert(tables.lists[l] + 4 * e as u32 + i as u32, *b);
                    }
                }
            }
            f
        }
    }

    impl Hw for Flash {
        fn mc_read(&mut self, _: u32) -> u32 { 0 }
        fn mc_write(&mut self, _: u32, _: u32) {}
        fn ioc_id(&mut self) -> u8 { 0 }
        fn port_config(&mut self) -> u8 { 0 }
        fn set_port_config(&mut self, _: u8) {}
        fn rex_read(&mut self, _: u32) -> u32 { 0 }
        fn rex_write(&mut self, _: u32, _: u32) {}
        fn flash_byte(&mut self, off: u32) -> u8 { *self.bytes.get(&off).unwrap_or(&0xff) }
        fn say(&mut self, t: &str) { self.say.push_str(t) }
        fn say_hex(&mut self, _: u32) {}
        fn say_dec(&mut self, _: u32) {}
    }

    /// A draw engine that stays busy for `busy` status reads; the MC's counter moves one tick (100 ns) per read.
    struct SlowEngine {
        busy: u32,
        ticks: u32,
    }

    impl Hw for SlowEngine {
        fn mc_read(&mut self, _: u32) -> u32 {
            self.ticks += 1;
            self.ticks
        }
        fn mc_write(&mut self, _: u32, _: u32) {}
        fn ioc_id(&mut self) -> u8 { 0 }
        fn port_config(&mut self) -> u8 { 0 }
        fn set_port_config(&mut self, _: u8) {}
        fn rex_read(&mut self, _: u32) -> u32 {
            let busy = self.busy > 0;
            self.busy = self.busy.saturating_sub(1);
            if busy { rex::GFX_BUSY } else { 0 }
        }
        fn rex_write(&mut self, _: u32, _: u32) {}
        fn flash_byte(&mut self, _: u32) -> u8 { 0xff }
        fn say(&mut self, _: &str) {}
        fn say_hex(&mut self, _: u32) {}
        fn say_dec(&mut self, _: u32) {}
    }

    fn gfx_idle_after(busy: u32) -> Result<(), Skip> {
        let mut h = SlowEngine { busy, ticks: 0 };
        Newport { h: &mut h, lanes: Lanes::Fixed, config: CONFIG }.gfx_idle()
    }

    #[test]
    fn a_wait_for_the_draw_engine_is_bounded_by_time_and_not_by_polls() {
        // A loaded host can hold an emulator's draw thread off for longer than any poll count takes.
        assert_eq!(gfx_idle_after(1_000_000), Ok(()));
        assert_eq!(gfx_idle_after(u32::MAX), Err(Skip::Timeout("draw engine")));
    }

    /// The record the page's rule picks for a board revision, Bt445 revision and monitor ID, as the list and entry it names.
    fn pick(board_rev: u32, bt445_rev: u32, id: u32, monitor: Option<u8>) -> Result<u32, Skip> {
        let mut f = Flash::new();
        let t = read_timing(&mut f, &INDY_TABLES, list_for(board_rev, bt445_rev), entry_for(id, board_rev, monitor, false))?;
        Ok(t.hz)
    }

    /// The same for an Indigo2 board, whose revision comes from the board register's bits 7:5 and whose PROM never reads `monitor`.
    fn pick_indigo2(raw: u32, bt445_rev: u32, id: u32) -> Result<u32, Skip> {
        let mut f = Flash::indigo2();
        let board_rev = indigo2_board_rev(raw);
        let t = read_timing(&mut f, &INDIGO2_TABLES, list_for(board_rev, bt445_rev), entry_for(id, board_rev, None, true))?;
        Ok(t.hz)
    }

    const A: u32 = 100;
    const B: u32 = 110;
    const C: u32 = 120;

    #[test]
    fn the_list_follows_the_board_revision_and_then_the_bt445_revision() {
        let lists: Vec<_> = [(0, 0), (2, 15), (3, 0), (3, 15), (4, 10), (4, 11), (7, 11), (7, 0)].iter().map(|&(b, t)| list_for(b, t)).collect();
        assert_eq!(lists, [0, 0, 1, 1, 1, 2, 2, 1]);
    }

    #[test]
    fn each_monitor_id_picks_its_entry_of_the_list() {
        // The simulated Newport of iris: board revision 0, Bt445 revision 10, monitor ID 10 is 1280 x 1024 at 60 Hz in list A.
        assert_eq!(pick(0, 10, 10, None), Ok(A + 2));
        for (id, entry) in [(6, 0), (10, 2), (12, 2), (13, 2), (9, 3), (1, 4), (2, 4), (11, 4)] {
            assert_eq!(pick(4, 11, id, None), Ok(C + entry), "list C, ID {id}");
            assert_eq!(pick(3, 0, id, None), Ok(B + if entry == 4 { 3 } else { entry }), "list B, ID {id}");
        }
        for id in [0, 3, 4, 5, 7, 8, 14, 15, 16, 0x40, 0x81, 0xff] {
            assert_eq!((pick(0, 0, id, None), pick(4, 10, id, None), pick(5, 11, id, None)), (Ok(A + 1), Ok(B + 1), Ok(C + 1)), "ID {id}");
        }
    }

    #[test]
    fn the_76_hz_entry_gives_way_to_72_below_board_revision_4() {
        assert_eq!(pick(2, 0, 1, None), Ok(A + 3));
        assert_eq!(pick(3, 0, 11, None), Ok(B + 3));
        assert_eq!(pick(4, 10, 2, None), Ok(B + 4));
        assert_eq!(pick(4, 11, 2, None), Ok(C + 4));
    }

    #[test]
    fn the_monitor_variable_counts_only_for_an_id_in_the_default_group() {
        assert_eq!(pick(4, 11, 0, Some(b'h')), Ok(C + 2));
        assert_eq!(pick(4, 11, 0, Some(b'H')), Ok(C + 2));
        assert_eq!(pick(4, 11, 0, Some(b'S')), Ok(C + 4));
        assert_eq!(pick(3, 0, 0, Some(b'S')), Ok(B + 3));
        assert_eq!(pick(4, 11, 0, Some(b'x')), Ok(C + 1));
        assert_eq!(pick(4, 11, 6, Some(b'h')), Ok(C), "ID 6 is not in the default group");
    }

    #[test]
    fn a_flat_panel_takes_the_lists_panel_entries() {
        assert_eq!((pick(4, 11, 0x82, None), pick(4, 11, 0x83, None)), (Ok(C + 5), Ok(C + 6)));
        // Lists A and B share their panel records.
        assert_eq!((pick(0, 0, 0x82, Some(b'h')), pick(3, 0, 0x83, None)), (Ok(B + 5), Ok(B + 6)));
    }

    #[test]
    fn erased_flash_has_no_tables() {
        let mut f = Flash::new();
        f.bytes.clear();
        assert_eq!(read_timing(&mut f, &INDY_TABLES, 0, 2), Err(Skip::Tables));
    }

    #[test]
    fn a_pointer_outside_the_copied_blocks_is_refused() {
        let mut f = Flash::new();
        // The list's entry 2 now points a few pages below the blocks.
        f.bytes.insert(LISTS[0] + 8 + 2, 0x4e);
        assert_eq!(read_timing(&mut f, &INDY_TABLES, 0, 2), Err(Skip::Tables));
    }

    #[test]
    fn a_record_is_read_as_the_page_lays_it_out() {
        let mut f = Flash::new();
        let t = read_timing(&mut f, &INDY_TABLES, 1, 2).unwrap();
        assert_eq!((t.flags, t.width, t.height, t.hz, t.mhz, t.frame_len, t.line_len), (0x40, 1280, 1024, 112, 100, 2, 2));
        assert!(t.frame >= TABLES_START && t.line > t.frame && t.chip > t.clock);
    }

    #[test]
    fn an_indigo2s_board_revision_comes_from_its_board_register() {
        assert_eq!([7, 0, 1, 2, 3, 6].map(indigo2_board_rev), [1, 2, 1, 2, 3, 6]);
    }

    #[test]
    fn an_indigo2_defaults_to_1280_by_1024_at_60_hz_and_never_reads_monitor() {
        // Raw 0 is revision 2, so list A, whatever the Bt445 revision; ID 0 is in the default group.
        assert_eq!(pick_indigo2(0, 10, 0), Ok(A + 2));
        assert_eq!(pick_indigo2(0, 10, 0xf), Ok(A + 2));
        // The IDs with an entry of their own still pick it.
        assert_eq!([6, 9, 1, 12].map(|id| pick_indigo2(0, 10, id)), [Ok(A), Ok(A + 3), Ok(A + 3), Ok(A + 2)]);
        // The same ID on an Indy, with no `monitor`, is 1024 x 768 at 60 Hz.
        assert_eq!(pick(2, 10, 0, None), Ok(A + 1));
        // Revision 3 and up take lists B and C as on an Indy.
        assert_eq!((pick_indigo2(3, 0, 0), pick_indigo2(4, 11, 0)), (Ok(B + 2), Ok(C + 2)));
    }

    #[test]
    fn an_indigo2s_tables_are_the_rev_e_images() {
        let mut f = Flash::indigo2();
        assert!(INDIGO2_TABLES.start < INDIGO2_TABLES.lists[0] && INDIGO2_TABLES.lists[2] + 24 == INDIGO2_TABLES.end);
        let t = read_timing(&mut f, &INDIGO2_TABLES, 1, 2).unwrap();
        assert_eq!((t.hz, t.width), (112, 1280));
        assert!(t.frame >= INDIGO2_TABLES.start && t.chip < INDIGO2_TABLES.lists[0]);
        // An Indy's offsets read nothing of an Indigo2's flash.
        assert_eq!(read_timing(&mut f, &INDY_TABLES, 0, 2), Err(Skip::Tables));
    }

    #[test]
    fn the_stock_tables_of_either_board_are_the_ones_the_one_image_flash_keeps_as_stored() {
        for t in [INDY_TABLES, INDIGO2_TABLES] {
            assert!(in_stock_tables(t.start) && in_stock_tables(t.end - 1));
            assert!(!in_stock_tables(t.start - 1) && !in_stock_tables(t.end));
        }
    }

    #[test]
    fn an_indigo2s_config_shadow_is_the_pages_0x2c004() {
        assert_eq!((CONFIG, CONFIG_INDIGO2), (0x2_0000, 0x2_c004));
    }
}
