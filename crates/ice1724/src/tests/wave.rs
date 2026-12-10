//! The buffer queues over the chip: what a wave driver's timer does with `Player` and `Recorder`, against the same software ICE1724.
use super::*;

/// A chip brought up on the Revolution board with one allocation holding both rings, and its player and recorder.
fn rig_variant(sub: u16) -> (Player<Fake>, Recorder, Mem) {
    let mut m = Mem::new(DMA_BYTES / 4);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    // the AC'97 codec of the other variant answers in the fake
    c.init(sub).unwrap();
    let (play, rec) = m.dma().rings();
    (Player::new(c, play), Recorder::new(Format { channels: 2, bits: 16, rate: START_RATE }, rec), m)
}

fn rig() -> (Player<Fake>, Recorder, Mem) {
    rig_variant(SUBSYSTEM_REVOLUTION)
}

/// Stereo 16-bit PCM of `n` frames, each frame distinct and never zero in the left sample.
fn tone(n: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..n {
        let (l, r) = tone_frame(i);
        v.extend_from_slice(&l.to_le_bytes());
        v.extend_from_slice(&r.to_le_bytes());
    }
    v
}

fn tone_frame(i: usize) -> (i16, i16) {
    ((i as i16).wrapping_mul(37).wrapping_add(1000), -(i as i16) - 5)
}

/// The engine plays `n` frames out of the ring: what reaches the converter, as 16-bit pairs.
fn engine(p: &mut Player<Fake>, n: usize) -> Vec<(i16, i16)> {
    let w = p.chip.regs().play_dwords(2 * n as u32);
    w.chunks(2).map(|f| (i16_from_word(f[0]), i16_from_word(f[1]))).collect()
}

/// Plays the engine in steps of `n` frames with a pump between, as the timer does, until `stop` or `limit` rounds. What it played
/// is returned.
fn run(p: &mut Player<Fake>, n: usize, limit: usize, mut stop: impl FnMut(&mut Player<Fake>) -> bool) -> Vec<(i16, i16)> {
    let mut out = Vec::new();
    for _ in 0..limit {
        if p.chip.regs().mt[0x18] & 1 == 0 || stop(p) {
            break;
        }
        out.extend(engine(p, n));
        p.pump();
    }
    out
}

fn wire(channels: u16, bits: u16, rate: u32) -> [u8; 16] {
    let mut w = [0u8; 16];
    w[0..2].copy_from_slice(&1u16.to_le_bytes());
    w[2..4].copy_from_slice(&channels.to_le_bytes());
    w[4..8].copy_from_slice(&rate.to_le_bytes());
    let align = channels * bits / 8;
    w[8..12].copy_from_slice(&(rate * align as u32).to_le_bytes());
    w[12..14].copy_from_slice(&align.to_le_bytes());
    w[14..16].copy_from_slice(&bits.to_le_bytes());
    w
}

#[test]
fn the_rings_are_one_allocation_playback_first() {
    let mut m = Mem::new(DMA_BYTES / 4);
    let d = m.dma();
    let (p, r) = d.rings();
    assert_eq!((p.bus, r.bus), (BUS, BUS + PLAY_RING_BYTES as u32));
    assert_eq!(r.va as usize - p.va as usize, PLAY_RING_BYTES);
    assert!(PLAY_RING_BYTES <= PLAY_MAX_BYTES && RECORD_RING_BYTES <= RECORD_MAX_BYTES, "both fit their count registers");
}

#[test]
fn the_revolution_board_plays_the_chips_own_rates_and_the_other_board_48_khz_only() {
    for hz in [8000, 11025, 22050, 44100, 48000, 96000, 192_000] {
        assert!(rate_ok(Variant::Revolution, hz), "{hz}");
        assert_eq!(Format::from_wire(&wire(2, 16, hz), Variant::Revolution).map(|f| f.rate), Some(hz));
    }
    // a rate the table would snap to a neighbour is not that rate
    for hz in [0, 44101, 47999, 50000, 200_000] {
        assert!(!rate_ok(Variant::Revolution, hz), "{hz}");
    }
    assert!(rate_ok(Variant::Ac97, 48000));
    assert!(!rate_ok(Variant::Ac97, 44100));
    assert_eq!(caps_formats(Variant::Revolution), 0xfff);
    assert_eq!(caps_formats(Variant::Ac97), 0, "48 kHz has no bit in NT 4.0's format word");
}

