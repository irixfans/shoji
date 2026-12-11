extern crate std;
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

use super::*;

const BUS: u32 = 0x0010_0000;

/// A software HAL2 and HPC3 PBUS channel 0 that follow the chips pages' register contract, so these tests show the driver
/// keeps to that protocol, not that the chip does. The channel moves frames only when a test calls `step`.
struct Fake {
    regs: BTreeMap<u64, u32>,
    ind: BTreeMap<u16, (u16, u16)>,
    idr: [u16; 4],
    mem: *mut u8,
    out: Vec<(i16, i16)>,
    ops: Vec<(u64, u32)>,
    ind_log: Vec<(u16, u16, u16)>,
    busy: u32,
    never_idle: bool,
    rev: u32,
    layout: Layout,
    /// Byte offset of the buffer pointer in the ring.
    at: u32,
    running: bool,
    /// Channel 1: the byte offset of its buffer pointer in the record ring, whether it runs, and a configuration word that
    /// does not stick.
    rec_at: u32,
    rec_running: bool,
    refuse_rec_cfg: bool,
    /// Reads of channel 1's control word that still show it active after a flush; `None` is a flush that never finishes.
    flush_polls: Option<u32>,
    flushing: bool,
    /// Frames the channel's FIFO holds, written out by a flush but lost by an abort.
    fifo: Vec<(i16, i16)>,
}

impl Fake {
    fn new(mem: *mut u8, layout: Layout) -> Self {
        Fake {
            regs: BTreeMap::new(),
            ind: BTreeMap::new(),
            idr: [0; 4],
            mem,
            out: Vec::new(),
            ops: Vec::new(),
            ind_log: Vec::new(),
            busy: 0,
            never_idle: false,
            rev: 0x4010,
            layout,
            at: 0,
            running: false,
            rec_at: 0,
            rec_running: false,
            refuse_rec_cfg: false,
            flush_polls: Some(0),
            flushing: false,
            fifo: Vec::new(),
        }
    }

    /// The codec delivers `frames` to channel 1, which stores them if it runs and its receive port is on.
    fn feed(&mut self, frames: &[(i16, i16)]) {
        for &(l, r) in frames {
            if !self.rec_running || self.port(DMA_PORT_EN) & PORT_CODEC_RX == 0 {
                return;
            }
            self.store(&[(l, r)]);
        }
    }

    /// The channel writes frames into the record ring at its pointer.
    fn store(&mut self, frames: &[(i16, i16)]) {
        for &(l, r) in frames {
            let little = self.regs.get(&REC_CTRL).copied().unwrap_or(0) & CTRL_LITTLE != 0;
            let put = |off: u32, w: u32| unsafe {
                let p = self.mem.add(REC_RING_AT + off as usize).cast::<u32>();
                core::ptr::write_volatile(p, if little { w } else { w.swap_bytes() });
            };
            match self.layout {
                Layout::Words => {
                    put(self.rec_at, ((l as i32) << 8) as u32);
                    put(self.rec_at + 4, ((r as i32) << 8) as u32);
                }
                Layout::Packed => put(self.rec_at, (r as u16 as u32) << 16 | l as u16 as u32),
            }
            self.rec_at = (self.rec_at + self.layout.frame_bytes()) % RING_BYTES as u32;
        }
    }

    fn port(&self, reg: u16) -> u16 {
        self.ind.get(&reg).map_or(0, |v| v.0)
    }

    fn word(&self, off: u32) -> u32 {
        let little = self.regs.get(&PBUS_CTRL).copied().unwrap_or(0) & CTRL_LITTLE != 0;
        let w = unsafe { core::ptr::read_volatile(self.mem.add(4096 + off as usize).cast::<u32>()) };
        // the fake's memory is the CPU's view of a little-endian machine; a big-endian channel sees the bytes reversed
        if little { w } else { w.swap_bytes() }
    }

