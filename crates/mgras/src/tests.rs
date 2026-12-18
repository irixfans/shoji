use crate::gdi::Gdi;
use crate::head::TextHead;
use hal_display::{Head, Rgb, BLUE, WHITE};
use crate::*;
use cmd_core::{Accounting, Error, Stall, SyncPolicy, Wait};
use gdi_core::{Chip, Glyph, Mirror, Point, Rect};
use mmio::rec::Recorder;
use mmio::{Io, Lane};
use std::boxed::Box;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::vec::Vec;

const BASE: u64 = 0x1_0000_0000;
const PORT: u64 = BASE + 0x20400;
const FIFO_STATUS: u64 = BASE + 0x20008;
const HOST_STATUS: u64 = BASE + 0x20000;
const BUSY: u64 = BASE + 0x20200;
const ID: u32 = 0x2c00_3555;

/// The recorder plus the clock a bounded wait stalls on.
struct Bus(Recorder);

impl Io for Bus {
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

impl Stall for Bus {
    fn stall_us(&mut self, us: u32) {
        self.0.now_ns += us as u64 * 1000;
    }
}

fn bus() -> Bus {
    Bus(Recorder::new())
}

/// A FIFO that fills with each packet stored and drains never, and can be cut at the start of a bus operation.
struct Board {
    bus: Bus,
    level: u32,
    stream: Vec<u64>,
    ops: usize,
    cut_at: Option<usize>,
}

struct Cut;

impl Board {
    fn new(level: u32) -> Self {
        Board { bus: bus(), level, stream: Vec::new(), ops: 0, cut_at: None }
    }

    fn op(&mut self) {
        if self.cut_at == Some(self.ops) {
            resume_unwind(Box::new(Cut));
        }
        self.ops += 1;
    }
}

impl Io for Board {
    fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
        self.op();
        assert_eq!(pa, FIFO_STATUS);
        self.level as u64
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.op();
        assert_eq!((pa, bytes), (PORT, 8));
        self.level += 1;
        self.stream.push(v);
    }
    fn sync(&mut self) {
        self.op();
    }
}

impl Stall for Board {
    fn stall_us(&mut self, us: u32) {
        self.bus.stall_us(us)
    }
}

fn fifo() -> Fifo {
    Fifo::new(BASE, Lane::Through)
}

/// gr4 `2d-transactions`, rectangle fill of a 64 by 48 block at (10, 20) in `0x00d0b0a0`, as the words the driver's
/// six writes make: PP1FILLMODE, FILLMODE, PACKEDCOLOR, BLOCKXYSTARTI, BLOCKXYENDI, then IR_ALIAS `0x18` with execute.
const FILL: [u64; 6] = [
    0x0019_6104_0c00_6300,
    0x0019_1004_0000_0000,
    0x0018_5b04_00d0_b0a0,
    0x0018_4604_000a_0014,
    0x0018_4704_0049_0043,
    0x001c_4504_0000_0018,
];

/// The same page's glyph set-up for foreground `0x00ffffff` and background `0x00d0b0a0`, whose BKGRD words it gives.
const GLYPH_STATE: [u64; 5] = [0x0019_6104_0c00_6300, 0x0019_1004_0040_0018, 0x0018_5b04_00ff_ffff, 0x0019_4004_00b0_0a00, 0x0019_4104_0000_0d00];

/// An 8 wide, 3 high glyph at (100, 200) with rows 0x18, 0x3c, 0xff: armed once, a CHAR_H execute per row.
const GLYPH8: [u64; 6] =
    [0x0018_4604_0064_00c8, 0x0018_4704_006b_00ca, 0x001c_4504_0000_0018, 0x001c_7004_1800_0000, 0x001c_7004_3c00_0000, 0x001c_7004_ff00_0000];

