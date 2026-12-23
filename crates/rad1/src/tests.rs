extern crate std;
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

use super::*;

const BUS: u32 = 0x8000_4000;

/// A software RAD1 that follows the chips register contract for what the driver touches: the position counter advances
/// only while the output runs and only when the test says (`play`), the one-shot status transfer writes a done word into
/// host memory, and the ring is read back from that memory. The tests show the driver keeps to that contract, not that the
/// chip does.
struct Fake {
    regs: BTreeMap<u64, u32>,
    writes: Vec<(u64, u32)>,
    mem: *mut u8,
    /// Which way round the engine's own writes land in host memory, and whether it writes them at all.
    wire: Option<Lanes>,
    running: bool,
    count: u64,
    frames: Vec<(i16, i16)>,
    /// Whether the position moves after the enable (a dead engine does not).
    alive: bool,
    /// Whether starting the channel puts the position back to zero (no source says if the engine does).
    restart_at_zero: bool,
    /// The digital-only board plays its AES3 output (control `0x54`, position `0x24`, descriptor entry 3) in place of the analog one.
    aes: bool,
    /// The input: whether it runs and the frames it has stored. Analog: position `0x14`, control `0x4c`; digital-only board: the
    /// AES3 input's position `0x0c`, control `0x48`.
    in_running: bool,
    in_count: u64,
}

impl Fake {
    fn new(mem: *mut u8) -> Self {
        Fake { regs: BTreeMap::new(), writes: Vec::new(), mem, wire: Some(Lanes::Native), running: false, count: 0, frames: Vec::new(), alive: true, restart_at_zero: false, aes: false, in_running: false, in_count: 0 }
    }

    fn reg(&self, r: u64) -> u32 {
        self.regs.get(&r).copied().unwrap_or(0)
    }

    /// The engine plays `n` frames from the ring, as the descriptor says, reading words the way round the board is wired.
    fn play(&mut self, n: u32) {
        assert!(self.running, "the engine plays only while enabled");
        let ring = self.mem.cast::<u32>();
        for _ in 0..n {
            let at = (self.count % RING_FRAMES as u64) as usize * 2;
            let word = |i: usize| {
                let w = unsafe { core::ptr::read_volatile(ring.add(at + i)) };
                let w = if self.wire == Some(Lanes::Reversed) { w.swap_bytes() } else { w };
                assert_eq!(w >> 24, if w & 0x80_0000 != 0 { 0xff } else { 0 }, "sign extension of {w:#x}");
                assert_eq!(w & 0xff, 0, "the low byte of a 16-bit sample is zero");
                (w >> 8) as u16 as i16
            };
            self.frames.push((word(0), word(1)));
            self.count += 1;
        }
    }
}

impl Fake {
    /// The engine stores `n` frames from `src` at the stream index it has reached, 24-bit samples with the low byte clear.
    fn record(&mut self, n: u32, src: impl Fn(u64) -> (i16, i16)) {
        assert!(self.in_running, "the engine records only while enabled");
        let ring = unsafe { self.mem.add(RING_BYTES).cast::<u32>() };
        for _ in 0..n {
            // the ring is as long as its programmed control word says
            let ctrl = self.reg(if self.aes { 0x4cc } else { 0x4d4 });
            let frames = (0u32.wrapping_sub(ctrl >> 7) & 0x01ff_ffff) as u64 * 16;
            let at = (self.in_count % frames) as usize * 2;
            let (l, r) = src(self.in_count);
            let word = |s: i16| {
                let w = ((s as i32) << 8) as u32;
                if self.wire == Some(Lanes::Reversed) { w.swap_bytes() } else { w }
            };
            unsafe {
                core::ptr::write_volatile(ring.add(at), word(l));
                core::ptr::write_volatile(ring.add(at + 1), word(r));
            }
            self.in_count += 1;
        }
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 4, "the shipped drivers use aligned 32-bit accesses");
        (match pa {
            0x24 if self.aes => ((self.count & 0x3fff) as u32) << 18,
            0x2c if !self.aes => ((self.count & 0x3fff) as u32) << 18,
            0x14 if !self.aes => ((self.in_count & 0x3fff) as u32) << 18,
            0x0c if self.aes => ((self.in_count & 0x3fff) as u32) << 18,
            _ => self.reg(pa),
        }) as u64
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 4);
        let v = v as u32;
        self.writes.push((pa, v));
        match pa {
            0x58 | 0x54 if (pa == 0x54) == self.aes => {
                if v & 1 != 0 && !self.running && self.restart_at_zero {
                    self.count = 0;
                }
                self.running = v & 1 != 0 && self.alive;
                if v & 1 != 0 {
                    // the working descriptor and its link entry are written alike, with the channel's own tag
                    let (lo, ctrl, entry, tag) = if self.aes { (0x4f0, 0x4f4, 0x424, 3) } else { (0x4f8, 0x4fc, 0x40c, 1) };
                    assert_eq!(self.reg(ctrl), self.reg(entry + 8));
                    assert_eq!(self.reg(lo), self.reg(entry));
                    assert_eq!(self.reg(ctrl) >> 3 & 0xf, tag);
                }
            }
            0x4c | 0x48 if (pa == 0x48) == self.aes => {
                self.in_running = v & 1 != 0;
                if v & 1 != 0 {
                    // both sets, with the input's own tag (analog 0, AES3 2); the length is per board
                    let (lo, ctrl, entry, tag) = if self.aes { (0x4c8, 0x4cc, 0x418, 2) } else { (0x4d0, 0x4d4, 0x400, 0) };
                    assert_eq!(self.reg(ctrl), self.reg(entry + 8));
                    assert_eq!(self.reg(ctrl) >> 3 & 0xf, tag);
                    assert_eq!((self.reg(lo), self.reg(entry)), (BUS + RING_BYTES as u32, BUS + RING_BYTES as u32));
                    assert_eq!((self.reg(entry + 4), self.reg(if self.aes { 0x50c } else { 0x510 })), (0, 0));
                }
            }
            0x5c if v == 0x4_0001 => {
                let slot = (self.reg(0x500) - BUS) as usize;
                if let Some(w) = self.wire {
                    let done = 0x8008_0000u32;
                    let word = if w == Lanes::Reversed { done.swap_bytes() } else { done };
                    unsafe { core::ptr::write_volatile(self.mem.add(slot + 0x7c).cast::<u32>(), word) };
                }
            }
            _ => {}
        }
        self.regs.insert(pa, v);
    }

    fn sync(&mut self) {}
}

