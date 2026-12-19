use crate::attach::{self, Error};
use crate::ip35;
use crate::lanes::Lanes;
use crate::mapram;
use crate::probe::{self, CANDIDATES, REPLY_OK};
use crate::tokens as tk;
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
    /// The ARM ignores its reset: nothing ever answers.
    hung: bool,
    id: u32,
    config: u32,
    ctrl: u32,
    seen: u32,
    mbox: VecDeque<u32>,
    plain: BTreeMap<u64, u32>,
    /// Every word stored to the command page, as the pipe decodes it.
    cmd: Vec<u32>,
    /// Bus reads, and microseconds the driver stalled.
    reads: u32,
    stalled: u32,
}

impl Dev {
    fn new(lane: Lane) -> Self {
        Dev {
            lane,
            need_sys_end: None,
            needs_arm: false,
            armed: false,
            hung: false,
            id: 0x0c10_2555,
            config: 0,
            ctrl: 0,
            seen: 0,
            mbox: VecDeque::new(),
            plain: BTreeMap::new(),
            cmd: Vec::new(),
            reads: 0,
            stalled: 0,
        }
    }

    fn sys_end_ok(&self) -> bool {
        self.need_sys_end.map_or(true, |n| (self.ctrl & xg::SYS_END != 0) == n) && !self.hung && (!self.needs_arm || self.armed)
    }
}

impl Dev {
    /// The register a bus access reaches: a word access under `Xor4` lands in the mirrored word.
    fn logical(&self, pa: u64) -> u64 {
        let o = pa - BASE;
        if self.lane == Lane::Xor4 {
            o ^ 4
        } else {
            o
        }
    }
}

impl Io for Dev {
    fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
        self.reads += 1;
        let off = self.logical(pa);
        let v = if off == xg::WIDGET_ID {
            self.id
        } else if off == kona_defs::hip::widget_config::OFFSET {
            self.config
        } else if off == hip(host_arm_mbox::OFFSET) {
            self.mbox.pop_front().unwrap_or(0)
        } else {
            self.plain.get(&off).copied().unwrap_or(0)
        };
        self.lane.wire32(v) as u64
    }

    fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
        let off = self.logical(pa);
        let v = self.lane.wire32(v as u32);
        if off == xg::XT_CTRL {
            self.ctrl = v;
        } else if off == hip(host_reset::OFFSET) {
            self.armed |= v == 2;
        } else if off == xg::CMD_PAGE {
            self.cmd.push(v);
            self.seen = match (self.seen, v) {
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
    fn stall_us(&mut self, us: u32) {
        self.stalled += us;
    }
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
        let got = probe::probe_lanes(&mut d, BASE, WAIT, Lane::Through).unwrap_or_else(|| panic!("{lane:?} not found"));
        assert_eq!(got, Lanes { lane, sys_end: true }, "{lane:?}");
    }
}

#[test]
fn lane_probe_follows_the_sys_end_the_pipe_needs() {
    let mut d = Dev::new(Lane::Xor4);
    d.need_sys_end = Some(false);
    assert_eq!(probe::probe_lanes(&mut d, BASE, WAIT, Lane::Through), Some(Lanes { lane: Lane::Xor4, sys_end: false }));
}

#[test]
fn lane_probe_refuses_when_nothing_answers() {
    let mut d = Dev::new(Lane::Through);
    d.needs_arm = true;
    assert_eq!(probe::probe_lanes(&mut d, BASE, WAIT, Lane::Through), None);
    assert_eq!(CANDIDATES.len(), 6);
}

#[test]
fn bring_up_starts_the_arm_and_retries_once() {
    let mut d = Dev::new(Lane::Reversed);
    d.needs_arm = true;
    let p = attach::bring_up(&mut d, BASE, WAIT, 0, u32::MAX).unwrap();
    assert_eq!(p.lanes, Lanes { lane: Lane::Reversed, sys_end: true });
    assert_eq!((p.revision, p.map_entries), (0, 8 << 15));
    assert!(d.armed);
}

/// A pipe whose ARM never answers the sync probe, not even after the reset write that starts it: the handshake the firmware
/// polls (up to 0x0fffffff times, with no reset) never finishes, and the ARM hangs.
#[test]
fn bring_up_gives_up_on_a_pipe_that_never_answers_the_sync() {
    let mut d = Dev::new(Lane::Reversed);
    d.needs_arm = true;
    d.hung = true;
    assert_eq!(attach::bring_up(&mut d, BASE, WAIT, 0, u32::MAX), Err(Error::SyncTimeout));
    // two passes over six candidates, each waiting twice (FIFO drained, then the reply), plus the identity reads
    let polls = 2 * CANDIDATES.len() as u32 * 2 * WAIT.polls;
    assert!(d.reads <= polls + 16, "{} bus reads", d.reads);
    assert!(d.stalled <= polls * WAIT.stall_us, "{} us stalled", d.stalled);
    assert!(d.cmd.len() <= 3 * 2 * CANDIDATES.len(), "{} words sent", d.cmd.len());
}

/// The attach stream sets display ID 0, the one the pixels carry, to direct colour and sends no display-ID table entry: the
/// entry cannot express 24 planes and no kona page shows a direct-colour window needs it.
#[test]
fn bring_up_sets_display_id_zero_to_direct_colour_and_loads_no_table_entry() {
    let mut d = Dev::new(Lane::Through);
    attach::bring_up(&mut d, BASE, WAIT, 0, 64).unwrap();
    let mode = tk::dispmode(tk::PIXEL_DISPLAY_ID, tk::MODE_DIRECT_COLOUR);
    assert_eq!(mode, [0x1e6, 0, 0, 0x10]);
    // the mode is the last thing sent, after the sync probe
    assert!(d.cmd.ends_with(&mode), "no display-mode load at the end of the attach stream");
    assert!(!d.cmd.contains(&0x132), "X_LOADXMAP_DID (0x132) was sent");
}

