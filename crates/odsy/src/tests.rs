use crate::fifo::{Fifo, Frame, BURST_WORDS, STATUS0_LOW_WATER};
use crate::probe::{microcode_ready, probe, probe_lane, ProbeError};
use crate::words::{pio_cell, quad_fill, rect_copy, triangle, Cell, Sink, BURST_PIXELS, COPY_WORDS, TRIANGLE_WORDS};
use crate::{Gdi, Window};
use cmd_core::{Error, Framer, Stall, SyncPolicy, Wait};
use gdi_core::{Chip, GlTri, Mirror, Point, Rect};
use mmio::rec::{Op, Recorder};
use mmio::{Io, Lane};
use std::vec;
use std::vec::Vec;

const BASE: u64 = 0x1_0000_0000;
const PORT: u64 = BASE + 0x110000;
const STATUS: u64 = BASE + 0x1064;
const ID: u32 = (2 << 28) | (0xc013 << 12) | (0x23 << 1);
const SMALL: Wait = Wait { polls: 4, stall_us: 1 };

struct Board {
    rec: Recorder,
    stalls: u32,
}

impl Board {
    fn new() -> Self {
        Board { rec: Recorder::new(), stalls: 0 }
    }

    /// A board whose command FIFO has room.
    fn ready() -> Self {
        let mut b = Board::new();
        b.rec.regs.insert(STATUS, STATUS0_LOW_WATER as u64);
        b
    }

    fn syncs(&self) -> usize {
        self.rec.ops.iter().filter(|o| matches!(o, Op::Sync)).count()
    }

    fn status_reads(&self) -> usize {
        self.rec.io_reads().iter().filter(|r| r.0 == STATUS).count()
    }

    /// The words stored to the command port, unswapped, for a pass-through rule.
    fn stored(&self) -> Vec<u32> {
        self.rec.io_writes().iter().filter(|w| w.0 == PORT).map(|w| w.2 as u32).collect()
    }
}

impl Io for Board {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.rec.io_read(pa, bytes)
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.rec.io_write(pa, bytes, v)
    }

    fn sync(&mut self) {
        self.rec.sync()
    }
}

impl Stall for Board {
    fn stall_us(&mut self, _us: u32) {
        self.stalls += 1;
    }
}

fn window(lane: Lane) -> Window {
    Window { base: BASE, lane }
}

fn fifo(sync: SyncPolicy) -> Fifo {
    Fifo::new(window(Lane::Through), sync, SMALL)
}

/// The words of a data file: hex tokens, `#` to end of line is a comment.
fn data(text: &str) -> Vec<u32> {
    text.lines().flat_map(|l| l.split('#').next().unwrap().split_whitespace()).map(|t| u32::from_str_radix(t, 16).unwrap()).collect()
}

const QUAD: &str = include_str!("../tests/data/quad_fill.txt");
const COPY: &str = include_str!("../tests/data/rect_copy.txt");
const CELL_3X2: &str = include_str!("../tests/data/pio_cell_3x2.txt");
const CELL_16X1: &str = include_str!("../tests/data/pio_cell_16x1.txt");

// ---- probe

#[test]
fn probe_reads_the_identity_then_the_strap_word() {
    let mut b = Board::new();
    b.rec.regs.insert(BASE + 4, ID as u64);
    b.rec.regs.insert(BASE + 0x106c, 1 << 30);
    let board = probe(&mut b, &window(Lane::Through)).unwrap();
    assert_eq!((board.revision, board.memory_mb), (2, 64));
    assert_eq!(b.rec.io_reads(), [(BASE + 4, 4), (BASE + 0x106c, 4)]);
    assert!(b.rec.io_writes().is_empty());
}

#[test]
fn probe_refuses_another_part_and_the_revisions_the_shipped_driver_refuses() {
    for (id, want) in [
        (ID & !(0xffff << 12), ProbeError::NotOdyssey(ID & !(0xffff << 12))),
        (ID & !(0x7ff << 1), ProbeError::NotOdyssey(ID & !(0x7ff << 1))),
        ((ID & 0x0fff_ffff) | 4 << 28, ProbeError::Revision(4)),
        ((ID & 0x0fff_ffff) | 8 << 28, ProbeError::Revision(8)),
        ((ID & 0x0fff_ffff) | 0 << 28, ProbeError::Revision(0)),
    ] {
        let mut b = Board::new();
        b.rec.regs.insert(BASE + 4, id as u64);
        assert_eq!(probe(&mut b, &window(Lane::Through)), Err(want));
    }
    for rev in [1u32, 3, 9, 15] {
        let mut b = Board::new();
        b.rec.regs.insert(BASE + 4, ((ID & 0x0fff_ffff) | rev << 28) as u64);
        assert_eq!(probe(&mut b, &window(Lane::Through)).unwrap().revision, rev);
    }
}

