//! The buffers a wave driver has queued, fed into the looping ring and completed as the channel's read point passes them.
//! The chip raises no interrupt: the driver calls [`Player::pump`] from a timer, as the shipped IRIX driver polls.
use crate::{Bus, Hal2};

/// Buffers queued at once.
pub const SLOTS: usize = 32;
/// Frames the chip keeps reading after the last queued frame before the channel stops: its FIFO drains and a late poll is covered.
const TAIL: u64 = 1024;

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

    /// Writes a frame at `p` in this format: 8-bit samples unsigned, 16-bit signed little-endian, a mono frame the mean of the
    /// two sides.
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
    /// The stream's frame number of this buffer's first frame.
    first: u64,
}

/// A buffer finished: `bytes` of it played (all, unless the stream was reset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub tag: usize,
    pub bytes: u32,
}

pub struct Player<B: Bus> {
    pub chip: Hal2<B>,
    fmt: Format,
    slots: [Slot; SLOTS],
    head: usize,
    len: usize,
    /// Frames of buffers submitted since the stream began, which numbers each buffer's frames.
    submitted: u64,
    /// Buffer frames in the ring or played, as stream frame numbers.
    pushed: u64,
    /// Stream frames played before the channel's current run.
    base: u64,
    /// This run: frames written to the ring, frames the chip has fetched, and the ring frame of the last read point.
    wr: u64,
    rd: u64,
    last: u32,
    started: bool,
    paused: bool,
    done: [Done; SLOTS],
    ndone: usize,
}

impl<B: Bus> Player<B> {
    pub fn new(chip: Hal2<B>) -> Self {
        let empty = Slot { tag: 0, data: core::ptr::null(), len: 0, pos: 0, first: 0 };
        Player {
            chip,
            fmt: Format { channels: 2, bits: 16, rate: crate::RATE_MAX },
            slots: [empty; SLOTS],
            head: 0,
            len: 0,
            submitted: 0,
            pushed: 0,
            base: 0,
            wr: 0,
            rd: 0,
            last: 0,
            started: false,
            paused: false,
            done: [Done { tag: 0, bytes: 0 }; SLOTS],
            ndone: 0,
        }
    }

    pub fn format(&self) -> Format {
        self.fmt
    }

    /// Takes a new format; false when the chip cannot play it or a stream is running.
    pub fn set_format(&mut self, f: Format) -> bool {
        if self.len != 0 || !Hal2::<B>::rate_ok(f.rate) || f.align() == 0 {
            return false;
        }
        if f.rate != self.fmt.rate {
            self.chip.set_rate(f.rate);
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
        self.slots[at] = Slot { tag, data, len, pos: 0, first: self.submitted };
        self.submitted += (len / self.fmt.align()) as u64;
        self.len += 1;
        true
    }

    fn finish(&mut self, bytes: u32) {
        self.done[self.ndone] = Done { tag: self.slots[self.head].tag, bytes };
        self.ndone += 1;
        self.head = (self.head + 1) % SLOTS;
        self.len -= 1;
    }

    /// Stream frames the channel has taken.
    pub fn played(&self) -> u64 {
        if self.started { self.base + self.rd.min(self.wr) } else { self.base }
    }

    /// Takes the chip's read point and silences what it has passed, so a late poll plays zeros and never an earlier lap.
    fn track(&mut self) {
        let Some(at) = self.chip.read_point() else { return };
        let n = self.chip.ring_frames();
        let moved = (at + n - self.last) % n;
        let from = self.last;
        self.chip.zero(from, moved);
        self.rd += moved as u64;
        self.last = at;
    }

    fn stop_run(&mut self) {
        self.chip.stop();
        self.base += self.rd.min(self.wr);
        self.started = false;
        self.wr = 0;
        self.rd = 0;
        self.last = 0;
    }

    /// Puts the buffers' read positions back at the first frame not played, for a run that starts again.
    fn rewind(&mut self) {
        let align = self.fmt.align() as u64;
        for i in 0..self.len {
            let s = &mut self.slots[(self.head + i) % SLOTS];
            let played = self.base.saturating_sub(s.first).min((s.len as u64) / align);
            s.pos = (played * align) as u32;
        }
        self.pushed = self.base;
    }

    /// Returns the buffers the channel has played in full.
    fn finish_played(&mut self) {
        let (played, align) = (self.played(), self.fmt.align());
        while self.len != 0 {
            let s = self.slots[self.head];
            if played < s.first + (s.len / align) as u64 {
                break;
            }
            self.finish(s.len);
        }
    }

    /// Feeds the ring from the queue, completes the buffers that have played and stops an idle channel. Called when a buffer
    /// arrives and from the driver's timer.
    pub fn pump(&mut self) {
        if self.paused {
            return;
        }
        if self.started {
            self.track();
            // everything written has been fetched: the ring is reading silence, so a new run starts cleanly
            if self.rd >= self.wr && self.pushed < self.submitted {
                self.stop_run();
            }
        }
        let align = self.fmt.align();
        if !self.started {
            if self.pushed >= self.submitted {
                return;
            }
            self.chip.zero(0, self.chip.ring_frames());
        }
        let room = (self.chip.capacity() as u64).saturating_sub(self.wr - self.rd.min(self.wr));
        let mut free = room;
        let mut i = 0;
        while free > 0 && i < self.len {
            let idx = (self.head + i) % SLOTS;
            let mut s = self.slots[idx];
            while free > 0 && s.pos < s.len {
                let (l, r) = unsafe { self.fmt.frame(s.data.add(s.pos as usize)) };
                self.chip.put((self.wr % self.chip.ring_frames() as u64) as u32, l, r);
                s.pos += align;
                self.wr += 1;
                self.pushed += 1;
                free -= 1;
            }
            self.slots[idx] = s;
            i += 1;
        }
        if !self.started && self.wr > 0 {
            self.chip.start();
            self.started = true;
            self.last = 0;
        }
        self.finish_played();
        if self.started && self.len == 0 && self.rd >= self.wr + TAIL {
            self.stop_run();
        }
    }

    /// Freezes playback: the channel stops where it is and the unplayed frames stay queued.
    pub fn pause(&mut self) {
        if self.paused {
            return;
        }
        if self.started {
            self.track();
            self.stop_run();
            // pump does nothing while paused, so a buffer already played would wait for the resume
            self.finish_played();
            self.rewind();
        }
        self.paused = true;
    }

    pub fn resume(&mut self) {
        if !self.paused {
            return;
        }
        self.paused = false;
        self.pump();
    }

    /// Stops, returns every queued buffer with the bytes of it that played, and zeroes the position.
    pub fn reset(&mut self) {
        if self.started {
            self.track();
            self.stop_run();
        }
        let played = self.base;
        let align = self.fmt.align() as u64;
        while self.len != 0 {
            let s = self.slots[self.head];
            let n = played.saturating_sub(s.first).min(s.len as u64 / align);
            self.finish((n * align) as u32);
        }
        self.submitted = 0;
        self.pushed = 0;
        self.base = 0;
        self.paused = false;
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

    pub fn is_running(&self) -> bool {
        self.started
    }
}