/// IRIX paints a window's display ID as a full-screen clip, a full-screen position, the ID-plane graphics context and boxes; ID 0 is
/// value 0 under mask 0xfc, in the second foreground and mask words (kona `display-id-painting.md`, layout B).
#[test]
fn display_id_zero_is_painted_over_the_screen_as_irix_paints_a_window() {
    let mut d = Dev::new(Lane::Through);
    let pipe = attach::Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 };
    attach::paint_display_id(&mut d, &pipe, 1280, 1024).unwrap();
    #[rustfmt::skip]
    let want = [
        0x12b, 1, 0, 0, 1280, 1024,
        0x12a, 0, 0, 1280, 1024,
        0x129, 0, 0, 0, 0, 0, 0xfc000, 0x8, 0x1, 0x0, 0x6, 0x0, 0x1, 0x1,
        tk::BOX, 0, 1280 << 16 | 1024,
    ];
    assert_eq!(d.cmd, want);
    // the worked values for another ID, from the same page: ID 5 is value 0x14
    assert_eq!(tk::paint_gc(5)[2], 0x4800);
}

#[test]
fn bring_up_refuses_a_widget_that_is_not_the_pipe() {
    let mut d = Dev::new(Lane::Through);
    d.id = 0x0c10_3555;
    assert_eq!(attach::bring_up(&mut d, BASE, WAIT, 0, u32::MAX), Err(Error::NotKona(0x0c10_3555)));
    let mut d = Dev::new(Lane::Through);
    d.config = 1;
    assert_eq!(attach::bring_up(&mut d, BASE, WAIT, 0, u32::MAX), Err(Error::Classification(1)));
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
    // cleared SYS_END drops bit 9 and every write sits in its lane's position, the widget block's too
    let mut r = Recorder::new();
    attach::attach(&mut r, BASE, &Lanes { lane: Lane::Xor4, sys_end: false }, 0);
    let w = r.io_writes();
    assert_eq!(w[0], (BASE + 0x24 ^ 4, 4, 0x0024_0000));
    assert_eq!(w[2], (BASE + 0x80_0238 ^ 4, 4, 0xfff));
    // and a reversing lane reverses every value, the control word included
    let mut r = Recorder::new();
    attach::attach(&mut r, BASE, &Lanes { lane: Lane::Reversed, sys_end: true }, 0);
    assert_eq!(r.io_writes()[0], (BASE + 0x24, 4, 0x0002_2400));
}

#[test]
fn the_identity_word_reads_as_the_pipes_under_the_rule_it_arrives_in() {
    for lane in LANES {
        let mut d = Dev::new(lane);
        let p = attach::bring_up(&mut d, BASE, WAIT, 0, u32::MAX).unwrap_or_else(|e| panic!("{lane:?}: {e:?}"));
        assert_eq!(p.lanes.lane, lane);
    }
}

#[test]
fn map_ram_test_passes_and_fails_on_scripted_memory() {
    let mut r = Recorder::new();
    assert_eq!(mapram::test(&mut r, BASE, Lane::Through, 64), Ok(()));
    let w = r.io_writes();
    assert_eq!(w.len(), 64);
    assert_eq!(w[5], (BASE + xg::MAP_RAM + 20, 4, 0x1000_0005));

    // entry 9 drops its low bit, as a faulty RAM cell would
    let mut r = Recorder::new();
    r.masked.insert(BASE + xg::MAP_RAM + 36, (0xffff_fffe, 0));
    assert_eq!(mapram::test(&mut r, BASE, Lane::Through, 64), Err(mapram::Mismatch { index: 9, wrote: 0x1000_0009, read: 0x1000_0008 }));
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
    // payload counts from the design's table; a command's length on the wire adds its token word
    let want = [13, 4, 5, 4, 2, 12, 2, 7, 4, 2, 1, 2, 3];
    for (e, n) in WIRE.iter().zip(want) {
        assert_eq!(XFramer::default().len(e.token), n + 1, "{}", e.name);
    }
    assert_eq!(XFramer { pixels: 9 }.len(WIRE[11].token), 12);
    assert_eq!(XFramer::default().len(0), 0);
    let mut tokens: Vec<u32> = WIRE.iter().map(|e| e.token).collect();
    tokens.sort();
    tokens.dedup();
    assert_eq!(tokens.len(), WIRE.len());
}

