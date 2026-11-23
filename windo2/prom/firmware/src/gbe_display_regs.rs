//! Addresses and register fields of the O2's display path: the GBE controller, the part of
//! CRIME's rendering engine that fills rectangles, and the tile tables between them. Names follow
//! the public Linux gbefb and NetBSD crmfb drivers where those name a register.

use crate::regs::CRIME_BASE;

/// CRIME's rendering engine and the GBE controller, in KSEG1.
pub const RE_BASE: u32 = 0xb500_0000;
pub const GBE_BASE: u32 = 0xb600_0000;

/// The ID word the display bring-up tests in CRIME (low word at +4) before touching anything.
pub const CRIME_ID_LOW: u32 = CRIME_BASE + 4;
pub const CRIME_ID_EXPECTED: u32 = 0xa1;

/// MACE ISA ring word whose bit 1 is the console jumper.
pub const CONSOLE_JUMPER: u32 = 0xbf31_000c;
pub const CONSOLE_JUMPER_BIT: u32 = 2;

// GBE registers (offsets from `GBE_BASE`).
pub const GBE_CTRLSTAT: u32 = 0x0;
pub const GBE_DOTCLOCK: u32 = 0x4;
pub const GBE_VT_XY: u32 = 0x1_0000;
pub const GBE_VT_XYMAX: u32 = 0x1_0004;
pub const GBE_VT_VSYNC: u32 = 0x1_0008;
pub const GBE_VT_HSYNC: u32 = 0x1_000c;
pub const GBE_VT_VBLANK: u32 = 0x1_0010;
pub const GBE_VT_HBLANK: u32 = 0x1_0014;
pub const GBE_VT_FLAGS: u32 = 0x1_0018;
pub const GBE_FP_HDRV: u32 = 0x1_0028;
pub const GBE_FP_VDRV: u32 = 0x1_002c;
pub const GBE_FP_DE: u32 = 0x1_0030;
pub const GBE_VT_HPIX_EN: u32 = 0x1_0034;
pub const GBE_VT_VPIX_EN: u32 = 0x1_0038;
pub const GBE_VT_HCMAP: u32 = 0x1_003c;
pub const GBE_VT_VCMAP: u32 = 0x1_0040;
pub const GBE_DID_START_XY: u32 = 0x1_0044;
pub const GBE_CRS_START_XY: u32 = 0x1_0048;
pub const GBE_VC_START_XY: u32 = 0x1_004c;
pub const GBE_OVR_WIDTH_TILE: u32 = 0x2_0000;
pub const GBE_OVR_INHWCTRL: u32 = 0x2_0004;
pub const GBE_OVR_CONTROL: u32 = 0x2_0008;
pub const GBE_FRM_SIZE_TILE: u32 = 0x3_0000;
pub const GBE_FRM_SIZE_PIXEL: u32 = 0x3_0004;
pub const GBE_FRM_INHWCTRL: u32 = 0x3_0008;
pub const GBE_FRM_CONTROL: u32 = 0x3_000c;
pub const GBE_DID_INHWCTRL: u32 = 0x4_0000;
pub const GBE_DID_CONTROL: u32 = 0x4_0004;
/// Eight lines of four mode registers, each set to 3.
pub const GBE_MODE_REGS: u32 = 0x4_8000;
pub const GBE_MODE_REG_COUNT: u32 = 32;
pub const GBE_CMAP: u32 = 0x5_0000;
pub const GBE_CMAP_FIFO: u32 = 0x5_8000;
pub const GBE_GMAP: u32 = 0x6_0000;
pub const GBE_GMAP_ENTRIES: u32 = 256;
pub const GBE_CRS_POS: u32 = 0x7_0000;
pub const GBE_CRS_CTL: u32 = 0x7_0004;
pub const GBE_CRS_CMAP: u32 = 0x7_0008;
pub const GBE_CRS_GLYPH: u32 = 0x7_8000;
pub const GBE_CRS_GLYPH_WORDS: u32 = 64;

// CTRLSTAT values and fields.
/// Power-on value: PLL selected, nothing running.
pub const CTRL_RESET: u32 = 0x020a_a000;
/// Dot clock running.
pub const CTRL_RUNNING: u32 = 0x300a_a000;
/// The same without the two run bits (the panel-off form).
pub const CTRL_STOPPED: u32 = 0x000a_a000;
/// Bits that say whether the controller has been set up and started.
pub const CTRL_STATE_MASK: u32 = 0x300a_a000;
pub const CTRL_BIT_REVISION_MASK: u32 = 0xf;
/// Stock's two ways to tell that a bring-up wrote the controller before.
pub const VT_FREEZE: u32 = 0x8000_0000;
/// Test pattern the reset-war probe writes into the cursor glyph RAM.
pub const RESET_WAR_PATTERN: u32 = 0xdead_beef;

