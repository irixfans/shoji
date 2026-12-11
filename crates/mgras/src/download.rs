//! Puts the host-interface and GE11 programs on an XIO IMPACT board and starts them, with the stores and waits of gr4
//! `software/kernel/microcode-download.md`. Unknown: the GE read-back check's layout, so engines load unverified (`Loaded::ge_verified`).
use cmd_core::{Stall, Timeout, Wait};
use mgras_defs::ge11::{UCODE_LOAD_ADDRESS, UCODE_START_DIAG_SELECT_DATA, UCODE_START_TRIM};
use mgras_defs::hq3::{config, gio_config, UCODE_RAM_OFFSET_XIO, UCODE_WORD_MASK};
use mgras_defs::mgras::{
    GE0_UPLOAD_PORT_A, GE0_UPLOAD_PORT_B, GE1_UPLOAD_PORT_A, GE1_UPLOAD_PORT_B, HQ_CTX_WORD_OFFSET, HQ_GE_SELECT_ADDR, HQ_GL_DMA_STATUS_OFFSET,
};
use mmio::{Io, Lane};

use crate::fifo::WAIT;
use crate::ucode::{ge_lines, GeImage, HqImage, Outcome, ProbeProgram};

/// The host-interface microcode RAM on the XIO boards: `lui 5` in the IP27 and IP30 download routines (established).
pub const HQ4_UCODE_RAM: u32 = UCODE_RAM_OFFSET_XIO;
/// Bit 0 of the DMA status word is the synchronising FIFO's busy bit: the kernel re-reads it while set (inferred for HQ4 from the
/// HQ3 word's use, established there).
const SYNC_FIFO_BUSY: u32 = 1;
/// Microseconds after the bypass bit goes on (established).
const BYPASS_SETTLE_US: u32 = 25;

/// Engine-internal addresses, written through the address port (established; the names are gr4's reading of them).
const GE_DIAG_SELECT: u32 = 0x4_0010;
const GE_TRIM_ADDR: u32 = 0x4_0018;
const GE_GO: u32 = 0x4_0000;
/// Microseconds the revision probe waits before it reads the engine's answer (established).
const PROBE_SETTLE_US: u32 = 13;
/// The two words read after the probe's program runs; the revision is the low byte of the second (inferred, gr4 `board-identity.md`).
const PROBE_WORD_0: u32 = 0x2_8000;
const PROBE_WORD_1: u32 = 0x2_8004;

/// What the load wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub hq_words: u32,
    pub ge_lines: u32,
    pub engines: u32,
    /// Always false: see the module note.
    pub ge_verified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub outcome: Outcome,
    /// The count of mismatching words for `HqVerify`, else zero.
    pub detail: u32,
}

