//! Token words, the FIFO writer and the 2D head against a board model that runs the two console tokens
//! into a framebuffer and counts every store to the FIFO window.
use crate::fifo::Fifo;
use crate::gdi::Chip;
use crate::probe::Board;
use crate::token::{color, recti2d, slot_addr, DATA_PORT};
use crate::Window;
use cmd_core::{Error, Stall, Wait};
use gdi_core::{Chip as _, Mirror, Point, Rect};
use mmio::{Io, Lane};
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

const FIFO: u64 = 0x40000;
const STATUS: u64 = 0x6a040;
const COLOR: u64 = FIFO + 0x648;
const RECT: u64 = FIFO + 0x654;

/// A board that answers the status count, runs `COLOR` and `RECTI2D` into a `w` by `h` framebuffer and
/// logs every FIFO store. Each status read reports the queued words and then drains `drain` of them.
struct Rig {
    w: usize,
    h: usize,
    fb: Vec<u8>,
    colour: u8,
    pending: Vec<u32>,
    count: u32,
    drain: u32,
    stuck: Option<u32>,
    overflowed: bool,
    log: Vec<(u64, u32)>,
    ports: BTreeMap<u64, u32>,
    mem: BTreeMap<u64, u32>,
    other_writes: u32,
}

impl Rig {
    fn new(w: usize, h: usize) -> Self {
        Rig { w, h, fb: vec![0; w * h], colour: 0, pending: Vec::new(), count: 0, drain: 20, stuck: None, overflowed: false, log: Vec::new(), ports: BTreeMap::new(), mem: BTreeMap::new(), other_writes: 0 }
    }

    fn board(&self) -> Board {
        Board { revision: 2, backend: 2, monitor: 0, planes: 8, z: false, engines: 1, ge_rev: 0, class: 0, width: self.w as u16, height: self.h as u16 }
    }

    fn stores(&self) -> usize {
        self.log.len()
    }
}

impl Io for Rig {
    fn io_read(&mut self, pa: u64, _: u8) -> u64 {
        if pa == STATUS {
            let c = self.stuck.unwrap_or(self.count);
            self.count = self.count.saturating_sub(self.drain);
            return (c << 6) as u64;
        }
        if pa == 0x6a07c {
            return 0xdead_beef;
        }
        if let Some(p) = self.ports.get(&pa) {
            return (*p as u64) << 24;
        }
        *self.mem.get(&pa).unwrap_or(&0) as u64
    }

    fn io_write(&mut self, pa: u64, _: u8, v: u64) {
        let v = v as u32;
        if !(FIFO..FIFO + 0x20000).contains(&pa) {
            self.other_writes += 1;
            self.mem.insert(pa, v);
            return;
        }
        self.log.push((pa, v));
        self.count += 1;
        self.overflowed |= self.count > 63;
        if pa == COLOR {
            self.colour = v as u8;
        } else if pa == RECT {
            self.pending = vec![v];
        } else if pa == DATA_PORT {
            self.pending.push(v);
        }
        if self.pending.len() == 4 {
            let p = core::mem::take(&mut self.pending);
            for y in p[1]..=p[3] {
                for x in p[0]..=p[2] {
                    self.fb[y as usize * self.w + x as usize] = self.colour;
                }
            }
        }
    }

    fn sync(&mut self) {}
}

impl Stall for Rig {
    fn stall_us(&mut self, _: u32) {}
}

const WIN: Window = Window { base: 0, lane: Lane::Through };

fn chip(rig: Rig) -> Chip<Rig> {
    let board = rig.board();
    Chip::new(rig, WIN, &board)
}

fn mirror(w: usize, h: usize, pix: &[u8]) -> Mirror {
    assert_eq!(pix.len(), w * h);
    unsafe { Mirror::new(pix.as_ptr(), w as isize, w as i32, h as i32, 1) }
}

fn rows(w: usize, rows: &[&[u8]]) -> Vec<u8> {
    rows.iter().flat_map(|r| {
        assert_eq!(r.len(), w);
        r.iter().copied()
    }).collect()
}