/// A 12 wide, 2 high glyph with rows 0x0ff0 and 0x8010: each row armed alone, CHAR_H staged, CHAR_L executed.
const GLYPH12: [u64; 10] = [
    0x0018_4604_0064_00c8,
    0x0018_4704_006f_00c8,
    0x001c_4504_0000_0018,
    0x0018_7004_0ff0_0000,
    0x001c_7104_f000_0000,
    0x0018_4604_0064_00c9,
    0x0018_4704_006f_00c9,
    0x001c_4504_0000_0018,
    0x0018_7004_8010_0000,
    0x001c_7104_1000_0000,
];

fn writes(b: &Bus) -> Vec<(u64, u8, u64)> {
    b.0.io_writes()
}

fn stream(b: &Bus) -> Vec<u64> {
    writes(b).iter().map(|&(pa, bytes, v)| {
        assert_eq!((pa, bytes), (PORT, 8));
        v
    }).collect()
}

fn rec_with(regs: &[(u64, u64)]) -> Bus {
    let mut b = bus();
    b.0.regs.extend(regs.iter().copied());
    b
}

#[test]
fn identity_word_decodes_and_only_the_impact_pair_matches() {
    let id = Identity::decode(ID);
    assert_eq!((id.hq_revision, id.part, id.manufacturer), (2, 0xc003, 0x2aa));
    assert!(id.is_impact());
    assert!(!Identity::decode(0x0e00_1d55).is_impact());
}

#[test]
fn probe_picks_each_rule_from_the_word_it_reads_and_only_reads() {
    for (lane, regs) in [
        (Lane::Through, [(BASE, ID as u64)]),
        (Lane::Reversed, [(BASE, ID.swap_bytes() as u64)]),
        (Lane::Xor4, [(BASE + 4, ID as u64)]),
    ] {
        let mut b = rec_with(&regs);
        assert_eq!(probe_lane(&mut b, BASE), Ok((lane, Identity::decode(ID))), "{lane:?}");
        assert!(b.0.io_writes().is_empty());
        assert_eq!(b.0.io_reads(), [(BASE, 4), (BASE, 4), (BASE + 4, 4)]);
    }
}

#[test]
fn probe_refuses_no_match_and_a_word_both_halves_carry() {
    assert_eq!(probe_lane(&mut bus(), BASE), Err(ProbeError::NoMatch));
    assert_eq!(probe_lane(&mut rec_with(&[(BASE, 0x2c00_4555)]), BASE), Err(ProbeError::NoMatch));
    assert_eq!(probe_lane(&mut rec_with(&[(BASE, ID as u64), (BASE + 4, ID as u64)]), BASE), Err(ProbeError::Ambiguous));
}

#[test]
fn fill_stream_is_the_gr4_sequence() {
    let b = Block::new(10, 20, 64, 48).unwrap();
    assert_eq!(fill(b, 0x00d0_b0a0, Op::Copy), FILL);
    assert_eq!(fill(b, 0xffd0_b0a0, Op::Copy), FILL, "the top byte is not part of the colour");
    assert_eq!(fill(b, 0, Op::Xor)[0], 0x0019_6104_1800_6304);
    assert_eq!(packet(mgras_defs::re4::instr_alias::OFFSET, 0x18, true), 0x001c_4504_0000_0018);
}

#[test]
fn fill_reaches_the_port_as_one_64_bit_store_per_packet() {
    let mut b = bus();
    let mut acct = Accounting::new();
    fifo().send(&mut b, &mut acct, &FILL).unwrap();
    assert_eq!(stream(&b), FILL);
    assert_eq!((acct.sent, acct.owed, acct.first, acct.burst_open), (6, 0, 0x0019_6104, 0));
    assert!(!acct.is_open() && !acct.is_dead());

    let mut r = bus();
    Fifo::new(BASE, Lane::Reversed).send(&mut r, &mut Accounting::new(), &FILL).unwrap();
    assert_eq!(stream(&r), FILL.map(u64::swap_bytes));
}

