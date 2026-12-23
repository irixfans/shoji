//! What a driver sets up on a board no PROM started, for the desktop: the sequence the public driver runs in its HQ4
//! set-up (OpenBSD `impact.c` `impact_setup` and `impactreg.h` at `2df91d80c104`), a software expectation on a real board.
//! It sets no video timing: a board that needs it (a cold real one) is not started here.
use cmd_core::{Accounting, Error, Stall, Timeout};
use mgras_defs::mgras::{
    HQ_CTXSW_START_OFFSET, HQ_CTXSW_START_VALUE, HQ_CTXSW_WAIT_MASK, HQ_CTXSW_WAIT_OFFSET, HQ_FIFO_CTL0_OFFSET, HQ_FIFO_CTL2_OFFSET, HQ_FIFO_CTL3_OFFSET,
    HQ_FIFO_LOWATER_OFFSET, HQ_INTR_PENDING_CLEAR_OFFSET, HQ_INTR_SRC_CTX_ACK1, HQ_INTR_SRC_CTX_ACK2, HQ_INTR_STATUS_OFFSET, PP1_SELECT_ADDR,
    RSS_RE_SELECT_PIO_ADDR, VC3_REG_CURS_CONTROL, VC3_REG_DISPLAY_CONTROL, WINDOW_MODE_MAIN_ADDR, XMAP_INDEX_ADDR,
};
use mgras_defs::mgras::pp1_config;
use mgras_defs::re4;
use mmio::{Io, Lane};

use crate::fifo::Fifo;
use crate::layout::Host;
use crate::packet::packet;

/// The HQ4 FIFO threshold words the public driver writes, as offset and value: command high water, low water and delay,
/// then the data FIFO's.
pub const FIFO_THRESHOLDS: [(u32, u32); 6] = [
    (HQ_FIFO_CTL0_OFFSET, 0x47),
    (HQ_FIFO_LOWATER_OFFSET, 0x14),
    (HQ_FIFO_CTL2_OFFSET, 0x64),
    (HQ_FIFO_CTL3_OFFSET, 0x40),
    (0x40028, 0x10),
    (0x40030, 0),
];

/// The VC3's index-and-data port: register number in bits 31:24, data in 23:8. The public driver writes the cursor
/// control register with 0x0001, which its comment calls disabling the hardware cursor.
pub const VC3_INDEX_DATA_OFFSET: u32 = 0x72038;
pub const VC3_CURSOR_OFF: u32 = (VC3_REG_CURS_CONTROL << 24) | (0x0001 << 8);

/// VC3 display control (register 0x1e) with bit 2 set, the display enable. The enable's meaning is the QEMU `sgi-mgras` page's
/// reading of what the X server writes (inferred); the PROM leaves it set on a board it started.
pub const VC3_DISPLAY_ON: u32 = (VC3_REG_DISPLAY_CONTROL << 24) | (0x0004 << 8);

/// The PROM's display control word for the 1280 x 1024 record, which a GIO board keeps.
const VC3_DISPLAY_ON_GIO: u32 = (VC3_REG_DISPLAY_CONTROL << 24) | (0x001e << 8);

/// The HQ4 context-selection transaction (established as what the IRIX kernel does, gr4 `hq4-host-interface`): the model does
/// not draw until a context is selected, and a real board's need for one at power-on is unknown. A new image is all zero with
/// word 0 set to -1 (no geometry-engine slot) and the two flag bits `0xc0000000` in word 1; the 63 words are the whole image.
pub const CONTEXT_WORDS: usize = 63;
const CONTEXT_PREFIX_OFFSET: u32 = 0x11000;
/// The port the 63 image words go to (gr4 `hq4-host-interface`).
const CONTEXT_IMAGE_OFFSET: u32 = 0x120400;

/// Raster registers the public driver sets that `mgras-defs` does not name, by register number.
const COLOR_MASK_MSBS: u64 = 0x162;
const COLOR_MASK_LSBS_A: u64 = 0x163;
const COLOR_MASK_LSBS_B: u64 = 0x164;
const DRB_POINTERS: u64 = 0x16d;

/// The raster state packets, in the public driver's order: colour and transfer masks open, the draw-buffer pointers, the
/// configuration word and the window origin (its Y in the high half).
pub const RASTER_STATE: [(u64, u32); 8] = [
    (COLOR_MASK_LSBS_A, 0x00ff_ffff),
    (COLOR_MASK_LSBS_B, 0x00ff_ffff),
    (COLOR_MASK_MSBS, 0),
    (re4::xfer_mask_lo::OFFSET, 0x00ff_ffff),
    (re4::xfer_mask_hi::OFFSET, 0x00ff_ffff),
    (DRB_POINTERS, 0x000c_8240),
    (re4::config::OFFSET, 0x0cac),
    (re4::window_origin::OFFSET, 0x03ff_0000),
];

/// The XMAP data port under index 0, which holds the pixel processors' configuration word (gr4 `two-re`). The kernel's final value for it,
/// with the raster engine count less one in bits 21:20 (established, every writer it lists).
const XMAP_CONFIG_ADDR: u32 = 0x71d00;
const XMAP_CONFIG: u32 = 0x0008_073f;
/// The raster select value that reaches both engines; the kernel leaves it there after its per-engine loops (established). The write goes
/// through the programmed I/O window the diagnostic uses for it (address inferred); the packet path to that register is not established.
const SELECT_BOTH_ENGINES: u32 = 4;

