//! A boot PROM's graphics-console install, which the bench stage stands in for: reset, the command FIFO's set-up and self-test,
//! the scan-out surfaces. SGI's microcode (`ucode`) and timing tables are left out: a real board needs them, QEMU's model does not.
//! Order, values and waits follow odsy's `bringup-without-prom.md` and `prom-board-handoff.md` (the IP30 PROM's form).
use crate::probe::{probe, Board, ProbeError};
use crate::Window;
use cmd_core::Stall;
use mmio::Io;
use odsy_defs::board::{
    BOARD_ABORT, BOARD_CMD_FIFO_PORT, BOARD_DISPLAY_FIFO_PORT, BOARD_FLAG_CLEAR, BOARD_FLAG_INTR_DISABLE, BOARD_FLOW_CLEAR, BOARD_FLOW_CONFIG,
    BOARD_FLOW_OFF, BOARD_INTR_CTL_HI, BOARD_INTR_CTL_LO, BOARD_INTR_DEST_HI, BOARD_INTR_HEADER, BOARD_INTR_VECTOR, BOARD_LEVELS_STRAPS,
    BOARD_MASTER_ID_A, BOARD_MASTER_ID_B, BOARD_SCAN_ADDR_HI, BOARD_SCAN_ADDR_LO, BOARD_SCAN_CONFIG, BOARD_SCAN_GO, BOARD_SDRAM_CONFIG,
    BOARD_STARTUP_PROBE_POS, BOARD_STARTUP_PROBE_VALUE, BOARD_SWAP_TIMING, BOARD_BUFFER_B_CLEAR, BOARD_STATS_ADDR_HI, BOARD_STATS_ADDR_LO,
    BOARD_STATS_CONTROL, BOARD_SHADOW_ADDR_HI, BOARD_SHADOW_ADDR_LO, BOARD_DIAG_ADDR_HI, BOARD_DIAG_ADDR_LO, BOARD_DIAG_MODE,
};
use odsy_defs::buzz::CMD_CLASS1_PREFIX;
use odsy_defs::pbj::{fb_base_a, fb_base_b, fb_depth, fb_pitch, scan_height, scan_width};

/// The IP30 PROM's pause after the reset store.
const RESET_US: u32 = 200_000;
const MEM_STEP_US: u32 = 400;
const CFIFO_ID_US: u32 = 2_000;
/// The scan-out the PROM sets, in pixels.
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 1024;
/// A depth code is 2 for 8 bytes a pixel, which is what the PROM's console starts with (its own units: odsy `pbj/PBJ.h` section 6).
const FB_DEPTH_CODE: u32 = 2;
/// The command FIFO is the first 16 tiles of board memory, a tile 8 KB; a region start is its tile count shifted left 9.
const FIFO_TILES: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    Probe(ProbeError),
    /// The self-test word did not read as a loaded start leaves it: the one read.
    SelfTest(u32),
}

impl From<ProbeError> for StartError {
    fn from(e: ProbeError) -> Self {
        StartError::Probe(e)
    }
}

/// A display back-end register write: a header (type 3, applied at once) and one data word, as a doubleword.
fn dbe<B: Io>(b: &mut B, win: &Window, index: u32, v: u32) {
    win.wr64(b, BOARD_DISPLAY_FIFO_PORT, 0x3000_0001 | (index << 14), v);
}

fn dbe_wait<B: Io + Stall>(b: &mut B, win: &Window, most: u32) {
    for _ in 0..100_000 {
        if win.rd(b, BOARD_LEVELS_STRAPS) & 0x7f <= most {
            return;
        }
        b.stall_us(5);
    }
}

fn delay<B: Stall>(b: &mut B, us: u32) {
    // Stall impls cap a single call, so a long pause is made of short ones
    let mut left = us;
    while left > 0 {
        let n = left.min(1000);
        b.stall_us(n);
        left -= n;
    }
}

