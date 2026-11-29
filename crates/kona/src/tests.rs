use crate::attach::{self, Error};
use crate::lanes::Lanes;
use crate::mapram;
use crate::probe::{self, CANDIDATES, REPLY_OK};
use crate::wire::{owed, XFramer, PAD_WORD, WIRE};
use crate::xg::{self, hip};
use cmd_core::{Accounting, Flow, Framer, Stall, Wait};
use kona_defs::hip::{host_arm_mbox, host_gfifo_level, host_reset};
use mmio::rec::Recorder;
use mmio::{Io, Lane};
use std::collections::{BTreeMap, VecDeque};
use std::vec::Vec;

const BASE: u64 = 0x2000_b000_000;
const WAIT: Wait = Wait { polls: 4, stall_us: 1 };
const LANES: [Lane; 3] = [Lane::Through, Lane::Xor4, Lane::Reversed];

/// A pipe in its textport: it answers the sync probe only when the words arrive under its own
/// lane rule (and `SYS_END` value, when it has one) and the mailbox is read the same way.
struct Dev {
    lane: Lane,
    need_sys_end: Option<bool>,
    /// The ARM answers only after the reset write that starts it.
    needs_arm: bool,
    armed: bool,
    id: u32,
    config: u32,
    ctrl: u32,
    seen: u32,
    mbox: VecDeque<u32>,
    plain: BTreeMap<u64, u32>,
}

impl Dev {
    fn new(lane: Lane) -> Self {
        Dev {
            lane,
            need_sys_end: None,
            needs_arm: false,
            armed: false,
            id: 0x0c10_2555,
            config: 0,
            ctrl: 0,
            seen: 0,
            mbox: VecDeque::new(),
            plain: BTreeMap::new(),
        }
    }

    fn at(&self, off: u64) -> u64 {
        BASE + self.lane.addr(off, 4)
    }

    fn sys_end_ok(&self) -> bool {
        self.need_sys_end.map_or(true, |n| (self.ctrl & xg::SYS_END != 0) == n) && (!self.needs_arm || self.armed)
    }
}

impl Io for Dev {
    fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
        let off = pa - BASE;
        let v = if off == xg::WIDGET_ID {
            self.id
        } else if off == kona_defs::hip::widget_config::OFFSET {
            self.config
        } else if pa == self.at(hip(host_arm_mbox::OFFSET)) {
            self.lane.wire32(self.mbox.pop_front().unwrap_or(0))
        } else {
            self.plain.get(&off).copied().unwrap_or(0)
        };
        v as u64
    }

    fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
        let off = pa - BASE;
        let v = v as u32;
        if off == xg::XT_CTRL {
            self.ctrl = v;
        } else if off == hip(host_reset::OFFSET) {
            self.armed |= v == 2;
        } else if pa == self.at(xg::CMD_PAGE) {
            let w = self.lane.wire32(v);
            self.seen = match (self.seen, w) {
                (0, 1) => 1,
                (1, 9) => 2,
                (2, _) => {
                    if self.sys_end_ok() {
                        self.mbox.push_back(REPLY_OK);
                    }
                    0
                }
                (_, 1) => 1,
                _ => 0,
            };
        } else {
            self.plain.insert(off, v);
        }
    }

    fn sync(&mut self) {}
}

impl Stall for Dev {
    fn stall_us(&mut self, _us: u32) {}
}

/// A recorder that can also stall, for the writer.
struct Rec(Recorder);