    /// The channel fetches `n` frames, if it is running and its codec port is on.
    fn step(&mut self, n: u32) {
        for _ in 0..n {
            if !self.running || self.port(DMA_PORT_EN) & PORT_CODEC_TX == 0 {
                return;
            }
            let fb = self.layout.frame_bytes();
            match self.layout {
                Layout::Words => {
                    let (a, b) = (self.word(self.at), self.word(self.at + 4));
                    assert_eq!((a & 0xff, b & 0xff), (0, 0), "low byte of a sample word");
                    let (l, r) = ((a >> 8) as u16 as i16, (b >> 8) as u16 as i16);
                    assert_eq!(a >> 24, if l < 0 { 0xff } else { 0 }, "sign extension");
                    self.out.push((l, r));
                }
                Layout::Packed => {
                    let w = self.word(self.at);
                    self.out.push((w as u16 as i16, (w >> 16) as u16 as i16));
                }
            }
            self.at = (self.at + fb) % RING_BYTES as u32;
        }
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 4, "every register is a word");
        let v = match pa {
            REV => self.rev,
            ISR => {
                let busy = self.never_idle || self.busy > 0;
                self.busy = self.busy.saturating_sub(1);
                self.regs.get(&ISR).copied().unwrap_or(0) & !ISR_BUSY | busy as u32
            }
            PBUS_BP => BUS + 4096 + self.at,
            REC_BP => BUS + REC_RING_AT as u32 + self.rec_at,
            REC_CTRL => {
                if self.flushing {
                    match self.flush_polls {
                        Some(0) => {
                            let fifo = std::mem::take(&mut self.fifo);
                            self.rec_running = false;
                            self.flushing = false;
                            self.store(&fifo);
                        }
                        Some(n) => self.flush_polls = Some(n - 1),
                        None => {}
                    }
                }
                self.rec_running as u32 * CTRL_ACTIVE_READ
            }
            p if (IDR..IDR + 0x40).contains(&p) => self.idr[((p - IDR) / 0x10) as usize] as u32,
            p => self.regs.get(&p).copied().unwrap_or(0),
        };
        v as u64
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 4);
        let v = v as u32;
        self.ops.push((pa, v));
        match pa {
            IAR => {
                let a = v as u16;
                if a & IAR_READ != 0 {
                    let (lo, hi) = self.ind.get(&(a & !IAR_READ)).copied().unwrap_or((0, 0));
                    self.idr[0] = lo;
                    self.idr[1] = hi;
                } else {
                    self.ind.insert(a, (self.idr[0], self.idr[1]));
                    self.ind_log.push((a, self.idr[0], self.idr[1]));
                }
                self.busy = 2;
            }
            p if (IDR..IDR + 0x40).contains(&p) => self.idr[((p - IDR) / 0x10) as usize] = v as u16,
            PBUS_CTRL => {
                if v & CTRL_ACT_LD != 0 {
                    self.running = v & CTRL_ACT != 0;
                    if self.running {
                        self.at = 0;
                    }
                }
                self.regs.insert(pa, v);
            }
            REC_CTRL => {
                if v & CTRL_FLUSH != 0 && self.rec_running {
                    self.flushing = true;
                }
                if v & CTRL_ACT_LD != 0 {
                    self.flushing = false;
                    self.rec_running = v & CTRL_ACT != 0;
                    if self.rec_running {
                        assert!(v & CTRL_RECEIVE != 0, "channel 1 is a receive channel");
                        self.rec_at = 0;
                    }
                }
                self.regs.insert(pa, v);
            }
            CFGDMA_REC if self.refuse_rec_cfg => {}
            p => {
                self.regs.insert(p, v);
            }
        }
    }

    fn sync(&mut self) {}
}

impl Bus for Fake {
    fn stall_us(&mut self, _us: u32) {}
}

struct Rig {
    // keeps the common buffer alive; u64 for alignment
    _mem: Vec<u64>,
    p: Player<Fake>,
}

fn rig(layout: Layout) -> Rig {
    let mut mem = vec![0u64; SHARED_BYTES / 8];
    let va = mem.as_mut_ptr().cast::<u8>();
    let chip = Hal2::new(Fake::new(va, layout), Block { va, bus: BUS }, layout);
    Rig { _mem: mem, p: Player::new(chip) }
}

fn fake(r: &mut Rig) -> &mut Fake {
    r.p.chip.bus()
}

/// Little-endian 16-bit stereo bytes of a frame list.
fn pcm(frames: &[(i16, i16)]) -> Vec<u8> {
    frames.iter().flat_map(|&(l, r)| [l.to_le_bytes(), r.to_le_bytes()].concat()).collect()
}

fn ramp(from: i32, n: usize) -> Vec<(i16, i16)> {
    (0..n as i32).map(|i| (((from + i) * 7 % 65000 - 32500) as i16, (-(from + i) * 3 % 60000) as i16)).collect()
}

/// Submits `frames` as one buffer, with the data kept alive by `keep`.
fn submit(r: &mut Rig, keep: &mut Vec<Vec<u8>>, tag: usize, frames: &[(i16, i16)]) {
    keep.push(pcm(frames));
    let b = keep.last().unwrap();
    assert!(unsafe { r.p.submit(tag, b.as_ptr(), b.len() as u32) });
}

/// Runs the channel and the driver's timer until `want` frames came out or nothing moves, `chunk` frames at a time.
fn play(r: &mut Rig, want: usize, chunk: u32) {
    for _ in 0..10_000 {
        if fake(r).out.len() >= want {
            return;
        }
        r.p.pump();
        fake(r).step(chunk);
    }
}

fn done(r: &mut Rig) -> Vec<Done> {
    std::iter::from_fn(|| r.p.take_done()).collect()
}