#[test]
fn a_format_must_be_pcm_8_or_16_bit_mono_or_stereo_with_its_own_block_align() {
    let ok = |b: &[u8]| Format::from_wire(b, Variant::Revolution);
    assert_eq!(ok(&wire(1, 8, 11025)), Some(Format { channels: 1, bits: 8, rate: 11025 }));
    assert_eq!(ok(&wire(2, 16, 44100)), Some(Format { channels: 2, bits: 16, rate: 44100 }));
    assert_eq!(ok(&wire(2, 16, 44100)[..15]), None, "short");
    assert_eq!(ok(&wire(4, 16, 44100)), None, "four channels");
    assert_eq!(ok(&wire(2, 24, 44100)), None, "24 bits");
    let mut w = wire(2, 16, 44100);
    w[0] = 3;
    assert_eq!(ok(&w), None, "not PCM");
    let mut w = wire(2, 16, 44100);
    w[12] = 3;
    assert_eq!(ok(&w), None, "block align that is not channels times bytes");
}

#[test]
fn the_first_frame_the_engine_plays_is_the_first_of_the_data() {
    let (mut p, _, _m) = rig();
    let data = tone(400);
    assert!(unsafe { p.submit(7, data.as_ptr(), data.len() as u32) });
    p.pump();
    assert_eq!(p.take_done(), None, "nothing has played");
    let f = engine(&mut p, 4);
    assert_eq!(f, (0..4).map(tone_frame).collect::<Vec<_>>());
    assert_eq!(wrote(&mut p.chip, Space::Mt, 0x19), [(1, 3)], "a stereo stream gives the other slots up");
}

#[test]
fn a_buffer_plays_in_order_and_completes_once_the_engine_is_past_it() {
    let (mut p, _, _m) = rig();
    let data = tone(1000);
    assert!(unsafe { p.submit(7, data.as_ptr(), data.len() as u32) });
    p.pump();
    let f = run(&mut p, 441, 100, |p| p.has_done());
    assert_eq!(p.take_done(), Some(Done { tag: 7, bytes: 4000 }));
    for i in 0..1000 {
        assert_eq!(f[i], tone_frame(i), "frame {i}");
    }
    assert!(f[1000..].iter().all(|&x| x == (0, 0)), "silence after the data");
}

#[test]
fn the_output_stops_once_everything_queued_has_played_and_starts_again_for_the_next_buffer() {
    let (mut p, _, _m) = rig();
    let data = tone(300);
    assert!(unsafe { p.submit(1, data.as_ptr(), 1200) });
    p.pump();
    run(&mut p, 100, 100, |_| false);
    assert_eq!(p.chip.regs().mt[0x18] & 1, 0, "stopped");
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 1200 }));
    assert_eq!(p.played(), 300, "the position runs on after the stream has finished");
    assert!(unsafe { p.submit(2, data.as_ptr(), 1200) });
    p.pump();
    assert_eq!(p.chip.regs().mt[0x18] & 1, 1);
    let f = run(&mut p, 100, 100, |_| false);
    assert_eq!(f[0], tone_frame(0), "the second stream starts at the ring's base");
    assert_eq!(p.take_done(), Some(Done { tag: 2, bytes: 1200 }));
    assert_eq!(p.played(), 600);
}

#[test]
fn consecutive_buffers_join_without_a_gap() {
    let (mut p, _, _m) = rig();
    let a = tone(10);
    assert!(unsafe { p.submit(1, a.as_ptr(), 40) });
    assert!(unsafe { p.submit(2, a.as_ptr(), 40) });
    p.pump();
    let f = run(&mut p, 10, 100, |_| false);
    assert_eq!((f[9], f[10]), (tone_frame(9), tone_frame(0)));
}

#[test]
fn eight_bit_mono_widens_to_both_sides() {
    let (mut p, _, _m) = rig();
    assert!(p.set_format(Format { channels: 1, bits: 8, rate: START_RATE }));
    // unsigned 8-bit: 0x80 is silence, 0xff and 0x00 the extremes
    let data = [0x80u8, 0xff, 0x00];
    assert!(unsafe { p.submit(1, data.as_ptr(), 3) });
    p.pump();
    assert_eq!(engine(&mut p, 3), [(0, 0), (0x7f00, 0x7f00), (-0x8000, -0x8000)]);
}

#[test]
fn volume_scales_each_side_in_software() {
    let (mut p, _, _m) = rig();
    p.set_volume(0xffff_0000, 0x7fff_0000);
    let data = tone(8);
    assert!(unsafe { p.submit(1, data.as_ptr(), 32) });
    p.pump();
    for (i, (l, r)) in engine(&mut p, 8).into_iter().enumerate() {
        let (sl, sr) = tone_frame(i);
        assert_eq!(l, sl, "full volume leaves the left alone");
        assert_eq!(r as i32, (sr as i32 * 0x8000) >> 16, "half volume halves the right");
    }
    p.set_volume(0, 0);
    assert_eq!(p.volume(), (0, 0));
}

