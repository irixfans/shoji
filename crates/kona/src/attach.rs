//! Bring-up in the order of the design: identity, lanes, XG programming, map RAM test.
use crate::lanes::Lanes;
use crate::mapram::{self, Mismatch};
use crate::probe;
use crate::wire::{Level, XFramer, FIFO_WORDS};
use crate::xg::{self, hip};
use cmd_core::{Stall, SyncPolicy, Wait, Writer};
use kona_defs::hip::{host_intr_status, widget_config, widget_err_status};
use mmio::Io;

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

/// One register write of the attach sequence; `host` ones go through the lane rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub off: u64,
    pub v: u32,
    pub host: bool,
}

/// The attach writes in order. `ctrl_fields` is the target widget and credit count for the widget
/// control register, whose field positions no source gives (K14). Not here: the interrupt
/// destination and vector words (interrupts stay off) and the output-DMA water marks at `+0x74`
/// (field positions unread, K14).
pub fn steps(lanes: &Lanes, ctrl_fields: u32) -> [Step; 4] {
    let sys_end = if lanes.sys_end { xg::SYS_END } else { 0 };
    let ctrl = (xg::XT_CTRL_RESET & !xg::SYS_END) | sys_end | ctrl_fields;
    [
        Step { off: xg::XT_CTRL, v: ctrl, host: false },
        Step { off: xg::REQ_TIMEOUT, v: 0, host: false },
        Step { off: hip(host_intr_status::OFFSET), v: 0xfff, host: true },
        Step { off: widget_err_status::OFFSET, v: 0, host: false },
    ]
}

/// Programs the XG as IRIX does at attach.
pub fn attach<B: Io>(b: &mut B, base: u64, lanes: &Lanes, ctrl_fields: u32) {
    for s in steps(lanes, ctrl_fields) {
        if s.host {
            lanes.wr(b, base + s.off, s.v);
        } else {
            b.write32(base + s.off, s.v);
        }
    }
    b.sync();
}

/// Identity, lane probe (starting the ARM and retrying once if nothing answers), XG programming and
/// the map RAM test. Fails soft: the caller keeps the HAL's text on the serial line.
pub fn bring_up<B: Io + Stall>(b: &mut B, base: u64, wait: Wait, ctrl_fields: u32) -> Result<Pipe, Error> {
    let id = b.read32(base + xg::WIDGET_ID);
    if (id >> 12) & 0xffff != xg::PART || (id >> 1) & 0x7ff != xg::MANUFACTURER || id & 1 == 0 {
        return Err(Error::NotKona(id));
    }
    let config = b.read32(base + widget_config::OFFSET);
    if widget_config::subsystem::get(config) != 0 {
        return Err(Error::Classification(config));
    }
    let lanes = match probe::probe_lanes(b, base, wait) {
        Some(l) => l,
        None => {
            probe::start_arm(b, base);
            probe::probe_lanes(b, base, wait).ok_or(Error::NoLane)?
        }
    };
    attach(b, base, &lanes, ctrl_fields);
    let map_entries = mapram::entries(config);
    mapram::test(b, base, map_entries).map_err(Error::MapRam)?;
    Ok(Pipe { base, lanes, revision: (id >> 28) as u8, map_entries })
}