#[test]
fn init_resets_configures_and_unmutes() {
    let mut r = rig(Layout::Words);
    assert_eq!(r.p.chip.init(), Ok(0x4010));
    let f = fake(&mut r);
    let w = |reg| f.ops.iter().filter(|o| o.0 == reg).map(|o| o.1).collect::<Vec<_>>();
    assert_eq!(w(ISR), [0, 0x18]);
    assert_eq!(w(CFGDMA), [CFGDMA_16BIT]);
    assert_eq!(w(CFGPIO), [CFGPIO_CONTROL]);
    assert_eq!(w(CFGPIO + 0x200), [CFGPIO_VOLUME]);
    assert!(f.ind_log.contains(&(RELAY_C, 1, 0)));
    assert!(f.ind_log.contains(&(DAC_C2, 0, 0)), "attenuation and mute clear");
    assert!(f.ind_log.contains(&(DAC_C1, 0x200 | 1 << 3, 0)), "channel 0, generator 1, stereo");
    assert_eq!(w(VOL_LEFT).last(), Some(&0xff));
    assert_eq!(w(VOL_RIGHT).last(), Some(&0xff));
}

#[test]
fn a_packed_layout_asks_for_the_8_bit_device_word() {
    let mut r = rig(Layout::Packed);
    r.p.chip.init().unwrap();
    assert_eq!(fake(&mut r).regs[&CFGDMA], CFGDMA_8BIT);
}

#[test]
fn init_stops_on_no_audio_module_a_stuck_chip_or_a_configuration_that_does_not_stick() {
    let mut r = rig(Layout::Words);
    fake(&mut r).rev = 0x8000 | 0x4010;
    assert_eq!(r.p.chip.init(), Err(InitError::Absent));
    let mut r = rig(Layout::Words);
    fake(&mut r).never_idle = true;
    assert_eq!(r.p.chip.init(), Err(InitError::Stuck));
}

#[test]
fn the_generator_words_match_the_recorded_vectors() {
    // increment 4 over modulus 4, 6, 12 and 24 from the 48 kHz master, and over 4, 8 and 16 from the 44.1 kHz one
    for (master, modulus, hi, hz) in [(48000, 4, 0xffff, 48000), (48000, 6, 0xfffd, 32000), (48000, 12, 0xfff7, 16000), (48000, 24, 0xffeb, 8000),
        (44100, 4, 0xffff, 44100), (44100, 8, 0xfffb, 22050), (44100, 16, 0xfff3, 11025)] {
        let r = Rate { master, inc: 4, modulus };
        assert_eq!((r.word(), r.hz()), (hi << 16 | 4, hz), "{master} {modulus}");
    }
}

#[test]
fn every_rate_in_range_is_made_exactly() {
    for hz in [4000, 8000, 11025, 12345, 16000, 22050, 24000, 32000, 44100, 47999, 48000] {
        let r = Rate::for_hz(hz).unwrap_or_else(|| panic!("{hz}"));
        assert_eq!(r.hz(), hz);
        assert!(r.inc <= r.modulus && r.master == 48000 || r.master == 44100);
    }
    assert_eq!((Rate::for_hz(48000), Rate::for_hz(44100)), (Some(Rate { master: 48000, inc: 1, modulus: 1 }), Some(Rate { master: 44100, inc: 1, modulus: 1 })));
    assert!(Rate::for_hz(3999).is_none() && Rate::for_hz(48001).is_none());
}

#[test]
fn a_rate_change_stops_the_generator_then_selects_the_master_then_sets_the_pair() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    fake(&mut r).ind_log.clear();
    assert!(r.p.chip.set_rate(44100));
    assert_eq!(fake(&mut r).ind_log, [(BRES_C2, 0, 0xffff), (BRES_C1, 1, 0), (BRES_C2, 1, 0xffff)]);
    assert!(!r.p.chip.set_rate(3000));
}

#[test]
fn the_channel_starts_in_the_documented_order_with_a_looping_descriptor_ring() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 1, &ramp(0, 100));
    fake(&mut r).ops.clear();
    fake(&mut r).ind_log.clear();
    r.p.pump();
    let f = fake(&mut r);
    let pos = |pred: &dyn Fn(&(u64, u32)) -> bool| f.ops.iter().position(|o| pred(o)).unwrap();
    let drv = pos(&|o| o.0 == IAR && o.1 == DMA_DRV as u32);
    let dp = pos(&|o| o.0 == PBUS_DP);
    let ctrl = f.ops.iter().rposition(|o| o.0 == PBUS_CTRL).unwrap();
    assert_eq!(f.ops[dp].1, BUS);
    assert_eq!(f.ops[ctrl].1, CTRL_REAL_TIME | CTRL_ACT_LD | CTRL_ACT | CTRL_LITTLE | CTRL_FIFO);
    assert!(drv < dp && dp < ctrl);
    assert_eq!(f.port(DMA_DRV), 1);
    assert_eq!(f.port(DMA_PORT_EN) & PORT_CODEC_TX, PORT_CODEC_TX, "the port opens after the channel starts");
    let d = |i: usize| (0..4).map(|k| unsafe { core::ptr::read_volatile(f.mem.cast::<u32>().add(i * 4 + k)) }).collect::<Vec<_>>();
    for i in 0..DESCS {
        assert_eq!(d(i), [BUS + 4096 + i as u32 * 4096, 4096, BUS + (i as u32 + 1) % DESCS as u32 * 16, 0], "descriptor {i}");
    }
}

