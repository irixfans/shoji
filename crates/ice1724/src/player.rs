//! The buffers a wave driver has queued, written into the looping output ring and completed as the engine plays past them. The
//! chip raises no interrupt, so the driver calls [`Player::pump`] from a timer.
use crate::{rate_ok, Chip, Dma, Regs, Variant, PLAY_RING_BYTES, PLAY_RING_FRAMES, START_RATE};

/// Buffers queued at once.
pub const SLOTS: usize = 32;
/// Frames the write point stays behind a full lap, so it never lands on the frame the engine is reading.
const MARGIN: u64 = 32;

/// A PCM format the driver accepts: 8 or 16 bits, mono or stereo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Format {
    pub channels: u16,
    pub bits: u16,
    pub rate: u32,
}

impl Format {
    /// A `PCMWAVEFORMAT` (or the front of a `WAVEFORMATEX`): tag, channels, rate, bytes a second, block align, bits.
    /// `None` unless it is 8 or 16 bit mono or stereo PCM at a rate `variant` plays.
    pub fn from_wire(b: &[u8], variant: Variant) -> Option<Format> {
        if b.len() < 16 {
            return None;
        }
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let f = Format { channels: u16_at(2), bits: u16_at(14), rate: u32::from_le_bytes([b[4], b[5], b[6], b[7]]) };
        let pcm = u16_at(0) == 1 && matches!(f.channels, 1 | 2) && matches!(f.bits, 8 | 16);
        (pcm && u16_at(12) as u32 == f.align() && rate_ok(variant, f.rate)).then_some(f)
    }

    pub fn align(&self) -> u32 {
        (self.channels * self.bits / 8) as u32
    }

    /// The frame at `p`: 8-bit samples are unsigned, 16-bit signed little-endian, mono goes to both sides.
    ///
    /// # Safety
    /// `p` points at `align()` readable bytes.
    unsafe fn frame(&self, p: *const u8) -> (i16, i16) {
        let sample = |i: usize| -> i16 {
            if self.bits == 8 {
                ((*p.add(i) as i16) - 128) << 8
            } else {
                i16::from_le_bytes([*p.add(2 * i), *p.add(2 * i + 1)])
            }
        };
        let l = sample(0);
        (l, if self.channels == 2 { sample(1) } else { l })
    }

    /// Writes the frame (mono takes the mean of the two sides, 8-bit samples are unsigned) at `p`.
    ///
    /// # Safety
    /// `p` points at `align()` writable bytes.
    pub(crate) unsafe fn store(&self, p: *mut u8, l: i16, r: i16) {
        let put = |i: usize, s: i16| {
            if self.bits == 8 {
                *p.add(i) = ((s >> 8) + 128) as u8;
            } else {
                let b = s.to_le_bytes();
                *p.add(2 * i) = b[0];
                *p.add(2 * i + 1) = b[1];
            }
        };
        if self.channels == 2 {
            put(0, l);
            put(1, r);
        } else {
            put(0, ((l as i32 + r as i32) / 2) as i16);
        }
    }
}

#[derive(Clone, Copy)]
struct Slot {
    tag: usize,
    data: *const u8,
    len: u32,
    /// Bytes written into the ring.
    pos: u32,
    /// The stream index after the buffer's last frame, once all of it is in the ring.
    end: u64,
}

/// A buffer finished: `bytes` of it played (all, unless the stream was reset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub tag: usize,
    pub bytes: u32,
}

pub struct Player<R: Regs> {
    pub chip: Chip<R>,
    ring: Dma,
    fmt: Format,
    slots: [Slot; SLOTS],
    head: usize,
    len: usize,
    /// Buffers from `head` that are wholly in the ring.
    filled: usize,
    /// The output is running. The stream index counts frames from its start: the engine's position and the write point.
    started: bool,
    written: u64,
    /// Data frames written since the start, and the stream index after the last of them.
    given: u64,
    data_end: u64,
    /// Bytes of the buffers completed since the stream started, which a reset does not count again.
    completed: u64,
    /// Data frames played by streams that have finished, so the position runs on across them until a reset.
    base: u64,
    paused: bool,
    volume: (u32, u32),
    /// Refills that came after the engine had passed the last frame written, and the frames it played past it.
    overruns: u32,
    lost: u64,
    done: [Done; SLOTS],
    ndone: usize,
}