#[test]
fn memory_follows_the_strap_word() {
    for (strap, mb) in [(0u32, 32), (1 << 30, 64), (2 << 30, 128), (3 << 30, 32)] {
        let mut b = Board::new();
        b.rec.regs.insert(BASE + 4, ID as u64);
        b.rec.regs.insert(BASE + 0x106c, strap as u64 | 0x7f);
        assert_eq!(probe(&mut b, &window(Lane::Through)).unwrap().memory_mb, mb);
    }
}

#[test]
fn the_lane_probe_finds_the_one_rule_that_reads_the_identity() {
    // where the identity register's bytes sit under each rule
    for (lane, pa, raw) in [(Lane::Through, BASE + 4, ID), (Lane::Xor4, BASE, ID), (Lane::Reversed, BASE + 4, ID.swap_bytes())] {
        let mut b = Board::new();
        b.rec.regs.insert(pa, raw as u64);
        assert_eq!(probe_lane(&mut b, BASE), Ok(lane), "{lane:?}");
        // each rule is read once, in the probe's order
        assert_eq!(b.rec.io_reads(), [(BASE + 4, 4), (BASE, 4), (BASE + 4, 4)], "{lane:?}");
    }
}

#[test]
fn the_lane_probe_refuses_a_silent_board_and_an_ambiguous_one() {
    assert_eq!(probe_lane(&mut Board::new(), BASE), Err(ProbeError::NoLane));
    let mut b = Board::new();
    b.rec.regs.insert(BASE + 4, ID as u64);
    b.rec.regs.insert(BASE, ID as u64);
    assert_eq!(probe_lane(&mut b, BASE), Err(ProbeError::AmbiguousLane));
}

#[test]
fn the_ready_word_is_the_microcode_probe_value() {
    let mut b = Board::new();
    assert!(!microcode_ready(&mut b, &window(Lane::Through)));
    b.rec.regs.insert(BASE + 0x201594, 0x003d_0046);
    assert!(microcode_ready(&mut b, &window(Lane::Through)));
}

// ---- words

fn cell_words(c: Cell, pixel: impl Fn(u32, u32) -> u32) -> Vec<u32> {
    let mut v = Vec::new();
    pio_cell(&mut v, c, |r, out| {
        for (i, o) in out.iter_mut().enumerate() {
            *o = pixel(r, i as u32);
        }
    });
    v
}

#[test]
fn the_quad_fill_words_equal_the_public_drivers_sequence() {
    let mut v = Vec::new();
    quad_fill(&mut v, 10, 20, 30, 40, 0x0033_2211);
    assert_eq!(v, data(QUAD));
    assert_eq!(v.len(), 23);
}

#[test]
fn the_copy_words_equal_the_public_drivers_sequence() {
    let mut v = Vec::new();
    rect_copy(&mut v, 10, 20, 30, 40, 100, 200);
    assert_eq!(v, data(COPY));
    assert_eq!(v.len(), COPY_WORDS);
}

#[test]
fn the_pio_cell_words_equal_the_public_drivers_sequence_but_for_the_row_header() {
    assert_eq!(cell_words(Cell { x: 32, y: 48, w: 3, h: 2 }, |r, i| 0x0010_0000 | r << 8 | i), data(CELL_3X2));
    assert_eq!(cell_words(Cell { x: 0, y: 0, w: 16, h: 1 }, |_, i| 0x0020_0000 | i), data(CELL_16X1));
}

/// The format operand after each row's `0x4570`, which the board reads as the length of the row's first burst.
fn row_headers(w: &[u32]) -> Vec<u32> {
    w.windows(3).filter(|t| t[0] == 0x4570 && t[2] == 0x71).map(|t| t[1]).skip(1).collect()
}