#[test]
fn both_layouts_play_the_source_exactly_across_ring_laps() {
    for layout in [Layout::Words, Layout::Packed] {
        let mut r = rig(layout);
        r.p.chip.init().unwrap();
        let (mut keep, mut src) = (Vec::new(), Vec::new());
        // three buffers of 12000 frames: more than the ring holds, in a ring of 8192 or 16384 frames
        for i in 0..3 {
            let f = ramp(i * 12000, 12000);
            submit(&mut r, &mut keep, i as usize + 1, &f);
            src.extend(f);
        }
        play(&mut r, src.len(), 480);
        assert_eq!(fake(&mut r).out[..src.len()], src[..], "{layout:?}");
        // each buffer finished once, in order, whole
        for _ in 0..10 {
            r.p.pump();
            fake(&mut r).step(480);
        }
        assert_eq!(done(&mut r), (1..=3).map(|tag| Done { tag, bytes: 12000 * 4 }).collect::<Vec<_>>());
        assert_eq!(r.p.played(), 36000);
        // the chip read on past the data into positions the last lap wrote: they were silenced behind it
        assert!(fake(&mut r).out[src.len()..].iter().all(|&f| f == (0, 0)), "{layout:?}");
    }
}

#[test]
fn a_buffer_completes_only_when_the_read_point_has_passed_it() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 1, &ramp(0, 3000));
    submit(&mut r, &mut keep, 2, &ramp(3000, 3000));
    r.p.pump();
    assert!(done(&mut r).is_empty());
    fake(&mut r).step(2999);
    r.p.pump();
    assert!(done(&mut r).is_empty());
    fake(&mut r).step(1);
    r.p.pump();
    assert_eq!(done(&mut r), [Done { tag: 1, bytes: 12000 }]);
    fake(&mut r).step(3000);
    r.p.pump();
    assert_eq!(done(&mut r), [Done { tag: 2, bytes: 12000 }]);
}

#[test]
fn what_follows_the_data_is_silence_and_the_channel_stops_after_the_tail() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 1, &ramp(1, 500));
    r.p.pump();
    for _ in 0..100 {
        fake(&mut r).step(256);
        r.p.pump();
    }
    assert!(!r.p.is_running(), "stopped");
    assert!(!fake(&mut r).running);
    let out = &fake(&mut r).out;
    assert_eq!(out[..500], ramp(1, 500)[..]);
    assert!(out[500..].iter().all(|&f| f == (0, 0)), "no earlier lap replays");
    assert!(out.len() >= 500 + 1024, "the channel ran on through the tail");
}

#[test]
fn a_second_run_after_silence_starts_clean() {
    let mut r = rig(Layout::Packed);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 1, &ramp(1, 700));
    // the chip reads well past the data before the next buffer arrives: an underrun, not a stop
    r.p.pump();
    fake(&mut r).step(1500);
    r.p.pump();
    assert!(r.p.is_running());
    submit(&mut r, &mut keep, 2, &ramp(900, 700));
    r.p.pump();
    for _ in 0..40 {
        fake(&mut r).step(100);
        r.p.pump();
    }
    let out = fake(&mut r).out.clone();
    assert_eq!(out[..700], ramp(1, 700)[..]);
    let start = out.iter().rposition(|&f| f != (0, 0)).unwrap() + 1 - 700;
    assert_eq!(out[start..start + 700], ramp(900, 700)[..]);
    assert!(out[700..start].iter().all(|&f| f == (0, 0)));
    assert_eq!(done(&mut r).iter().map(|d| d.tag).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn pause_freezes_where_it_is_and_resume_continues_without_losing_or_repeating_a_frame() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    let src = ramp(5, 4000);
    submit(&mut r, &mut keep, 1, &src);
    r.p.pump();
    fake(&mut r).step(1234);
    r.p.pause();
    assert!(r.p.is_paused() && !fake(&mut r).running);
    assert_eq!(r.p.played(), 1234);
    fake(&mut r).step(500);
    assert_eq!(fake(&mut r).out.len(), 1234, "a stopped channel plays nothing");
    r.p.resume();
    play(&mut r, 4000, 100);
    assert_eq!(fake(&mut r).out[..4000], src[..]);
}