#[test]
fn glyph_state_and_rows_are_the_gr4_sequences() {
    assert_eq!(glyph_state(0x00ff_ffff, 0x00d0_b0a0), GLYPH_STATE);
    assert_eq!(glyph(100, 200, 8, 3, 1, &[0x18, 0x3c, 0xff]).unwrap().as_slice(), GLYPH8);
    assert_eq!(glyph(100, 200, 12, 2, 2, &[0x0f, 0xf0, 0x80, 0x10]).unwrap().as_slice(), GLYPH12);
}

#[test]
fn glyph_clears_bits_past_the_width_and_refuses_what_it_cannot_encode() {
    let s = glyph(0, 0, 3, 1, 1, &[0xff]).unwrap();
    assert_eq!(s.as_slice()[3] & 0xffff_ffff, 0xe000_0000);
    assert!(glyph(0, 0, 17, 1, 3, &[0; 3]).is_none());
    assert!(glyph(0, 0, 0, 1, 1, &[0]).is_none());
    assert!(glyph(0, 0, 8, 33, 1, &[0; 33]).is_none());
    assert!(glyph(0, 0, 8, 2, 1, &[0]).is_none(), "bits short of the rows");
    assert!(glyph(0, 0, 12, 1, 1, &[0; 2]).is_none(), "a pitch under the row");
    assert!(glyph(0xffff, 0, 2, 1, 1, &[0]).is_none(), "off the 16-bit range");
}

#[test]
fn a_stuck_fifo_gives_up_at_the_bound_and_the_board_is_dead() {
    let mut b = rec_with(&[(FIFO_STATUS, FLOW_HIGH as u64)]);
    let mut acct = Accounting::new();
    let f = Fifo { wait: Wait { polls: 7, stall_us: 10 }, ..fifo() };
    assert_eq!(f.send(&mut b, &mut acct, &FILL), Err(Error::Timeout));
    assert_eq!(b.0.io_reads().len(), 7);
    assert!(b.0.io_writes().is_empty());
    assert_eq!(b.0.now_ns, 6 * 10_000 + 7 * b.0.step_ns, "six stalls between seven reads");
    assert!(acct.is_dead());
    let ops = b.0.ops.len();
    assert_eq!(f.send(&mut b, &mut acct, &FILL), Err(Error::Dead));
    assert_eq!(b.0.ops.len(), ops, "a dead board is not touched");
}

#[test]
fn a_command_cut_by_a_full_fifo_is_reported_open() {
    let mut b = Board::new(FLOW_HIGH - 3);
    let mut acct = Accounting::new();
    assert_eq!(fifo().send(&mut b, &mut acct, &FILL), Err(Error::Timeout));
    assert_eq!(b.stream, FILL[..3]);
    assert_eq!((acct.sent, acct.owed, acct.first), (3, 3, 0x0019_6104));
    assert!(acct.is_open() && acct.is_dead());
    assert_eq!(fifo().send(&mut b, &mut Accounting { dead: 0, ..acct }, &FILL), Err(Error::Open));
}

#[test]
fn accounting_is_exact_at_every_bus_operation() {
    for sync in [SyncPolicy::PerWord, SyncPolicy::PerBurst] {
        for burst in [1, 2, 6] {
            let f = Fifo { sync, burst, ..fifo() };
            let mut whole = Board::new(0);
            f.send(&mut whole, &mut Accounting::new(), &FILL).unwrap();
            for cut in 0..whole.ops {
                let mut b = Board::new(0);
                b.cut_at = Some(cut);
                let mut acct = Accounting::new();
                let r = catch_unwind(AssertUnwindSafe(|| f.send(&mut b, &mut acct, &FILL)));
                assert!(r.is_err());
                let sent = b.stream.len() as u64;
                assert_eq!(acct.sent, sent, "{sync:?} burst {burst} cut {cut}");
                assert_eq!(acct.owed as u64, if sent == 0 { 0 } else { 6 - sent }, "{sync:?} burst {burst} cut {cut}");
                assert_eq!(b.stream, FILL[..sent as usize]);
            }
        }
    }
}

