extern crate std;
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

use super::*;

const BUS: u32 = 0x0010_0000;

/// A software MACE audio block and AD1843 that follow the specification's audio chapter and the data sheet, so
/// these tests show the driver keeps to that protocol, not that the chip does. The playback engine takes frames
/// only when the test says (`take`).
struct Fake {
    regs: BTreeMap<u64, u64>,
    codec: [u16; 32],
    mem: Vec<u8>,
    rp: u32,
    wp: u32,
    out: Vec<(i16, i16)>,
    writes: Vec<(u64, u64)>,
    reset_polls: u32,
    present: bool,
    stuck_init: bool,
}

impl Fake {
    fn new() -> Self {
        let mut codec = [0u16; 32];
        codec[0] = 0xc001;
        codec[9] = 0x8888;
        codec[8] = 0x8868;
        codec[27] = 0x00c0;
        codec[28] = 0xc400;
        Fake {
            regs: BTreeMap::new(),
            codec,
            mem: vec![0; SHARED_BYTES],
            rp: 0,
            wp: 0,
            out: Vec::new(),
            writes: Vec::new(),
            reset_polls: 0,
            present: true,
            stuck_init: false,
        }
    }

    fn depth(&self) -> u32 {
        (self.wp + BLOCKS - self.rp) % BLOCKS
    }

    /// The engine plays `n` frames (whole blocks only), reading the ring as the specification lays it out.
    fn take(&mut self, n: u32) {
        for _ in 0..n / FRAMES_PER_BLOCK {
            if self.depth() == 0 {
                break;
            }
            let at = PLAY_RING_AT + self.rp as usize * BLOCK;
            for i in 0..4 {
                let w = u64::from_be_bytes(self.mem[at + i * 8..at + i * 8 + 8].try_into().unwrap());
                let (l, r) = ((w >> 40) as u16 as i16, (w >> 8) as u16 as i16);
                assert_eq!(w >> 56, if l < 0 { 0xff } else { 0 }, "left sign extension");
                assert_eq!((w >> 24) & 0xff, if r < 0 { 0xff } else { 0 }, "right sign extension");
                self.out.push((l, r));
            }
            self.rp = (self.rp + 1) % BLOCKS;
        }
    }

    fn reg(&self, r: u64) -> u64 {
        self.regs.get(&r).copied().unwrap_or(0)
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 8, "the audio registers are doublewords");
        let r = pa - BASE;
        let v = match r {
            CONTROL => self.reg(r) & !CTL_CODEC_PRESENT | if self.present { CTL_CODEC_PRESENT } else { 0 },
            CODEC_STATUS => {
                let cc = self.reg(CODEC_CONTROL);
                self.codec[(cc >> 17) as usize & 31] as u64
            }
            CH_DEPTH => ((self.depth() << 5) as u64) & 0xfe0,
            _ => self.reg(r),
        };
        rule::wire64(v)
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 8);
        let (r, v) = (pa - BASE, rule::wire64(v));
        self.writes.push((r, v));
        match r {
            CONTROL => {
                if v & CTL_RESET != 0 {
                    // INIT stays set until the codec's reset has been released and settled
                    self.codec[0] |= 0x8000;
                } else if self.reg(CONTROL) & CTL_RESET != 0 && !self.stuck_init {
                    self.codec[0] &= !0x8000;
                }
                self.regs.insert(r, v);
            }
            CODEC_CONTROL => {
                self.regs.insert(r, v);
                let (a, w) = ((v >> 17) as usize & 31, v as u16);
                if v & CODEC_READ == 0 {
                    // registers 1 to 15, 25 and 27 hold their reset values while PDNO is set
                    let locked = self.codec[0] & 0x4000 != 0 && ((1..=15).contains(&a) || a == 25 || a == 27);
                    if !locked && a != 0 {
                        self.codec[a] = w;
                        if a == 28 && w & 0x8000 == 0 {
                            self.reset_polls = 3;
                        }
                    }
                }
            }
            CH_CONTROL => {
                if v & CH_RESET != 0 {
                    self.rp = 0;
                    self.wp = 0;
                }
                self.regs.insert(r, v);
            }
            CH_WRITE => {
                self.wp = (v >> 5) as u32 & 0x7f;
                self.regs.insert(r, v);
            }
            _ => {
                self.regs.insert(r, v);
            }
        }
        // PDNO clears a few status reads after PDNI does
        if self.codec[28] & 0x8000 == 0 && self.codec[0] & 0x4000 != 0 {
            if self.reset_polls == 0 {
                self.codec[0] &= !0x4000;
            } else if r == CODEC_CONTROL {
                self.reset_polls -= 1;
            }
        }
    }

    fn sync(&mut self) {}
}