impl Bus for Fake {
    fn stall_us(&mut self, _us: u32) {}
}

fn rig_board(board: Board) -> Player<Fake> {
    let mem = vec![0u8; DMA_BYTES].leak().as_mut_ptr();
    let mut fake = Fake::new(mem);
    fake.aes = !board.has_analog();
    Player::new(Chip::new(fake, board, Dma { va: mem, bus: BUS }))
}

fn rig() -> Player<Fake> {
    rig_board(Board::Octane)
}

fn tone(n: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..n {
        v.extend_from_slice(&((i as i16).wrapping_mul(37).wrapping_sub(1000)).to_le_bytes());
        v.extend_from_slice(&(-(i as i16) - 5).to_le_bytes());
    }
    v
}

fn tone_frame(i: usize) -> (i16, i16) {
    ((i as i16).wrapping_mul(37).wrapping_sub(1000), -(i as i16) - 5)
}

#[test]
fn start_up_writes_the_board_12_values_and_releases_the_relay_last() {
    let mut p = rig();
    p.chip.init();
    let w = &p.chip.bus().writes;
    let central: Vec<u32> = w.iter().filter(|(r, _)| *r == 0x80).map(|(_, v)| *v).collect();
    assert_eq!(central, [0xffff_ffff, 0xffe3_cffe, 0xffe3_c0fe, 0xffe2_4070, 0xffe2_0000]);
    for (r, v) in [
        (0x74, 0x0800_0010), (0x78, 0x00fa_c688), (0xb8, 0x9fff_ffff), (0xbc, 0x9fff_ffff), (0xa0, 0x0200_0001), (0x44, 0xa000_0008),
        (0x48, 0x10), (0x4c, 0x0300_0000), (0x50, 0x6000_0000), (0x54, 0x4000_0000), (0x58, 0x2000_0000), (0x70, 0x1500), (0x7c, 0xd6d6_d6d6),
        (0x8c, 2), (0x90, 2), (0x88, 3),
    ] {
        assert!(w.contains(&(r, v)), "{r:#x} = {v:#x}");
    }
    assert_eq!(*w.last().unwrap(), (0x88, 3), "the relay is released last");
    assert!(!w.iter().any(|(r, _)| *r == 0x84), "board 12 never writes 0x84");
}

#[test]
fn board_7_starts_with_its_own_analog_input_word_and_writes_0x84() {
    let octane = {
        let mut p = rig();
        p.chip.init();
        p.chip.bus().writes.clone()
    };
    let mut p = rig_board(Board::MediaIo);
    p.chip.init();
    let w = &p.chip.bus().writes;
    assert!(w.contains(&(0x4c, 0x0500_0000)) && !w.contains(&(0x4c, 0x0300_0000)));
    assert_eq!(*w.last().unwrap(), (0x84, 0));
    // everything else is board 12's, in board 12's order
    let rest: Vec<_> = w.iter().filter(|(r, _)| !matches!(*r, 0x4c | 0x84)).collect();
    let base: Vec<_> = octane.iter().filter(|(r, _)| *r != 0x4c).collect();
    assert_eq!(rest, base);
}

#[test]
fn board_13_plays_through_the_aes3_output_and_paces_it_with_generator_2() {
    let mut p = rig_board(Board::Pci);
    p.chip.init();
    assert!(p.chip.set_rate(44100));
    assert_eq!(p.chip.bus().writes.iter().rev().take(5).rev().copied().collect::<Vec<_>>(),
        [(0x80, 0xffe2_0400), (0xa4, 0xffff), (0xac, 0), (0xa0, 1 << 30 | 0x600 | 3), (0x80, 0xffe2_0000)]);
    let data = tone(500);
    assert!(unsafe { p.submit(3, data.as_ptr(), data.len() as u32) });
    p.pump();
    assert!(p.chip.bus().running, "the AES3 output's enable started it");
    assert_eq!(p.chip.bus().reg(0x54), 0x4000_0001);
    run(&mut p, 441, 100, |p| p.has_done());
    assert_eq!(p.take_done(), Some(Done { tag: 3, bytes: 2000 }));
    assert_eq!(p.chip.bus().frames[499], tone_frame(499));
    assert_eq!(p.chip.bus().reg(0x54), 0x4000_0000, "idle again once everything has played");
}

#[test]
fn board_7_plays_like_board_12() {
    let mut p = rig_board(Board::MediaIo);
    p.chip.init();
    let data = tone(500);
    assert!(unsafe { p.submit(3, data.as_ptr(), data.len() as u32) });
    p.pump();
    run(&mut p, 441, 100, |p| p.has_done());
    assert_eq!(p.take_done(), Some(Done { tag: 3, bytes: 2000 }));
    assert_eq!(p.chip.bus().frames[499], tone_frame(499));
}

#[test]
fn board_13_starts_without_the_analog_output_or_the_gain() {
    let mut p = rig_board(Board::Pci);
    p.chip.init();
    let w = &p.chip.bus().writes;
    for (r, v) in [(0x4c, 0x0500_0000), (0x50, 0x2000_0000), (0x54, 0), (0x70, 0x1500), (0x84, 0), (0x88, 0), (0x8c, 0), (0x90, 0)] {
        assert!(w.contains(&(r, v)), "{r:#x} = {v:#x}");
    }
    assert!(!w.iter().any(|(r, _)| matches!(*r, 0x58 | 0x7c)), "no analog output control and no gain word");
}

#[test]
fn boards_come_from_the_revision_nibble() {
    assert_eq!(Board::from_revision(0xc0), Some(Board::Octane));
    assert_eq!(Board::from_revision(0x70), Some(Board::MediaIo));
    assert_eq!(Board::from_revision(0xd0), Some(Board::Pci));
    assert_eq!(Board::from_revision(0x00), None);
    assert!(Board::Octane.has_analog() && Board::MediaIo.has_analog() && !Board::Pci.has_analog());
}