#[test]
fn wait_idle_checks_the_fifo_then_the_status_then_the_busy_word() {
    let regs = [(FIFO_STATUS, 0), (HOST_STATUS, 0x13), (BUSY, 0)];
    let mut b = rec_with(&regs);
    assert_eq!(fifo().wait_idle(&mut b), Ok(()));
    assert_eq!(b.0.io_reads(), [(FIFO_STATUS, 4), (HOST_STATUS, 4), (BUSY, 4)]);
    for (stuck, want) in [((FIFO_STATUS, 3), NotIdle::Fifo), ((HOST_STATUS, 0x11), NotIdle::Status), ((BUSY, 0x1000), NotIdle::Busy)] {
        let mut b = rec_with(&regs);
        b.0.regs.insert(stuck.0, stuck.1);
        let f = Fifo { wait: Wait { polls: 4, stall_us: 1 }, ..fifo() };
        assert_eq!(f.wait_idle(&mut b), Err(want));
    }
}

#[test]
fn state_check_reads_three_words_and_writes_nothing() {
    let mut b = rec_with(&[(BASE, ID as u64), (FIFO_STATUS, 0), (HOST_STATUS, 0x13)]);
    let s = check_state(&mut b, Lane::Through, BASE);
    assert!(s.quiescent());
    assert_eq!(b.0.ops.len(), 3);
    assert_eq!(b.0.io_reads().len(), 3);
    let busy = check_state(&mut rec_with(&[(BASE, ID as u64), (FIFO_STATUS, 5), (HOST_STATUS, 0x13)]), Lane::Through, BASE);
    assert!(busy.is_impact() && !busy.quiescent());
    assert!(!check_state(&mut bus(), Lane::Through, BASE).is_impact());
}

fn gdi() -> Gdi<Bus> {
    Gdi::new(bus(), BASE, Lane::Through)
}

fn ops(g: &mut Gdi<Bus>) -> usize {
    g.bus().0 as usize + g.bus().1 as usize
}

#[test]
fn the_chip_takes_the_fill_and_punts_the_rest() {
    let mut g = gdi();
    assert!(g.fill(Rect::new(10, 20, 74, 68), 0x00d0_b0a0));
    assert_eq!(g.bus(), (6, 1), "six packets after one level read");
    g.bus_reset();
    assert_eq!(g.bus(), (0, 0));

    let mut g = gdi();
    assert!(!g.copy(Point { x: 0, y: 0 }, Rect::new(10, 10, 20, 20)));
    assert!(!g.glyphs(1, &mut core::iter::empty::<Glyph>()));
    assert!(!g.set_pointer(None, Point::default(), None));
    assert!(!g.glyph_accel());
    assert!(!g.merge_rows());
    assert!(g.mirror_bits(1280, 1024, 4).is_none());
    g.move_pointer(None);
    g.restore_pointer();
    g.batch(true);
    assert_eq!(ops(&mut g), 0, "a punt does not touch the board");
}

#[test]
fn the_chip_fill_stream_equals_the_sequence_and_refuses_what_the_board_cannot_take() {
    let mut g = gdi();
    assert!(g.fill(Rect::new(10, 20, 74, 68), 0xffd0_b0a0));
    assert_eq!(g.accounting().sent, 6);
    for r in [Rect::new(5, 5, 5, 9), Rect::new(-1, 0, 4, 4), Rect::new(0, 0, 70_000, 4), Rect::new(9, 9, 3, 3)] {
        assert!(!g.fill(r, 1), "{r:?}");
    }
    assert_eq!(g.accounting().sent, 6);
}

#[test]
fn a_dead_board_turns_the_fill_down_and_the_push_draws_nothing() {
    let mut g = Gdi::new(Bus(rec_with(&[(FIFO_STATUS, FLOW_HIGH as u64)]).0), BASE, Lane::Through);
    assert!(!g.fill(Rect::new(0, 0, 4, 4), 1));
    assert!(g.accounting().is_dead());
    let px = [0u8; 16];
    // SAFETY: `px` outlives the mirror and holds one row of four 32-bit pixels
    let m = unsafe { Mirror::new(px.as_ptr(), 16, 4, 1, 4) };
    let before = g.bus();
    g.push(&m, Rect::new(0, 0, 4, 1));
    assert_eq!(g.bus(), before);
}