/// The scan-out surfaces of a `w` x `h` frame at the PROM's depth code.
fn config_fb<B: Io>(b: &mut B, win: &Window, w: u32, h: u32) {
    let tiles_w = (w.div_ceil(16) + 1) & !1;
    let tiles = tiles_w * h.div_ceil(16);
    // 8 bytes a pixel is a tile of 16 x 16 x 8 bytes, a quarter of the allocation unit
    let region = tiles.div_ceil(4);
    let first = FIFO_TILES;
    let second = (first + region).div_ceil(4) * 4;
    dbe(b, win, fb_base_b::OFFSET as u32, second << 9);
    dbe(b, win, fb_base_a::OFFSET as u32, first << 9);
    dbe(b, win, scan_width::OFFSET as u32, 0);
    dbe(b, win, scan_height::OFFSET as u32, 0);
    dbe(b, win, fb_pitch::OFFSET as u32, tiles_w);
    dbe(b, win, fb_depth::OFFSET as u32, FB_DEPTH_CODE);
}

/// Resets the board and starts it as the PROM's console install does. `master` is the host's widget number (the Octane's HEART is 8).
/// `ucode` is the microcode array as 12-byte records, when the caller has SGI's; `None` skips its load.
pub fn start<B: Io + Stall>(b: &mut B, win: &Window, master: u32, ucode: Option<&[[u8; 12]]>) -> Result<Board, StartError> {
    // the reset: the form for a host chip revision above 4
    win.wr(b, BOARD_ABORT, 0x200);
    delay(b, RESET_US);
    win.wr(b, BOARD_SDRAM_CONFIG, master << 19);
    let board = probe(b, win)?;

    // the display back end, quick form
    dbe_wait(b, win, 10);
    for _ in 0..5 {
        dbe(b, win, 0x2b00, 0);
    }
    dbe(b, win, 0x2700, 0x0006_d3e0);
    dbe_wait(b, win, 0);
    config_fb(b, win, WIDTH, HEIGHT);

    // interrupt and engine registers off; the master id is the host's widget
    win.wr(b, BOARD_FLAG_INTR_DISABLE, !0);
    win.wr(b, BOARD_FLAG_CLEAR, !0);
    for off in [BOARD_INTR_CTL_HI, BOARD_INTR_CTL_LO, BOARD_INTR_VECTOR, BOARD_INTR_HEADER, BOARD_FLOW_CONFIG, BOARD_FLOW_OFF, BOARD_SCAN_CONFIG, BOARD_SCAN_ADDR_HI, BOARD_SCAN_ADDR_LO, BOARD_SCAN_GO] {
        win.wr(b, off, 0);
    }
    for off in [BOARD_STATS_ADDR_HI, BOARD_STATS_ADDR_LO, BOARD_STATS_CONTROL, BOARD_SHADOW_ADDR_HI, BOARD_SHADOW_ADDR_LO] {
        win.wr(b, off, 0);
    }
    win.wr(b, BOARD_MASTER_ID_B, 0x0001_c00c | master << 4);
    win.wr(b, BOARD_MASTER_ID_A, 0x0104_0012 | master << 20);
    for off in [BOARD_DIAG_ADDR_HI, BOARD_DIAG_ADDR_LO, BOARD_DIAG_MODE, BOARD_SWAP_TIMING] {
        win.wr(b, off, 0);
    }
    win.wr(b, BOARD_BUFFER_B_CLEAR, !0);

    // the memory configuration word: bit 2 four banks, bit 1 CAS latency 2, bits 4:3 the size, as the strap word says
    let strap = win.rd(b, BOARD_LEVELS_STRAPS);
    let cfg = (master << 19) | ((strap >> 29 & 1) << 2) | ((strap >> 28 & 1) << 1) | ((strap >> 30 & 3).min(2) << 3);
    delay(b, MEM_STEP_US);
    win.wr(b, BOARD_SDRAM_CONFIG, cfg & !0x20);
    delay(b, MEM_STEP_US);
    win.wr(b, BOARD_SDRAM_CONFIG, cfg | 0x20);
    delay(b, MEM_STEP_US);
    win.wr(b, BOARD_SDRAM_CONFIG, cfg | 0x20);
    win.wr(b, BOARD_SDRAM_CONFIG, cfg & !0x20);
    delay(b, MEM_STEP_US);

    win.wr(b, BOARD_INTR_DEST_HI, 0);
    win.wr(b, BOARD_INTR_CTL_HI, 0);
    win.wr(b, BOARD_FLAG_INTR_DISABLE, !0);
    win.wr(b, BOARD_FLOW_CONFIG, 0);
    pulse_flow_clear(b, win);
    win.wr(b, BOARD_FLAG_CLEAR, !0);
    win.wr(b, 0x5c, 0);

    // the console install: drain, flow control off, the command FIFO's set-up
    for _ in 0..100_000 {
        if win.rd(b, BOARD_LEVELS_STRAPS) >> 7 & 0x1ff == 0 {
            break;
        }
        b.stall_us(5);
    }
    pulse_flow_clear(b, win);
    win.wr(b, BOARD_FLOW_CONFIG, 0);
    win.wr(b, BOARD_FLOW_OFF, 1);
    for w in [CMD_CLASS1_PREFIX | 0x0854, 0, 0x0fff_ffff] {
        win.wr(b, BOARD_CMD_FIFO_PORT, w);
    }
    for (id, v) in [(0x6b0, 0), (0x6b1, 0x100), (0x6b3, 0x5e50), (0x6b2, 0x7dc0), (0x7b5, 1)] {
        win.wr64(b, BOARD_CMD_FIFO_PORT, id, v);
    }
    win.wr(b, BOARD_CMD_FIFO_PORT, 0x0001_0046);
    // the PROM waits once; a short bounded poll stands in for a board whose engine runs behind the processor
    let mut probe_word = 0;
    for _ in 0..50 {
        delay(b, CFIFO_ID_US);
        probe_word = win.rd(b, BOARD_STARTUP_PROBE_POS);
        if probe_word == BOARD_STARTUP_PROBE_VALUE {
            break;
        }
    }
    if probe_word != BOARD_STARTUP_PROBE_VALUE {
        return Err(StartError::SelfTest(probe_word));
    }
    if let Some(records) = ucode {
        load_ucode(b, win, records);
    }
    end_of_load(b, win);

    // scan-out size; the timing load that belongs with it is the PROM's table, left out
    config_fb(b, win, WIDTH, HEIGHT);
    dbe(b, win, scan_width::OFFSET as u32, WIDTH);
    dbe(b, win, scan_height::OFFSET as u32, HEIGHT);
    Ok(board)
}