#[test]
fn descriptor_words_are_a_negative_count_of_128_byte_units_and_the_link() {
    assert_eq!(desc_ctrl(1, 4096), 0xffff_f008);
    assert_eq!(desc_ctrl(1, RING_BYTES as u32), 0xffff_0008);
}

#[test]
fn rates_are_exact_divisions_of_the_44_1_or_48_kilohertz_master() {
    let load = |div: u32| 1 << 29 | 0x600 | (div - 1);
    assert_eq!(rate_words(44100, 1), Some((0, load(4))));
    assert_eq!(rate_words(22050, 1), Some((0, load(8))));
    assert_eq!(rate_words(11025, 1), Some((0, load(16))));
    assert_eq!(rate_words(48000, 1), Some((1, load(4))));
    assert_eq!(rate_words(32000, 1), Some((1, load(6))));
    assert_eq!(rate_words(8000, 1), Some((1, load(24))));
    for hz in [3999, 12345, 96000, 0] {
        assert_eq!(rate_words(hz, 1), None, "{hz}");
    }
}

#[test]
fn a_rate_is_loaded_with_its_generator_held_in_reset_around_it() {
    let mut p = rig();
    assert!(p.chip.set_rate(44100));
    assert_eq!(p.chip.bus().writes, [(0x80, 0xffe2_0200), (0xa4, 0xffff), (0xb0, 0), (0xa0, 1 << 29 | 0x600 | 3), (0x80, 0xffe2_0000)]);
    assert!(!p.chip.set_rate(12345));
}

#[test]
fn the_lane_probe_sees_native_reversed_and_absent_status_words() {
    for (wire, want) in [(Some(Lanes::Native), Some(Lanes::Native)), (Some(Lanes::Reversed), Some(Lanes::Reversed)), (None, None)] {
        let mut p = rig();
        p.chip.bus().wire = wire;
        assert_eq!(p.chip.probe_lanes(), want);
        let mut r = |a| p.chip.bus().reg(a);
        assert_eq!((r(0x500), r(0x504)), (BUS + (RING_BYTES + IN_RING_BYTES) as u32, 0xffff_fffc), "the one-shot's slot and limit");
        assert_eq!(r(0x5c), 0x4_0001);
    }
}

#[test]
fn samples_go_into_the_ring_at_bits_23_to_8_left_first_in_the_probed_byte_order() {
    for lanes in [Lanes::Native, Lanes::Reversed] {
        let mut p = rig();
        p.chip.set_lanes(lanes);
        let ring = p.chip.bus().mem.cast::<u32>();
        let read = |i: usize| {
            let v = unsafe { core::ptr::read_volatile(ring.add(i)) };
            if lanes == Lanes::Reversed { v.swap_bytes() } else { v }
        };
        p.chip.put_frame(5, 1, -1);
        assert_eq!((read(10), read(11)), (0x0000_0100, 0xffff_ff00));
        p.chip.put_frame(5 + RING_FRAMES as u64, -32768, 32767);
        assert_eq!((read(10), read(11)), (0xff80_0000, 0x007f_ff00), "the ring wraps: the second frame replaced the first");
    }
}

/// Plays the engine in steps of `n` frames with a pump between, as the timer does, until `stop` or `limit` rounds.
fn run(p: &mut Player<Fake>, n: u32, limit: usize, mut stop: impl FnMut(&mut Player<Fake>) -> bool) -> usize {
    for round in 0..limit {
        if !p.chip.bus().running || stop(p) {
            return round;
        }
        p.chip.bus().play(n);
        p.pump();
    }
    limit
}

#[test]
fn a_buffer_plays_in_order_and_completes_once_the_engine_is_past_it() {
    let mut p = rig();
    p.chip.init();
    let data = tone(1000);
    assert!(unsafe { p.submit(7, data.as_ptr(), data.len() as u32) });
    p.pump();
    assert!(p.chip.bus().running, "the first buffer starts the output");
    assert_eq!(p.take_done(), None, "nothing has played");
    run(&mut p, 441, 100, |p| p.has_done());
    assert_eq!(p.take_done(), Some(Done { tag: 7, bytes: 4000 }));
    let f = p.chip.bus().frames.clone();
    for i in 0..1000 {
        assert_eq!(f[i], tone_frame(i), "frame {i}");
    }
    assert!(f[1000..].iter().all(|&x| x == (0, 0)), "silence after the data");
}

#[test]
fn the_output_stops_once_everything_queued_has_played_and_starts_again_for_the_next_buffer() {
    let mut p = rig();
    p.chip.init();
    let data = tone(300);
    assert!(unsafe { p.submit(1, data.as_ptr(), 1200) });
    p.pump();
    run(&mut p, 100, 100, |_| false);
    assert!(!p.chip.bus().running, "stopped");
    assert_eq!(p.chip.bus().reg(0x58), 0x2000_0000, "idle value, enable clear");
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 1200 }));
    assert_eq!(p.played(), 300, "the position runs on after the stream has finished");
    let n = p.chip.bus().frames.len();
    assert!(unsafe { p.submit(2, data.as_ptr(), 1200) });
    p.pump();
    assert!(p.chip.bus().running);
    p.chip.bus().count = 0;
    p.chip.bus().frames.clear();
    run(&mut p, 100, 100, |_| false);
    assert_eq!(p.take_done(), Some(Done { tag: 2, bytes: 1200 }));
    assert_eq!(p.chip.bus().frames[0], tone_frame(0), "the second stream starts at the ring's base");
    assert_eq!(p.played(), 600);
    assert!(n >= 300);
}

#[test]
fn consecutive_buffers_join_without_a_gap() {
    let mut p = rig();
    p.chip.init();
    let a = tone(10);
    assert!(unsafe { p.submit(1, a.as_ptr(), 40) });
    assert!(unsafe { p.submit(2, a.as_ptr(), 40) });
    p.pump();
    run(&mut p, 10, 100, |_| false);
    let f = &p.chip.bus().frames;
    assert_eq!(f[9], tone_frame(9));
    assert_eq!(f[10], tone_frame(0));
}

#[test]
fn eight_bit_mono_widens_to_both_sides() {
    let mut p = rig();
    p.chip.init();
    assert!(p.set_format(Format { channels: 1, bits: 8, rate: 8000 }));
    let data = [128u8, 255, 0, 129, 127];
    assert!(unsafe { p.submit(1, data.as_ptr(), 5) });
    p.pump();
    p.chip.bus().play(5);
    assert_eq!(p.chip.bus().frames, [(0, 0), (127 << 8, 127 << 8), (-128 << 8, -128 << 8), (256, 256), (-256, -256)]);
}