#[test]
fn a_row_header_counts_the_pixels_of_the_rows_first_burst() {
    for w in 1..=16u32 {
        let words = cell_words(Cell { x: 0, y: 0, w, h: 2 }, |_, i| i);
        let want = w.min(BURST_PIXELS);
        assert_eq!(row_headers(&words).iter().map(|h| h >> 20 & 0xf).collect::<Vec<_>>(), [want, want], "width {w}");
        assert!(row_headers(&words).iter().all(|h| h & !(0xf << 20) == 0x0f01_104c), "width {w}");
    }
}

#[test]
fn every_data_stream_frames_into_whole_commands() {
    for text in [QUAD, COPY, CELL_3X2, CELL_16X1] {
        let w = data(text);
        let mut at = 0;
        while at < w.len() {
            let n = Frame.len(w[at]) as usize;
            assert!(n != 0, "word {at} starts no command");
            at += n;
        }
        assert_eq!(at, w.len());
    }
}

#[test]
fn cell_chunks_are_whole_commands_so_a_sink_may_send_between_them() {
    struct Chunks(Vec<Vec<u32>>);
    impl Sink for Chunks {
        fn put(&mut self, w: &[u32]) {
            self.0.push(w.to_vec());
        }
    }
    let mut c = Chunks(Vec::new());
    pio_cell(&mut c, Cell { x: 0, y: 0, w: 16, h: 3 }, |_, out| out.fill(1));
    // prelude, three rows, tail
    assert_eq!(c.0.iter().map(Vec::len).collect::<Vec<_>>(), [47, 21, 21, 21, 29]);
    for ch in &c.0 {
        let mut at = 0;
        while at < ch.len() {
            at += Frame.len(ch[at]) as usize;
        }
        assert_eq!(at, ch.len());
    }
}

// ---- writer

#[test]
fn a_fill_is_one_poll_all_its_words_and_one_sync() {
    let mut b = Board::ready();
    let mut f = fifo(SyncPolicy::PerBurst);
    f.send(&mut b, &data(QUAD)).unwrap();
    assert_eq!(b.stored(), data(QUAD));
    assert_eq!((b.status_reads(), b.syncs()), (1, 1));
    assert_eq!(f.acct.sent, 23);
    // the poll comes first and the sync last
    assert!(matches!(b.rec.ops[0], Op::IoRead { pa: STATUS, .. }));
    assert_eq!(b.rec.ops.last(), Some(&Op::Sync));
}

#[test]
fn the_shipped_form_syncs_after_every_word() {
    let mut b = Board::ready();
    fifo(SyncPolicy::PerWord).send(&mut b, &data(QUAD)).unwrap();
    assert_eq!((b.status_reads(), b.syncs()), (1, 23));
}

#[test]
fn a_run_of_exactly_the_burst_size_is_one_burst_and_one_more_word_is_a_second() {
    let pad = 0x0001_0046;
    for (n, bursts) in [(BURST_WORDS as usize, 1), (BURST_WORDS as usize + 1, 2)] {
        let mut b = Board::ready();
        fifo(SyncPolicy::PerBurst).send(&mut b, &vec![pad; n]).unwrap();
        assert_eq!(b.stored().len(), n);
        assert_eq!((b.status_reads(), b.syncs()), (bursts, bursts), "{n} words");
    }
}

#[test]
fn a_command_is_never_split_across_bursts() {
    // 341 three-word commands are 1023 words; the next would pass the bound
    let cmd = [0x0001_0840, 1, 2];
    let words: Vec<u32> = cmd.iter().copied().cycle().take(3 * 342).collect();
    let mut b = Board::ready();
    fifo(SyncPolicy::PerBurst).send(&mut b, &words).unwrap();
    assert_eq!(b.stored(), words);
    assert_eq!((b.status_reads(), b.syncs()), (2, 2));
    let first_sync = b.rec.ops.iter().position(|o| matches!(o, Op::Sync)).unwrap();
    let before = b.rec.ops[..first_sync].iter().filter(|o| matches!(o, Op::IoWrite { .. })).count();
    assert_eq!(before, 1023);
}

#[test]
fn a_full_fifo_holds_the_writer_at_its_poll_bound_and_kills_the_board() {
    let mut b = Board::new();
    let mut f = fifo(SyncPolicy::PerBurst);
    assert_eq!(f.send(&mut b, &data(QUAD)), Err(Error::Timeout));
    assert_eq!((b.status_reads(), b.stalls), (4, 3));
    assert!(b.rec.io_writes().is_empty() && b.syncs() == 0);
    assert!(f.acct.is_dead());
    let reads = b.rec.io_reads().len();
    assert_eq!(f.send(&mut b, &data(QUAD)), Err(Error::Dead));
    assert_eq!(b.rec.io_reads().len(), reads);
}