/// The high edge of X_BOX and X_RECT is exclusive (kona `box-edge-rule.md`, software expectation): x + width, no minus
/// one, and X_RECT's extent is unsigned halfwords.
#[test]
fn the_high_edge_of_a_box_and_a_rectangle_is_exclusive() {
    assert_eq!(tk::fill_box(10, 20, 110, 70), [0x154, 10 << 16 | 20, 110 << 16 | 70]);
    assert_eq!(tk::fill_rect(10, 20, 100, 50), [0x152, 10 << 16 | 20, 100 << 16 | 50]);
    assert_eq!(tk::fill_rect(-3, -4, 5, 6), [0x152, 0xfffd_fffc, 5 << 16 | 6]);
    assert_eq!(tk::fill_rect(0, 0, 70_000, 0x1_0000)[2], 0xffff_ffff, "an extent past a halfword saturates");
    // the same pixels as a box and as a rectangle name the same high corner: origin plus extent
    for (l, t, w, h) in [(0, 0, 1280, 1024), (7, 9, 293, 191), (-5, -6, 20, 30)] {
        let (b, r) = (tk::fill_box(l, t, l + w as i32, t + h as i32), tk::fill_rect(l, t, w, h));
        assert_eq!(b[1], r[1]);
        assert_eq!(b[2], (((l + w as i32) as u32) << 16) | ((t + h as i32) as u32 & 0xffff));
        assert_eq!(r[2], w << 16 | h);
    }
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
        pipe.writer().send(&mut r, &mut acct, &[loadpos, 0, 0, 1, 2]).unwrap();
        let want: Vec<_> = [loadpos, 0, 0, 1, 2].iter().map(|&v| (BASE + lane.addr(xg::CMD_PAGE, 4), 4u8, lane.wire32(v) as u64)).collect();
        assert_eq!(r.0.io_writes(), want, "{lane:?}");
        assert_eq!((acct.sent, acct.owed), (5, 0));
    }
}

#[test]
fn flow_room_is_the_fifo_less_the_held_words() {
    let mut r = Recorder::new();
    r.regs.insert(BASE + hip(host_gfifo_level::OFFSET), 100 << 1);
    let mut l = crate::wire::Level { base: BASE, lanes: Lanes::STRAIGHT };
    assert_eq!(l.free(&mut r), 924);
}

// The display head: push and fills over a recording bus, and a model that reads the word stream back into pixels.
mod head {
    use super::*;
    use crate::attach::Pipe;
    use crate::gdi::Chip;
    use crate::tokens::{self as tk, Mode};
    use gdi_core::{Chip as _, Glyph, Mirror, Point, Rect};
    use std::boxed::Box;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::vec;
    use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

    const W: i32 = 1280;
    const H: i32 = 1024;
    const CMD: u64 = BASE + xg::CMD_PAGE;
    const LEVEL: u64 = BASE + hip(host_gfifo_level::OFFSET);