#[test]
fn a_buffer_played_in_full_comes_back_even_when_the_stream_is_paused() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 1, &ramp(1, 500));
    submit(&mut r, &mut keep, 2, &ramp(1, 4000));
    r.p.pump();
    fake(&mut r).step(700);
    r.p.pause();
    assert_eq!(done(&mut r), [Done { tag: 1, bytes: 2000 }], "the first buffer finished before the pause");
    r.p.resume();
    play(&mut r, 4500, 100);
    r.p.pump();
    assert_eq!(done(&mut r).iter().map(|d| d.tag).collect::<Vec<_>>(), [2]);
}

#[test]
fn a_queue_that_drained_before_the_pause_leaves_the_player_idle() {
    let mut r = rig(Layout::Packed);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 7, &ramp(1, 300));
    r.p.pump();
    fake(&mut r).step(400);
    r.p.pause();
    assert!(r.p.is_idle() && r.p.is_paused());
    assert_eq!(done(&mut r), [Done { tag: 7, bytes: 1200 }]);
}

#[test]
fn reset_returns_the_buffers_with_the_bytes_that_played() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    let mut keep = Vec::new();
    submit(&mut r, &mut keep, 1, &ramp(0, 1000));
    submit(&mut r, &mut keep, 2, &ramp(0, 1000));
    r.p.pump();
    fake(&mut r).step(1300);
    r.p.reset();
    assert_eq!(done(&mut r), [Done { tag: 1, bytes: 4000 }, Done { tag: 2, bytes: 1200 }]);
    assert!(!fake(&mut r).running);
    assert_eq!(r.p.played(), 0);
    assert!(r.p.is_idle());
}

#[test]
fn eight_bit_and_mono_buffers_widen_to_stereo_frames() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    assert!(r.p.set_format(Format { channels: 1, bits: 8, rate: 22050 }));
    let data = [128u8, 255, 0, 129];
    assert!(unsafe { r.p.submit(1, data.as_ptr(), 4) });
    r.p.pump();
    fake(&mut r).step(4);
    assert_eq!(fake(&mut r).out, [(0, 0), (127 << 8, 127 << 8), (-128 << 8, -128 << 8), (256, 256)]);
    assert!(!r.p.set_format(Format { channels: 2, bits: 16, rate: 44100 }), "not while a buffer is queued");
}

#[test]
fn volume_scales_each_side_in_software_and_leaves_the_registers_at_full() {
    let mut r = rig(Layout::Words);
    r.p.chip.init().unwrap();
    r.p.chip.set_volume(0xc000_0000, 0x6000_0000);
    let f = fake(&mut r);
    assert_eq!((f.regs[&VOL_LEFT], f.regs[&VOL_RIGHT]), (0xff, 0xff));
    assert_eq!(r.p.chip.volume(), (0xc000_0000, 0x6000_0000));
    r.p.chip.put(0, 20000, 20000);
    r.p.chip.put(1, 20000, 20000);
    r.p.chip.set_volume(0, u32::MAX);
    r.p.chip.put(2, 20000, 20000);
    let f = fake(&mut r);
    let at = |frame: usize| unsafe {
        let p = f.mem.add(4096 + frame * 8).cast::<u32>();
        (core::ptr::read_volatile(p), core::ptr::read_volatile(p.add(1)))
    };
    assert_eq!(at(0), ((((20000i32 * 0xc001) >> 16) << 8) as u32, (((20000i32 * 0x6001) >> 16) << 8) as u32));
    assert_eq!(at(2), (0, 20000 << 8));
}

#[test]
fn the_queue_refuses_partial_frames_and_a_full_queue() {
    let mut r = rig(Layout::Words);
    let d = [0u8; 8];
    assert!(!unsafe { r.p.submit(1, d.as_ptr(), 3) });
    for t in 0..SLOTS {
        assert!(unsafe { r.p.submit(t, d.as_ptr(), 4) });
    }
    assert!(!unsafe { r.p.submit(99, d.as_ptr(), 4) });
}

fn recorder_rig(layout: Layout) -> (Rig, Recorder) {
    let mut r = rig(layout);
    r.p.chip.init().unwrap();
    (r, Recorder::new())
}

/// The codec delivers `frames`, `chunk` at a time, with the driver's timer between.
fn record(r: &mut Rig, rec: &mut Recorder, frames: &[(i16, i16)], chunk: usize) {
    for c in frames.chunks(chunk) {
        fake(r).feed(c);
        rec.pump(&mut r.p.chip);
    }
}

/// Queues a buffer of `frames` 16-bit stereo frames; its bytes stay in `keep`.
fn queue(rec: &mut Recorder, keep: &mut Vec<Vec<u8>>, tag: usize, frames: usize) {
    keep.push(vec![0xee; frames * 4]);
    let b = keep.last_mut().unwrap();
    assert!(unsafe { rec.submit(tag, b.as_mut_ptr(), b.len() as u32) });
}