#[test]
fn tokens_address_their_slot_and_carry_the_box_in_four_words() {
    assert_eq!(slot_addr(402), 0x40648);
    assert_eq!(slot_addr(405), 0x40654);
    let c = color(9);
    assert_eq!((c.addr(), c.words()), (0x40648, &[9u32][..]));
    let r = recti2d(1, 2, 3, 4);
    assert_eq!((r.addr(), r.words()), (0x40654, &[1u32, 2, 3, 4][..]));
}

#[test]
fn a_fill_at_each_corner_stores_the_token_then_the_data_port_words() {
    let corners = [
        (Rect::new(0, 0, 4, 3), [0, 0, 3, 2]),
        (Rect::new(60, 0, 64, 3), [60, 0, 63, 2]),
        (Rect::new(0, 45, 4, 48), [0, 45, 3, 47]),
        (Rect::new(60, 45, 64, 48), [60, 45, 63, 47]),
    ];
    for (r, w) in corners {
        let mut c = chip(Rig::new(64, 48));
        assert!(c.fill(r, 7));
        let want = [(COLOR, 7), (RECT, w[0]), (DATA_PORT, w[1]), (DATA_PORT, w[2]), (DATA_PORT, w[3])];
        assert_eq!(c.b.log, want, "{r:?}");
        assert!(!c.b.overflowed);
    }
}

#[test]
fn a_push_of_known_runs_is_the_expected_stream_and_merges_vertically() {
    let pix = rows(8, &[&[1, 1, 2, 2, 2, 3, 3, 3], &[1, 1, 2, 2, 2, 3, 3, 3], &[1, 1, 1, 2, 2, 3, 3, 3], &[1, 1, 1, 2, 2, 3, 3, 3]]);
    let mut c = chip(Rig::new(8, 4));
    c.push(&mirror(8, 4, &pix), Rect::new(0, 0, 8, 4));
    let run = |p: u32, x0: u32, y0: u32, x1: u32, y1: u32| [(COLOR, p), (RECT, x0), (DATA_PORT, y0), (DATA_PORT, x1), (DATA_PORT, y1)];
    let want: Vec<(u64, u32)> = [run(1, 0, 0, 1, 1), run(2, 2, 0, 4, 1), run(3, 5, 0, 7, 3), run(1, 0, 2, 2, 3), run(2, 3, 2, 4, 3)].concat();
    assert_eq!(c.b.log, want);
    assert_eq!(c.stores(), 25);
    assert_eq!(c.b.fb, pix);
}

#[test]
fn a_run_repeated_with_a_different_extent_in_the_next_row_does_not_merge() {
    let pix = rows(4, &[&[5, 5, 5, 5], &[5, 5, 5, 0], &[5, 5, 5, 0]]);
    let mut c = chip(Rig::new(4, 3));
    c.push(&mirror(4, 3, &pix), Rect::new(0, 0, 4, 3));
    // row 0 is one run of four; rows 1 and 2 hold [0..2] of 5 and a 0 each, merged in pairs
    assert_eq!(c.stores(), 3 * 5);
    assert_eq!(c.b.fb, pix);
}

#[test]
fn a_fill_and_a_push_of_the_same_rectangle_give_the_same_mirror() {
    let r = Rect::new(3, 5, 41, 30);
    let mut pix = vec![0u8; 64 * 48];
    for y in r.top..r.bottom {
        for x in r.left..r.right {
            pix[y as usize * 64 + x as usize] = 7;
        }
    }
    let mut a = chip(Rig::new(64, 48));
    assert!(a.fill(r, 7));
    let mut b = chip(Rig::new(64, 48));
    b.push(&mirror(64, 48, &pix), Rect::new(0, 0, 64, 48));
    assert_eq!(a.b.fb, pix);
    assert_eq!(b.b.fb, a.b.fb);
    assert_eq!(a.stores(), 5);
}