    fn pipe() -> Pipe {
        Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 }
    }

    /// A bus that stops dead at the nth command-page store, as a bug check does: the store never lands, and the
    /// writer's accounting is whatever it had after the one before.
    struct Cut {
        rec: Rec,
        stores_left: Option<u32>,
    }

    struct Frozen;

    impl Io for Cut {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.rec.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            if pa == CMD {
                if let Some(n) = &mut self.stores_left {
                    if *n == 0 {
                        resume_unwind(Box::new(Frozen));
                    }
                    *n -= 1;
                }
            }
            self.rec.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {
            self.rec.sync()
        }
    }

    impl Stall for Cut {
        fn stall_us(&mut self, _us: u32) {}
    }

    fn chip(mode: Mode, stores_left: Option<u32>) -> Chip<Cut> {
        Chip::new(Cut { rec: Rec(Recorder::new()), stores_left }, &pipe(), mode, W, H)
    }

    fn words(c: &Chip<Cut>) -> Vec<u32> {
        c.io.rec.0.io_writes().into_iter().filter(|w| w.0 == CMD).map(|w| w.2 as u32).collect()
    }

    /// A mirror of `w` by `h` pixels as NT's little-endian memory holds them (one byte a pixel is the same either way), filled by `f`.
    struct Fb {
        buf: Vec<u8>,
        w: i32,
        h: i32,
        bpp: u32,
    }

    impl Fb {
        fn new(mode: Mode, w: i32, h: i32, f: impl Fn(i32, i32) -> u32) -> Fb {
            let bpp = mode.bytes_per_pixel();
            let mut buf = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    buf.extend_from_slice(&f(x, y).to_le_bytes()[..bpp as usize]);
                }
            }
            Fb { buf, w, h, bpp }
        }

        fn mirror(&self) -> Mirror {
            // SAFETY: `buf` holds `h` rows of `w * bpp` bytes and outlives the mirror in every test
            unsafe { Mirror::new(self.buf.as_ptr(), (self.w as u32 * self.bpp) as isize, self.w, self.h, self.bpp) }
        }
    }

    fn pattern(mode: Mode) -> impl Fn(i32, i32) -> u32 {
        move |x, y| match mode {
            Mode::Rgb24 => ((x as u32 * 7 & 0xff) << 16) | ((y as u32 * 13 & 0xff) << 8) | ((x + y) as u32 * 5 & 0xff),
            Mode::Index8 => (x as u32 * 3 + y as u32 * 5) & 0xff,
        }
    }

    const GC24: [u32; 14] = [0x129, 0, 0, 0, 0, 0xff_ffff, 0xff_ffff, 0x2804, 0x6_0001, 1, 6, 8, 0, 0];
    const GC8: [u32; 14] = [0x129, 0, 0, 0, 0, 0xf0_0fff, 0, 0x180c, 0x4_0001, 1, 6, 5, 1, 1];

    /// The push the design writes out, built from its words and a pixel list; the pixels are the caller's.
    fn design_push(gc: [u32; 14], setup: [u32; 8], rect: [u32; 4], pixels: &[u32]) -> Vec<u32> {
        let mut v = Vec::new();
        v.extend_from_slice(&gc);
        v.extend_from_slice(&setup);
        v.extend_from_slice(&[0x12a, 0, 0, W as u32, H as u32]);
        v.extend_from_slice(&[0x12b, 1, rect[0], rect[1], rect[2], rect[3]]);
        v.extend_from_slice(&[0x139, rect[0], rect[1]]);
        v.extend_from_slice(pixels);
        v.extend_from_slice(&[0x13a, 0]);
        v
    }

    fn push(mode: Mode, fb: &Fb, r: Rect, stores_left: Option<u32>) -> Chip<Cut> {
        let mut c = chip(mode, stores_left);
        c.push(&fb.mirror(), r);
        c
    }

    #[test]
    fn push_of_3x2_is_the_design_sequence_at_24_and_8_bits() {
        let r = Rect::new(0, 0, 3, 2);
        let f = pattern(Mode::Rgb24);
        let px: Vec<u32> = (0..2).flat_map(|y| (0..3).map(move |x| (x, y))).map(|(x, y)| f(x, y)).collect();
        let fb = Fb::new(Mode::Rgb24, 3, 2, &f);
        assert_eq!(words(&push(Mode::Rgb24, &fb, r, None)), design_push(GC24, [0x136, 0, 2, 2, 8, 3, 2, 0], [0, 0, 3, 2], &px));

        // 8-bit rows are three bytes, padded to a word; the last row's pad is trimmed away with the word count
        let f = pattern(Mode::Index8);
        let b = |x, y| f(x, y);
        let px = [b(0, 0) << 24 | b(1, 0) << 16 | b(2, 0) << 8, b(0, 1) << 24 | b(1, 1) << 16 | b(2, 1) << 8];
        let fb = Fb::new(Mode::Index8, 3, 2, &f);
        assert_eq!(words(&push(Mode::Index8, &fb, r, None)), design_push(GC8, [0x136, 0, 0, 1, 8, 3, 2, 0], [0, 0, 3, 2], &px));
    }

    #[test]
    fn push_of_64x64_is_the_design_sequence_at_24_and_8_bits() {
        let r = Rect::new(16, 8, 80, 72);
        let f = pattern(Mode::Rgb24);
        let fb = Fb::new(Mode::Rgb24, W, 80, &f);
        let px: Vec<u32> = (8..72).flat_map(|y| (16..80).map(move |x| (x, y))).map(|(x, y)| f(x, y)).collect();
        assert_eq!(px.len(), 4096);
        assert_eq!(words(&push(Mode::Rgb24, &fb, r, None)), design_push(GC24, [0x136, 0, 2, 2, 8, 64, 64, 0], [16, 8, 80, 72], &px));

        let f = pattern(Mode::Index8);
        let fb = Fb::new(Mode::Index8, W, 80, &f);
        let px: Vec<u32> = (8..72).flat_map(|y| (0..16).map(move |q| (16 + 4 * q, y))).map(|(x, y)| (0..4).fold(0, |a, i| a << 8 | f(x + i, y))).collect();
        assert_eq!(px.len(), 1024);
        assert_eq!(words(&push(Mode::Index8, &fb, r, None)), design_push(GC8, [0x136, 0, 0, 1, 8, 64, 64, 0], [16, 8, 80, 72], &px));
    }

    #[test]
    fn fill_is_gc_clip_box_with_the_position_sent_once_first() {
        let mut c = chip(Mode::Rgb24, None);
        assert!(c.fill(Rect::new(10, 20, 50, 60), 0xff_ffff));
        let gc = [0x129, 0xf_ff7f, 0xfbff_dffe, 0, 0x1ffe, 0xff_ffff, 0xff_ffff, 0x2804, 0x6_0001, 1, 6, 8, 0, 0];
        let one = [&gc[..], &[0x12b, 1, 10, 20, 50, 60][..], &[0x154, 10 << 16 | 20, 50 << 16 | 60][..]].concat();
        assert_eq!(words(&c), [&[0x12a, 0, 0, 1280, 1024][..], &one[..]].concat());
        let n = words(&c).len();
        assert!(c.fill(Rect::new(10, 20, 50, 60), 0xff_ffff));
        assert_eq!(words(&c)[n..], one);

        let mut c = chip(Mode::Index8, None);
        assert!(c.fill(Rect::new(0, 0, 1, 1), 0x2a));
        let w = words(&c);
        assert_eq!(w[5..19], [0x129, 0x2a000, 0x1ffe, 0, 0x1ffe, 0xf0_0fff, 0, 0x180c, 0x4_0001, 1, 6, 5, 1, 1]);
        assert_eq!(w[19..], [0x12b, 1, 0, 0, 1, 1, 0x154, 0, 1 << 16 | 1]);
        // black and a rectangle off the screen
        assert_eq!(Mode::Rgb24.colour(0), [0, 0x1ffe]);
        let mut c = chip(Mode::Rgb24, None);
        assert!(c.fill(Rect::new(2000, 0, 2010, 5), 1));
        assert!(words(&c).is_empty());
    }

    #[test]
    fn colour_words_round_trip_and_open_commands_match_the_wire_table() {
        for p in (0..2000u32).map(|i| i.wrapping_mul(2_654_435_761) & 0xff_ffff).chain([0xff_ffff, 0, 0x12_3456]) {
            assert_eq!(unpack(Mode::Rgb24, Mode::Rgb24.colour(p)), p);
        }
        assert_eq!(unpack(Mode::Index8, Mode::Index8.colour(0xa5)), 0xa5);
        let counts = [
            (tk::LOADGC, tk::LOADGC_WORDS),
            (tk::LOADPOS, tk::LOADPOS_WORDS),
            (tk::LOADCLIP, tk::LOADCLIP_WORDS),
            (tk::BOX, tk::BOX_WORDS),
            (tk::PIX_SETUP, tk::PIX_SETUP_WORDS),
            (tk::PIX_WRITE, tk::PIX_WRITE_HEAD_WORDS),
            (tk::PIX_FINISH, tk::PIX_FINISH_WORDS),
        ];
        for (tok, n) in counts {
            assert_eq!(WIRE.iter().find(|e| e.token == tok).unwrap().words as usize, n, "{tok:#x}");
        }
        assert_eq!([tk::LOADGC, tk::LOADPOS, tk::LOADCLIP, tk::BOX, tk::PIX_SETUP, tk::PIX_WRITE, tk::PIX_FINISH], [0x129, 0x12a, 0x12b, 0x154, 0x136, 0x139, 0x13a]);
        assert_eq!([tk::pixel_words(4, 3, 2), tk::pixel_words(1, 3, 2), tk::pixel_words(1, 64, 64), tk::pixel_words(1, 1, 3), tk::pixel_words(4, 64, 64)], [6, 2, 1024, 3, 4096]);
    }

    /// Splits a stream into commands by the table and says whether it ends on a boundary.
    fn whole(stream: &[u32], pixels: u32) -> bool {
        let mut i = 0;
        while i < stream.len() {
            let n = XFramer { pixels }.len(stream[i]) as usize;
            if n == 0 || i + n > stream.len() {
                return false;
            }
            i += n;
        }
        true
    }

    /// Cuts the call at every chosen store, pads, and checks the stream ends on a command boundary with exactly the
    /// words sent so far followed by zeros.
    fn cut_every(mode: Mode, pixels: u32, cuts: &[u32], call: &dyn Fn(&mut Chip<Cut>)) {
        let mut full = chip(mode, None);
        call(&mut full);
        let want = words(&full);
        for &n in cuts.iter().filter(|&&n| (n as usize) < want.len()) {
            let mut c = chip(mode, Some(n));
            let r = catch_unwind(AssertUnwindSafe(|| call(&mut c)));
            assert!(r.is_err() && r.unwrap_err().is::<Frozen>(), "cut {n}");
            assert!(c.accounting().is_open() || whole(&words(&c), pixels), "cut {n}");
            c.io.stores_left = None;
            c.pad().unwrap();
            let got = words(&c);
            assert_eq!(got[..n as usize], want[..n as usize], "cut {n}");
            assert!(got[n as usize..].iter().all(|&w| w == PAD_WORD), "cut {n}");
            assert!(whole(&got, pixels), "cut {n} leaves a partial command");
            assert_eq!((c.accounting().owed, c.accounting().burst_open), (0, 0));
        }
    }

    #[test]
    fn a_cut_mid_command_is_padded_to_its_wire_length() {
        let all = |len: usize| (1..len as u32).collect::<Vec<_>>();
        for (mode, w, h) in [(Mode::Rgb24, 3, 2), (Mode::Index8, 3, 2)] {
            let fb = Fb::new(mode, w, h, pattern(mode));
            let px = tk::pixel_words(mode.bytes_per_pixel(), w as u32, h as u32);
            let len = 14 + 8 + 5 + 6 + 3 + px as usize + 2;
            cut_every(mode, px, &all(len), &|c| c.push(&fb.mirror(), Rect::new(0, 0, w, h)));
        }
        cut_every(Mode::Rgb24, 0, &all(5 + 14 + 6 + 3), &|c| {
            c.fill(Rect::new(3, 4, 9, 9), 0x12_3456);
        });
        // inside a long pixel write, across its burst boundaries
        let fb = Fb::new(Mode::Rgb24, 64, 64, pattern(Mode::Rgb24));
        let cuts = [33, 34, 35, 36, 37, 1000, 1055, 1056, 1057, 2079, 2080, 2081, 4000, 4130, 4131, 4132];
        cut_every(Mode::Rgb24, 4096, &cuts, &|c| c.push(&fb.mirror(), Rect::new(0, 0, 64, 64)));
    }

    #[test]
    fn the_pixel_write_polls_the_fifo_every_1024_words() {
        let fb = Fb::new(Mode::Rgb24, 64, 64, pattern(Mode::Rgb24));
        for held in [0u64, 24] {
            let mut c = chip(Mode::Rgb24, None);
            c.io.rec.0.regs.insert(LEVEL, held << 1);
            c.push(&fb.mirror(), Rect::new(0, 0, 64, 64));
            let room = 1024 - held as usize;
            let mut run = 0;
            let (mut polls, mut longest) = (0, 0);
            for op in &c.io.rec.0.ops {
                match *op {
                    mmio::rec::Op::IoRead { pa, .. } if pa == LEVEL => {
                        polls += 1;
                        run = 0;
                    }
                    mmio::rec::Op::IoWrite { pa, .. } if pa == CMD => {
                        run += 1;
                        longest = longest.max(run);
                    }
                    _ => {}
                }
            }
            assert!(longest <= room, "burst of {longest} with {held} words held");
            let pixel_write: usize = 3 + 4096;
            assert_eq!(polls, 1 + pixel_write.div_ceil(room) + 1, "held {held}");
        }
    }

    /// The pipe as far as a push and a fill need: the stream read back into a 32-bit-per-pixel screen.
    struct Model {
        mode: Mode,
        fb: Vec<u32>,
        clip: [i32; 4],
        fg: u32,
        size: (u32, u32),
    }

    fn unpack(mode: Mode, [hi, lo]: [u32; 2]) -> u32 {
        // the inverse of the documented packing: the top eight bits of each 12-bit component
        match mode {
            Mode::Rgb24 => {
                let r = ((hi >> 8) & 0xfff) >> 4;
                let g = ((((hi & 0x7f) << 5) | ((lo >> 27) & 0x1f)) & 0xfff) >> 4;
                let b = ((lo >> 14) & 0xfff) >> 4;
                (r << 16) | (g << 8) | b
            }
            Mode::Index8 => (hi >> 12) & 0xff,
        }
    }

    impl Model {
        fn new(mode: Mode) -> Model {
            Model { mode, fb: vec![0; (W * H) as usize], clip: [0; 4], fg: 0, size: (0, 0) }
        }

        fn put(&mut self, x: i32, y: i32, v: u32) {
            let [l, t, r, b] = self.clip;
            if x >= l && x < r && y >= t && y < b {
                self.fb[(y * W + x) as usize] = v;
            }
        }

        fn run(&mut self, s: &[u32]) {
            let mut i = 0;
            while i < s.len() {
                match s[i] {
                    tk::LOADGC => {
                        self.fg = unpack(self.mode, [s[i + 1], s[i + 2]]);
                        i += 14;
                    }
                    tk::LOADPOS => i += 5,
                    tk::LOADCLIP => {
                        self.clip = [s[i + 2] as i32, s[i + 3] as i32, s[i + 4] as i32, s[i + 5] as i32];
                        i += 6;
                    }
                    tk::PIX_SETUP => {
                        self.size = (s[i + 5], s[i + 6]);
                        i += 8;
                    }
                    tk::PIX_WRITE => {
                        let bpp = self.mode.bytes_per_pixel();
                        let n = tk::pixel_words(bpp, self.size.0, self.size.1) as usize;
                        let bytes: Vec<u8> = s[i + 3..i + 3 + n].iter().flat_map(|w| w.to_be_bytes()).collect();
                        let padded = (self.size.0 * bpp).div_ceil(4) * 4;
                        for y in 0..self.size.1 {
                            for x in 0..self.size.0 {
                                let at = (y * padded + x * bpp) as usize;
                                let v = bytes[at..at + bpp as usize].iter().fold(0u32, |a, &b| a << 8 | b as u32);
                                self.put(s[i + 1] as i32 + x as i32, s[i + 2] as i32 + y as i32, v);
                            }
                        }
                        i += 3 + n;
                    }
                    tk::PIX_FINISH => i += 2,
                    tk::BOX => {
                        let (x0, y0, x1, y1) = ((s[i + 1] >> 16) as i32, (s[i + 1] & 0xffff) as i32, (s[i + 2] >> 16) as i32, (s[i + 2] & 0xffff) as i32);
                        // the high corner is exclusive: the QEMU model leaves its pixel unpainted
                        for y in y0..y1 {
                            for x in x0..x1 {
                                self.put(x, y, self.fg);
                            }
                        }
                        i += 3;
                    }
                    t => panic!("token {t:#x} at {i}"),
                }
            }
        }
    }

    #[test]
    fn a_push_and_a_fill_of_the_same_area_give_the_same_mirror() {
        for (mode, colour) in [(Mode::Rgb24, 0x12_89ef), (Mode::Index8, 0x5b)] {
            let r = Rect::new(7, 5, 71, 37);
            let solid = Fb::new(mode, W, 40, |x, y| if r.left <= x && x < r.right && r.top <= y && y < r.bottom { colour } else { 0 });
            let mut by_push = Model::new(mode);
            by_push.run(&words(&push(mode, &solid, r, None)));
            let mut c = chip(mode, None);
            assert!(c.fill(r, colour));
            let mut by_fill = Model::new(mode);
            by_fill.run(&words(&c));
            assert!(by_push.fb == by_fill.fb, "{mode:?}: push and fill differ");
            assert_eq!(by_fill.fb[(5 * W + 7) as usize], colour);
            assert_eq!(by_fill.fb[(36 * W + 70) as usize], colour);
            assert_eq!([by_fill.fb[(37 * W + 70) as usize], by_fill.fb[(5 * W + 71) as usize]], [0, 0]);

            // a push of ordinary pixels lands them where the mirror has them
            let fb = Fb::new(mode, W, 40, pattern(mode));
            let mut m = Model::new(mode);
            m.run(&words(&push(mode, &fb, r, None)));
            for (x, y) in [(7, 5), (70, 36), (33, 20), (8, 6)] {
                assert_eq!(m.fb[(y * W + x) as usize], pattern(mode)(x, y), "{mode:?} {x},{y}");
            }
        }
    }

    #[test]
    fn what_the_head_does_not_draw_it_declines() {
        let mut c = chip(Mode::Rgb24, None);
        let g = [0u8; 1];
        let mut it = core::iter::once(Glyph { x: 0, y: 0, w: 1, h: 1, pitch: 1, bits: &g });
        assert!(!c.copy(Point { x: 0, y: 0 }, Rect::new(10, 10, 20, 20)));
        assert!(!c.glyphs(1, &mut it) && !c.glyph_accel());
        assert!(!c.set_pointer(None, Point::default(), None));
        assert!(words(&c).is_empty());
        // a mirror of the wrong pixel size is refused, not written
        let fb = Fb::new(Mode::Index8, 4, 4, |_, _| 0);
        c.push(&fb.mirror(), Rect::new(0, 0, 4, 4));
        assert_eq!(c.fault, Some(crate::gdi::Fault::Format));
        assert!(words(&c).is_empty());
        c.fill(Rect::new(0, 0, 2, 2), 1);
        assert_eq!(c.bus(), (words(&c).len() as u32, 0));
        c.bus_reset();
        assert_eq!(c.bus(), (0, 0));
    }

    /// A pipe whose FIFO has one word free until `busy_us` of virtual time have passed, then is empty. A bus read costs
    /// 1 us and a stall its length.
    struct Slow {
        us: u64,
        busy_us: u64,
        cmd: Vec<u32>,
    }

    impl Slow {
        fn new(busy_us: u64) -> Self {
            Slow { us: 0, busy_us, cmd: Vec::new() }
        }
    }

    impl Io for Slow {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            self.us += 1;
            assert_eq!(pa, LEVEL);
            u64::from(self.us < self.busy_us) * (1023 << 1)
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            assert_eq!(pa, CMD);
            self.cmd.push(v as u32);
        }
        fn sync(&mut self) {}
    }

    impl Stall for Slow {
        fn stall_us(&mut self, us: u32) {
            self.us += u64::from(us);
        }
        fn now_us(&mut self) -> Option<u64> {
            Some(self.us)
        }
    }

    /// The kernel waits out a full FIFO for as long as its watchdog allows, not for a fixed count of reads: a pipe
    /// that stays busy for 50 ms (the poll count is about 10 ms) still gets every word.
    #[test]
    fn a_pipe_busy_past_the_poll_count_is_waited_for_not_dropped() {
        let mut c = Chip::new(Slow::new(50_000), &pipe(), Mode::Rgb24, W, H);
        let ok = c.fill(Rect::new(8, 16, 72, 80), 0x12_3456);
        let mut want = Vec::new();
        for part in [&tk::loadpos(W as u32, H as u32)[..], &tk::loadgc(Mode::Rgb24, Some(0x12_3456))[..], &tk::loadclip(8, 16, 72, 80)[..], &tk::fill_box(8, 16, 72, 80)[..]] {
            want.extend_from_slice(part);
        }
        assert!(ok && c.fault.is_none(), "fill refused ({:?}) after {} of {} words, {} us", c.fault, c.io.cmd.len(), want.len(), c.io.us);
        assert_eq!(c.io.cmd, want);
    }

    static DEAD: AtomicU32 = AtomicU32::new(0);

    /// A pipe that never drains is given up on after the 60 s bound, with one report, and then left alone.
    #[test]
    fn a_pipe_that_never_drains_is_given_up_on_after_60_s_and_reported_once() {
        let mut c = Chip::new(Slow::new(u64::MAX), &pipe(), Mode::Rgb24, W, H).on_dead(
            |ctx| {
                DEAD.fetch_add(ctx as u32, Ordering::Relaxed);
            },
            1,
        );
        assert!(!c.fill(Rect::new(0, 0, 8, 8), 1));
        assert_eq!(c.fault, Some(crate::gdi::Fault::Bus(cmd_core::Error::Timeout)));
        let us = c.io.us;
        assert!((60_000_000..60_020_000).contains(&us), "gave up after {us} us");
        assert!(c.io.cmd.is_empty());
        assert!(!c.fill(Rect::new(0, 0, 8, 8), 1));
        assert_eq!((c.io.us, DEAD.load(Ordering::Relaxed)), (us, 1));
    }
}