fn scale(s: i16, v: u32) -> i16 {
    let f = (v >> 16) as i32;
    if f == 0 { 0 } else { ((s as i32 * (f + 1)) >> 16) as i16 }
}

impl<R: Regs> Player<R> {
    /// `ring` is the playback ring: [`PLAY_RING_BYTES`] of uncached memory.
    pub fn new(chip: Chip<R>, ring: Dma) -> Self {
        let empty = Slot { tag: 0, data: core::ptr::null(), len: 0, pos: 0, end: 0 };
        Player {
            chip,
            ring,
            fmt: Format { channels: 2, bits: 16, rate: START_RATE },
            slots: [empty; SLOTS],
            head: 0,
            len: 0,
            filled: 0,
            started: false,
            written: 0,
            given: 0,
            data_end: 0,
            base: 0,
            completed: 0,
            paused: false,
            volume: (u32::MAX, u32::MAX),
            overruns: 0,
            lost: 0,
            done: [Done { tag: 0, bytes: 0 }; SLOTS],
            ndone: 0,
        }
    }

    pub fn format(&self) -> Format {
        self.fmt
    }

    /// Takes a new format; false when the clock generator cannot make the rate or a stream is queued.
    pub fn set_format(&mut self, f: Format) -> bool {
        if self.len != 0 || !rate_ok(self.chip.variant(), f.rate) || f.align() == 0 {
            return false;
        }
        // the recorder shares the clock, so the chip's rate is not necessarily the last format's: always ask
        if self.chip.set_rate(f.rate).is_err() {
            return false;
        }
        self.fmt = f;
        true
    }

    pub fn set_volume(&mut self, left: u32, right: u32) {
        self.volume = (left, right);
    }

    pub fn volume(&self) -> (u32, u32) {
        self.volume
    }

    /// Queues a buffer of whole frames. False when the queue is full or the length is not whole frames.
    ///
    /// # Safety
    /// `data` stays readable for `len` bytes until the buffer is returned by [`Player::take_done`].
    pub unsafe fn submit(&mut self, tag: usize, data: *const u8, len: u32) -> bool {
        if self.len == SLOTS || len == 0 || len % self.fmt.align() != 0 {
            return false;
        }
        let at = (self.head + self.len) % SLOTS;
        self.slots[at] = Slot { tag, data, len, pos: 0, end: 0 };
        self.len += 1;
        true
    }

    fn finish(&mut self, bytes_played: Option<u32>) {
        let s = self.slots[self.head];
        self.done[self.ndone] = Done { tag: s.tag, bytes: bytes_played.unwrap_or(s.len) };
        self.completed += bytes_played.unwrap_or(s.len) as u64;
        self.ndone += 1;
        self.head = (self.head + 1) % SLOTS;
        self.len -= 1;
        self.filled = self.filled.saturating_sub(1);
    }

    fn engine_at(&mut self) -> u64 {
        if self.started { self.chip.frames_played() } else { 0 }
    }

    /// Data frames the running stream has played: those written, less the ones still ahead of the engine.
    fn stream_played(&mut self) -> u64 {
        let hw = self.engine_at();
        self.given - self.data_end.saturating_sub(hw).min(self.given)
    }

    /// Data frames played since the last reset, for the wave position.
    pub fn played(&mut self) -> u64 {
        self.base + self.stream_played()
    }