#[test]
fn the_position_counter_wraps_at_16384_frames_and_the_player_counts_past_it() {
    let mut p = rig();
    p.chip.init();
    let data = tone(20000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 80000) });
    p.pump();
    run(&mut p, 700, 1000, |p| p.has_done());
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 80000 }));
    let f = &p.chip.bus().frames;
    for i in (0..20000).step_by(97) {
        assert_eq!(f[i], tone_frame(i), "frame {i}");
    }
    assert_eq!(p.played(), 20000);
}

/// The engine plays `gap` frames between two pumps, as it does while the timer's deferred routine is held off.
fn late(p: &mut Player<Fake>, gap: u32) {
    p.chip.bus().play(gap);
    p.pump();
}

#[test]
fn a_refill_a_whole_old_ring_late_replays_nothing() {
    let mut p = rig();
    p.chip.init();
    let data = tone(30000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 120000) });
    p.pump();
    // one refill 2449 frames (55 ms) late: a lap and 401 frames of the old 2048-frame ring, whose first wrap replayed old frames
    late(&mut p, 2449);
    for (i, f) in p.chip.bus().frames.iter().enumerate() {
        assert_eq!(*f, tone_frame(i), "frame {i} is the data in order, not the previous lap");
    }
    assert_eq!(p.overruns(), 0);
}

#[test]
fn a_refill_later_than_the_ring_counts_the_lost_frames_and_resumes_after_silence() {
    let mut p = rig();
    p.chip.init();
    let data = tone(30000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 120000) });
    p.pump();
    let written = RING_FRAMES as u64 - 32;
    let gap = RING_FRAMES + 300;
    late(&mut p, gap);
    assert_eq!((p.overruns(), p.lost_frames()), (1, gap as u64 - written), "frames the engine played past the last one written");
    let seen = p.chip.bus().frames.len();
    run(&mut p, 441, 100, |p| p.chip.bus().frames.len() > seen + 3 * RING_FRAMES as usize);
    let f = &p.chip.bus().frames;
    // what the engine plays after the resync: silence over what it may have fetched already, then the data from where it left off
    let after = &f[gap as usize..];
    assert!(after[..32].iter().all(|&x| x == (0, 0)), "silence over the fetch-ahead");
    for (i, x) in after[32..].iter().take(30000 - written as usize).enumerate() {
        assert_eq!(*x, tone_frame(written as usize + i), "frame {i} after the silence");
    }
    assert_eq!(p.overruns(), 1);
}

#[test]
fn a_refill_inside_the_ring_is_no_overrun() {
    let mut p = rig();
    p.chip.init();
    let data = tone(30000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 120000) });
    p.pump();
    late(&mut p, RING_FRAMES - 40);
    run(&mut p, 441, 100, |_| false);
    assert_eq!((p.overruns(), p.lost_frames()), (0, 0));
}

#[test]
fn no_buffer_completes_and_no_position_is_reported_before_the_engine_has_played_it() {
    let mut p = rig();
    p.chip.init();
    let data = tone(2000);
    for tag in 0..30 {
        assert!(unsafe { p.submit(tag, data.as_ptr(), 8000) });
    }
    p.pump();
    let (mut seed, mut done_frames) = (12345u32, 0u64);
    // refills of every lateness the 14-bit counter can show, from nothing to just under its wrap
    while p.chip.bus().running && !p.is_idle() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let gap = 1 + (seed >> 8) % 16383;
        late(&mut p, gap);
        let engine = p.chip.bus().count;
        while let Some(d) = p.take_done() {
            done_frames += d.bytes as u64 / 4;
        }
        assert!(done_frames <= engine, "{done_frames} frames completed with the engine at {engine}");
        assert!(p.played() <= engine, "position {} with the engine at {engine}", p.played());
    }
    assert_eq!(done_frames, 60000);
}

#[test]
fn a_second_stream_is_counted_from_where_the_engine_started_if_the_position_restarts_at_zero() {
    let mut p = rig();
    p.chip.init();
    p.chip.bus().restart_at_zero = true;
    let data = tone(30000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 20000) });
    p.pump();
    run(&mut p, 100, 100, |_| false);
    assert!(!p.chip.bus().running && p.chip.bus().count > 4000, "the first stream ended with the position well along");
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 20000 }));
    assert!(unsafe { p.submit(2, data.as_ptr(), 120000) });
    p.pump();
    late(&mut p, 441);
    assert_eq!(p.take_done(), None, "only 441 of 30000 frames have played");
    assert_eq!(p.played(), 5000 + 441);
}

#[test]
fn an_empty_queue_while_the_engine_runs_on_plays_silence_not_old_data() {
    let mut p = rig();
    p.chip.init();
    let data = tone(100);
    assert!(unsafe { p.submit(1, data.as_ptr(), 400) });
    p.pump();
    // the engine plays three laps with the data long gone from the queue: every frame after it is silence
    run(&mut p, 50, 100, |p| p.has_done() && p.chip.bus().count > 3 * RING_FRAMES as u64);
    assert!(p.chip.bus().frames[100..].iter().all(|&x| x == (0, 0)));
}

#[test]
fn a_buffer_queued_just_after_the_last_one_was_written_follows_it_with_no_silence_between() {
    let mut p = rig();
    p.chip.init();
    let a = tone(20000);
    assert!(unsafe { p.submit(1, a.as_ptr(), 80000) });
    p.pump();
    // the tick that writes the last frame of the first buffer also writes silence after it, up to the write point's lead
    let mut ticks = 0;
    while p.chip.bus().count + (RING_FRAMES as u64 - 32) < 20000 {
        p.chip.bus().play(441);
        p.pump();
        ticks += 1;
    }
    assert!(ticks > 20, "the first buffer is longer than the ring");
    let b = tone(3000);
    assert!(unsafe { p.submit(2, b.as_ptr(), 12000) });
    p.pump();
    run(&mut p, 441, 200, |p| p.chip.bus().count > 24000);
    let f = &p.chip.bus().frames;
    assert_eq!(f[19999], tone_frame(19999));
    for i in 0..3000 {
        assert_eq!(f[20000 + i], tone_frame(i), "frame {i} of the second buffer, where the first one ended");
    }
}