#[test]
fn push_sends_one_fill_per_run_of_one_colour() {
    let mut px = Vec::new();
    for c in [0x0011_2233u32, 0x0011_2233, 0x0044_5566, 0x0011_2233] {
        px.extend_from_slice(&c.to_le_bytes());
    }
    // SAFETY: `px` outlives the mirror and holds one row of four 32-bit pixels
    let m = unsafe { Mirror::new(px.as_ptr(), 16, 4, 1, 4) };
    let mut g = gdi();
    g.push(&m, Rect::new(0, 0, 4, 1));
    assert_eq!(g.bus().0, 18);
    let s = stream(&g.bus_inner());
    // per run: the colour, then the start and end corners (x in the high half)
    let runs: Vec<[u32; 3]> = s.chunks(6).map(|c| [c[2] as u32, c[3] as u32, c[4] as u32]).collect();
    assert_eq!(runs, [[0x11_2233, 0, 1 << 16], [0x44_5566, 2 << 16, 2 << 16], [0x11_2233, 3 << 16, 3 << 16]]);
}

/// An ICD's span stream (the frame `gl-core` rasterised on the CPU) is drawn with the solid fills and nothing else: a
/// rectangle is one fill, a pixel run one fill per run of one colour, so the OpenGL frame needs no GL token or microcode.
#[test]
fn an_icd_span_stream_is_drawn_by_solid_fills_only() {
    use gdi_core::glesc::{wire, Format};
    use gdi_core::glstream::{run, Target};
    use gdi_core::Platform;

    let mut pix = [0u8; 16 * 8 * 4];
    // SAFETY: `pix` outlives the mirror and holds 8 rows of 16 32-bit pixels
    let m = unsafe { Mirror::new(pix.as_ptr(), 64, 16, 8, 4) };
    let mut p = Platform::new(gdi(), m);
    let f = Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 };
    let w = [
        wire::SPAN_FILL, 1 | 1 << 16, 4 | 2 << 16, 0xff30_2010,
        wire::SPAN_RUN | 3 << 8, 2 | 5 << 16, 0xff00_00ff, 0xff00_00ff, 0xffff_0000,
    ];
    let bytes: Vec<u8> = w.iter().flat_map(|x| x.to_le_bytes()).collect();
    assert_eq!(run(&mut p, Rect::new(0, 0, 16, 8), &Target { fmt: &f, lut: None }, &bytes), Ok(2));
    let want = fills(&[(1, 1, 4, 2, 0x0030_2010), (2, 5, 2, 1, 0x0000_00ff), (4, 5, 1, 1, 0x00ff_0000)]);
    assert_eq!(stream(&p.chip.bus_inner()), want);
    assert_eq!(p.chip.bus().0 as usize, want.len());
    assert_eq!(&pix[(5 * 16 + 2) * 4..][..12], [0xff, 0, 0, 0, 0xff, 0, 0, 0, 0, 0, 0xff, 0]);
}

/// The set-up sequence: the public driver's HQ4 set-up with the kernel's context selection and the display enable added.
mod start_tests {
    use super::*;
    use mmio::rec::Op;

    const PENDING: u64 = BASE + 0x11020;

    /// A board that has every wait satisfied, its registers placed as `lane` reads them.
    fn board(lane: Lane) -> Bus {
        let mut b = bus();
        for (pa, v) in [(FIFO_STATUS, 0), (PENDING, 0x1008_0000), (BASE + 0x8000, 0)] {
            b.0.regs.insert(lane.addr(pa, 4), lane.wire32(v) as u64);
        }
        b
    }