#[test]
fn the_writer_waits_for_low_water_and_then_sends() {
    let mut b = Board::new();
    b.rec.queue(STATUS, 0);
    b.rec.queue(STATUS, 0);
    b.rec.queue(STATUS, STATUS0_LOW_WATER as u64);
    fifo(SyncPolicy::PerBurst).send(&mut b, &data(QUAD)).unwrap();
    assert_eq!((b.status_reads(), b.stalls), (3, 2));
    assert_eq!(b.stored().len(), 23);
}

#[test]
fn a_run_that_does_not_frame_touches_nothing() {
    let mut b = Board::ready();
    let mut f = fifo(SyncPolicy::PerBurst);
    assert_eq!(f.send(&mut b, &[0]), Err(Error::BadCommand(0)));
    assert_eq!(f.send(&mut b, &[0x0001_0443]), Err(Error::Truncated(0)));
    assert!(b.rec.ops.is_empty());
}

#[test]
fn stores_follow_the_lane_rule() {
    let words = [0x0001_0443, 0xfa];
    for (lane, pa, v1) in [(Lane::Through, PORT, 0xfa), (Lane::Xor4, PORT ^ 4, 0xfa), (Lane::Reversed, PORT, 0xfa000000)] {
        // the status word is read through the same rule
        let mut b = Board::new();
        b.rec.regs.insert(lane.addr(STATUS, 4), lane.wire32(STATUS0_LOW_WATER) as u64);
        Fifo::new(window(lane), SyncPolicy::PerBurst, SMALL).send(&mut b, &words).unwrap();
        let w: Vec<_> = b.rec.io_writes().into_iter().filter(|w| w.0 == pa || w.0 == PORT).collect();
        assert_eq!(w.len(), 2);
        assert_eq!((w[1].0, w[1].2), (pa, v1), "{lane:?}");
    }
}

// ---- head

fn gdi(b: Board) -> Gdi<Board> {
    Gdi::new(b, fifo(SyncPolicy::PerBurst))
}

#[test]
fn the_head_fills_with_a_quad() {
    let mut g = gdi(Board::ready());
    assert!(g.fill(Rect::new(10, 20, 40, 60), 0xff33_2211));
    assert_eq!(g.bus.stored(), data(QUAD));
    assert_eq!((g.bus.status_reads(), g.bus.syncs()), (1, 1));
}

#[test]
fn the_head_counts_its_bus_accesses_and_resets_the_count() {
    let mut g = gdi(Board::ready());
    assert_eq!(g.bus(), (0, 0));
    assert!(g.fill(Rect::new(10, 20, 40, 60), 0xff33_2211));
    let ops = &g.bus.rec;
    assert_eq!(g.bus(), (ops.io_writes().len() as u32, ops.io_reads().len() as u32));
    assert!(g.bus().0 > 0 && g.bus().1 > 0);
    g.bus_reset();
    assert_eq!(g.bus(), (0, 0));
}

#[test]
fn a_fill_on_a_dead_board_says_so_and_an_empty_one_draws_nothing() {
    let mut g = gdi(Board::new());
    assert!(g.fill(Rect::new(5, 5, 5, 9), 1));
    assert!(g.bus.rec.ops.is_empty());
    assert!(!g.fill(Rect::new(0, 0, 4, 4), 1));
    assert!(!g.fill(Rect::new(0, 0, 4, 4), 1));
    assert_eq!(g.bus.status_reads(), 4);
}

fn mirror(buf: &[u8], w: i32, h: i32, bpp: u32) -> Mirror {
    // SAFETY: the buffer outlives the mirror in every test and holds w * h pixels
    unsafe { Mirror::new(buf.as_ptr(), (w as u32 * bpp) as isize, w, h, bpp) }
}

fn pixels(w: i32, h: i32) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..h {
        for x in 0..w {
            v.extend_from_slice(&[x as u8, y as u8, 0x40, 0xff]);
        }
    }
    v
}