#[test]
fn reset_returns_every_buffer_with_what_played_and_zeroes_the_position() {
    let mut p = rig();
    p.chip.init();
    let a = tone(100);
    assert!(unsafe { p.submit(1, a.as_ptr(), 400) });
    assert!(unsafe { p.submit(2, a.as_ptr(), 400) });
    p.pump();
    p.chip.bus().play(120);
    p.pump();
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 400 }));
    p.reset();
    assert_eq!(p.take_done(), Some(Done { tag: 2, bytes: 80 }));
    assert!(p.is_idle());
    assert!(!p.chip.bus().running);
    assert_eq!(p.played(), 0);
}

#[test]
fn pause_writes_silence_and_resume_goes_on_with_the_queue() {
    let mut p = rig();
    p.chip.init();
    let a = tone(20000);
    assert!(unsafe { p.submit(1, a.as_ptr(), 80000) });
    p.pump();
    p.chip.bus().play(1000);
    p.pump();
    p.pause();
    // within two laps everything written before the pause has played and only silence follows it
    for _ in 0..2 * RING_FRAMES / 441 + 2 {
        p.chip.bus().play(441);
        p.pump();
    }
    let played_before = p.played();
    assert!(played_before < 20000 && p.take_done().is_none(), "the buffer waits");
    let silent_from = p.chip.bus().frames.len() - RING_FRAMES as usize;
    assert!(p.chip.bus().frames[silent_from..].iter().all(|&x| x == (0, 0)));
    p.resume();
    run(&mut p, 441, 200, |p| p.has_done());
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 80000 }));
    let data: Vec<(i16, i16)> = p.chip.bus().frames.iter().copied().filter(|&x| x != (0, 0)).collect();
    // the tone's own zero crossings aside, the data came out whole and in order
    let want: Vec<(i16, i16)> = (0..20000).map(tone_frame).filter(|&x| x != (0, 0)).collect();
    assert_eq!(data, want);
}

#[test]
fn volume_scales_each_side_in_software() {
    let mut p = rig();
    p.chip.init();
    p.set_volume(0x8000_0000, 0);
    let a = [0x00u8, 0x40, 0x00, 0x40];
    assert!(unsafe { p.submit(1, a.as_ptr(), 4) });
    p.pump();
    p.chip.bus().play(1);
    assert_eq!(p.chip.bus().frames, [(0x2000, 0)], "half scale left, mute right");
    assert_eq!(p.volume(), (0x8000_0000, 0));
}

#[test]
fn a_partial_frame_or_a_full_queue_is_refused() {
    let mut p = rig();
    let a = [0u8; 8];
    assert!(!unsafe { p.submit(1, a.as_ptr(), 6) });
    for i in 0..SLOTS {
        assert!(unsafe { p.submit(i, a.as_ptr(), 8) });
    }
    assert!(!unsafe { p.submit(99, a.as_ptr(), 8) });
}

#[test]
fn a_dead_engine_does_not_hang_the_start() {
    let mut p = rig();
    p.chip.init();
    p.chip.bus().alive = false;
    let a = tone(10);
    assert!(unsafe { p.submit(1, a.as_ptr(), 40) });
    p.pump();
    assert!(!p.chip.bus().running);
}

fn recorder() -> (Chip<Fake>, Recorder) {
    recorder_board(Board::Octane)
}

fn recorder_board(board: Board) -> (Chip<Fake>, Recorder) {
    let mem = vec![0u8; DMA_BYTES].leak().as_mut_ptr();
    let mut fake = Fake::new(mem);
    fake.aes = !board.has_analog();
    let mut chip = Chip::new(fake, board, Dma { va: mem, bus: BUS });
    chip.init();
    (chip, Recorder::new(Format { channels: 2, bits: 16, rate: 44100 }))
}

fn sig(i: u64) -> (i16, i16) {
    ((i as i16).wrapping_mul(37).wrapping_sub(1000), -(i as i16) - 5)
}

#[test]
fn the_input_starts_with_its_ring_in_both_descriptor_sets_and_its_own_control_word() {
    let (mut c, mut r) = recorder();
    r.start(&mut c);
    assert!(c.bus().in_running);
    assert_eq!(c.bus().reg(0x4c), 0x0300_0001, "board 12's start-up word with the enable set");
    assert_eq!(c.bus().reg(0x4d4), 0xffff_f000, "board 12's 4 KiB ring");
    r.reset(&mut c);
    assert_eq!(c.bus().reg(0x4c), 0x0300_0000);
    let (mut c, _) = recorder();
    c = Chip::new(Fake::new(c.bus().mem), Board::MediaIo, Dma { va: c.bus().mem, bus: BUS });
    c.begin_in();
    assert_eq!(c.bus().reg(0x4c), 0x0500_0001, "board 7's");
    assert_eq!(c.bus().reg(0x4d4), 0xffff_c000, "16 KiB");
}

#[test]
fn the_pci_board_records_from_its_aes3_input_with_its_own_ring_tag_and_enable() {
    let (mut c, mut r) = recorder_board(Board::Pci);
    assert!(c.bus().aes);
    let mut a = vec![0u8; 300 * 4];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), a.len() as u32) });
    r.start(&mut c);
    assert!(c.bus().in_running);
    assert_eq!(c.bus().reg(0x48), 0x11, "the AES3 input's start-up word with the enable set");
    assert_eq!(c.bus().reg(0x4cc), 0xffff_c010, "a 16 KiB ring");
    assert!(!c.bus().writes.iter().any(|&(r, v)| r == 0x4c && v & 1 != 0), "the analog input, which the board does not have, stays off");
    c.bus().record(300, sig);
    r.pump(&mut c);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 1200 }));
    for i in 0..300 {
        assert_eq!((i16::from_le_bytes([a[4 * i], a[4 * i + 1]]), i16::from_le_bytes([a[4 * i + 2], a[4 * i + 3]])), sig(i as u64), "frame {i}");
    }
    r.reset(&mut c);
    assert!(!c.bus().in_running);
    assert_eq!(c.bus().reg(0x48), 0x10);
}

