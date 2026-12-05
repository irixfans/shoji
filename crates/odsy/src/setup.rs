//! What a driver sends after the firmware's start-up, as OpenBSD's public console driver does (`odyssey_setup`, BSD-licensed,
//! `sys/arch/sgi/xbow/odyssey.c` at 2df91d80c104): sequencer, transform tables, raster blocks, the drawable, display-mode words,
//! cursor control and the gamma ramp. Like that driver it relies on the microcode, timing and scan-out size the firmware left.
use crate::words::Sink;
use crate::Window;
use cmd_core::Stall;
use mmio::Io;
use odsy_defs::board::{BOARD_DISPLAY_FIFO_PORT, BOARD_LEVELS_STRAPS};

const SEQUENCER: [u32; 20] = [
    0x2000_8003, 0x2100_8010, 0x2200_8000, 0x2300_8002, 0x2400_800c, 0x2500_800e, 0x2700_8000, 0x2800_8000, 0x2900_80d6, 0x2a00_80e0,
    0x2c00_80ea, 0x2e00_8380, 0x2f00_8000, 0x3000_8000, 0x3100_8000, 0x3200_8000, 0x3300_8000, 0x3400_8000, 0x3500_8000, 0x3100_81e0,
];

const XFORM_A: [u32; 18] = [
    0x9080_bda2, 0x3f80_0000, 0x3f00_0000, 0xbf80_0000, 0, 0x4e00_0000, 0x4040_0000, 0x4e00_0000, 0x4d00_0000, 0, 0, 0, 0, 0, 0, 0, 0,
    0x3400_8000,
];
const XFORM_B: [u32; 18] = [
    0x9080_bdc8, 0x3f80_0000, 0, 0, 0x3f00_0000, 0, 0x3f80_0000, 0, 0x3f00_0000, 0, 0, 0x3f80_0000, 0, 0, 0, 0, 0x3f80_0000, 0x3400_8010,
];
const XFORM_C: [u32; 6] = [0x9080_91df, 0, 0, 0, 0x3f80_0000, 0x3400_8000];

const RASTER: [u32; 50] = [
    0x0001_203b, 0x1000, 0, 0x1000, 0, 0x1000, 0, 0x1000, 0, //
    0x0001_084a, 0x80, 0x80, //
    0x0001_0845, 0xff, 0x76ff, //
    0x0001_141b, 1, 0, 0, 0, 0, //
    0x0001_1c16, 0, 0, 0, 0, 0x0300_0000, 0, 0, //
    0x0001_0404, 0, //
    0x0001_1023, 0x00ff_0ff0, 0x00ff_0ff0, 0, 0xff, //
    // block 0x017: the drawable, origin 0x2000 and a pitch of 80 tiles, which is where the scan-out looks
    0x0001_1017, 0x2000, 0x50, 0x2000_4950, 0, //
    0x0001_204b, 0, 0x004f_f3ff, 0x00ff_ffff, 0, 0x00ff_ffff, 0, 0x00ff_ffff, 0,
];

/// The driver's flush after each group: wait, a settle, and the fuller second form.
const FLUSH: [u32; 15] = [
    0x0001_0443, 0xfa, 0x0001_0046, 0x0001_0046, 0x0001_0019, 0x0001_0443, 0x96, 0x0001_0046, 0x0001_0046, 0x0001_0046, 0x0001_0046, 0x0001_0443,
    0xfa, 0x0001_0046, 0x0001_0046,
];

/// The engine's part, in the driver's order: each group ends with a flush.
pub fn engine_words<S: Sink>(s: &mut S) {
    s.put(&SEQUENCER);
    s.put(&FLUSH);
    s.put(&XFORM_A);
    s.put(&XFORM_B);
    s.put(&XFORM_C);
    s.put(&FLUSH);
    s.put(&RASTER);
    s.put(&FLUSH);
}

fn dbe_wait<B: Io + Stall>(b: &mut B, win: &Window) {
    for _ in 0..100_000 {
        if win.rd(b, BOARD_LEVELS_STRAPS) & 0x7f == 0 {
            return;
        }
        b.stall_us(1);
    }
}

fn dbe<B: Io>(b: &mut B, win: &Window, index: u32, v: u32) {
    win.wr64(b, BOARD_DISPLAY_FIFO_PORT, 0x3000_0001 | (index << 14), v);
}

/// The display back end's part: mode words for the 32 drawable ids, the cursor control and the gamma ramp, each write
/// waiting for the display FIFO to drain every 16 stores.
pub fn display<B: Io + Stall>(b: &mut B, win: &Window) {
    for i in 0..32 {
        if i & 0xf == 0 {
            dbe_wait(b, win);
        }
        dbe(b, win, 0x2900 + i, 0x9052_15a6);
    }
    dbe_wait(b, win);
    dbe(b, win, 0x2581, 0);
    for i in 0..0x600u32 {
        if i & 0xf == 0 {
            dbe_wait(b, win);
        }
        let v = if i < 0x200 {
            i >> 2
        } else if i < 0x300 {
            ((i - 0x200) >> 1) + 0x80
        } else {
            i - 0x300 + 0x100
        };
        dbe(b, win, 0x1a00 + i, v << 20 | v << 10 | v);
    }
}

/// The whole of the driver's part: the engine's words through the command FIFO, then the display back end's.
pub fn run<B: Io + Stall>(b: &mut B, win: &Window, fifo: &mut crate::fifo::Fifo) -> Result<(), cmd_core::Error> {
    let mut buf = [0u32; 64];
    let mut out = crate::fifo::Stage::new(fifo, b, &mut buf);
    engine_words(&mut out);
    out.finish()?;
    display(b, win);
    Ok(())
}