#[test]
fn a_push_is_cells_of_sixteen_with_the_mirrors_pixels() {
    let buf = pixels(20, 2);
    let m = mirror(&buf, 20, 2, 4);
    let mut g = gdi(Board::ready());
    g.push(&m, Rect::new(0, 0, 20, 2));
    let px = |x0: u32| move |r: u32, i: u32| (x0 + i) | r << 8 | 0x40 << 16;
    let mut want = cell_words(Cell { x: 0, y: 0, w: 16, h: 2 }, px(0));
    want.extend(cell_words(Cell { x: 16, y: 0, w: 4, h: 2 }, px(16)));
    assert_eq!(g.bus.stored(), want);
    // both cells fit one stage, so one burst
    assert_eq!((g.bus.status_reads(), g.bus.syncs()), (1, 1));
}

#[test]
fn a_tall_push_goes_out_in_bursts_and_every_word_arrives() {
    let buf = pixels(12, 60);
    let m = mirror(&buf, 12, 60, 4);
    let mut g = gdi(Board::ready());
    g.push(&m, Rect::new(0, 0, 12, 60));
    let want = cell_words(Cell { x: 0, y: 0, w: 12, h: 60 }, |r, i| i | r << 8 | 0x40 << 16);
    assert_eq!(want.len(), 47 + 60 * 16 + 29);
    assert_eq!(g.bus.stored(), want);
    assert!(g.bus.syncs() >= 2);
    assert_eq!(g.bus.syncs(), g.bus.status_reads());
    assert_eq!(g.accounting().sent, want.len() as u64);
}

#[test]
fn a_push_of_a_mirror_that_is_not_32_bit_draws_nothing() {
    let buf = vec![0u8; 16 * 4];
    let m = mirror(&buf, 16, 4, 1);
    let mut g = gdi(Board::ready());
    g.push(&m, Rect::new(0, 0, 16, 4));
    assert!(g.bus.rec.ops.is_empty());
}

#[test]
fn the_head_copies_apart_blocks_with_the_boards_copy() {
    let mut g = gdi(Board::ready());
    assert!(g.copy(Point { x: 10, y: 20 }, Rect::new(100, 200, 130, 240)));
    assert_eq!(g.bus.stored(), data(COPY));
    assert_eq!((g.bus.status_reads(), g.bus.syncs()), (1, 1));
}

#[test]
fn a_copy_that_overlaps_or_leaves_the_operand_fields_is_left_to_the_push() {
    let mut g = gdi(Board::ready());
    // overlapping in x only, then in y only, then a corner touch that is apart
    assert!(!g.copy(Point { x: 4, y: 0 }, Rect::new(0, 0, 8, 8)));
    assert!(!g.copy(Point { x: 0, y: 4 }, Rect::new(0, 0, 8, 8)));
    assert!(!g.copy(Point { x: 0, y: 0 }, Rect::new(0, 0, 8, 8)));
    // a source or destination outside 16 bits cannot be named
    assert!(!g.copy(Point { x: -1, y: 0 }, Rect::new(10, 10, 18, 18)));
    assert!(!g.copy(Point { x: 0, y: 0 }, Rect::new(0x1_0000, 0, 0x1_0008, 8)));
    assert!(g.bus.rec.ops.is_empty());
    assert!(g.copy(Point { x: 8, y: 8 }, Rect::new(0, 0, 8, 8)));
    assert_eq!(g.bus.stored().len(), COPY_WORDS);
}

#[test]
fn an_empty_copy_draws_nothing_and_a_dead_board_cannot_copy() {
    let mut g = gdi(Board::ready());
    assert!(g.copy(Point { x: 0, y: 0 }, Rect::new(30, 30, 30, 40)));
    assert!(g.bus.rec.ops.is_empty());
    let mut g = gdi(Board::new());
    assert!(!g.copy(Point { x: 0, y: 0 }, Rect::new(30, 30, 40, 40)));
    assert!(!g.copy(Point { x: 0, y: 0 }, Rect::new(30, 30, 40, 40)));
}

#[test]
fn everything_else_punts() {
    let mut g = gdi(Board::ready());
    assert!(!g.glyph_accel());
    assert!(!g.set_pointer(None, Point { x: 0, y: 0 }, None));
    assert!(g.bus.rec.ops.is_empty());
}

// ---- OpenGL triangles

const READY_WORD: u64 = BASE + 0x201594;

fn gl_gdi(b: Board) -> Gdi<Board> {
    gdi(b).with_window(window(Lane::Through))
}