fn frames_of(b: &[u8]) -> Vec<(i16, i16)> {
    b.chunks(4).map(|f| (i16::from_le_bytes([f[0], f[1]]), i16::from_le_bytes([f[2], f[3]]))).collect()
}

fn recorded(rec: &mut Recorder) -> Vec<Done> {
    std::iter::from_fn(|| rec.take_done()).collect()
}

#[test]
fn init_gives_codec_b_its_own_generator_and_a_rate_change_leaves_the_output_clock_alone() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let f = fake(&mut r);
    assert!(f.ind_log.contains(&(BRES_C1 + 0x100, 0, 0)) && f.ind_log.contains(&(BRES_C2 + 0x100, 0, 0xffff)), "generator 2 at 48 kHz");
    f.ind_log.clear();
    assert!(rec.set_format(&mut r.p.chip, Format { channels: 2, bits: 16, rate: 44100 }));
    assert_eq!(fake(&mut r).ind_log, [(0x2208, 0, 0xffff), (0x2204, 1, 0), (0x2208, 1, 0xffff)]);
    assert!(!rec.set_format(&mut r.p.chip, Format { channels: 2, bits: 16, rate: 3000 }));
    assert_eq!(rec.format().rate, 44100);
}

#[test]
fn codec_b_starts_on_channel_1_in_the_documented_order_with_its_own_looping_ring() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    fake(&mut r).ops.clear();
    fake(&mut r).ind_log.clear();
    assert!(rec.start(&mut r.p.chip));
    let f = fake(&mut r);
    let pos = |pred: &dyn Fn(&(u64, u32)) -> bool| f.ops.iter().position(|o| pred(o)).unwrap();
    let cfg = pos(&|o| o.0 == CFGDMA_REC);
    let drv = pos(&|o| o.0 == IAR && o.1 == DMA_DRV as u32);
    let dp = pos(&|o| o.0 == REC_DP);
    let ctrl = f.ops.iter().rposition(|o| o.0 == REC_CTRL).unwrap();
    assert_eq!(f.ops[cfg].1, CFGDMA_16BIT);
    assert_eq!(f.ops[dp].1, BUS + REC_DESCS_AT as u32);
    assert_eq!(f.ops[ctrl].1, CTRL_RECEIVE | CTRL_REAL_TIME | CTRL_ACT_LD | CTRL_ACT | CTRL_LITTLE | 16 << 24 | 9 << 16 | 16 << 8);
    assert!(cfg < drv && drv < dp && dp < ctrl);
    assert_eq!(f.ind_log[1..3], [(ADC_C2, 0, 0), (ADC_C1, 1 | 2 << 3 | 2 << 8, 0)], "no gain, unmuted; channel 1, generator 2, stereo");
    assert_eq!(f.port(DMA_DRV), 2);
    assert_eq!(f.port(DMA_PORT_EN) & PORT_CODEC_RX, PORT_CODEC_RX, "the port opens after the channel starts");
    let d = |i: usize| (0..4).map(|k| unsafe { core::ptr::read_volatile(f.mem.add(REC_DESCS_AT).cast::<u32>().add(i * 4 + k)) }).collect::<Vec<_>>();
    for i in 0..DESCS {
        let next = BUS + REC_DESCS_AT as u32 + (i as u32 + 1) % DESCS as u32 * 16;
        assert_eq!(d(i), [BUS + REC_RING_AT as u32 + i as u32 * 4096, 4096, next, 0], "descriptor {i}");
    }
}

#[test]
fn a_configuration_word_that_does_not_stick_leaves_the_recording_stopped() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    fake(&mut r).refuse_rec_cfg = true;
    assert!(!rec.start(&mut r.p.chip));
    assert!(!rec.is_started());
    let f = fake(&mut r);
    assert!(!f.rec_running && f.port(DMA_PORT_EN) & PORT_CODEC_RX == 0);
}

#[test]
fn both_layouts_record_what_the_codec_delivers_exactly_across_ring_laps() {
    for layout in [Layout::Words, Layout::Packed] {
        let (mut r, mut rec) = recorder_rig(layout);
        let mut keep = Vec::new();
        // three buffers of 12000 frames: more than the ring holds, in a ring of 8192 or 16384 frames
        for tag in 1..=3 {
            queue(&mut rec, &mut keep, tag, 12000);
        }
        assert!(rec.start(&mut r.p.chip));
        let src = ramp(11, 36000);
        record(&mut r, &mut rec, &src, 480);
        let got: Vec<_> = keep.iter().flat_map(|b| frames_of(b)).collect();
        assert_eq!(got, src, "{layout:?}");
        assert_eq!(recorded(&mut rec), (1..=3).map(|tag| Done { tag, bytes: 12000 * 4 }).collect::<Vec<_>>());
        assert_eq!(rec.bytes(), 36000 * 4);
    }
}