/// The word the console install sends after its microcode step, whether or not the program was loaded.
fn end_of_load<B: Io>(b: &mut B, win: &Window) {
    win.wr64(b, BOARD_CMD_FIFO_PORT, 0x7f0, 0x3b9a_ca00);
}

/// Loads the program into a board [`start`] already brought up without one, and sends the word that closes the step again.
/// The stage that starts the board has no file system, so the miniport calls this once it can read the user's array.
pub fn load_microcode<B: Io>(b: &mut B, win: &Window, records: &[[u8; 12]]) {
    load_ucode(b, win, records);
    end_of_load(b, win);
}

fn pulse_flow_clear<B: Io>(b: &mut B, win: &Window) {
    for v in [0, 1, 0] {
        win.wr(b, BOARD_FLOW_CLEAR, v);
    }
}

/// The program: the sequencer words, then six words a 12-byte record, from the halfwords at its high end down.
fn load_ucode<B: Io>(b: &mut B, win: &Window, records: &[[u8; 12]]) {
    for w in [0x2e00_8380, 0x2600_807f, 0x2700_8000] {
        win.wr(b, BOARD_CMD_FIFO_PORT, w);
    }
    for rec in records.iter().take(2048) {
        for k in (0..6).rev() {
            let h = u16::from_be_bytes([rec[2 * k], rec[2 * k + 1]]) as u32;
            win.wr(b, BOARD_CMD_FIFO_PORT, 0x4000_8000 | (h & 0x3ff) | ((h >> 10) << 23));
        }
    }
}