impl Bus for Fake {
    fn stall_us(&mut self, _us: u32) {}
}

fn rig() -> (Player<Fake>, *mut u8) {
    let mut va = vec![0u8; SHARED_BYTES].into_boxed_slice();
    let p = va.as_mut_ptr();
    std::mem::forget(va);
    let fake = Fake::new();
    let audio = Audio::new(fake, BASE, Block { va: p, bus: BUS });
    (Player::new(audio), p)
}

/// The fake's own copy of the ring is the host memory the player wrote; mirror it before the engine reads.
fn sync_mem(pl: &mut Player<Fake>, p: *mut u8) {
    let src = unsafe { core::slice::from_raw_parts(p, SHARED_BYTES) };
    pl.audio.bus().mem.copy_from_slice(src);
}

fn tone(n: usize) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..n {
        let l = (i as i16).wrapping_mul(37).wrapping_sub(1000);
        let r = -(i as i16) - 5;
        v.extend_from_slice(&l.to_le_bytes());
        v.extend_from_slice(&r.to_le_bytes());
    }
    v
}

#[test]
fn init_follows_the_data_sheet_and_leaves_dac1_unmuted() {
    let (mut pl, _) = rig();
    assert_eq!(pl.audio.init(), Ok(0xc001u16 as u8 & 0xf));
    let f = pl.audio.bus();
    assert_eq!(f.codec[28] & 0x8000, 0, "PDNI cleared");
    assert_eq!(f.codec[28] & 0x1800, 0x1800, "clock generators 1 and 2 on");
    assert_eq!(f.codec[9], 0x0808, "DAC1 at code 8, 0 dB, unmuted");
    assert_eq!(f.codec[8] & 0x60, 0, "headphone and mono outputs unmuted");
    assert_eq!(f.codec[27] & 0x0193, 0x0193, "DAC1, analog, mixer and both ADCs enabled");
    assert_eq!(f.codec[26] >> 8 & 3, 1, "signed 16-bit");
    assert_eq!(f.codec[15] >> 8 & 3, 2, "DAC1 on generator 2");
    assert_eq!(f.codec[20], 48000);
    assert_eq!(f.reg(RING_BASE) & !0x7fff, BUS as u64, "ring base");
}

#[test]
fn init_gives_up_without_a_codec_or_when_it_stays_busy() {
    let (mut pl, _) = rig();
    pl.audio.bus().present = false;
    assert_eq!(pl.audio.init(), Err(InitError::NoCodec));
    let (mut pl, _) = rig();
    pl.audio.bus().stuck_init = true;
    assert_eq!(pl.audio.init(), Err(InitError::NotReady));
}

#[test]
fn volume_runs_from_0_db_at_code_8_down_to_code_63_with_the_mute_bits_clear() {
    let (mut pl, _) = rig();
    pl.audio.init().unwrap();
    pl.audio.set_volume(0x8000_0000, 0);
    assert_eq!(pl.audio.bus().codec[9], (8 + 27) << 8 | 63);
    assert_eq!(pl.audio.volume(), (0x8000_0000, 0));
}

#[test]
fn rates_outside_the_generator_range_are_refused() {
    let (mut pl, _) = rig();
    pl.audio.init().unwrap();
    let f = Format { channels: 2, bits: 16, rate: 44100 };
    assert!(pl.set_format(f));
    assert_eq!(pl.audio.bus().codec[20], 44100);
    assert!(!pl.set_format(Format { rate: 3999, ..f }));
    assert!(!pl.set_format(Format { rate: 54000, ..f }));
}

#[test]
fn a_buffer_plays_in_order_and_completes_when_the_ring_has_drained_past_it() {
    let (mut pl, mem) = rig();
    pl.audio.init().unwrap();
    let data = tone(1000);
    assert!(unsafe { pl.submit(7, data.as_ptr(), data.len() as u32) });
    pl.pump();
    assert_eq!(pl.take_done(), None, "nothing has played");
    assert_eq!(pl.audio.bus().reg(CH_CONTROL), CH_DMA as u64 | 2 << 5, "interrupt at half full while data waits");
    let mut rounds = 0;
    while pl.take_done().is_none() && rounds < 20 {
        sync_mem(&mut pl, mem);
        pl.audio.bus().take(4 * 40);
        pl.pump();
        rounds += 1;
        if let Some(d) = pl.take_done() {
            assert_eq!(d, Done { tag: 7, bytes: 4000 });
            break;
        }
    }
    sync_mem(&mut pl, mem);
    pl.audio.bus().take(4 * 200);
    let out = pl.audio.bus().out.clone();
    assert_eq!(out.len(), 1000);
    for (i, f) in out.iter().enumerate() {
        assert_eq!(f.0, (i as i16).wrapping_mul(37).wrapping_sub(1000), "left {i}");
        assert_eq!(f.1, -(i as i16) - 5, "right {i}");
    }
}

