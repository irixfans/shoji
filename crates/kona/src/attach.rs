//! Bring-up in the order of the design: identity, lanes, XG programming, map RAM test.
use crate::lanes::Lanes;
use crate::mapram::{self, Mismatch};
use crate::probe;
use crate::wire::{Level, XFramer, FIFO_WORDS};
use crate::xg::{self, hip};
use cmd_core::{Stall, SyncPolicy, Wait, Writer};
use kona_defs::hip::{host_intr_status, widget_config, widget_err_status};
use mmio::{Io, Lane};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The identity register is not the pipe's widget.
    NotKona(u32),
    /// Bits 2:0 of the classification word are non-zero, which the PROM's own classifier refuses.
    Classification(u32),
    /// No lane candidate answered the sync probe, even after starting the ARM.
    NoLane,
    /// The map RAM is not what the design thinks.
    MapRam(Mismatch),
}

/// A pipe that attached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pipe {
    pub base: u64,
    pub lanes: Lanes,
    pub revision: u8,
    pub map_entries: u32,
}

impl Pipe {
    /// A writer for the command page. A STOP block embeds its `Accounting` and calls `pad`.
    pub fn writer(&self) -> Writer<Level, XFramer, crate::lanes::Rule> {
        Writer {
            flow: Level { base: self.base, lanes: self.lanes },
            framer: XFramer::default(),
            lane: self.lanes.rule(),
            port: self.base + xg::CMD_PAGE,
            burst_limit: FIFO_WORDS,
            // the PROM waits at most about 5000 reads for the FIFO to drain
            wait: Wait { polls: 5000, stall_us: 1 },
            // the design flushes after each command; cmd-core has no per-command policy, per word is the superset
            sync: SyncPolicy::PerWord,
        }
    }
}

/// One register write of the attach sequence, issued under the lane rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub off: u64,
    pub v: u32,
}

/// The attach writes in order. `ctrl_fields` is the target widget and credit count for the widget
/// control register, whose field positions no source gives (K14). Not here: the interrupt
/// destination and vector words (interrupts stay off) and the output-DMA water marks at `+0x74`
/// (field positions unread, K14).
pub fn steps(lanes: &Lanes, ctrl_fields: u32) -> [Step; 4] {
    let sys_end = if lanes.sys_end { xg::SYS_END } else { 0 };
    let ctrl = (xg::XT_CTRL_RESET & !xg::SYS_END) | sys_end | ctrl_fields;
    [
        Step { off: xg::XT_CTRL, v: ctrl },
        Step { off: xg::REQ_TIMEOUT, v: 0 },
        Step { off: hip(host_intr_status::OFFSET), v: 0xfff },
        Step { off: widget_err_status::OFFSET, v: 0 },
    ]
}

/// Programs the XG as IRIX does at attach.
pub fn attach<B: Io>(b: &mut B, base: u64, lanes: &Lanes, ctrl_fields: u32) {
    for s in steps(lanes, ctrl_fields) {
        lanes.wr(b, base + s.off, s.v);
    }
    b.sync();
}

/// The lane rules under which the widget's identity register reads as the pipe's, the likeliest first.
fn identity_lanes<B: Io>(b: &mut B, base: u64) -> impl Iterator<Item = Lane> + '_ {
    [Lane::Through, Lane::Reversed, Lane::Xor4].into_iter().filter(move |l| {
        let id = l.read32(b, base + xg::WIDGET_ID);
        (id >> 12) & 0xffff == xg::PART && (id >> 1) & 0x7ff == xg::MANUFACTURER && id & 1 != 0
    })
}

/// Identity, lane probe (starting the ARM and retrying once if nothing answers), XG programming and
/// the map RAM test of its first `map_test` entries (all of them for `u32::MAX`; a QEMU model takes minutes over the
/// 262144 of a full test). Fails soft: the caller keeps the HAL's text on the serial line. The identity word is read under each
/// lane rule, since a little-endian processor sees it byte-reversed on QEMU's model.
pub fn bring_up<B: Io + Stall>(b: &mut B, base: u64, wait: Wait, ctrl_fields: u32, map_test: u32) -> Result<Pipe, Error> {
    let Some(guess) = identity_lanes(b, base).next() else { return Err(Error::NotKona(b.read32(base + xg::WIDGET_ID))) };
    let lanes = match probe::probe_lanes(b, base, wait, guess) {
        Some(l) => l,
        None => {
            probe::start_arm(b, base, guess);
            probe::probe_lanes(b, base, wait, guess).ok_or(Error::NoLane)?
        }
    };
    let id = lanes.rd(b, base + xg::WIDGET_ID);
    let config = lanes.rd(b, base + widget_config::OFFSET);
    if widget_config::subsystem::get(config) != 0 {
        return Err(Error::Classification(config));
    }
    attach(b, base, &lanes, ctrl_fields);
    let map_entries = mapram::entries(config);
    mapram::test(b, base, lanes.lane, map_entries.min(map_test)).map_err(Error::MapRam)?;
    Ok(Pipe { base, lanes, revision: (id >> 28) as u8, map_entries })
}