/// The step 3 baseline: FIFO words a push of each scene costs, 5 a run.
#[test]
fn the_baseline_stores_per_scene() {
    let scenes: [(&str, Vec<u8>, u64); 4] = [
        ("solid", vec![3; 64 * 48], 5),
        ("two columns", (0..64 * 48).map(|i| (i % 64 >= 32) as u8).collect(), 10),
        ("row stripes", (0..64 * 48).map(|i| (i / 64 % 2) as u8).collect(), 48 * 5),
        ("checker", (0..64 * 48).map(|i| ((i % 64 + i / 64) % 2) as u8).collect(), 64 * 48 * 5),
    ];
    for (name, pix, want) in scenes {
        let mut c = chip(Rig::new(64, 48));
        c.push(&mirror(64, 48, &pix), Rect::new(0, 0, 64, 48));
        assert_eq!(c.stores(), want, "{name}");
        assert_eq!(c.b.fb, pix, "{name}");
        assert!(!c.b.overflowed, "{name}");
        std::println!("gr2 push baseline: {name}: {} stores", c.stores());
    }
}

#[test]
fn a_push_stays_inside_its_rectangle() {
    let pix = vec![9u8; 64 * 48];
    let mut c = chip(Rig::new(64, 48));
    c.push(&mirror(64, 48, &pix), Rect::new(10, 20, 14, 22));
    assert_eq!(c.stores(), 5);
    assert_eq!(c.b.fb.iter().filter(|&&p| p == 9).count(), 8);
}

#[test]
fn a_wait_that_times_out_is_an_error_and_the_board_stays_untouched() {
    let mut rig = Rig::new(64, 48);
    rig.stuck = Some(63);
    let mut f = Fifo::new(0, Lane::Through);
    f.wait = Wait { polls: 4, stall_us: 1 };
    assert_eq!(f.send(&mut rig, &[color(1)]), Err(Error::Timeout));
    assert!(f.acct.is_dead());
    assert_eq!(f.space.reads, 4);
    assert_eq!(f.send(&mut rig, &[color(1)]), Err(Error::Dead));
    assert_eq!(rig.stores(), 0);
}

#[test]
fn an_overflow_bit_reads_as_no_room() {
    let mut f = Fifo::new(0, Lane::Through);
    f.wait = Wait { polls: 2, stall_us: 1 };
    // status with bit 5 set and a count of zero
    struct Ovf(Rig);
    impl Io for Ovf {
        fn io_read(&mut self, pa: u64, b: u8) -> u64 {
            if pa == STATUS { 1 << 5 } else { self.0.io_read(pa, b) }
        }
        fn io_write(&mut self, pa: u64, b: u8, v: u64) {
            self.0.io_write(pa, b, v)
        }
        fn sync(&mut self) {}
    }
    impl Stall for Ovf {
        fn stall_us(&mut self, _: u32) {}
    }
    let mut o = Ovf(Rig::new(64, 48));
    assert_eq!(f.send(&mut o, &[color(1)]), Err(Error::Timeout));
    assert_eq!(o.0.stores(), 0);
}

#[test]
fn a_chip_with_a_dead_fifo_declines_and_reports_the_fault() {
    let mut rig = Rig::new(64, 48);
    rig.stuck = Some(63);
    let mut c = chip(rig);
    c.fifo.wait = Wait { polls: 2, stall_us: 1 };
    assert!(!c.fill(Rect::new(0, 0, 4, 4), 1));
    assert_eq!(c.fault(), Some(Error::Timeout));
    assert!(!c.fill(Rect::new(0, 0, 4, 4), 1));
    assert_eq!(c.b.stores(), 0);
}

#[test]
fn a_big_push_never_overflows_a_slow_draining_fifo() {
    let pix: Vec<u8> = (0..64 * 48).map(|i| ((i % 64 + i / 64) % 2) as u8).collect();
    let mut rig = Rig::new(64, 48);
    rig.drain = 5;
    let mut c = chip(rig);
    c.push(&mirror(64, 48, &pix), Rect::new(0, 0, 64, 48));
    assert!(!c.b.overflowed);
    assert_eq!(c.b.fb, pix);
    assert!(c.fifo.space.reads > 100);
}