    fn run(lane: Lane) -> Vec<Op> {
        let mut b = board(lane);
        let mut acct = Accounting::new();
        start_desktop(&mut b, &Fifo::new(BASE, lane), &mut acct, 1).unwrap();
        b.0.ops.into_iter().filter(|o| !matches!(o, Op::IoRead { .. } | Op::Sync | Op::Nops(_))).collect()
    }

    #[test]
    fn thresholds_cursor_context_raster_state_xmap_then_display() {
        let ops = run(Lane::Through);
        let w = |pa: u64, bytes: u8, v: u64| Op::IoWrite { pa: BASE + pa, bytes, v };
        let mut want: Vec<Op> = FIFO_THRESHOLDS.iter().map(|&(o, v)| w(o as u64, 4, v as u64)).collect();
        want.push(w(0x72038, 4, 0x1d00_0100));
        want.extend([w(0x11000, 4, 0), w(0x130500, 4, 0x4fc), w(0x11028, 4, 0x80000)]);
        want.extend((0..CONTEXT_WORDS).map(|i| w(0x120400, 4, match i { 0 => 0xffff_ffff, 1 => 0xc000_0000, _ => 0 })));
        want.push(w(0x11028, 4, 0x1000_0000));
        want.extend(RASTER_STATE.iter().map(|&(r, v)| w(0x20400, 8, packet(r, v, false))));
        want.extend([w(0x71c08, 1, 1), w(0x71c88, 1, 0), w(0x71e00, 4, 0x7a4), w(0x72038, 4, 0x1e00_0400)]);
        assert_eq!(ops, want);
    }

    #[test]
    fn the_context_image_is_all_zero_but_word_0_minus_one_and_the_flags_in_word_1() {
        let words: Vec<u64> = run(Lane::Through).into_iter().filter_map(|o| match o {
            Op::IoWrite { pa, v, .. } if pa == BASE + 0x120400 => Some(v),
            _ => None,
        }).collect();
        assert_eq!(words.len(), CONTEXT_WORDS);
        assert_eq!((words[0], words[1]), (0xffff_ffff, 0xc000_0000));
        assert!(words[2..].iter().all(|&v| v == 0));
    }

    #[test]
    fn no_raster_packet_executes() {
        assert!(RASTER_STATE.iter().all(|&(r, v)| packet(r, v, false) & EXECUTE == 0));
    }

    #[test]
    fn a_reversed_lane_swaps_every_value_and_an_xor4_lane_the_narrow_addresses() {
        let ops = run(Lane::Reversed);
        assert!(ops.contains(&Op::IoWrite { pa: BASE + 0x71e00, bytes: 4, v: 0xa407_0000 }));
        let ops = run(Lane::Xor4);
        assert!(ops.contains(&Op::IoWrite { pa: (BASE + 0x71c08) ^ 7, bytes: 1, v: 1 }));
        assert!(ops.contains(&Op::IoWrite { pa: (BASE + 0x71e00) ^ 4, bytes: 4, v: 0x7a4 }));
    }

    #[test]
    fn a_context_that_never_completes_stops_the_start_before_any_drawing() {
        let mut b = board(Lane::Through);
        b.0.regs.insert(PENDING, 0);
        let mut acct = Accounting::new();
        assert_eq!(start_desktop(&mut b, &Fifo::new(BASE, Lane::Through), &mut acct, 1), Err(StartError::Board(Error::Timeout)));
        assert_eq!(acct.sent, 0);
        assert!(!b.0.ops.iter().any(|o| matches!(o, Op::IoWrite { pa, bytes: 8, .. } if *pa == BASE + 0x20400)));
    }

    #[test]
    fn a_fifo_that_never_drains_stops_the_start_with_the_board_dead() {
        let mut b = board(Lane::Through);
        b.0.regs.insert(FIFO_STATUS, 0xff);
        let mut acct = Accounting::new();
        assert_eq!(start_desktop(&mut b, &Fifo::new(BASE, Lane::Through), &mut acct, 1), Err(StartError::Board(Error::Timeout)));
        assert!(acct.is_dead());
    }
}