#[test]
fn reset_returns_every_buffer_with_what_played_and_zeroes_the_position() {
    let (mut p, _, _m) = rig();
    let data = tone(100);
    assert!(unsafe { p.submit(1, data.as_ptr(), 400) });
    assert!(unsafe { p.submit(2, data.as_ptr(), 400) });
    p.pump();
    engine(&mut p, 150);
    p.reset();
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: 400 }));
    assert_eq!(p.take_done(), Some(Done { tag: 2, bytes: 200 }));
    assert_eq!(p.take_done(), None);
    assert_eq!(p.played(), 0);
    assert_eq!(p.chip.regs().mt[0x18] & 1, 0, "the engine is stopped");
    assert!(p.is_idle());
}

#[test]
fn pause_writes_silence_and_resume_goes_on_with_the_queue() {
    let (mut p, _, _m) = rig();
    let data = tone(PLAY_RING_FRAMES as usize * 2);
    assert!(unsafe { p.submit(1, data.as_ptr(), data.len() as u32) });
    p.pump();
    engine(&mut p, 100);
    p.pause();
    p.pump();
    assert!(p.is_paused() && !p.is_idle(), "the queue keeps its buffer");
    // the engine plays what was already in the ring; the frames written after the pause are silence
    let hw = 100usize;
    let ring_end = PLAY_RING_FRAMES as usize - 32;
    let f = engine(&mut p, PLAY_RING_FRAMES as usize - hw);
    p.pump();
    let silent = engine(&mut p, 64);
    assert_eq!(f[0], tone_frame(hw));
    assert!(silent.iter().all(|&x| x == (0, 0)), "paused: silence, not old data");
    assert!(ring_end > hw);
    p.resume();
    let f = run(&mut p, 441, 200, |p| p.has_done());
    assert!(f.contains(&tone_frame(ring_end)), "the data goes on from where the pause stopped writing it");
    assert_eq!(p.take_done(), Some(Done { tag: 1, bytes: data.len() as u32 }));
}

#[test]
fn a_refill_past_the_write_point_counts_the_lost_frames_and_resumes_after_silence() {
    let (mut p, _, _m) = rig();
    let data = tone(30000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 120000) });
    p.pump();
    let written = PLAY_RING_FRAMES as u64 - 32;
    // the count register is the ring position, so a lap or more late cannot be told from less: the check sees the margin only
    let gap = PLAY_RING_FRAMES as usize - 10;
    engine(&mut p, gap);
    p.pump();
    assert_eq!((p.overruns(), p.lost_frames()), (1, gap as u64 - written), "frames the engine played past the last one written");
    let after = run(&mut p, 441, 100, |_| false);
    assert!(after[..32].iter().all(|&x| x == (0, 0)), "silence over what the engine had fetched already");
    for (i, x) in after[32..].iter().take(1000).enumerate() {
        assert_eq!(*x, tone_frame(written as usize + i), "frame {i} after the silence");
    }
}

#[test]
fn a_refill_inside_the_ring_is_no_overrun() {
    let (mut p, _, _m) = rig();
    let data = tone(30000);
    assert!(unsafe { p.submit(1, data.as_ptr(), 120000) });
    p.pump();
    engine(&mut p, PLAY_RING_FRAMES as usize - 40);
    p.pump();
    run(&mut p, 441, 100, |_| false);
    assert_eq!((p.overruns(), p.lost_frames()), (0, 0));
}

#[test]
fn a_partial_frame_or_a_full_queue_is_refused() {
    let (mut p, _, _m) = rig();
    let data = tone(4);
    assert!(!unsafe { p.submit(1, data.as_ptr(), 0) });
    assert!(!unsafe { p.submit(1, data.as_ptr(), 3) });
    for tag in 0..SLOTS {
        assert!(unsafe { p.submit(tag, data.as_ptr(), 16) });
    }
    assert!(!unsafe { p.submit(99, data.as_ptr(), 16) });
}

