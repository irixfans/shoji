//! Bring-up in the order of the design: identity, lanes, XG programming, map RAM test.
use crate::lanes::Lanes;
use crate::mapram::{self, Mismatch};
use crate::probe;
use crate::wire::{Level, XFramer, FIFO_WORDS};
use crate::xg::{self, hip};
use crate::tokens as tk;
use cmd_core::{Accounting, Stall, SyncPolicy, Wait, Writer};
use kona_defs::hip::{host_intr_status, widget_config, widget_err_status};
use mmio::{Io, Lane};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The identity register is not the pipe's widget.
    NotKona(u32),
    /// Bits 2:0 of the classification word are non-zero, which the PROM's own classifier refuses.
    Classification(u32),
    /// No probe answered even after starting the ARM. The ARM's own sync poll hangs after 0x0fffffff reads, so the host
    /// gives up first.
    SyncTimeout,
    /// The map RAM is not what the design thinks.
    MapRam(Mismatch),
    /// The command FIFO refused the display-mode load.
    Display(cmd_core::Error),
}

/// How long a sender waits on a full command FIFO before it gives the pipe up.
pub const FIFO_BOUND_US: u64 = 60_000_000;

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
            // IRIX zeroes its spin limit and sleeps on FIFO-low; the 0.5 s tick expires the FIFO record after 120 ticks, 60 s
            // (kona devices/hip, watchdog; software/kernel/kernel-functions.md, kona_flow_init). This polls to that bound.
            wait: Wait { polls: 1000, stall_us: 1 },
            bound_us: FIFO_BOUND_US,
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

/// Sets display ID 0, the one our pixels carry, to direct colour. No power-up mode is graded and no start-up stream sets it,
/// so QEMU's model decodes every pixel as textport and shows black (observed).
pub fn load_display_ids<B: Io + Stall>(b: &mut B, pipe: &Pipe) -> Result<(), cmd_core::Error> {
    let id = tk::PIXEL_DISPLAY_ID;
    pipe.writer().send(b, &mut Accounting::new(), &tk::dispmode(id, tk::MODE_DIRECT_COLOUR))
}

/// Paints display ID 0 over the whole `width` by `height` screen as IRIX paints a window's ID: full-screen clip and position, the
/// ID-plane graphics context, one box (kona `display-id-painting.md`). The pixels' ID then no longer rests on the power-up value.
pub fn paint_display_id<B: Io + Stall>(b: &mut B, pipe: &Pipe, width: u32, height: u32) -> Result<(), cmd_core::Error> {
    let (w, h) = (width as i32, height as i32);
    let mut run = [0; 6 + 5 + 14 + 3];
    let parts: [&[u32]; 4] = [&tk::loadclip(0, 0, w, h), &tk::loadpos(width, height), &tk::paint_gc(tk::PIXEL_DISPLAY_ID), &tk::fill_box(0, 0, w, h)];
    let mut n = 0;
    for p in parts {
        run[n..n + p.len()].copy_from_slice(p);
        n += p.len();
    }
    pipe.writer().send(b, &mut Accounting::new(), &run)
}

/// The lane rules under which the widget's identity register reads as the pipe's, the likeliest first.
fn identity_lanes<B: Io>(b: &mut B, base: u64) -> impl Iterator<Item = Lane> + '_ {
    [Lane::Through, Lane::Reversed, Lane::Xor4].into_iter().filter(move |l| {
        let id = l.read32(b, base + xg::WIDGET_ID);
        (id >> 12) & 0xffff == xg::PART && (id >> 1) & 0x7ff == xg::MANUFACTURER && id & 1 != 0
    })
}

/// Identity, lane probe (starting the ARM and retrying once if nothing answers), XG programming, the map RAM test of its first
/// `map_test` entries (all of them for `u32::MAX`; a QEMU model takes minutes over the 262144 of a full test) and the
/// display-mode load. Fails soft: the caller keeps the HAL's text on the serial line. The identity word is read under each
/// lane rule, since a little-endian processor sees it byte-reversed on QEMU's model.
pub fn bring_up<B: Io + Stall>(b: &mut B, base: u64, wait: Wait, ctrl_fields: u32, map_test: u32) -> Result<Pipe, Error> {
    let Some(guess) = identity_lanes(b, base).next() else { return Err(Error::NotKona(b.read32(base + xg::WIDGET_ID))) };
    let lanes = match probe::probe_lanes(b, base, wait, guess) {
        Some(l) => l,
        None => {
            probe::start_arm(b, base, guess);
            probe::probe_lanes(b, base, wait, guess).ok_or(Error::SyncTimeout)?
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
    let pipe = Pipe { base, lanes, revision: (id >> 28) as u8, map_entries };
    load_display_ids(b, &pipe).map_err(Error::Display)?;
    Ok(pipe)
}
