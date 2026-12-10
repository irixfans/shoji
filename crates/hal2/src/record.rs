//! The buffers a wave-in driver has queued, filled from codec B's record ring as the PBUS channel stores frames into it.
//! The chip raises no interrupt: the driver calls [`Recorder::pump`] from a timer, as [`crate::Player`] is pumped.
use crate::player::{Done, Format};
use crate::{Bus, Hal2, RATE_MAX, SLOTS};

#[derive(Clone, Copy)]
struct Slot {
    tag: usize,
    data: *mut u8,
    len: u32,
    /// Bytes filled.
    pos: u32,
}

/// The queue and the state of the one recording. The chip is the player's: every call that touches it takes it.
pub struct Recorder {
    fmt: Format,
    slots: [Slot; SLOTS],
    head: usize,
    len: usize,
    started: bool,
    /// The ring frame the queue has been filled from, and bytes stored in buffers since the last reset.
    last: u32,
    bytes: u64,
    done: [Done; SLOTS],
    ndone: usize,
}

impl Recorder {
    pub fn new() -> Self {
        let empty = Slot { tag: 0, data: core::ptr::null_mut(), len: 0, pos: 0 };
        Recorder {
            fmt: Format { channels: 2, bits: 16, rate: RATE_MAX },
            slots: [empty; SLOTS],
            head: 0,
            len: 0,
            started: false,
            last: 0,
            bytes: 0,
            done: [Done { tag: 0, bytes: 0 }; SLOTS],
            ndone: 0,
        }
    }

    pub fn format(&self) -> Format {
        self.fmt
    }

    /// Takes a new format; false while buffers are queued or the channel runs, or when generator 2 cannot make the rate.
    pub fn set_format<B: Bus>(&mut self, chip: &mut Hal2<B>, f: Format) -> bool {
        if self.len != 0 || self.started || f.align() == 0 || !chip.set_rate_in(f.rate) {
            return false;
        }
        self.fmt = f;
        true
    }

    /// Queues an empty buffer for whole frames. False when the queue is full or the length is not whole frames.
    ///
    /// # Safety
    /// `data` stays writable for `len` bytes until the buffer is returned by [`Recorder::take_done`].
    pub unsafe fn submit(&mut self, tag: usize, data: *mut u8, len: u32) -> bool {
        if self.len == SLOTS || len == 0 || len % self.fmt.align() != 0 {
            return false;
        }
        let at = (self.head + self.len) % SLOTS;
        self.slots[at] = Slot { tag, data, len, pos: 0 };
        self.len += 1;
        true
    }

    fn finish(&mut self) {
        let s = self.slots[self.head];
        self.done[self.ndone] = Done { tag: s.tag, bytes: s.pos };
        self.ndone += 1;
        self.head = (self.head + 1) % SLOTS;
        self.len -= 1;
    }

    /// Starts the channel if it is stopped; frames stored from here on fill the queue. False when the chip refused.
    pub fn start<B: Bus>(&mut self, chip: &mut Hal2<B>) -> bool {
        if !self.started {
            if !chip.start_in() {
                return false;
            }
            self.started = true;
            self.last = 0;
        }
        true
    }

    /// Takes the frames the channel has stored into the queued buffers (frames that arrive with no buffer queued are dropped)
    /// and completes the buffers they fill. A poll more than a ring late loses the laps it missed: the pointer alone cannot
    /// tell them.
    fn take<B: Bus>(&mut self, chip: &mut Hal2<B>) {
        let Some(at) = chip.rec_point() else { return };
        let n = chip.ring_frames();
        let (align, mut from) = (self.fmt.align(), self.last);
        while from != at {
            let (l, r) = chip.get(from);
            from = (from + 1) % n;
            if self.len == 0 {
                continue;
            }
            let s = &mut self.slots[self.head];
            unsafe { self.fmt.store(s.data.add(s.pos as usize), l, r) };
            s.pos += align;
            self.bytes += align as u64;
            if s.pos == s.len {
                self.finish();
            }
        }
        self.last = at;
    }

    /// Called when a buffer arrives and from the driver's timer.
    pub fn pump<B: Bus>(&mut self, chip: &mut Hal2<B>) {
        if self.started {
            self.take(chip);
        }
    }

    /// Stops the channel and returns the buffer being filled with what it has (`waveInStop`); the others stay queued.
    pub fn stop<B: Bus>(&mut self, chip: &mut Hal2<B>) {
        if self.started {
            chip.stop_in();
            self.take(chip);
            self.started = false;
        }
        if self.len != 0 && self.slots[self.head].pos != 0 {
            self.finish();
        }
    }

    /// Stops and returns every queued buffer with what was stored in it, and zeroes the position.
    pub fn reset<B: Bus>(&mut self, chip: &mut Hal2<B>) {
        if self.started {
            chip.stop_in();
            self.take(chip);
            self.started = false;
        }
        while self.len != 0 {
            self.finish();
        }
        self.bytes = 0;
    }

    /// Bytes stored in buffers since the last reset, for the wave position.
    pub fn bytes(&self) -> u64 {
        self.bytes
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

    pub fn is_started(&self) -> bool {
        self.started
    }

    pub fn is_idle(&self) -> bool {
        self.len == 0 && !self.started
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}
