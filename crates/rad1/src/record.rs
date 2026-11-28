//! The buffers a wave-in driver has queued, filled from the analog input ring as the engine stores frames into it.
use crate::player::{Done, Format};
use crate::{Bus, Chip, IN_RING_FRAMES, SLOTS};

/// Frames the read point stays behind a full lap before it counts an overrun and skips ahead.
const MARGIN: u64 = 32;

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
    /// Frames taken from the ring since the engine started, and bytes stored in buffers since the last reset.
    consumed: u64,
    bytes: u64,
    overruns: u32,
    done: [Done; SLOTS],
    ndone: usize,
}

impl Recorder {
    pub fn new(fmt: Format) -> Self {
        let empty = Slot { tag: 0, data: core::ptr::null_mut(), len: 0, pos: 0 };
        Recorder {
            fmt,
            slots: [empty; SLOTS],
            head: 0,
            len: 0,
            started: false,
            consumed: 0,
            bytes: 0,
            overruns: 0,
            done: [Done { tag: 0, bytes: 0 }; SLOTS],
            ndone: 0,
        }
    }

    pub fn format(&self) -> Format {
        self.fmt
    }

    /// Takes a new format; false while buffers are queued or the engine runs, or when the clock generator cannot make the rate.
    pub fn set_format<B: Bus>(&mut self, chip: &mut Chip<B>, f: Format) -> bool {
        if self.len != 0 || self.started || crate::rate_words(f.rate, 1).is_none() || f.align() == 0 {
            return false;
        }
        if !chip.set_rate(f.rate) {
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

    /// Starts the engine if it is stopped; frames stored from here on fill the queue.
    pub fn start<B: Bus>(&mut self, chip: &mut Chip<B>) {
        if !self.started {
            chip.begin_in();
            self.started = true;
            self.consumed = 0;
        }
    }

    /// Takes the frames the engine has stored into the queued buffers (frames that arrive with no buffer queued are dropped) and
    /// completes the buffers they fill. Called from the timer and when a buffer arrives.
    pub fn pump<B: Bus>(&mut self, chip: &mut Chip<B>) {
        if !self.started {
            return;
        }
        let hw = chip.frames_recorded();
        let keep = IN_RING_FRAMES as u64 - MARGIN;
        if hw - self.consumed > keep {
            // the engine lapped the read point: what it overwrote is gone
            self.overruns += 1;
            self.consumed = hw - keep;
        }
        let align = self.fmt.align();
        while self.consumed < hw {
            let (l, r) = chip.get_frame(self.consumed);
            self.consumed += 1;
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
    }

    /// Stops the engine and returns the buffer being filled with what it has (`waveInStop`); the others stay queued.
    pub fn stop<B: Bus>(&mut self, chip: &mut Chip<B>) {
        self.pump(chip);
        if self.started {
            chip.end_in();
            self.started = false;
        }
        if self.len != 0 && self.slots[self.head].pos != 0 {
            self.finish();
        }
    }

    /// Stops and returns every queued buffer with what was stored in it, and zeroes the position.
    pub fn reset<B: Bus>(&mut self, chip: &mut Chip<B>) {
        self.pump(chip);
        if self.started {
            chip.end_in();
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

    pub fn overruns(&self) -> u32 {
        self.overruns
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