#[test]
fn the_head_takes_solid_fills_and_declines_everything_else() {
    let mut c = chip(Rig::new(64, 48));
    assert!(!c.fill(Rect::new(0, 0, 4, 4), 0x100));
    assert!(!c.copy(Point { x: 0, y: 0 }, Rect::new(8, 8, 12, 12)));
    assert!(!c.glyph_accel());
    assert!(!c.set_pointer(None, Point::default(), None));
    assert_eq!(c.stores(), 0);
    // a fill off the screen is nothing to draw, and succeeds
    assert!(c.fill(Rect::new(100, 100, 120, 120), 1));
    assert_eq!(c.stores(), 0);
}

#[test]
fn a_fill_is_clipped_to_the_screen() {
    let mut c = chip(Rig::new(64, 48));
    assert!(c.fill(Rect::new(60, 44, 70, 60), 2));
    assert_eq!(c.b.log[1..], [(RECT, 60), (DATA_PORT, 44), (DATA_PORT, 63), (DATA_PORT, 47)]);
}

#[test]
fn the_bus_counts_stores_and_status_reads_since_the_last_reset() {
    let mut c = chip(Rig::new(64, 48));
    c.fill(Rect::new(0, 0, 4, 4), 1);
    assert_eq!(c.bus(), (5, 1));
    c.bus_reset();
    c.fill(Rect::new(0, 0, 4, 4), 1);
    assert_eq!(c.bus(), (5, 1));
}

#[test]
fn a_store_follows_the_probed_lane_rule() {
    for (lane, pa, v) in [(Lane::Through, RECT, 5), (Lane::Xor4, RECT ^ 4, 5), (Lane::Reversed, RECT, 5u32.swap_bytes())] {
        let mut rig = Rig::new(64, 48);
        let mut f = Fifo::new(0, lane);
        // the status word is read through the same rule: count 0 reads as 0 in every byte order
        f.send(&mut rig, &[recti2d(5, 0, 0, 0)]).unwrap();
        assert_eq!(rig.log[0], (pa, v), "{lane:?}");
    }
}

#[test]
fn a_revision_4_board_opens_without_a_store_to_the_board() {
    let mut rig = Rig::new(64, 48);
    // port 0: monitor code 0 in bits 7:4, ~4 below; port 1: back end 2, 24 planes, Z
    for (pa, v) in [(0x6c000, 0x0b), (0x6c004, 0x32), (0x6c008, 0), (0x6c00c, 0)] {
        rig.ports.insert(pa, v);
    }
    let c = Chip::open(rig, WIN).ok().unwrap();
    assert_eq!((c.stores(), c.b.other_writes), (0, 0));
}

#[test]
fn an_indigo_board_opens_without_a_store_to_the_board() {
    let mut rig = Rig::new(64, 48);
    for (pa, v) in [(0x6c000, 0xdd), (0x6c004, 0x04), (0x6c008, 0x34), (0x6c00c, 0x15)] {
        rig.ports.insert(pa, v);
    }
    let c = Chip::open(rig, WIN).ok().unwrap();
    assert_eq!((c.stores(), c.b.other_writes), (0, 0));
}

/// The recording double as a board: it answers every status read with an empty FIFO.
struct Recording(mmio::rec::Recorder);

impl Io for Recording {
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

impl Stall for Recording {
    fn stall_us(&mut self, _: u32) {}
}

/// What the display DLL's platform does when the head declines everything: a fill of a colour the board cannot take, a
/// copy and a text run are all pushed from the mirror, and the FIFO sees the runs in the order the dirty list holds them.
#[test]
fn an_all_punting_platform_pushes_the_mirror_as_ordered_fifo_runs() {
    use gdi_core::{Glyph, Platform};
    use mmio::rec::Op;

    let mut pix = vec![0u8; 16 * 12];
    let mut put = |x: usize, y: usize, p: u8| pix[y * 16 + x] = p;
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        put(x, y, 4);
    }
    for y in 4..6 {
        put(4, y, 5);
        put(5, y, 6);
    }
    for (x, p) in [(10, 7), (11, 7), (12, 8), (13, 8)] {
        put(x, 8, p);
    }
    for (x, p) in [(10, 7), (11, 7), (12, 9), (13, 9)] {
        put(x, 9, p);
    }
    let board = Board { revision: 2, backend: 2, monitor: 0, planes: 8, z: false, engines: 1, ge_rev: 0, class: 0, width: 16, height: 12 };
    let chip = Chip::new(Recording(mmio::rec::Recorder::new()), WIN, &board);
    let mut p = Platform::new(chip, mirror(16, 12, &pix));