fn text_head(status: u64) -> TextHead<Bus> {
    TextHead::new(rec_with(&[(FIFO_STATUS, status)]), BASE, Lane::Through, 1280, 1024)
}

fn fills(parts: &[(u16, u16, u16, u16, u32)]) -> Vec<u64> {
    parts.iter().flat_map(|&(x, y, w, h, c)| fill(Block::new(x, y, w, h).unwrap(), c, Op::Copy)).collect()
}

fn sent(h: &TextHead<Bus>) -> Vec<u64> {
    h.bus().0.io_writes().iter().map(|w| w.2).collect()
}

#[test]
fn the_text_head_clears_to_the_background_then_fills_with_it() {
    let mut h = text_head(0);
    h.reset(BLUE, WHITE).unwrap();
    h.fill(8, 16, 100, 2).unwrap();
    assert_eq!(sent(&h), fills(&[(0, 0, 1280, 1024, 0x00aa_0000), (8, 16, 100, 2, 0x00aa_0000)]));
}

#[test]
fn a_glyph_is_its_background_and_a_fill_for_each_run_of_set_bits() {
    let mut h = text_head(0);
    h.reset(Rgb(1, 2, 3), Rgb(0xff, 0x80, 0x40)).unwrap();
    let before = sent(&h).len();
    h.glyph(16, 32, 8, &[0b1100_0000, 0b0000_0011, 0]).unwrap();
    let back = 0x0003_0201;
    let fore = 0x0040_80ff;
    assert_eq!(sent(&h)[before..], fills(&[(16, 32, 8, 3, back), (16, 32, 2, 1, fore), (22, 33, 2, 1, fore)])[..]);
    assert_eq!(h.copy_up(0, 1280, 100, 16), Ok(false));
}

#[test]
fn a_board_that_never_drains_is_a_fault_not_a_hang() {
    let mut h = text_head(FLOW_HIGH as u64);
    assert_eq!(h.reset(BLUE, WHITE), Err(hal_display::Fault));
    assert_eq!(h.fill(0, 0, 8, 8), Err(hal_display::Fault));
    assert_eq!(h.fill(70_000, 0, 8, 8), Err(hal_display::Fault));
}

#[test]
fn gl_tokens_are_refused_until_the_microcode_runs_then_go_to_the_gl_port_whole_commands_only() {
    let mut g = gdi();
    assert!(!g.gl_tokens(&[0x3600]), "level A: nothing is stored");
    assert!(g.bus_inner().0.io_writes().is_empty());
    g.set_microcode_loaded(true);
    assert!(g.gl_tokens(&[0x3310, 1, 2, 3, 4, 0x3600]));
    let w: Vec<u64> = g.bus_inner().0.io_writes().iter().map(|&(_, bytes, v)| {
        assert_eq!(bytes, 4);
        v
    }).collect();
    assert_eq!(w, [0x3310, 1, 2, 3, 4, 0x3600]);
    // a command cut short is refused before its first store
    assert!(!g.gl_tokens(&[0x3310, 1, 2]));
    assert_eq!(g.bus_inner().0.io_writes().len(), 6);
    g.set_microcode_loaded(false);
    assert!(!g.gl_tokens(&[0x3600]));
}

#[test]
fn the_info_query_answers_one_word_of_the_state_and_other_sub_escapes_are_not_the_heads() {
    use crate::loader::{LoadReply, UcodeState};
    let mut g = gdi();
    let q = |g: &mut Gdi<Bus>, i: u32| g.gl_escape(0x60, &i.to_le_bytes());
    assert_eq!(q(&mut g, 0), Some(0), "nothing runs before the miniport says so");
    let reply = LoadReply { engines: 2, ge_revision: 3, tables: [1, 2, 3, 4, 5], ..LoadReply::default() };
    g.set_microcode(&UcodeState::after(&reply, &[]));
    assert_eq!((q(&mut g, 0), q(&mut g, 1), q(&mut g, 2), q(&mut g, 6)), (Some(1), Some(2), Some(1), Some(5)));
    assert_eq!(q(&mut g, 7 + 468), Some(-1));
    assert_eq!(g.gl_escape(0x61, &[0; 4]), None);
    assert_eq!(g.gl_escape(0x60, &[0; 3]), None, "a short body is not a query");
}

