//! The byte-lane probe: the textport sync command answers `0x1234abcd` only if the candidate rule
//! delivered its three words intact and reads the reply back the same way.
use crate::lanes::Lanes;
use crate::xg::{self, hip};
use cmd_core::{Stall, Wait};
use kona_defs::hip::{host_arm_mbox, host_gfifo_level, host_intr_info, host_reset};
use mmio::{Io, Lane};

/// Sync word, sub-command 9, its one argument.
pub const SYNC_PROBE: [u32; 3] = [1, 9, 0];
pub const REPLY_OK: u32 = 0x1234_abcd;
pub const REPLY_FAIL: u32 = 0xdead_babe;
const LEVEL_MASK: u32 = 0x7fe;

/// Candidates in the order tried: IRIX's `SYS_END` first, then cleared; each over the three lane rules.
pub const CANDIDATES: [Lanes; 6] = [
    Lanes { lane: Lane::Through, sys_end: true },
    Lanes { lane: Lane::Xor4, sys_end: true },
    Lanes { lane: Lane::Reversed, sys_end: true },
    Lanes { lane: Lane::Through, sys_end: false },
    Lanes { lane: Lane::Xor4, sys_end: false },
    Lanes { lane: Lane::Reversed, sys_end: false },
];

/// Sends the sync probe under each candidate and returns the first that answers; `None` means the
/// caller must refuse the mode. The widget control write is plain: the widget block is not a lane.
pub fn probe_lanes<B: Io + Stall>(b: &mut B, base: u64, wait: Wait) -> Option<Lanes> {
    CANDIDATES.into_iter().find(|&c| answers(b, base, c, wait))
}

fn answers<B: Io + Stall>(b: &mut B, base: u64, c: Lanes, wait: Wait) -> bool {
    let ctrl = if c.sys_end { xg::XT_CTRL_RESET | xg::SYS_END } else { xg::XT_CTRL_RESET & !xg::SYS_END };
    b.write32(base + xg::XT_CTRL, ctrl);
    b.sync();
    let level = base + hip(host_gfifo_level::OFFSET);
    if wait.run(b, |b| (c.rd(b, level) & LEVEL_MASK == 0).then_some(())).is_err() {
        return false;
    }
    for w in SYNC_PROBE {
        c.wr(b, base + xg::CMD_PAGE, w);
    }
    b.sync();
    let mbox = base + hip(host_arm_mbox::OFFSET);
    matches!(wait.run(b, |b| match c.rd(b, mbox) {
        REPLY_OK => Some(true),
        REPLY_FAIL => Some(false),
        _ => None,
    }), Ok(true))
}

/// Starts the ARM from its EEPROM as the textport does: interrupt info cleared, then reset 3, then 2.
/// Plain writes: no rule is known yet.
pub fn start_arm<B: Io>(b: &mut B, base: u64) {
    b.write32(base + hip(host_intr_info::OFFSET), 0);
    b.write32(base + hip(host_reset::OFFSET), 3);
    b.write32(base + hip(host_reset::OFFSET), 2);
    b.sync();
}