#[test]
fn the_pci_board_records_at_44_1_kilohertz_only_and_leaves_the_aes3_output_clock_alone() {
    let (mut c, mut r) = recorder_board(Board::Pci);
    let before = c.bus().writes.len();
    assert!(!r.set_format(&mut c, Format { channels: 2, bits: 16, rate: 22050 }));
    assert!(!r.set_format(&mut c, Format { channels: 2, bits: 16, rate: 48000 }));
    assert!(r.set_format(&mut c, Format { channels: 1, bits: 8, rate: 44100 }));
    assert_eq!(c.bus().writes.len(), before, "the input follows its source: no clock generator is loaded for it");
}

#[test]
fn buffers_fill_in_order_from_the_frames_the_engine_stores_and_complete_when_full() {
    let (mut c, mut r) = recorder();
    let (mut a, mut b) = (vec![0u8; 1000 * 4], vec![0u8; 400 * 4]);
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), a.len() as u32) });
    assert!(unsafe { r.submit(2, b.as_mut_ptr(), b.len() as u32) });
    r.start(&mut c);
    for _ in 0..4 {
        c.bus().record(350, sig);
        r.pump(&mut c);
    }
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 4000 }));
    assert_eq!(r.take_done(), Some(Done { tag: 2, bytes: 1600 }));
    for i in 0..1000 {
        assert_eq!((i16::from_le_bytes([a[4 * i], a[4 * i + 1]]), i16::from_le_bytes([a[4 * i + 2], a[4 * i + 3]])), sig(i as u64), "frame {i}");
    }
    for i in 0..400 {
        assert_eq!((i16::from_le_bytes([b[4 * i], b[4 * i + 1]]), i16::from_le_bytes([b[4 * i + 2], b[4 * i + 3]])), sig(1000 + i as u64), "frame {}", 1000 + i);
    }
    assert_eq!(r.bytes(), 5600);
    assert_eq!(r.overruns(), 0);
}

#[test]
fn byte_order_probed_as_reversed_is_undone_on_the_way_out() {
    let (mut c, mut r) = recorder();
    c.set_lanes(Lanes::Reversed);
    c.bus().wire = Some(Lanes::Reversed);
    let mut a = vec![0u8; 100 * 4];
    unsafe { r.submit(1, a.as_mut_ptr(), a.len() as u32) };
    r.start(&mut c);
    c.bus().record(100, sig);
    r.pump(&mut c);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 400 }));
    assert_eq!((i16::from_le_bytes([a[4], a[5]]), i16::from_le_bytes([a[6], a[7]])), sig(1));
}

#[test]
fn frames_with_no_buffer_queued_are_dropped_and_the_next_buffer_starts_at_the_next_frame() {
    let (mut c, mut r) = recorder();
    r.start(&mut c);
    c.bus().record(200, sig);
    r.pump(&mut c);
    let mut a = vec![0u8; 10 * 4];
    unsafe { r.submit(1, a.as_mut_ptr(), a.len() as u32) };
    c.bus().record(10, sig);
    r.pump(&mut c);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 40 }));
    assert_eq!(i16::from_le_bytes([a[0], a[1]]), sig(200).0);
}

#[test]
fn stop_returns_the_buffer_being_filled_and_keeps_the_rest_and_reset_returns_all() {
    let (mut c, mut r) = recorder();
    let (mut a, mut b, mut d) = (vec![0u8; 100 * 4], vec![0u8; 100 * 4], vec![0u8; 100 * 4]);
    for (t, v) in [(1, &mut a), (2, &mut b), (3, &mut d)] {
        unsafe { r.submit(t, v.as_mut_ptr(), 400) };
    }
    r.start(&mut c);
    c.bus().record(130, sig);
    r.stop(&mut c);
    assert!(!c.bus().in_running);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 400 }));
    assert_eq!(r.take_done(), Some(Done { tag: 2, bytes: 120 }));
    assert_eq!(r.take_done(), None);
    assert!(!r.is_idle(), "buffer 3 is still queued");
    r.reset(&mut c);
    assert_eq!(r.take_done(), Some(Done { tag: 3, bytes: 0 }));
    assert_eq!(r.bytes(), 0);
    assert!(r.is_idle());
}

#[test]
fn a_reader_that_falls_a_ring_behind_counts_an_overrun_and_skips_to_the_newest_frames() {
    let (mut c, mut r) = recorder();
    let mut a = vec![0u8; 10 * 4];
    unsafe { r.submit(1, a.as_mut_ptr(), 40) };
    r.start(&mut c);
    c.bus().record(600, sig);
    r.pump(&mut c);
    assert_eq!(r.overruns(), 1);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 40 }));
    assert_eq!(i16::from_le_bytes([a[0], a[1]]), sig(600 - (512 - 32)).0);
}

#[test]
fn boards_7_and_13_keep_every_frame_across_a_30_millisecond_late_pump() {
    for board in [Board::MediaIo, Board::Pci] {
        let (mut c, mut r) = recorder_board(board);
        let mut a = vec![0u8; 1323 * 4];
        unsafe { r.submit(1, a.as_mut_ptr(), a.len() as u32) };
        r.start(&mut c);
        c.bus().record(1323, sig);
        r.pump(&mut c);
        assert_eq!(r.overruns(), 0, "{board:?}");
        assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 5292 }));
        assert_eq!(i16::from_le_bytes([a[0], a[1]]), sig(0).0);
    }
}

#[test]
fn eight_bit_mono_is_the_mean_of_the_sides_as_an_unsigned_byte_and_the_position_counter_wraps() {
    let (mut c, mut r) = recorder();
    assert!(r.set_format(&mut c, Format { channels: 1, bits: 8, rate: 22050 }));
    let mut a = vec![0u8; 20000];
    unsafe { r.submit(1, a.as_mut_ptr(), 20000) };
    r.start(&mut c);
    for _ in 0..50 {
        c.bus().record(400, |_| (0x4000, 0x2000));
        r.pump(&mut c);
    }
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 20000 }));
    assert!(a.iter().all(|&x| x == 128 + 0x30), "(0x4000 + 0x2000) / 2 = 0x3000 is 0x30 above the unsigned zero");
    assert!(c.bus().in_count > 16384, "the stream ran past the 14-bit counter");
}