#[test]
fn eight_bit_mono_widens_to_both_sides() {
    let (mut pl, mem) = rig();
    pl.audio.init().unwrap();
    assert!(pl.set_format(Format { channels: 1, bits: 8, rate: 8000 }));
    let data = [128u8, 255, 0, 129, 127, 128, 128, 128];
    assert!(unsafe { pl.submit(1, data.as_ptr(), 8) });
    pl.pump();
    sync_mem(&mut pl, mem);
    pl.audio.bus().take(8);
    assert_eq!(pl.audio.bus().out, [(0, 0), (127 << 8, 127 << 8), (-128 << 8, -128 << 8), (256, 256), (-256, -256), (0, 0), (0, 0), (0, 0)]);
}

#[test]
fn a_short_tail_is_padded_with_silence_only_once_the_ring_has_drained() {
    let (mut pl, mem) = rig();
    pl.audio.init().unwrap();
    let data = tone(6);
    assert!(unsafe { pl.submit(1, data.as_ptr(), 24) });
    pl.pump();
    assert_eq!(pl.audio.staged(), 2, "a block's worth is held back so the next buffer can follow it");
    sync_mem(&mut pl, mem);
    pl.audio.bus().take(4);
    pl.pump();
    assert_eq!(pl.audio.staged(), 0, "padded when the ring ran dry");
    sync_mem(&mut pl, mem);
    pl.audio.bus().take(4);
    pl.pump();
    assert_eq!(pl.take_done(), Some(Done { tag: 1, bytes: 24 }));
    let out = pl.audio.bus().out.clone();
    assert_eq!(out.len(), 8);
    assert_eq!(out[6], (0, 0));
    assert_eq!(pl.audio.bus().reg(CH_CONTROL) & 0xe0, 0, "interrupt off once nothing is left");
}

#[test]
fn consecutive_buffers_join_without_a_gap() {
    let (mut pl, mem) = rig();
    pl.audio.init().unwrap();
    let a = tone(10);
    let b = tone(10);
    assert!(unsafe { pl.submit(1, a.as_ptr(), 40) });
    assert!(unsafe { pl.submit(2, b.as_ptr(), 40) });
    pl.pump();
    sync_mem(&mut pl, mem);
    pl.audio.bus().take(20);
    let out = pl.audio.bus().out.clone();
    assert_eq!(out.len(), 20);
    assert_eq!(out[10], out[0]);
    assert_eq!(out[9].1, -14);
}

#[test]
fn reset_returns_every_buffer_with_what_played() {
    let (mut pl, mem) = rig();
    pl.audio.init().unwrap();
    let a = tone(100);
    let b = tone(100);
    assert!(unsafe { pl.submit(1, a.as_ptr(), 400) });
    assert!(unsafe { pl.submit(2, b.as_ptr(), 400) });
    pl.pump();
    sync_mem(&mut pl, mem);
    pl.audio.bus().take(40);
    pl.reset();
    assert_eq!(pl.take_done(), Some(Done { tag: 1, bytes: 160 }));
    assert_eq!(pl.take_done(), Some(Done { tag: 2, bytes: 0 }));
    assert!(pl.is_idle());
    assert_eq!(pl.audio.bus().reg(CH_CONTROL), CH_RESET as u64);
}

#[test]
fn pause_freezes_the_channel_and_resume_continues_it() {
    let (mut pl, _) = rig();
    pl.audio.init().unwrap();
    let a = tone(100);
    assert!(unsafe { pl.submit(1, a.as_ptr(), 400) });
    pl.pump();
    pl.pause();
    assert_eq!(pl.audio.bus().reg(CH_CONTROL), 0, "DMA off, interrupt off");
    pl.resume();
    assert_eq!(pl.audio.bus().reg(CH_CONTROL) & CH_DMA as u64, CH_DMA as u64);
}

#[test]
fn a_partial_frame_or_a_full_queue_is_refused() {
    let (mut pl, _) = rig();
    let a = [0u8; 8];
    assert!(!unsafe { pl.submit(1, a.as_ptr(), 6) });
    for i in 0..SLOTS {
        assert!(unsafe { pl.submit(i, a.as_ptr(), 8) });
    }
    assert!(!unsafe { pl.submit(99, a.as_ptr(), 8) });
}

#[test]
fn ring_words_put_each_sample_at_bits_23_to_8_with_the_sign_extended() {
    assert_eq!(ring_word(1, -1), 0x0000_0100_ffff_ff00);
    assert_eq!(ring_word(-32768, 32767), 0xff80_0000_007f_ff00);
}