/// The XMAP main mode of window 0 the public driver writes: a 24-bit RGB format (format field 4, colour map block 29).
pub const MAIN_MODE_RGB: u32 = 0x0000_07a4;

/// Why the set-up did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    /// Nothing was written: the board's raster engine count is none the set-up handles (one or two).
    Unsupported,
    /// The FIFO writer or a wait gave up; the board is marked dead where the accounting says so.
    Board(Error),
}

impl From<Error> for StartError {
    fn from(e: Error) -> StartError {
        StartError::Board(e)
    }
}

/// Sets the board up for 24-bit RGB drawing at the default window: FIFO thresholds, the cursor off, the raster state, then
/// the XMAP's PP1 select, index 0 and main mode. On a two-engine board both raster engines are selected before the raster state
/// and the pixel processors are told the count. `re_count` is the board's, from [`crate::Variant`]. The packets go through the bounded FIFO
/// writer, so a board that stops draining ends the call with its error and the board marked dead.
pub fn start_desktop<B: Io + Stall>(b: &mut B, fifo: &Fifo, acct: &mut Accounting, re_count: u32) -> Result<(), StartError> {
    if !matches!(re_count, 1 | 2) {
        return Err(StartError::Unsupported);
    }
    let (base, lane, l) = (fifo.base, fifo.lane, fifo.layout());
    // A GIO board was started by the HAL's head ([`crate::gio::bring_up`]), which left the FIFO marks, and its PROM never selects a context.
    let xio = fifo.host == Host::Xio;
    if xio {
        for (off, v) in FIFO_THRESHOLDS {
            lane.write32(b, base + off as u64, v);
        }
    }
    let vc3 = base + l.dcb(VC3_INDEX_DATA_OFFSET) as u64;
    lane.write32(b, vc3, VC3_CURSOR_OFF);
    b.sync();
    if xio {
        select_default_context(b, fifo)?;
    }
    if re_count == 2 {
        lane.write32(b, base + RSS_RE_SELECT_PIO_ADDR as u64, SELECT_BOTH_ENGINES);
        b.sync();
    }
    let packets: [u64; 8] = core::array::from_fn(|i| packet(RASTER_STATE[i].0, RASTER_STATE[i].1, false));
    fifo.send(b, acct, &packets)?;
    // a byte of a GIO board sits at the other end of its word from a little-endian processor
    let narrow = if xio { 0 } else { 3 };
    byte(b, lane, (base + l.dcb(PP1_SELECT_ADDR) as u64) ^ narrow, 0x01);
    byte(b, lane, (base + l.dcb(XMAP_INDEX_ADDR) as u64) ^ narrow, 0x00);
    // the GIO bring-up wrote its own configuration word with the count in it
    if re_count == 2 && xio {
        lane.write32(b, base + l.dcb(XMAP_CONFIG_ADDR) as u64, pp1_config::re_count_less_one::set(XMAP_CONFIG, re_count - 1));
    }
    lane.write32(b, base + l.dcb(WINDOW_MODE_MAIN_ADDR) as u64, MAIN_MODE_RGB);
    lane.write32(b, vc3, if xio { VC3_DISPLAY_ON } else { VC3_DISPLAY_ON_GIO });
    b.sync();
    Ok(())
}

/// Waits, bounded, for `bit` of the pending-interrupt word and acknowledges it. The enable word is left alone: this polls.
fn take_pending<B: Io + Stall>(b: &mut B, fifo: &Fifo, bit: u32) -> Result<(), Error> {
    let (base, lane) = (fifo.base, fifo.lane);
    fifo.wait.run(b, |b| (lane.read32(b, base + HQ_INTR_STATUS_OFFSET as u64) & bit != 0).then_some(())).map_err(|Timeout| Error::Timeout)?;
    lane.write32(b, base + HQ_INTR_PENDING_CLEAR_OFFSET as u64, bit);
    Ok(())
}

fn select_default_context<B: Io + Stall>(b: &mut B, fifo: &Fifo) -> Result<(), Error> {
    let (base, lane) = (fifo.base, fifo.lane);
    let at = |off: u32| base + off as u64;
    fifo.wait.run(b, |b| (lane.read32(b, at(HQ_CTXSW_WAIT_OFFSET)) & HQ_CTXSW_WAIT_MASK == 0).then_some(())).map_err(|Timeout| Error::Timeout)?;
    lane.write32(b, at(CONTEXT_PREFIX_OFFSET), 0);
    lane.write32(b, at(HQ_CTXSW_START_OFFSET), HQ_CTXSW_START_VALUE);
    take_pending(b, fifo, HQ_INTR_SRC_CTX_ACK1)?;
    for i in 0..CONTEXT_WORDS {
        let word = match i {
            0 => u32::MAX,
            1 => 0xc000_0000,
            _ => 0,
        };
        lane.write32(b, at(CONTEXT_IMAGE_OFFSET), word);
    }
    take_pending(b, fifo, HQ_INTR_SRC_CTX_ACK2)
}

fn byte<B: Io>(b: &mut B, lane: Lane, pa: u64, v: u8) {
    b.write8(lane.addr(pa, 1), v)
}