#[test]
fn a_new_format_is_refused_while_buffers_are_queued_or_the_engine_runs() {
    let (mut c, mut r) = recorder();
    let mut a = vec![0u8; 40];
    unsafe { r.submit(1, a.as_mut_ptr(), 40) };
    assert!(!r.set_format(&mut c, Format { channels: 2, bits: 16, rate: 22050 }));
    r.reset(&mut c);
    r.start(&mut c);
    assert!(!r.set_format(&mut c, Format { channels: 2, bits: 16, rate: 22050 }));
    r.reset(&mut c);
    assert!(r.set_format(&mut c, Format { channels: 2, bits: 16, rate: 22050 }));
    assert!(!r.set_format(&mut c, Format { channels: 2, bits: 16, rate: 12345 }));
    assert!(unsafe { !r.submit(2, a.as_mut_ptr(), 41) }, "not whole frames");
}

/// A fake bus fabric: `buses` is how many buses exist, `card` the one RAD1's (bus, slot); every other slot is empty (two bytes, as
/// the HAL gives for no device). Records each probe in order.
fn fabric(buses: u32, card: Option<(u32, u32)>, rev: u8) -> (impl FnMut(u32, u32, &mut [u32; 64]) -> usize, std::rc::Rc<std::cell::RefCell<Vec<(u32, u32)>>>) {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = seen.clone();
    let get = move |bus: u32, slot: u32, cfg: &mut [u32; 64]| {
        log.borrow_mut().push((bus, slot));
        if bus >= buses {
            return 0;
        }
        if Some((bus, slot)) == card {
            cfg[0] = VENDOR as u32 | (DEVICE as u32) << 16;
            cfg[2] = 0x0780_0000 | rev as u32;
            return 256;
        }
        cfg[0] = 0xffff;
        2
    };
    (get, seen)
}

#[test]
fn the_scan_visits_bus_0_first_and_each_bus_in_slot_order() {
    let (get, seen) = fabric(2, None, 0);
    assert_eq!(find_on_buses(get), None);
    let seen = seen.borrow();
    assert_eq!(seen[0], (0, 0));
    assert_eq!(seen[1], (0, 1));
    assert_eq!(seen[31], (0, 31));
    assert_eq!(seen[32], (1, 0));
}

#[test]
fn a_card_on_bus_2_is_found_when_buses_0_and_1_are_empty() {
    let (get, _) = fabric(3, Some((2, 5)), 12);
    assert_eq!(find_on_buses(get), Some((2, 5, 12)));
}

#[test]
fn bus_0_wins_over_a_later_bus_and_slot_31_is_scanned() {
    let (get, _) = fabric(3, Some((0, 31)), 7);
    assert_eq!(find_on_buses(get), Some((0, 31, 7)));
}

#[test]
fn the_scan_stops_at_the_first_bus_with_no_data() {
    // bus 1 does not exist, so a card claimed on bus 2 is never reached
    let (mut inner, _) = fabric(3, Some((2, 5)), 12);
    let mut probes = Vec::new();
    let get = |bus, slot, cfg: &mut [u32; 64]| {
        probes.push((bus, slot));
        if bus == 1 { 0 } else { inner(bus, slot, cfg) }
    };
    assert_eq!(find_on_buses(get), None);
    assert_eq!(probes.last(), Some(&(1, 0)), "one probe of bus 1, then nothing");
}

#[test]
fn an_empty_fixture_finds_nothing() {
    assert_eq!(find_on_buses(|_, _, _| 0), None);
    let (get, seen) = fabric(1, None, 0);
    assert_eq!(find_on_buses(get), None);
    assert_eq!(seen.borrow().len(), 33);
}

fn list(descs: &[[u32; 4]]) -> Vec<u32> {
    let mut w = vec![1, 0, 0, 0, descs.len() as u32];
    w.extend(descs.iter().flatten());
    w
}

#[test]
fn a_port_descriptor_before_the_memory_one_is_skipped() {
    let w = list(&[[1, 0xc000, 0, 0x100], [3, 0x1000_0000, 0, 0x2000]]);
    assert_eq!(memory_bar(&w, BAR0_BYTES), Some(0x1000_0000));
}

#[test]
fn a_memory_descriptor_shorter_than_the_bar_is_skipped() {
    let w = list(&[[3, 0x2000_0000, 0, 0x1000], [3, 0x1000_0000, 0, 0x2000]]);
    assert_eq!(memory_bar(&w, BAR0_BYTES), Some(0x1000_0000));
    assert_eq!(memory_bar(&w[..9], BAR0_BYTES), None);
}

#[test]
fn an_empty_resource_list_has_no_bar() {
    assert_eq!(memory_bar(&list(&[]), BAR0_BYTES), None);
    assert_eq!(memory_bar(&[], BAR0_BYTES), None);
}

#[test]
fn the_start_high_word_is_ignored() {
    let w = list(&[[3, 0x1000_0000, 0x1, 0x2000]]);
    assert_eq!(memory_bar(&w, BAR0_BYTES), Some(0x1000_0000));
}

#[test]
fn the_ring_fits_up_to_the_4_gib_line_and_not_a_byte_past_it() {
    let last = (1u64 << 32) - DMA_BYTES as u64;
    assert!(ring_fits(last));
    assert!(!ring_fits(last + 1));
}

#[test]
fn board_13_is_found_on_bus_3_slot_9_behind_three_buses_of_empty_slots() {
    let (get, _) = fabric(4, Some((3, 9)), 0xd0);
    let (bus, slot, rev) = find_on_buses(get).unwrap();
    assert_eq!((bus, slot), (3, 9));
    assert_eq!(Board::from_revision(rev), Some(Board::Pci));
}

/// An x86 PC shape: a host bridge on bus 0 (256 bytes, vendor 8086), buses 1 and 2 behind bridges with nothing in any slot (two
/// bytes, vendor 0xffff), and board 13 on bus 3. The scan must not stop at an empty slot 0.
#[test]
fn board_13_on_bus_3_is_found_past_buses_1_and_2_whose_slots_are_all_empty() {
    let mut probes = 0;
    let get = |bus: u32, slot: u32, cfg: &mut [u32; 64]| {
        probes += 1;
        if bus > 3 {
            return 0;
        }
        cfg[0] = 0xffff;
        match (bus, slot) {
            (0, 0) => {
                cfg[0] = 0x8086;
                256
            }
            (3, 9) => {
                cfg[0] = VENDOR as u32 | (DEVICE as u32) << 16;
                cfg[2] = 0x0780_00d0;
                256
            }
            _ => 2,
        }
    };
    assert_eq!(find_on_buses(get), Some((3, 9, 0xd0)));
    assert!(probes <= 4 * SLOTS_PER_BUS, "{probes} probes, bounded by 32 slots a bus");
}