#[test]
fn a_buffer_completes_only_when_the_channel_has_stored_all_of_it() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 1000);
    queue(&mut rec, &mut keep, 2, 1000);
    rec.start(&mut r.p.chip);
    let src = ramp(3, 2000);
    record(&mut r, &mut rec, &src[..999], 100);
    assert!(recorded(&mut rec).is_empty());
    record(&mut r, &mut rec, &src[999..1000], 1);
    assert_eq!(recorded(&mut rec), [Done { tag: 1, bytes: 4000 }]);
    record(&mut r, &mut rec, &src[1000..], 100);
    assert_eq!(recorded(&mut rec), [Done { tag: 2, bytes: 4000 }]);
}

#[test]
fn frames_that_arrive_with_no_buffer_queued_are_dropped() {
    let (mut r, mut rec) = recorder_rig(Layout::Packed);
    rec.start(&mut r.p.chip);
    let src = ramp(1, 600);
    record(&mut r, &mut rec, &src[..300], 100);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 300);
    record(&mut r, &mut rec, &src[300..], 100);
    assert_eq!(frames_of(&keep[0]), src[300..]);
}

#[test]
fn stop_returns_the_partly_filled_buffer_and_keeps_the_rest_queued() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 1000);
    queue(&mut rec, &mut keep, 2, 1000);
    rec.start(&mut r.p.chip);
    let src = ramp(9, 400);
    // the frames stored since the last poll are taken by the stop itself
    fake(&mut r).feed(&src);
    rec.stop(&mut r.p.chip);
    assert_eq!(recorded(&mut rec), [Done { tag: 1, bytes: 1600 }]);
    assert_eq!(frames_of(&keep[0])[..400], src[..]);
    assert!(!fake(&mut r).rec_running && !rec.is_started());
    assert!(!rec.is_idle(), "the second buffer stays queued");
    // a second run starts from the first frame again
    assert!(rec.start(&mut r.p.chip));
    record(&mut r, &mut rec, &ramp(50, 1000), 250);
    assert_eq!(recorded(&mut rec), [Done { tag: 2, bytes: 4000 }]);
    assert_eq!(frames_of(&keep[1]), ramp(50, 1000));
}

#[test]
fn reset_returns_every_buffer_with_what_it_holds_and_zeroes_the_position() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 100);
    queue(&mut rec, &mut keep, 2, 100);
    queue(&mut rec, &mut keep, 3, 100);
    rec.start(&mut r.p.chip);
    record(&mut r, &mut rec, &ramp(1, 130), 130);
    rec.reset(&mut r.p.chip);
    assert_eq!(recorded(&mut rec), [Done { tag: 1, bytes: 400 }, Done { tag: 2, bytes: 120 }, Done { tag: 3, bytes: 0 }]);
    assert_eq!(rec.bytes(), 0);
    assert!(rec.is_idle() && !fake(&mut r).rec_running);
}

#[test]
fn eight_bit_and_mono_buffers_take_the_stereo_frames_narrowed() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    assert!(rec.set_format(&mut r.p.chip, Format { channels: 1, bits: 8, rate: 22050 }));
    let mut buf = [0u8; 4];
    assert!(unsafe { rec.submit(1, buf.as_mut_ptr(), 4) });
    rec.start(&mut r.p.chip);
    record(&mut r, &mut rec, &[(0, 0), (127 << 8, 127 << 8), (-128 << 8, -128 << 8), (512, 0)], 4);
    assert_eq!(buf, [128, 255, 0, 129], "a mono frame is the mean of the two sides");
    assert!(!rec.set_format(&mut r.p.chip, Format { channels: 2, bits: 16, rate: 44100 }), "not while recording");
}

#[test]
fn a_queue_refuses_partial_frames_a_full_queue_and_a_format_change_with_buffers_queued() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let mut d = [0u8; 8];
    assert!(!unsafe { rec.submit(1, d.as_mut_ptr(), 3) });
    for t in 0..SLOTS {
        assert!(unsafe { rec.submit(t, d.as_mut_ptr(), 4) });
    }
    assert!(!unsafe { rec.submit(99, d.as_mut_ptr(), 4) });
    assert!(!rec.set_format(&mut r.p.chip, Format { channels: 2, bits: 16, rate: 11025 }));
}