    p.fill(Rect::new(0, 0, 2, 2), 0x100);
    p.copy(Point { x: 8, y: 0 }, Rect::new(4, 4, 6, 6));
    p.text(1, Rect::new(10, 8, 14, 10), &mut core::iter::empty::<Glyph>());
    assert_eq!(p.chip.bus(), (0, 0), "nothing reaches the board before the push");
    p.flush();

    let run = |c: u32, x0: u32, y0: u32, x1: u32, y1: u32| [(COLOR, c), (RECT, x0), (DATA_PORT, y0), (DATA_PORT, x1), (DATA_PORT, y1)];
    let want: Vec<(u64, u32)> = [run(4, 0, 0, 1, 1), run(5, 4, 4, 4, 5), run(6, 5, 4, 5, 5), run(7, 10, 8, 11, 9), run(8, 12, 8, 13, 8), run(9, 12, 9, 13, 9)].concat();
    let writes: Vec<(u64, u32)> = p.chip.b.0.ops.iter().filter_map(|op| match *op {
        Op::IoWrite { pa, bytes: 4, v } => Some((pa, v as u32)),
        Op::IoWrite { .. } => panic!("a store that is not a word"),
        _ => None,
    }).collect();
    assert_eq!(writes, want);
    assert!(matches!(p.chip.b.0.ops[0], Op::IoRead { pa: STATUS, bytes: 4 }), "the first access waits on the FIFO count");
    assert_eq!((p.stats.hw_fills, p.stats.hw_copies, p.stats.hw_text_runs, p.stats.pushes), (0, 0, 0, 3));
    assert_eq!(p.chip.bus().0, 30);
    assert!(p.chip.fault().is_none());
}

#[test]
fn the_registers_reply_round_trips_each_lane_rule_and_refuses_an_unknown_code() {
    use crate::gdi::RegsReply;
    for lane in [Lane::Through, Lane::Xor4, Lane::Reversed] {
        assert_eq!(RegsReply::new(0xbf00_0000, lane).lane(), Some(lane));
    }
    assert_eq!(RegsReply { base: 0, lane: 3 }.lane(), None);
    assert_eq!(core::mem::size_of::<RegsReply>(), 8);
}

/// A board for the cursor: a status word with room, a readable `sysctl`, and a log of every store as (offset, value),
/// a port's value taken from its lane.
struct CursorRig {
    ev: Vec<(u64, u32)>,
    sysctl: u8,
}

impl Io for CursorRig {
    fn io_read(&mut self, pa: u64, _: u8) -> u64 {
        match pa {
            0x6c11c => 0x0200_0000,
            0x6c058 => (self.sysctl as u64) << 24,
            _ => 0,
        }
    }
    fn io_write(&mut self, pa: u64, _: u8, v: u64) {
        let half = pa == 0x6c040 || pa == 0x6c048;
        let v = if half { v >> 16 } else { v >> 24 } as u32;
        if pa == 0x6c058 {
            self.sysctl = v as u8;
        }
        self.ev.push((pa, v));
    }
    fn sync(&mut self) {}
}

impl Stall for CursorRig {
    fn stall_us(&mut self, _: u32) {}
}

fn pointer_chip(width: u16) -> Chip<CursorRig> {
    let board = Board { revision: 2, backend: 2, monitor: 0, planes: 8, z: false, engines: 1, ge_rev: 0, class: 0, width, height: 1024 };
    Chip::new(CursorRig { ev: Vec::new(), sysctl: 0x0c }, WIN, &board)
}