fn gl_tri(depth: bool) -> GlTri {
    GlTri {
        xyz: [[10.0, 20.5, 0.25], [90.0, 20.5, 0.5], [50.0, 70.0, 0.75]],
        rgba: [[255.0, 0.0, 127.5, 255.0], [0.4, 254.6, 300.0, 255.0], [-3.0, 128.0, 64.0, 255.0]],
        smooth: true,
        depth,
        depth_func: 1,
        depth_write: true,
        tex: None,
    }
}

#[test]
fn a_triangle_is_begin_four_a_colour_and_a_float_position_per_vertex_and_end() {
    let mut w = Vec::new();
    triangle(&mut w, [[1.0, 2.0, 0.5], [3.0, 4.0, 0.0], [5.0, 6.0, 1.0]], [[1, 2, 3], [4, 5, 6], [7, 8, 9]]);
    let want = [
        0x14400, 4, 0xc580_cc08, 1, 2, 3, 0x8080_cc03, 0x3f80_0000, 0x4000_0000, 0x3f00_0000, 0xc580_cc08, 4, 5, 6, 0x8080_cc03, 0x4040_0000,
        0x4080_0000, 0, 0xc580_cc08, 7, 8, 9, 0x8080_cc03, 0x40a0_0000, 0x40c0_0000, 0x3f80_0000, 0x14001,
        // the quick settle
        0x10443, 0xfa, 0x10046, 0x10046,
    ];
    assert_eq!(w, want);
    assert_eq!(w.len(), TRIANGLE_WORDS);
    let mut at = 0;
    while at < w.len() {
        at += Frame.len(w[at]) as usize;
    }
    assert_eq!(at, w.len(), "whole commands");
}

#[test]
fn the_head_draws_a_triangle_with_rounded_clamped_colours_and_counts_it() {
    let mut g = gl_gdi(Board::ready());
    assert!(g.gl_triangle(&gl_tri(false)));
    let mut want = Vec::new();
    triangle(&mut want, gl_tri(false).xyz, [[255, 0, 128], [0, 255, 255], [0, 128, 64]]);
    assert_eq!(g.bus.stored(), want);
    assert_eq!(g.gl_triangles(), 1);
    assert!(g.gl_triangle(&gl_tri(false)));
    assert_eq!(g.gl_triangles(), 2);
}

#[test]
fn a_non_finite_triangle_is_refused_and_touches_nothing() {
    let mut g = gl_gdi(Board::ready());
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut t = gl_tri(false);
        t.xyz[1][2] = bad;
        assert!(!g.gl_triangle(&t));
    }
    assert!(g.bus.rec.ops.is_empty());
    assert_eq!(g.gl_triangles(), 0);
}

#[test]
fn a_depth_tested_triangle_turns_the_test_on_and_off_and_scales_z_to_the_far_plane() {
    let mut g = gl_gdi(Board::ready());
    let mut t = gl_tri(true);
    t.xyz = [[1.0, 2.0, 0.5], [3.0, 4.0, 0.0], [5.0, 6.0, 1.0]];
    assert!(g.gl_triangle(&t));
    let w = g.bus.stored();
    // depth test (0x004 bit 16), LESS, colour and depth writes
    assert_eq!(w[..6], [0x10404, 0x1_0000, 0x10420, 1, 0x10452, 0x01f0_0000]);
    let z: Vec<u32> = (0..3).map(|v| w[6 + 2 + 8 * v + 7]).collect();
    assert_eq!(z, [0x4f7f_ffc0, 0, 0x4fff_ffc0]);
    assert_eq!(w[w.len() - 4..], [0x10404, 0, 0x10452, 0x00f0_0000]);
}

#[test]
fn a_depth_clear_is_a_quad_that_writes_depth_and_no_colour() {
    let mut g = gl_gdi(Board::ready());
    g.gl_clear_depth(Rect { left: 2, top: 3, right: 10, bottom: 11 }, 0xff_ffff);
    let w = g.bus.stored();
    assert_eq!(w[..8], [0x10404, 0x1_0000, 0x10420, 7, 0x10452, 0x0100_0000, 0x14400, 7]);
    assert_eq!(w[8..12], [0x8080_cc03, 2.0f32.to_bits(), 3.0f32.to_bits(), 0x4fff_ffc0]);
    assert_eq!(w[w.len() - 4..], [0x10404, 0, 0x10452, 0x00f0_0000]);
}

#[test]
fn a_triangle_on_a_dead_board_is_refused_and_not_counted() {
    let mut g = gl_gdi(Board::new());
    assert!(!g.gl_triangle(&gl_tri(false)));
    assert!(!g.gl_triangle(&gl_tri(false)));
    assert_eq!(g.gl_triangles(), 0);
}