#[test]
fn the_regs_reply_round_trips_a_pipe() {
    let p = crate::Pipe { base: 0x0f00_0000, lanes: Lanes { lane: mmio::Lane::Xor4, sys_end: false }, revision: 0, map_entries: 128 * 1024 };
    let r = crate::gdi::RegsReply::of(&p);
    assert_eq!(r.pipe(), Some(p));
    assert_eq!(crate::gdi::RegsReply { lane: 3, ..r }.pipe(), None, "no such lane rule");
}

// The HAL's text head: the console's fills as boxes, in the pipe's colour order.
mod text_head {
    use super::*;
    use crate::attach::Pipe;
    use crate::head::TextHead;
    use crate::tokens::{self as tk, Mode};
    use hal_display::{Head, Rgb, BLUE, WHITE};
    use std::vec;

    const CMD: u64 = BASE + xg::CMD_PAGE;

    fn head(level: u64) -> TextHead<Rec> {
        let mut r = Recorder::new();
        r.regs.insert(BASE + hip(host_gfifo_level::OFFSET), level << 1);
        let pipe = Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 };
        TextHead::new(Rec(r), &pipe, 1280, 1024)
    }

    fn sent(h: &TextHead<Rec>) -> Vec<u32> {
        h.bus().0.io_writes().into_iter().filter(|w| w.0 == CMD).map(|w| w.2 as u32).collect()
    }

    fn boxes(parts: &[(i32, i32, i32, i32, u32)]) -> Vec<u32> {
        let mut v = tk::loadpos(1280, 1024).to_vec();
        for &(l, t, r, b, c) in parts {
            v.extend(tk::loadgc(Mode::Rgb24, Some(c)));
            v.extend(tk::loadclip(l, t, r, b));
            v.extend(tk::fill_box(l, t, r, b));
        }
        v
    }

    #[test]
    fn reset_clears_the_screen_to_the_background_and_fills_follow() {
        let mut h = head(0);
        h.reset(BLUE, WHITE).unwrap();
        h.fill(8, 16, 100, 2).unwrap();
        // the position is sent once, with the first box
        let want = boxes(&[(0, 0, 1280, 1024, 0x0000_00aa), (8, 16, 108, 18, 0x0000_00aa)]);
        assert_eq!(sent(&h), want);
    }

    #[test]
    fn a_glyph_is_its_background_and_a_box_for_each_run_of_set_bits() {
        let mut h = head(0);
        h.reset(Rgb(1, 2, 3), Rgb(0xff, 0x80, 0x40)).unwrap();
        let before = sent(&h).len();
        h.glyph(16, 32, 8, &[0b1100_0000, 0b0000_0011, 0]).unwrap();
        let (back, fore) = (0x0001_0203, 0x00ff_8040);
        let mut want = vec![];
        for (l, t, r, b, c) in [(16, 32, 24, 35, back), (16, 32, 18, 33, fore), (22, 33, 24, 34, fore)] {
            want.extend(tk::loadgc(Mode::Rgb24, Some(c)));
            want.extend(tk::loadclip(l, t, r, b));
            want.extend(tk::fill_box(l, t, r, b));
        }
        assert_eq!(sent(&h)[before..], want[..]);
        assert_eq!(h.copy_up(0, 1280, 100, 16), Ok(false));
    }
}