impl Io for Rec {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

impl Stall for Rec {
    fn stall_us(&mut self, _us: u32) {}
}

#[test]
fn lane_probe_finds_each_of_the_three_rules() {
    for lane in LANES {
        let mut d = Dev::new(lane);
        let got = probe::probe_lanes(&mut d, BASE, WAIT).unwrap_or_else(|| panic!("{lane:?} not found"));
        assert_eq!(got, Lanes { lane, sys_end: true }, "{lane:?}");
    }
}

#[test]
fn lane_probe_follows_the_sys_end_the_pipe_needs() {
    let mut d = Dev::new(Lane::Xor4);
    d.need_sys_end = Some(false);
    assert_eq!(probe::probe_lanes(&mut d, BASE, WAIT), Some(Lanes { lane: Lane::Xor4, sys_end: false }));
}

#[test]
fn lane_probe_refuses_when_nothing_answers() {
    let mut d = Dev::new(Lane::Through);
    d.needs_arm = true;
    assert_eq!(probe::probe_lanes(&mut d, BASE, WAIT), None);
    assert_eq!(CANDIDATES.len(), 6);
}

#[test]
fn bring_up_starts_the_arm_and_retries_once() {
    let mut d = Dev::new(Lane::Reversed);
    d.needs_arm = true;
    let p = attach::bring_up(&mut d, BASE, WAIT, 0).unwrap();
    assert_eq!(p.lanes, Lanes { lane: Lane::Reversed, sys_end: true });
    assert_eq!((p.revision, p.map_entries), (0, 8 << 15));
    assert!(d.armed);
}

#[test]
fn bring_up_refuses_a_widget_that_is_not_the_pipe() {
    let mut d = Dev::new(Lane::Through);
    d.id = 0x0c10_3555;
    assert_eq!(attach::bring_up(&mut d, BASE, WAIT, 0), Err(Error::NotKona(0x0c10_3555)));
    let mut d = Dev::new(Lane::Through);
    d.config = 1;
    assert_eq!(attach::bring_up(&mut d, BASE, WAIT, 0), Err(Error::Classification(1)));
}

#[test]
fn attach_writes_the_recorded_sequence_in_order() {
    let mut r = Recorder::new();
    attach::attach(&mut r, BASE, &Lanes::STRAIGHT, 0x1);
    let ctrl = 0x0024_0200 | 1;
    assert_eq!(
        r.io_writes(),
        [
            (BASE + 0x24, 4, ctrl as u64),
            (BASE + 0x2c, 4, 0),
            (BASE + 0x80_0238, 4, 0xfff),
            (BASE + 0x6c, 4, 0),
        ]
    );
    // cleared SYS_END drops bit 9 and the host-window write sits in its lane's position
    let mut r = Recorder::new();
    attach::attach(&mut r, BASE, &Lanes { lane: Lane::Xor4, sys_end: false }, 0);
    let w = r.io_writes();
    assert_eq!(w[0], (BASE + 0x24, 4, 0x0024_0000));
    assert_eq!(w[2], (BASE + 0x80_0238 ^ 4, 4, 0xfff));
}

#[test]
fn map_ram_test_passes_and_fails_on_scripted_memory() {
    let mut r = Recorder::new();
    assert_eq!(mapram::test(&mut r, BASE, 64), Ok(()));
    let w = r.io_writes();
    assert_eq!(w.len(), 64);
    assert_eq!(w[5], (BASE + xg::MAP_RAM + 20, 4, 0x1000_0005));

    // entry 9 drops its low bit, as a faulty RAM cell would
    let mut r = Recorder::new();
    r.masked.insert(BASE + xg::MAP_RAM + 36, (0xffff_fffe, 0));
    assert_eq!(mapram::test(&mut r, BASE, 64), Err(mapram::Mismatch { index: 9, wrote: 0x1000_0009, read: 0x1000_0008 }));
    assert_eq!(r.io_writes().len(), 10);
}

#[test]
fn map_ram_size_follows_the_classification_word() {
    assert_eq!(mapram::entries(0), 262_144);
    assert_eq!(mapram::entries(1 << 3), 32_768);
    assert_eq!(mapram::entries(5 << 3), 5 << 15);
    assert_eq!(xg::map_page(0x1234_c000), 0x2001_234c);
}

#[test]
fn wire_lengths_are_the_table_and_a_pixel_write_adds_its_pixels() {
    let want = [13, 4, 5, 4, 2, 12, 2, 7, 4, 2, 1, 2];
    for (e, n) in WIRE.iter().zip(want) {
        assert_eq!(XFramer::default().len(e.token), n, "{}", e.name);
    }
    assert_eq!(XFramer { pixels: 9 }.len(WIRE[11].token), 11);
    assert_eq!(XFramer::default().len(0), 0);
    let mut tokens: Vec<u32> = WIRE.iter().map(|e| e.token).collect();
    tokens.sort();
    tokens.dedup();
    assert_eq!(tokens.len(), WIRE.len());
}

#[test]
fn pad_finishes_a_cut_command_with_exactly_the_words_it_owes() {
    let pipe = attach::Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 };
    for e in WIRE {
        let pixels = 5;
        let total = XFramer { pixels }.len(e.token);
        for sent in 1..total {
            let mut r = Rec(Recorder::new());
            let mut wr = pipe.writer();
            wr.framer.pixels = pixels;
            let mut acct = Accounting { sent: sent as u64, first: e.token, owed: total - sent, burst_open: 1, dead: 0 };
            wr.pad(&mut r, &mut acct).unwrap();
            let stores: Vec<_> = r.0.io_writes().into_iter().filter(|w| w.0 == BASE + xg::CMD_PAGE).collect();
            assert_eq!(stores.len() as u32, total - sent, "{} cut after {sent}", e.name);
            assert!(stores.iter().all(|w| w.2 == PAD_WORD as u64));
            assert_eq!((acct.owed, acct.burst_open), (0, 0));
            assert_eq!(owed(e.token, sent, pixels), Some(total - sent));
        }
    }
    assert_eq!(owed(0x1ff, 1, 0), None);
}

#[test]
fn pad_writes_nothing_when_no_command_is_open() {
    let pipe = attach::Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 };
    let mut r = Rec(Recorder::new());
    let mut acct = Accounting::new();
    pipe.writer().pad(&mut r, &mut acct).unwrap();
    assert!(r.0.io_writes().is_empty());
}

#[test]
fn a_whole_command_goes_to_the_command_page_under_the_lane_rule() {
    for lane in LANES {
        let pipe = attach::Pipe { base: BASE, lanes: Lanes { lane, sys_end: true }, revision: 0, map_entries: 0 };
        let mut r = Rec(Recorder::new());
        let mut acct = Accounting::new();
        let loadpos = WIRE[1].token;
        pipe.writer().send(&mut r, &mut acct, &[loadpos, 1, 2, 3]).unwrap();
        let want: Vec<_> = [loadpos, 1, 2, 3].iter().map(|&v| (BASE + lane.addr(xg::CMD_PAGE, 4), 4u8, lane.wire32(v) as u64)).collect();
        assert_eq!(r.0.io_writes(), want, "{lane:?}");
        assert_eq!((acct.sent, acct.owed), (4, 0));
    }
}

#[test]
fn flow_room_is_the_fifo_less_the_held_words() {
    let mut r = Recorder::new();
    r.regs.insert(BASE + hip(host_gfifo_level::OFFSET), 100 << 1);
    let mut l = crate::wire::Level { base: BASE, lanes: Lanes::STRAIGHT };
    assert_eq!(l.free(&mut r), 924);
}