#[test]
fn opengl_asks_for_the_engine_only_once_the_microcode_ready_word_reads() {
    let mut b = Board::ready();
    let mut g = gl_gdi(Board::ready());
    assert!(!g.gl_ready(), "no ready word");
    g.bus.rec.regs.insert(READY_WORD, 0x003d_0045);
    assert!(!g.gl_ready(), "a wrong ready word");
    g.bus.rec.regs.insert(READY_WORD, 0x003d_0046);
    assert!(g.gl_ready());
    // a head given no window cannot read the word, so it never offers the engine
    b.rec.regs.insert(READY_WORD, 0x003d_0046);
    assert!(!gdi(b).gl_ready());
}

#[test]
fn a_dead_board_is_not_ready_for_opengl_whatever_it_reads() {
    let mut g = gl_gdi(Board::new());
    g.bus.rec.regs.insert(READY_WORD, 0x003d_0046);
    assert!(!g.fill(Rect::new(0, 0, 4, 4), 1));
    assert!(!g.gl_ready());
}

// ---- start-up and driver set-up

fn started_board() -> Board {
    let mut b = Board::ready();
    b.rec.regs.insert(BASE + 4, ID as u64);
    b.rec.regs.insert(BASE + 0x106c, 2 << 30);
    b.rec.regs.insert(BASE + 0x201594, 0x003d_0046);
    b
}

#[test]
fn start_resets_first_and_sets_the_command_fifo_up_in_the_prom_order() {
    use crate::startup::start;
    let mut b = started_board();
    let board = start(&mut b, &window(Lane::Through), 8, None).unwrap();
    assert_eq!(board.memory_mb, 128);
    let w = b.rec.io_writes();
    assert_eq!(w[0], (BASE + 0x100c, 4, 0x200));
    assert_eq!(w[1], (BASE + 0x1004, 4, 8 << 19));
    // the command FIFO's five set-up doublewords, register id in the high word, then the bare 0x46 word
    let fifo: Vec<(u8, u64)> = w.iter().filter(|x| x.0 == PORT).map(|x| (x.1, x.2)).collect();
    let dw = |id: u64, v: u64| (8u8, id << 32 | v);
    assert_eq!(&fifo[..9], [(4, 0x0001_0854), (4, 0), (4, 0x0fff_ffff), dw(0x6b0, 0), dw(0x6b1, 0x100), dw(0x6b3, 0x5e50), dw(0x6b2, 0x7dc0), dw(0x7b5, 1), (4, 0x0001_0046)]);
    assert_eq!(fifo.last(), Some(&dw(0x7f0, 0x3b9a_ca00)));
    // the scan-out size is the last thing set
    let last = w.last().unwrap();
    assert_eq!((last.0, last.1, last.2), (BASE + 0x400000, 8, 0x3000_0001u64 << 32 | (0x2803u64 << 14) << 32 | 1024));
}

#[test]
fn start_stops_when_the_self_test_word_is_wrong() {
    use crate::startup::{start, StartError};
    let mut b = started_board();
    b.rec.regs.insert(BASE + 0x201594, 0);
    assert_eq!(start(&mut b, &window(Lane::Through), 8, None), Err(StartError::SelfTest(0)));
    assert!(b.rec.io_writes().iter().all(|w| w.0 != PORT || w.2 != 0x3b9a_ca00 | 0x7f0 << 32), "no microcode or later word after a failed test");
}

#[test]
fn setup_words_frame_as_whole_commands() {
    let mut words = Vec::<u32>::new();
    crate::setup::engine_words(&mut words);
    let mut i = 0;
    while i < words.len() {
        let n = Frame.len(words[i]) as usize;
        assert!(n >= 1, "a zero word starts no command at {i}");
        i += n;
    }
    assert_eq!(i, words.len());
    assert_eq!(words[0], 0x2000_8003);
}

#[test]
fn an_operand_count_of_fifteen_means_sixteen() {
    assert_eq!(Frame.len(0x9080_bda2), 17);
    assert_eq!(Frame.len(0x0001_0443), 2);
}

// ---- text head

use crate::head::TextHead;
use hal_display::{Head, Rgb, BLUE, WHITE};

fn text_head(b: Board) -> TextHead<Board> {
    TextHead::new(b, fifo(SyncPolicy::PerBurst), 1280, 1024)
}