#[test]
fn a_ring_the_engine_cannot_address_returns_the_buffers_unplayed() {
    let mut m = Mem::new(DMA_BYTES / 4);
    let mut c = chip_with(&mut m, Some(&IMAGE));
    c.init(SUBSYSTEM_REVOLUTION).unwrap();
    // the ring ends past 4 GiB
    let d = Dma { va: m.dma().va, bus: 0xffff_8000 };
    let mut p = Player::new(c, d);
    let data = tone(10);
    assert!(unsafe { p.submit(5, data.as_ptr(), 40) });
    p.pump();
    assert_eq!(p.take_done(), Some(Done { tag: 5, bytes: 0 }));
    assert!(p.is_idle());
    assert_eq!(p.chip.regs().mt[0x18] & 1, 0);
}

#[test]
fn a_new_format_takes_the_rate_and_is_refused_while_buffers_are_queued() {
    let (mut p, _, _m) = rig();
    assert!(p.set_format(Format { channels: 2, bits: 16, rate: 22050 }));
    assert_eq!(p.chip.rate(), 22050);
    let data = tone(4);
    assert!(unsafe { p.submit(1, data.as_ptr(), 16) });
    assert!(!p.set_format(Format { channels: 2, bits: 16, rate: 44100 }));
    assert_eq!(p.chip.rate(), 22050);
    // a rate the board cannot make is refused
    p.reset();
    assert!(!p.set_format(Format { channels: 2, bits: 16, rate: 44101 }));
    assert!(!p.set_format(Format { channels: 0, bits: 16, rate: 44100 }));
}

#[test]
fn the_other_board_refuses_every_rate_but_48_khz() {
    let (mut p, _, _m) = rig_variant(0x1234);
    assert!(p.set_format(Format { channels: 2, bits: 16, rate: 48000 }));
    assert!(!p.set_format(Format { channels: 2, bits: 16, rate: 44100 }));
}

fn sig(i: u64) -> (i16, i16) {
    ((i as i16).wrapping_mul(13).wrapping_add(300), -(i as i16) * 3 - 7)
}

/// The engine stores frames `from..to` of the signal.
fn record(p: &mut Player<Fake>, from: u64, to: u64) {
    let src: Vec<u32> = (from..to).flat_map(|i| [word_from_i16(sig(i).0), word_from_i16(sig(i).1)]).collect();
    p.chip.regs().record_dwords(&src);
}

fn frames(buf: &[u8]) -> Vec<(i16, i16)> {
    buf.chunks(4).map(|f| (i16::from_le_bytes([f[0], f[1]]), i16::from_le_bytes([f[2], f[3]]))).collect()
}

#[test]
fn buffers_fill_in_order_from_the_frames_the_engine_stores_and_complete_when_full() {
    let (mut p, mut r, _m) = rig();
    let mut a = [0u8; 40];
    let mut b = [0u8; 40];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), 40) });
    assert!(unsafe { r.submit(2, b.as_mut_ptr(), 40) });
    assert!(r.start(&mut p.chip));
    record(&mut p, 0, 15);
    r.pump(&mut p.chip);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 40 }));
    assert_eq!(r.take_done(), None, "the second buffer is half full");
    record(&mut p, 15, 20);
    r.pump(&mut p.chip);
    assert_eq!(r.take_done(), Some(Done { tag: 2, bytes: 40 }));
    assert_eq!(frames(&a), (0..10).map(sig).collect::<Vec<_>>());
    assert_eq!(frames(&b), (10..20).map(sig).collect::<Vec<_>>());
    assert_eq!(r.bytes(), 80);
}

#[test]
fn frames_with_no_buffer_queued_are_dropped_and_the_next_buffer_starts_at_the_next_frame() {
    let (mut p, mut r, _m) = rig();
    assert!(r.start(&mut p.chip));
    record(&mut p, 0, 6);
    r.pump(&mut p.chip);
    let mut a = [0u8; 8];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), 8) });
    record(&mut p, 6, 8);
    r.pump(&mut p.chip);
    assert_eq!(frames(&a), [sig(6), sig(7)]);
}

#[test]
fn stop_returns_the_buffer_being_filled_and_keeps_the_rest_and_reset_returns_all() {
    let (mut p, mut r, _m) = rig();
    let mut a = [0u8; 40];
    let mut b = [0u8; 40];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), 40) });
    assert!(unsafe { r.submit(2, b.as_mut_ptr(), 40) });
    r.start(&mut p.chip);
    record(&mut p, 0, 3);
    r.stop(&mut p.chip);
    assert_eq!(r.take_done(), Some(Done { tag: 1, bytes: 12 }));
    assert_eq!(r.take_done(), None);
    assert!(!r.is_started() && !r.is_idle(), "the second buffer is still queued");
    assert_eq!(p.chip.regs().mt[0x18] & 2, 0, "the engine is stopped");
    r.reset(&mut p.chip);
    assert_eq!(r.take_done(), Some(Done { tag: 2, bytes: 0 }));
    assert_eq!(r.bytes(), 0);
    assert!(r.is_idle());
}