// Rendering engine registers (offsets from `RE_BASE`).
/// Read for its low bit when an EDID picks the timing (the interface buffer's odd/even line).
pub const RE_IBUF_SELECT: u32 = 0x400;
pub const RE_IBUF_CONTROL: u32 = 0x408;
pub const RE_TLB_A: u32 = 0x1000;
pub const RE_TLB_B: u32 = 0x1200;
pub const RE_TLB_C: u32 = 0x1400;
pub const RE_TLB_ENTRIES_PER_ROW: u32 = 16;
pub const RE_PIPE_NULL_A: u32 = 0x2000;
pub const RE_PIPE_NULL_B: u32 = 0x2008;
pub const RE_MODE: u32 = 0x2018;
pub const RE_PRIM_MODE: u32 = 0x2060;
pub const RE_VERTEX0: u32 = 0x2070;
pub const RE_VERTEX1: u32 = 0x2074;
pub const RE_SRC_OFFSET: u32 = 0x20a8;
pub const RE_SRC_OFFSET2: u32 = 0x20ac;
pub const RE_VERTEX2_START: u32 = 0x20a0 | 0x800;
pub const RE_STIPPLE_MODE: u32 = 0x20c0;
pub const RE_STIPPLE_PATTERN: u32 = 0x20c4;
pub const RE_FOREGROUND: u32 = 0x20d0;
pub const RE_PLANE_MASK_A: u32 = 0x21b0;
pub const RE_PLANE_MASK_B: u32 = 0x21b8;
pub const RE_START_DRAW: u32 = 0x21f0 | 0x800;
pub const RE_FLUSH: u32 = 0x21f8;
pub const RE_BG_FILL: u32 = 0x3018;
pub const RE_STATUS: u32 = 0x4000;

/// Frame-buffer TLB rows: each row of tile pointers takes four 64-bit entries.
pub const RE_TLB_ROW_ENTRIES: u32 = 4;
/// The queue-depth field of RE_STATUS the draw routines wait on, and the depth at which they go on.
pub const RE_STATUS_DEPTH_SHIFT: u32 = 18;
pub const RE_STATUS_DEPTH_MASK: u32 = 0x7f;
pub const RE_QUEUE_LIMIT: i32 = 10;

// The frame buffer's tile list: 16-bit tile numbers in RAM, and the first tile.
/// Uncached view of the tile list the GBE reads (physical 0x00d60000).
pub const TILE_LIST_VIRT: u32 = 0xa0d6_0000;
pub const TILE_LIST_PHYS: u32 = 0x00d6_0000;
/// The first frame-buffer tile as a bus address; every tile is 64 KiB.
pub const TILE_FIRST: u32 = 0x00d7_0000;
/// The tile that pads a row out to four, as a TLB entry.
pub const TILE_PAD_ENTRY: u32 = 0x80d5;
pub const TLB_VALID: u64 = 0x8000_8000_8000_8000;
/// GBE FRM_CONTROL: the tile list's address with the DMA-enable bit.
pub const FRM_LIST: u32 = 0x00d6_0000;
pub const FRM_LIST_ENABLE: u32 = 0x00d6_0001;

/// Display colour-map FIFO fill bits and the CRM revision that changes which level is waited for.
pub const CMAP_FIFO_FILL_MASK: u32 = 0x3f;

// Flat-panel identity codes `crime_i2c_fp_probe` returns.
pub const PANEL_CORONA: u8 = 0x82;
pub const PANEL_ICHIBAN: u8 = 0x83;
pub const PANEL_7OF9: u8 = 0x84;

/// The cursor glyph's 32 words in the stock image: a picture, read at build time.
pub const CURSOR_GLYPH: u32 = 0x8105_87b0;

// Names of the variables the bring-up reads.
pub const VAR_CONSOLE: &[u8] = b"console\0";
pub const VAR_MONITOR: &[u8] = b"monitor\0";
pub const VAR_NO_GBE_RESET_WAR: &[u8] = b"no_gbe_reset_war\0";
pub const CRM_LABEL: &[u8] = b"CRM\0";

/// The hardware cursor's position register, in the controller block.
pub const GBE_CURSOR_POSITION: u32 = 0x7_0000;

/// Values the display operations load into the rendering engine's mode registers (stock's, unnamed there).
pub const RE_MASK_ALL: u32 = 0xffff_ffff;
pub const RE_PRIM_MODE_A: u32 = 0x0302_0000;
pub const RE_PRIM_MODE_B: u32 = 0x0303_0000;
pub const RE_PRIM_MODE_C: u32 = 0x0300_0000;
pub const RE_PRIM_MODE_D: u32 = 0x0301_0000;
pub const RE_PRIM_MODE_E: u32 = 0x0100_0020;
pub const RE_STIPPLE_ON: u32 = 0x101f_0000;
pub const RE_STIPPLE_OFF: u32 = 0x001f_0000;
pub const RE_MODE_DEFAULT: u32 = 0x0020_02f8;
/// The cursor colour-map words, the DID control bit the quiesce clears, and the cursor row field.
pub const CRS_CMAP_WORD0: u32 = 0xffff_ff00;
pub const CRS_CMAP_WORD1: u32 = 0xff00_0000;
pub const DID_CONTROL_BIT16: u32 = 0x1_0000;
pub const CURSOR_Y_MASK: u32 = 0x0fff_0000;