/// The take-back of a board on the Octane's widget 11, whose Crossbow port answers alive after its reset.
mod take_back_tests {
    use super::*;
    use crate::takeback::TakeBack;

    const XBOW: u64 = 0x1000_0000;
    const PLAN: TakeBack = TakeBack { xbow: XBOW, widget: 11 };
    const RESET: u64 = XBOW + 0x100 + 0x40 * 3 + 0x34;

    fn board(fifo_level: u64) -> Bus {
        let alive = (1u64 << 31).swap_bytes() >> 32;
        rec_with(&[(XBOW + 0x100 + 0x40 * 3 + 0x14, alive), (BASE + 0x11020, 0x1008_0000), (FIFO_STATUS, fifo_level)])
    }

    #[test]
    fn a_driver_that_ran_gets_its_board_reset_and_started_before_the_head_draws() {
        let mut h = TextHead::new(board(0), BASE, Lane::Through, 1280, 1024).with_takeback(PLAN);
        h.driver_ran();
        assert_eq!(writes(h.bus())[0], (RESET, 4, 0));
        let before = writes(h.bus()).len();
        h.reset(BLUE, WHITE).unwrap();
        assert_eq!(writes(h.bus())[before..].iter().map(|w| w.2).collect::<Vec<_>>(), fills(&[(0, 0, 1280, 1024, 0x00aa_0000)]));
    }

    #[test]
    fn a_head_that_stopped_draining_draws_again_after_the_take_back() {
        let mut h = TextHead::new(board(FLOW_HIGH as u64), BASE, Lane::Through, 1280, 1024).with_takeback(PLAN);
        assert_eq!(h.reset(BLUE, WHITE), Err(hal_display::Fault));
        h.bus_mut().0.regs.insert(FIFO_STATUS, 0);
        h.driver_ran();
        assert_eq!(h.fill(0, 0, 8, 8), Ok(()));
    }

    #[test]
    fn a_take_back_that_fails_leaves_the_head_dead() {
        let mut b = board(0);
        b.0.regs.insert(XBOW + 0x100 + 0x40 * 3 + 0x14, 0);
        let mut h = TextHead::new(b, BASE, Lane::Through, 1280, 1024).with_takeback(PLAN);
        h.driver_ran();
        assert_eq!(h.reset(BLUE, WHITE), Err(hal_display::Fault));
    }

    #[test]
    fn a_head_with_no_take_back_leaves_the_board_alone() {
        let mut h = TextHead::new(board(0), BASE, Lane::Through, 1280, 1024);
        h.driver_ran();
        assert!(h.bus().0.ops.is_empty());
    }

    #[test]
    fn a_cut_command_leaves_a_header_open_and_its_value_owed() {
        let mut g = gdi();
        assert!(g.cut_command());
        // the header of a write to the block start register: the framing's high word with the register in bits 16:8
        assert_eq!(g.bus_inner().0.io_writes(), [(BASE + 0x120400, 4, 0x0018_4604)]);
        assert_eq!((g.accounting().is_open(), g.accounting().owed, g.accounting().first), (true, 1, 0x0018_4604));
        assert!(!g.cut_command(), "a command is already open");
        assert!(!g.fill(Rect::new(0, 0, 8, 8), 0), "the writer refuses a new command until the open one is finished");
    }

    #[test]
    fn a_whole_command_is_not_a_cut_one() {
        let mut acct = Accounting::new();
        let mut b = bus();
        assert_eq!(fifo().send_cut(&mut b, &mut acct, &[0x0018_4604, 0]), Err(StreamError::Board(Error::BadCommand(0))));
        assert!(b.0.io_writes().is_empty());
    }
}