#[test]
fn a_reader_that_falls_a_ring_behind_counts_an_overrun_and_skips_to_the_newest_frames() {
    let (mut p, mut r, _m) = rig();
    r.start(&mut p.chip);
    // the engine wraps the ring and passes the read point before the first look
    let n = RECORD_RING_FRAMES as u64 - 10;
    record(&mut p, 0, n);
    r.pump(&mut p.chip);
    assert_eq!(r.overruns(), 1);
    let mut a = [0u8; 8];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), 8) });
    record(&mut p, n, n + 2);
    r.pump(&mut p.chip);
    assert_eq!(frames(&a), [sig(n), sig(n + 1)]);
}

#[test]
fn eight_bit_mono_is_the_mean_of_the_sides_as_an_unsigned_byte() {
    let (mut p, mut r, _m) = rig();
    assert!(r.set_format(&mut p.chip, Format { channels: 1, bits: 8, rate: START_RATE }));
    let mut a = [0u8; 2];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), 2) });
    r.start(&mut p.chip);
    let src = [word_from_i16(0x4000), word_from_i16(0x2000), word_from_i16(-0x2000), word_from_i16(-0x4000)];
    p.chip.regs().record_dwords(&src);
    r.pump(&mut p.chip);
    assert_eq!(a, [(0x3000 >> 8) as u8 + 128, 128 - 0x30]);
}

#[test]
fn a_recording_format_is_refused_while_a_buffer_is_queued_or_the_engine_runs_and_follows_the_rate_rule() {
    let (mut p, mut r, _m) = rig();
    let f = Format { channels: 2, bits: 16, rate: 22050 };
    assert!(r.set_format(&mut p.chip, f));
    assert_eq!(p.chip.rate(), 22050);
    let mut a = [0u8; 8];
    assert!(unsafe { r.submit(1, a.as_mut_ptr(), 8) });
    assert!(!r.set_format(&mut p.chip, Format { rate: 44100, ..f }), "a buffer is queued");
    r.reset(&mut p.chip);
    r.take_done();
    r.start(&mut p.chip);
    assert!(!r.set_format(&mut p.chip, Format { rate: 44100, ..f }), "the engine runs");
    r.stop(&mut p.chip);
    assert!(!r.set_format(&mut p.chip, Format { rate: 44101, ..f }), "not a rate of the chip's");
    assert!(r.set_format(&mut p.chip, Format { rate: 44100, ..f }));
}

#[test]
fn the_rate_cannot_change_under_a_playing_stream_from_the_recorder_or_the_player() {
    let (mut p, mut r, _m) = rig();
    let data = tone(100);
    assert!(unsafe { p.submit(1, data.as_ptr(), 400) });
    p.pump();
    assert!(!r.set_format(&mut p.chip, Format { channels: 2, bits: 16, rate: 22050 }), "the chip runs one rate for both streams");
    assert!(r.set_format(&mut p.chip, Format { channels: 2, bits: 16, rate: START_RATE }), "the same rate changes nothing");
}

#[test]
fn recording_starts_in_its_own_ring_after_the_playback_ring() {
    let (mut p, mut r, _m) = rig();
    assert!(r.start(&mut p.chip));
    assert_eq!(wrote(&mut p.chip, Space::Mt, 0x20), [(4, BUS + PLAY_RING_BYTES as u32)]);
    assert_eq!(wrote(&mut p.chip, Space::Mt, 0x24), [(2, RECORD_RING_BYTES as u32 / 4 - 1)]);
}

#[test]
fn a_recording_that_moved_the_clock_does_not_leave_the_player_at_its_rate() {
    let (mut p, mut r, _m) = rig();
    assert!(p.set_format(Format { channels: 2, bits: 16, rate: 44100 }));
    assert!(r.set_format(&mut p.chip, Format { channels: 2, bits: 16, rate: 22050 }));
    assert_eq!(p.chip.rate(), 22050);
    // the format the player already holds is asked for again, not assumed to be in effect
    assert!(p.set_format(Format { channels: 2, bits: 16, rate: 44100 }));
    assert_eq!(p.chip.rate(), 44100);
    // and playing re-asserts it when the recorder moved it after the format was set
    assert!(r.set_format(&mut p.chip, Format { channels: 2, bits: 16, rate: 22050 }));
    let data = tone(8);
    assert!(unsafe { p.submit(1, data.as_ptr(), 32) });
    p.pump();
    assert_eq!(p.chip.rate(), 44100);
}