    /// Writes the ring ahead of the engine from the queue (silence when it is empty or paused), completes the buffers the
    /// engine has played past and stops the output once everything queued has played. Called when a buffer arrives and from
    /// the timer.
    pub fn pump(&mut self) {
        if !self.started {
            if self.len == 0 || self.paused {
                return;
            }
            // a recording that ran at another rate since the format was set has left the clock there; a running one refuses
            let _ = self.chip.set_rate(self.fmt.rate);
            if self.chip.arm_play(self.ring, PLAY_RING_BYTES, 2).is_err() {
                // a ring the engine cannot take is a driver fault: return the buffers rather than leave them pending
                while self.len != 0 {
                    self.finish(Some(0));
                }
                return;
            }
            self.started = true;
            self.written = 0;
            self.given = 0;
            self.data_end = 0;
            // the ring is written before the engine starts, so the first frame it plays is the first of the data
            self.fill(0);
            self.chip.start_play();
        }
        let hw = self.chip.frames_played();
        while self.len != 0 && self.filled != 0 && hw >= self.slots[self.head].end {
            self.finish(None);
        }
        if self.len == 0 && hw >= self.data_end && !self.paused {
            self.chip.end_play();
            self.started = false;
            self.base += self.given;
            self.given = 0;
            self.data_end = 0;
            self.completed = 0;
            return;
        }
        self.fill(hw);
    }

    /// Writes frames up to a lap, less the margin, past the engine's position `hw`.
    fn fill(&mut self, hw: u64) {
        if self.written < hw {
            // the engine played the previous lap from `written` on, which cannot be undone: count it, then silence what it may
            // have fetched already and go on with the data from where it stopped
            self.overruns += 1;
            self.lost += hw - self.written;
            self.written = hw;
            for _ in 0..MARGIN {
                self.chip.put_frame(self.written, &[0, 0]);
                self.written += 1;
            }
        }
        let align = self.fmt.align();
        let limit = hw + PLAY_RING_FRAMES as u64 - MARGIN;
        while self.written < limit {
            let mut frame = None;
            if !self.paused && self.filled < self.len {
                let idx = (self.head + self.filled) % SLOTS;
                let s = &mut self.slots[idx];
                frame = Some(unsafe { self.fmt.frame(s.data.add(s.pos as usize)) });
                s.pos += align;
                self.given += 1;
                if s.pos == s.len {
                    s.end = self.written + 1;
                    self.filled += 1;
                }
                self.data_end = self.written + 1;
            }
            let (l, r) = frame.unwrap_or((0, 0));
            self.chip.put_frame(self.written, &[scale(l, self.volume.0), scale(r, self.volume.1)]);
            self.written += 1;
        }
    }

    /// Stops writing buffer data: what is in the ring (up to 170 ms) plays out and silence follows. The queue keeps its buffers.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        if self.paused {
            self.paused = false;
            self.pump();
        }
    }

    /// Stops, returns every queued buffer with the bytes of it that played, and zeroes the position.
    pub fn reset(&mut self) {
        let mut played = (self.stream_played() * self.fmt.align() as u64).saturating_sub(self.completed);
        while self.len != 0 {
            let s = self.slots[self.head];
            let n = (played.min(s.len as u64)) as u32;
            played -= n as u64;
            self.finish(Some(n));
        }
        if self.started {
            self.chip.end_play();
            self.started = false;
        }
        self.paused = false;
        self.filled = 0;
        self.given = 0;
        self.data_end = 0;
        self.completed = 0;
        self.base = 0;
    }

    pub fn take_done(&mut self) -> Option<Done> {
        if self.ndone == 0 {
            return None;
        }
        self.ndone -= 1;
        let d = self.done[0];
        self.done.copy_within(1..self.ndone + 1, 0);
        Some(d)
    }

    pub fn has_done(&self) -> bool {
        self.ndone != 0
    }

    pub fn overruns(&self) -> u32 {
        self.overruns
    }

    pub fn lost_frames(&self) -> u64 {
        self.lost
    }

    pub fn is_idle(&self) -> bool {
        self.len == 0
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }
}