fn quads(parts: &[(i32, i32, u32, u32, u32)]) -> Vec<u32> {
    let mut v = Vec::new();
    for &(x, y, w, h, c) in parts {
        quad_fill(&mut v, x, y, w, h, c);
    }
    v
}

#[test]
fn the_text_head_clears_to_the_background_then_fills_with_it() {
    let mut h = text_head(Board::ready());
    h.reset(BLUE, WHITE).unwrap();
    h.fill(8, 16, 100, 2).unwrap();
    assert_eq!(h.bus().stored(), quads(&[(0, 0, 1280, 1024, 0x00aa_0000), (8, 16, 100, 2, 0x00aa_0000)]));
}

#[test]
fn a_glyph_is_its_background_and_a_quad_for_each_run_of_set_bits_in_one_burst() {
    let mut h = text_head(Board::ready());
    h.reset(Rgb(1, 2, 3), Rgb(0xff, 0x80, 0x40)).unwrap();
    let before = (h.bus().stored().len(), h.bus().status_reads());
    h.glyph(16, 32, 8, &[0b1100_0000, 0b0000_0011, 0]).unwrap();
    let (back, fore) = (0x0003_0201, 0x0040_80ff);
    assert_eq!(h.bus().stored()[before.0..], quads(&[(16, 32, 8, 3, back), (16, 32, 2, 1, fore), (22, 33, 2, 1, fore)])[..]);
    assert_eq!(h.bus().status_reads() - before.1, 1);
    assert_eq!(h.copy_up(0, 1280, 100, 16), Ok(false));
}

#[test]
fn a_board_that_never_drains_is_a_fault_not_a_hang() {
    let mut h = text_head(Board::new());
    assert_eq!(h.reset(BLUE, WHITE), Err(hal_display::Fault));
    let reads = h.bus().status_reads();
    assert_eq!(h.fill(0, 0, 8, 8), Err(hal_display::Fault));
    assert_eq!(h.bus().status_reads(), reads);
}

// ---- taking the board back after a display driver

#[test]
fn driver_ran_resets_and_restarts_the_board_then_the_head_draws() {
    let mut h = TextHead::new(started_board(), fifo(SyncPolicy::PerBurst), 1280, 1024).with_takeback(window(Lane::Through), 8);
    h.driver_ran();
    let mut set_up = Vec::<u32>::new();
    crate::setup::engine_words(&mut set_up);
    assert_eq!(h.bus().rec.io_writes()[0], (BASE + 0x100c, 4, 0x200));
    assert!(h.bus().stored().ends_with(&set_up), "the console driver's words are the last through the command port");
    let sent = h.bus().stored().len();
    h.reset(BLUE, WHITE).unwrap();
    assert_eq!(h.bus().stored()[sent..], quads(&[(0, 0, 1280, 1024, 0x00aa_0000)])[..]);
}

#[test]
fn driver_ran_loads_the_microcode_the_miniport_handed_over() {
    let sent = |ucode: Option<&'static [[u8; 12]]>| {
        let mut h = TextHead::new(started_board(), fifo(SyncPolicy::PerBurst), 1280, 1024).with_takeback(window(Lane::Through), 8);
        if let Some(r) = ucode {
            h.set_microcode(r);
        }
        h.driver_ran();
        h.bus().stored().len()
    };
    let records: &'static [[u8; 12]] = std::boxed::Box::leak(vec![[0x5a; 12]; crate::ucode::LOADED_RECORDS].into_boxed_slice());
    // three sequencer words and six words for each record, on top of what the restart sends with no program
    assert_eq!(sent(Some(records)) - sent(None), 3 + 6 * crate::ucode::LOADED_RECORDS);
}

#[test]
fn a_take_back_that_fails_leaves_the_head_dead() {
    let mut b = started_board();
    b.rec.regs.insert(BASE + 0x201594, 0);
    let mut h = TextHead::new(b, fifo(SyncPolicy::PerBurst), 1280, 1024).with_takeback(window(Lane::Through), 8);
    h.driver_ran();
    assert_eq!(h.reset(BLUE, WHITE), Err(hal_display::Fault));
}

#[test]
fn a_head_with_no_take_back_leaves_the_board_alone() {
    let mut h = text_head(Board::ready());
    h.driver_ran();
    assert!(h.bus().rec.ops.is_empty());
}