/// A PIC board's HAL (Origin 350, Tezro): four buses, each answering only configuration devices 1 to 4, so device 0 of every
/// bus is an empty slot (two bytes, vendor 0xffff) and buses 4 up do not exist (zero). The IOC4 sits on bus 0 device 2.
fn pic_fabric(cards: &'static [(u32, u32)]) -> impl FnMut(u32, u32, &mut [u32; 64]) -> usize {
    move |bus, slot, cfg| {
        if bus > 3 {
            return 0;
        }
        cfg[0] = 0xffff;
        if cards.contains(&(bus, slot)) {
            cfg[0] = VENDOR as u32 | (DEVICE as u32) << 16;
            cfg[2] = 0x0780_00d0;
            return 256;
        }
        if (bus, slot) == (0, 2) {
            cfg[0] = 0x10a9 | 0x100a << 16;
            return 256;
        }
        2
    }
}

#[test]
fn a_pic_board_with_slot_0_empty_on_every_bus_finds_the_card_on_bus_1_first() {
    assert_eq!(find_on_buses(pic_fabric(&[(1, 3), (3, 1)])), Some((1, 3, 0xd0)));
}

#[test]
fn a_pic_board_finds_a_card_on_bus_3_when_buses_0_to_2_have_none() {
    assert_eq!(find_on_buses(pic_fabric(&[(3, 1)])), Some((3, 1, 0xd0)));
}

#[test]
fn a_pic_board_with_no_card_probes_four_buses_and_the_first_missing_one() {
    let mut probes = 0;
    let mut inner = pic_fabric(&[]);
    let get = |bus, slot, cfg: &mut [u32; 64]| {
        probes += 1;
        inner(bus, slot, cfg)
    };
    assert_eq!(find_on_buses(get), None);
    assert_eq!(probes, 4 * SLOTS_PER_BUS as usize + 1);
}

/// Unverified against the NT 4.0 DDK, which the Library does not hold: the scan ends at a bus whose slot 0 returns nothing,
/// even if a later slot of that bus has the card.
#[test]
fn a_bus_whose_slot_0_returns_nothing_ends_the_scan_even_with_the_card_in_slot_4() {
    let get = |bus: u32, slot: u32, cfg: &mut [u32; 64]| match (bus, slot) {
        (1, 4) => {
            cfg[0] = VENDOR as u32 | (DEVICE as u32) << 16;
            256
        }
        (1, _) => 0,
        _ => {
            cfg[0] = 0xffff;
            2
        }
    };
    assert_eq!(find_on_buses(get), None);
}

#[test]
fn the_registry_path_reaches_the_resource_call() {
    let mut path = 0u8;
    let reg = &mut path as *mut u8 as *mut core::ffi::c_void;
    let mut seen = None;
    let r = assign_bar0(reg, 1, 1, |p, bus, slot| {
        seen = Some((p, bus, slot));
        Ok(Some(0x8000_0000u32))
    });
    assert_eq!(r, Ok(Some(0x8000_0000u32)));
    assert_eq!(seen, Some((reg, 1, 1)));
}

#[test]
fn a_null_registry_path_never_reaches_the_hal() {
    let r: Result<(), i32> = assign_bar0(core::ptr::null_mut(), 0, 3, |_, _, _| panic!("the HAL needs a registry path"));
    assert_eq!(r, Err(STATUS_INVALID_PARAMETER));
}

fn wire(channels: u16, bits: u16, rate: u32) -> [u8; 16] {
    let align = channels * bits / 8;
    let mut w = [0u8; 16];
    w[0..2].copy_from_slice(&1u16.to_le_bytes());
    w[2..4].copy_from_slice(&channels.to_le_bytes());
    w[4..8].copy_from_slice(&rate.to_le_bytes());
    w[8..12].copy_from_slice(&(rate * align as u32).to_le_bytes());
    w[12..14].copy_from_slice(&align.to_le_bytes());
    w[14..16].copy_from_slice(&bits.to_le_bytes());
    w
}

#[test]
fn the_pci_board_plays_only_the_rate_its_aes3_output_runs_at() {
    for (ch, bits) in [(1, 8), (2, 8), (1, 16), (2, 16)] {
        assert_eq!(Format::from_wire(&wire(ch, bits, 44100), Board::Pci), Some(Format { channels: ch, bits, rate: 44100 }));
        for hz in [11025, 22050, 48000, 8000] {
            assert_eq!(Format::from_wire(&wire(ch, bits, hz), Board::Pci), None, "{hz}");
        }
    }
    assert_eq!(Format::from_wire(&wire(1, 16, 22050), Board::Octane), Some(Format { channels: 1, bits: 16, rate: 22050 }));
    assert_eq!(Format::from_wire(&wire(2, 16, 48000), Board::MediaIo).map(|f| f.rate), Some(48000));
}

#[test]
fn the_pci_board_advertises_the_44_1_kilohertz_formats_only() {
    assert_eq!(Board::Pci.caps_formats(), 0xf00);
    assert_eq!(Board::Octane.caps_formats(), 0xfff);
    let mut p = rig_board(Board::Pci);
    p.chip.init();
    assert!(!p.set_format(Format { channels: 1, bits: 16, rate: 22050 }));
    assert!(p.set_format(Format { channels: 1, bits: 8, rate: 44100 }));
}

#[test]
fn a_short_or_malformed_format_is_refused() {
    let w = wire(2, 16, 44100);
    assert_eq!(Format::from_wire(&w[..15], Board::Pci), None);
    let mut bad = w;
    bad[12] = 3; // block align that does not match
    assert_eq!(Format::from_wire(&bad, Board::Pci), None);
    let mut adpcm = w;
    adpcm[0] = 2;
    assert_eq!(Format::from_wire(&adpcm, Board::Pci), None);
}
