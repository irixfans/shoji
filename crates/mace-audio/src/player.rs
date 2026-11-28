//! The buffers a wave driver has queued, fed into the playback ring and completed as they finish playing.
use crate::{Audio, Bus, Level, BLOCKS, FRAMES_PER_BLOCK};

/// Buffers queued at once.
pub const SLOTS: usize = 32;

/// A PCM format the driver accepts: 8 or 16 bits, mono or stereo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Format {
    pub channels: u16,
    pub bits: u16,
    pub rate: u32,
}

impl Format {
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
    /// Bytes given to the ring.
    pos: u32,
    /// Frames pushed in all when the last frame of this buffer was; set once the buffer is in the ring.
    end_frame: u64,
}

/// A buffer finished: `bytes` of it played (all, unless the stream was reset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub tag: usize,
    pub bytes: u32,
}

pub struct Player<B: Bus> {
    pub audio: Audio<B>,
    fmt: Format,
    slots: [Slot; SLOTS],
    head: usize,
    len: usize,
    /// Buffers from `head` that are fully in the ring.
    filled: usize,
    /// Frames of buffer data pushed since the stream began (padding excluded).
    pushed: u64,
    /// Silent frames added to finish a block.
    padded: u64,
    started: bool,
    paused: bool,
    done: [Done; SLOTS],
    ndone: usize,
}

impl<B: Bus> Player<B> {
    pub fn new(audio: Audio<B>) -> Self {
        let empty = Slot { tag: 0, data: core::ptr::null(), len: 0, pos: 0, end_frame: 0 };
        Player {
            audio,
            fmt: Format { channels: 2, bits: 16, rate: crate::RATE_MAX },
            slots: [empty; SLOTS],
            head: 0,
            len: 0,
            filled: 0,
            pushed: 0,
            padded: 0,
            started: false,
            paused: false,
            done: [Done { tag: 0, bytes: 0 }; SLOTS],
            ndone: 0,
        }
    }

    pub fn format(&self) -> Format {
        self.fmt
    }

    /// Takes a new format; false when the codec cannot play it or a stream is running.
    pub fn set_format(&mut self, f: Format) -> bool {
        if self.len != 0 || !Audio::<B>::rate_ok(f.rate) || f.align() == 0 {
            return false;
        }
        if f.rate != self.fmt.rate {
            self.audio.set_rate(f.rate);
        }
        self.fmt = f;
        true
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
        self.slots[at] = Slot { tag, data, len, pos: 0, end_frame: 0 };
        self.len += 1;
        true
    }

    fn finish(&mut self, bytes_played: Option<u32>) {
        let s = self.slots[self.head];
        self.done[self.ndone] = Done { tag: s.tag, bytes: bytes_played.unwrap_or(s.len) };
        self.ndone += 1;
        self.head = (self.head + 1) % SLOTS;
        self.len -= 1;
        self.filled = self.filled.saturating_sub(1);
    }

    /// Frames of queued data the engine has taken, for the position.
    pub fn played(&mut self) -> u64 {
        if !self.started {
            return self.pushed;
        }
        self.data_played().min(self.pushed)
    }

    fn data_played(&mut self) -> u64 {
        self.audio.played_frames().saturating_sub(self.padded)
    }

    /// Feeds the ring from the queue, completes the buffers that have played and sets the interrupt for what is
    /// left. Called when a buffer arrives and from the interrupt's deferred routine.
    pub fn pump(&mut self) {
        if !self.started {
            if self.len == 0 {
                return;
            }
            self.audio.play_start();
            self.started = true;
        }
        if self.paused {
            return;
        }
        let align = self.fmt.align();
        let mut free = self.audio.free_frames();
        while free > 0 && self.filled < self.len {
            let idx = (self.head + self.filled) % SLOTS;
            let mut s = self.slots[idx];
            while free > 0 && s.pos < s.len {
                let (l, r) = unsafe { self.fmt.frame(s.data.add(s.pos as usize)) };
                self.audio.push(l, r);
                s.pos += align;
                self.pushed += 1;
                free -= 1;
            }
            if s.pos == s.len {
                s.end_frame = self.pushed;
                self.filled += 1;
            }
            self.slots[idx] = s;
        }
        self.audio.commit();
        if self.filled == self.len && self.audio.staged() != 0 && self.audio.ring_frames() == 0 {
            // the stream's last frames do not fill a block: play them with silence behind
            self.padded += self.audio.pad() as u64;
            self.audio.commit();
        }
        let played = self.data_played();
        while self.len != 0 && self.filled != 0 && played >= self.slots[self.head].end_frame {
            self.finish(None);
        }
        let ring = self.audio.ring_frames();
        if self.len == 0 && ring == 0 && self.audio.staged() == 0 {
            self.audio.disarm();
            self.started = false;
        } else if self.filled < self.len || ring > BLOCKS / 2 * FRAMES_PER_BLOCK {
            self.audio.arm(Level::Half);
        } else {
            self.audio.arm(Level::Empty);
        }
    }

    /// Freezes playback; queued buffers stay.
    pub fn pause(&mut self) {
        self.paused = true;
        if self.started {
            self.audio.disarm();
            self.audio.play_hold(true);
        }
    }

    pub fn resume(&mut self) {
        if !self.paused {
            return;
        }
        self.paused = false;
        if self.started {
            self.audio.play_hold(false);
        }
        self.pump();
    }

    /// Stops, returns every queued buffer with the bytes of it that played, and zeroes the position.
    pub fn reset(&mut self) {
        let mut played = self.played() * self.fmt.align() as u64;
        while self.len != 0 {
            let s = self.slots[self.head];
            let n = (played.min(s.len as u64)) as u32;
            played -= n as u64;
            self.finish(Some(n));
        }
        if self.started {
            self.audio.play_stop();
            self.started = false;
        }
        self.pushed = 0;
        self.padded = 0;
        self.paused = false;
        self.filled = 0;
        self.audio.reset_count();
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

    pub fn is_idle(&self) -> bool {
        self.len == 0
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }
}