impl Failure {
    const fn new(outcome: Outcome, detail: u32) -> Failure {
        Failure { outcome, detail }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Download<'a> {
    pub hq: HqImage<'a>,
    pub ge: GeImage<'a>,
    /// One or two; the product check in `ucode` has refused the rest.
    pub ge_count: u32,
    /// The trim word for the engine revision, `ucode::ge_trim`.
    pub trim: u32,
}

/// Loads both programs and leaves the host-interface program stalled; [`start`] releases it. Stops at the first failure and never
/// starts anything, leaving the stall bit set.
pub fn download<B: Io + Stall>(b: &mut B, lane: Lane, base: u64, d: &Download) -> Result<Loaded, Failure> {
    let at = |off: u32| base + off as u64;
    let config_word = lane.read32(b, at(HQ_GE_SELECT_ADDR));
    let stalled = config::ucode_stall::set(config_word, 1);
    if stalled != config_word {
        lane.write32(b, at(HQ_GE_SELECT_ADDR), stalled);
    }
    let hq_words = load_hq(b, lane, base, &d.hq)?;
    let ge_lines = load_ge(b, lane, base, d)?;
    Ok(Loaded { hq_words, ge_lines, engines: d.ge_count, ge_verified: false })
}

/// Clears the stall bit with the engine count ORed into the configuration word, as the kernel's start does.
pub fn start<B: Io>(b: &mut B, lane: Lane, base: u64, ge_count: u32) {
    let at = base + HQ_GE_SELECT_ADDR as u64;
    let word = lane.read32(b, at);
    lane.write32(b, at, config::ucode_stall::set(word | ge_count, 0));
}

fn load_hq<B: Io>(b: &mut B, lane: Lane, base: u64, image: &HqImage) -> Result<u32, Failure> {
    let ram = base + HQ4_UCODE_RAM as u64;
    let mut n = 0u32;
    for (i, w) in image.words().enumerate() {
        lane.write32(b, ram + 4 * i as u64, w);
        n += 1;
    }
    b.sync();
    let mut bad = 0u32;
    for (i, w) in image.words().enumerate() {
        if (lane.read32(b, ram + 4 * i as u64) ^ w) & UCODE_WORD_MASK != 0 {
            bad += 1;
        }
    }
    if bad != 0 {
        return Err(Failure::new(Outcome::HqVerify, bad));
    }
    Ok(n)
}

fn ports(engine: u32) -> (u32, u32) {
    if engine == 0 { (GE0_UPLOAD_PORT_A, GE0_UPLOAD_PORT_B) } else { (GE1_UPLOAD_PORT_A, GE1_UPLOAD_PORT_B) }
}

/// The GE routine: stall on, per engine select it, bypass on, upload, rewrite line 0, three start stores; configuration and GIO
/// words restored at the end, also after a failure.
fn load_ge<B: Io + Stall>(b: &mut B, lane: Lane, base: u64, d: &Download) -> Result<u32, Failure> {
    run_ge(b, lane, base, d.ge_count, d.ge.bytes(), d.trim)
}

fn run_ge<B: Io + Stall>(b: &mut B, lane: Lane, base: u64, ge_count: u32, program: &[u8], trim: u32) -> Result<u32, Failure> {
    let at = |off: u32| base + off as u64;
    let config_saved = lane.read32(b, at(HQ_GE_SELECT_ADDR));
    let gio_saved = lane.read32(b, at(HQ_CTX_WORD_OFFSET));
    let result = (|| {
        let stalled = config::ucode_stall::set(config_saved, 1);
        let mut lines = 0;
        for engine in 0..ge_count {
            let select = config::diag_route::set(stalled, config::diag_route::GE0 + engine);
            lane.write32(b, at(HQ_GE_SELECT_ADDR), select);
            // the read-back flushes the synchronising FIFO
            let _ = lane.read32(b, at(HQ_GE_SELECT_ADDR));
            lane.write32(b, at(HQ_CTX_WORD_OFFSET), gio_config::bus_bypass::set(gio_saved, 1));
            b.stall_us(BYPASS_SETTLE_US);
            lines = upload(b, lane, base, engine, program, trim)?;
        }
        Ok(lines)
    })();
    lane.write32(b, at(HQ_GE_SELECT_ADDR), config_saved);
    lane.write32(b, at(HQ_CTX_WORD_OFFSET), gio_saved);
    result
}

fn upload<B: Io + Stall>(b: &mut B, lane: Lane, base: u64, engine: u32, program: &[u8], trim: u32) -> Result<u32, Failure> {
    let (data, addr) = ports(engine);
    let put = |b: &mut B, port: u32, v: u32| -> Result<(), Failure> {
        lane.write32(b, base + port as u64, v);
        wait_sync_fifo(b, lane, base)
    };
    put(b, addr, UCODE_LOAD_ADDRESS)?;
    let mut lines = 0;
    for line in ge_lines(program) {
        for w in line {
            put(b, data, w)?;
        }
        lines += 1;
    }
    // writing line 0 again resets the engine's program counter
    put(b, addr, UCODE_LOAD_ADDRESS)?;
    for w in ge_lines(program).next().unwrap_or_default() {
        put(b, data, w)?;
    }
    for (a, v) in [(GE_DIAG_SELECT, UCODE_START_DIAG_SELECT_DATA), (GE_TRIM_ADDR, trim), (GE_GO, 1)] {
        put(b, addr, a)?;
        put(b, data, v)?;
    }
    Ok(lines)
}

/// The board's engine revision, read as IRIX's attach probe does: the 64-line program runs on every engine, then the low byte of the
/// second answer word is the revision. `None` when a store timed out or the revision byte is the 0xff a failed probe leaves.
pub fn probe_revision<B: Io + Stall>(b: &mut B, lane: Lane, base: u64, ge_count: u32, program: &ProbeProgram) -> Option<u32> {
    run_ge(b, lane, base, ge_count, program.bytes(), UCODE_START_TRIM).ok()?;
    b.stall_us(PROBE_SETTLE_US);
    let _ = lane.read32(b, base + PROBE_WORD_0 as u64);
    let rev = lane.read32(b, base + PROBE_WORD_1 as u64) & 0xff;
    (rev != 0xff).then_some(rev)
}

fn wait_sync_fifo<B: Io + Stall>(b: &mut B, lane: Lane, base: u64) -> Result<(), Failure> {
    let wait: Wait = WAIT;
    wait.run(b, |b| (lane.read32(b, base + HQ_GL_DMA_STATUS_OFFSET as u64) & SYNC_FIFO_BUSY == 0).then_some(()))
        .map_err(|Timeout| Failure::new(Outcome::Timeout, 0))
}