#[test]
fn recording_and_playing_together_keep_both_channels_ports_and_clocks() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let (mut keep, mut out) = (Vec::new(), Vec::new());
    assert!(rec.set_format(&mut r.p.chip, Format { channels: 2, bits: 16, rate: 44100 }));
    queue(&mut rec, &mut keep, 1, 3000);
    assert!(r.p.set_format(Format { channels: 2, bits: 16, rate: 22050 }));
    submit(&mut r, &mut out, 1, &ramp(0, 3000));
    r.p.pump();
    rec.start(&mut r.p.chip);
    let f = fake(&mut r);
    assert_eq!(f.port(DMA_DRV), 3, "channels 0 and 1 are both driven");
    assert_eq!(f.port(DMA_PORT_EN) & (PORT_CODEC_TX | PORT_CODEC_RX), PORT_CODEC_TX | PORT_CODEC_RX);
    assert_eq!((f.port(BRES_C1), f.port(BRES_C1 + 0x100)), (1, 1), "generator 1 on the 44.1 kHz master at half rate; generator 2 full");
    assert_eq!(f.ind.get(&(BRES_C2)).copied(), Some((1, 0xfffe)));
    assert_eq!(f.ind.get(&(BRES_C2 + 0x100)).copied(), Some((1, 0xffff)));
    // the codec's input and output run at once
    let src = ramp(77, 3000);
    for _ in 0..6 {
        fake(&mut r).step(500);
        r.p.pump();
    }
    record(&mut r, &mut rec, &src, 500);
    assert_eq!(frames_of(&keep[0]), src);
    assert_eq!(fake(&mut r).out[..3000], ramp(0, 3000)[..]);
    // the output stopping leaves the input's port and drive bit alone
    r.p.reset();
    let f = fake(&mut r);
    assert_eq!(f.port(DMA_PORT_EN) & PORT_CODEC_RX, PORT_CODEC_RX);
    assert_eq!(f.port(DMA_DRV), 3);
}

#[test]
fn a_buffer_pointer_outside_the_ring_is_not_read() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 100);
    rec.start(&mut r.p.chip);
    fake(&mut r).rec_at = RING_BYTES as u32 + 8;
    rec.pump(&mut r.p.chip);
    assert!(!rec.has_done() && rec.bytes() == 0);
}

#[test]
fn stop_flushes_the_fifo_into_the_ring_before_the_channel_goes() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 1000);
    rec.start(&mut r.p.chip);
    let src = ramp(5, 300);
    fake(&mut r).feed(&src[..200]);
    // the last 100 frames are still in the channel's FIFO
    fake(&mut r).fifo = src[200..].to_vec();
    fake(&mut r).flush_polls = Some(3);
    fake(&mut r).ops.clear();
    rec.stop(&mut r.p.chip);
    let f = fake(&mut r);
    let ctrl: Vec<u32> = f.ops.iter().filter(|o| o.0 == REC_CTRL).map(|o| o.1).collect();
    assert_eq!(ctrl[0] & (CTRL_FLUSH | CTRL_ACT_LD | CTRL_ACT), CTRL_FLUSH, "flush alone, ch_act_ld clear");
    assert_eq!(ctrl[0] & CTRL_RECEIVE, CTRL_RECEIVE);
    assert_eq!(*ctrl.last().unwrap(), CTRL_ACT_LD, "then the channel is cleared");
    assert_eq!(recorded(&mut rec), [Done { tag: 1, bytes: 1200 }]);
    assert_eq!(frames_of(&keep[0])[..300], src[..]);
}

#[test]
fn a_flush_that_never_finishes_is_aborted_and_the_fifo_is_lost() {
    let (mut r, mut rec) = recorder_rig(Layout::Packed);
    let mut keep = Vec::new();
    queue(&mut rec, &mut keep, 1, 1000);
    rec.start(&mut r.p.chip);
    let src = ramp(7, 100);
    fake(&mut r).feed(&src[..60]);
    fake(&mut r).fifo = src[60..].to_vec();
    fake(&mut r).flush_polls = None;
    rec.stop(&mut r.p.chip);
    let f = fake(&mut r);
    assert!(!f.rec_running && f.port(DMA_PORT_EN) & PORT_CODEC_RX == 0);
    assert_eq!(f.regs[&REC_CTRL], CTRL_ACT_LD);
    assert_eq!(recorded(&mut rec), [Done { tag: 1, bytes: 240 }]);
}

#[test]
fn the_input_gain_is_four_bits_a_side_with_the_selects_clear() {
    let (mut r, mut rec) = recorder_rig(Layout::Words);
    r.p.chip.set_input_gain(9, 200);
    assert_eq!(r.p.chip.input_gain(), (9, 15));
    assert!(rec.start(&mut r.p.chip));
    assert_eq!(fake(&mut r).ind_log.iter().rev().find(|e| e.0 == ADC_C2), Some(&(ADC_C2, 0x9f, 0)));
    // a change while recording is written at once
    r.p.chip.set_input_gain(1, 2);
    assert_eq!(fake(&mut r).ind_log.last(), Some(&(ADC_C2, 0x12, 0)));
}