/// An IP35 node as the attach sees it: widget 0's crossbar word, the Hub's request-buffer entry and a pipe at widget 10, each reached under one
/// lane rule, with every access to the crossbar and the Hub logged.
struct Node {
    pipe: Dev,
    lane: Lane,
    xbar: u32,
    prb: u64,
    log: Vec<(&'static str, u64)>,
}

const PIPE_PA: u64 = 10 << 24;
const PRB_PA: u64 = 0x0140_0198 + 8 * 3;
const PRB_OLD: u64 = 0x0000_0000_0100_00ff;

impl Node {
    fn new(lane: Lane, xbar: u32) -> Self {
        Node { pipe: Dev::new(lane), lane, xbar, prb: PRB_OLD, log: Vec::new() }
    }
}

impl Io for Node {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        match pa {
            4 | 0 => {
                self.log.push(("xbar read", pa));
                self.lane.wire32(self.xbar) as u64
            }
            PRB_PA => {
                self.log.push(("prb read", pa));
                self.lane.wire64(self.prb)
            }
            _ => self.pipe.io_read(BASE + (pa - PIPE_PA), bytes),
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if pa == PRB_PA {
            self.log.push(("prb write", pa));
            self.prb = self.lane.wire64(v);
        } else {
            self.log.push(("pipe write", pa));
            self.pipe.io_write(BASE + (pa - PIPE_PA), bytes, v)
        }
    }
    fn sync(&mut self) {}
}

impl Stall for Node {
    fn stall_us(&mut self, us: u32) {
        self.pipe.stall_us(us)
    }
}

const XBAR_REV3: u32 = 3 << 28 | 0xd100 << 12 | 0x24 << 1 | 1;

/// On the Onyx 350 the pipe takes the credits the crossbar's identity word gives, the Bedrock's widget as its interrupt target and its own widget
/// number in the control word, and the Hub's entry for widget 10 is rewritten first (kona `ip35-attach.md`; chips `graphics-widget-attach.md`).
#[test]
fn the_ip35_attach_writes_the_hub_entry_then_the_planned_control_word() {
    for lane in LANES {
        let mut n = Node::new(lane, XBAR_REV3);
        let a = ip35::attach(&mut n, 0, 10, 11, lane, WAIT, 64).unwrap_or_else(|e| panic!("{lane:?}: {e:?}"));
        assert_eq!((a.pipe.base, a.crossbar, a.plan.credits), (PIPE_PA, XBAR_REV3, 4), "{lane:?}");
        assert_eq!(n.prb, ip35::Plan::prb_value(PRB_OLD), "{lane:?}");
        let order: Vec<_> = n.log.iter().map(|l| l.0).collect();
        let first_pipe = order.iter().position(|l| *l == "pipe write").unwrap();
        assert_eq!(&order[..first_pipe], ["xbar read", "prb read", "prb write"], "{lane:?}: the Hub entry goes before the pipe is programmed");
        let want = (xg::XT_CTRL_RESET & !xg::SYS_END) | xg::SYS_END | xg::ctrl_fields(10, 11, 4);
        assert_eq!(n.pipe.ctrl, want, "{lane:?}");
    }
}

#[test]
fn a_crossbar_word_with_no_part_and_an_old_revision_gives_three_credits() {
    let mut n = Node::new(Lane::Through, 2 << 28 | 1);
    let a = ip35::attach(&mut n, 0, 10, 11, Lane::Through, WAIT, 64).unwrap();
    assert_eq!(a.plan.credits, 3);
    assert_eq!(n.pipe.ctrl >> 12 & 0xf, 3);
}

/// An unread crossbar word (no valid bit, or an empty bus's all ones) is a refusal that leaves the Hub and the pipe as they were.
#[test]
fn the_ip35_attach_refuses_without_the_crossbar_word_and_touches_nothing() {
    for xbar in [0, u32::MAX, 0x3d10_0020] {
        let mut n = Node::new(Lane::Through, xbar);
        assert_eq!(ip35::attach(&mut n, 0, 10, 11, Lane::Through, WAIT, 64), Err(ip35::Failure::Refused(ip35::Refusal::Missing)), "{xbar:#x}");
        assert_eq!((n.prb, n.pipe.ctrl, n.pipe.cmd.len()), (PRB_OLD, 0, 0), "{xbar:#x}");
        assert!(n.log.iter().all(|l| l.0 == "xbar read"), "{xbar:#x}: {:?}", n.log);
    }
}

#[test]
fn the_ip35_attach_leaves_a_widget_that_is_not_the_pipe_alone() {
    let mut n = Node::new(Lane::Through, XBAR_REV3);
    n.pipe.id = 0x0c10_3555;
    assert_eq!(ip35::attach(&mut n, 0, 10, 11, Lane::Through, WAIT, 64), Err(ip35::Failure::NotPipe(0x0c10_3555)));
    assert!(n.log.is_empty(), "{:?}", n.log);
    assert_eq!(ip35::attach(&mut n, 0, 5, 11, Lane::Through, WAIT, 64), Err(ip35::Failure::Refused(ip35::Refusal::Place { nasid: 0, widget: 5 })));
}