fn arrow() -> gdi_core::Pointer {
    let mut p = gdi_core::Pointer { w: 3, h: 2, and: [!0; 32], xor: [0; 32] };
    p.and[0] = 0x3fff_ffff;
    p.xor[0] = 0x4000_0000;
    p
}

/// The values stored to VC1's command port, in order, with the register each went to.
fn vc1_regs(c: &Chip<CursorRig>) -> Vec<(u32, u32)> {
    let mut lo = 0;
    let mut v = Vec::new();
    for &(pa, x) in &c.b.ev {
        match pa {
            0x6c050 => lo = x,
            0x6c040 => v.push((lo, x)),
            _ => {}
        }
    }
    v
}

#[test]
fn a_pointer_loads_the_glyph_then_is_placed_by_its_hot_spot_and_switched_on() {
    let mut c = pointer_chip(1280);
    assert!(c.set_pointer(Some(&arrow()), Point { x: 1, y: 2 }, Some(Point { x: 100, y: 50 })));
    // mode and glyph pointer, the frame table (written on every load), then x and y; x is over 32 so no x adjustment
    assert_eq!(vc1_regs(&c), [(0x26, 0), (0x20, 0xa00), (0, 0x900), (0x22, 99), (0x24, 48 + 35)]);
    assert_eq!(c.b.sysctl, 0x3c);
    let sram: Vec<u32> = c.b.ev.iter().filter(|e| e.0 == 0x6c048).map(|e| e.1).collect();
    assert_eq!((sram.len(), sram[0], sram[64]), (128, 0x8000, 0x4000));
}

#[test]
fn a_move_writes_only_the_position_and_a_move_under_the_threshold_switches_the_frame_table_once() {
    let mut c = pointer_chip(1280);
    c.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 100, y: 50 }));
    c.b.ev.clear();
    c.move_pointer(Some(Point { x: 120, y: 60 }));
    assert_eq!(vc1_regs(&c), [(0x22, 120), (0x24, 95)]);
    c.b.ev.clear();
    c.move_pointer(Some(Point { x: 10, y: 60 }));
    assert_eq!(vc1_regs(&c), [(0, 0x800), (0x22, 260), (0x24, 95)]);
    c.b.ev.clear();
    c.move_pointer(Some(Point { x: 11, y: 60 }));
    assert_eq!(vc1_regs(&c), [(0x22, 261), (0x24, 95)]);
    c.b.ev.clear();
    c.move_pointer(Some(Point { x: 40, y: 60 }));
    assert_eq!(vc1_regs(&c), [(0, 0x900), (0x22, 40), (0x24, 95)]);
}

#[test]
fn hiding_a_pointer_clears_the_display_bit_and_restoring_loads_it_again() {
    let mut c = pointer_chip(1280);
    c.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 100, y: 50 }));
    c.move_pointer(None);
    assert_eq!(c.b.sysctl, 0x1c);
    c.b.ev.clear();
    c.restore_pointer();
    assert_eq!(c.b.sysctl, 0x1c, "a restore keeps the pointer hidden while it has no position");
    assert_eq!(c.b.ev.iter().filter(|e| e.0 == 0x6c048).count(), 128);
    c.move_pointer(Some(Point { x: 100, y: 50 }));
    assert_eq!(c.b.sysctl, 0x3c);
}

#[test]
fn a_pointer_the_cursor_cannot_show_is_declined_and_the_old_one_goes_off() {
    let mut c = pointer_chip(1280);
    assert!(c.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 100, y: 50 })));
    let mut inv = arrow();
    inv.and[1] = 0x8000_0000;
    inv.xor[1] = 0x8000_0000;
    assert!(!c.set_pointer(Some(&inv), Point::default(), Some(Point { x: 100, y: 50 })));
    assert_eq!(c.b.sysctl & 0x20, 0);
    c.b.ev.clear();
    c.move_pointer(Some(Point { x: 5, y: 5 }));
    assert!(c.b.ev.is_empty(), "nothing is loaded to move");
}

#[test]
fn a_screen_under_1026_wide_has_no_cursor() {
    let mut c = pointer_chip(1024);
    assert!(!c.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 100, y: 50 })));
    assert!(c.b.ev.is_empty());
}
