//! The buffers a wave-in driver has queued, filled from the capture ring as the chip writes blocks into it.
use crate::player::{Done, Format};
use crate::{Audio, Bus, SLOTS};

#[derive(Clone, Copy)]
struct Slot {
    tag: usize,
    data: *mut u8,
    len: u32,
    /// Bytes filled.
    pos: u32,
}

/// The queue and the state of the one recording. The codec and the chip are the player's: every call that touches them takes the `Audio`.
pub struct Recorder {
    fmt: Format,
    slots: [Slot; SLOTS],
    head: usize,
    len: usize,
    started: bool,
    /// Bytes stored in buffers since the last reset.
    bytes: u64,
    overruns: u32,
    done: [Done; SLOTS],
    ndone: usize,
}

impl Recorder {
    pub fn new(fmt: Format) -> Self {
        let empty = Slot { tag: 0, data: core::ptr::null_mut(), len: 0, pos: 0 };
        Recorder { fmt, slots: [empty; SLOTS], head: 0, len: 0, started: false, bytes: 0, overruns: 0, done: [Done { tag: 0, bytes: 0 }; SLOTS], ndone: 0 }
    }

    pub fn format(&self) -> Format {
        self.fmt
    }

    /// Takes a new format; false while buffers are queued or the capture runs, or when the codec cannot make the rate.
    pub fn set_format<B: Bus>(&mut self, audio: &mut Audio<B>, f: Format) -> bool {
        if self.len != 0 || self.started || f.align() == 0 || !audio.rec_set_rate(f.rate) {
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

    /// Starts the capture channel if it is stopped, with its interrupt armed.
    pub fn start<B: Bus>(&mut self, audio: &mut Audio<B>) {
        if !self.started {
            audio.rec_start();
            audio.rec_arm();
            self.started = true;
        }
    }

    /// Takes the blocks the chip has written into the queued buffers (frames that arrive with no buffer queued are dropped), completes the
    /// buffers they fill and arms the interrupt again, which the interrupt routine turned off.
    pub fn pump<B: Bus>(&mut self, audio: &mut Audio<B>) {
        if !self.started {
            return;
        }
        let align = self.fmt.align();
        while audio.rec_blocks() != 0 {
            for (l, r) in audio.rec_take() {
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
            audio.rec_commit();
        }
        audio.rec_arm();
    }

    /// The deferred work of the capture interrupt. After a FIFO overflow the chip has stopped and only a channel reset clears it, so this takes
    /// what the chip stored, resets and restarts the channel and keeps the queue; the frames lost in between are a gap in the recording.
    pub fn service<B: Bus>(&mut self, audio: &mut Audio<B>) {
        if self.started && audio.rec_faulted() {
            self.pump(audio);
            audio.rec_restart();
            audio.rec_arm();
            self.overruns += 1;
        } else {
            self.pump(audio);
        }
    }

    /// Overflows recovered since the driver started.
    pub fn overruns(&self) -> u32 {
        self.overruns
    }

    /// Stops the capture and returns the buffer being filled with what it has (`waveInStop`); the others stay queued.
    pub fn stop<B: Bus>(&mut self, audio: &mut Audio<B>) {
        self.pump(audio);
        if self.started {
            audio.rec_stop();
            self.started = false;
        }
        if self.len != 0 && self.slots[self.head].pos != 0 {
            self.finish();
        }
    }

    /// Stops and returns every queued buffer with what was stored in it, and zeroes the position.
    pub fn reset<B: Bus>(&mut self, audio: &mut Audio<B>) {
        self.pump(audio);
        if self.started {
            audio.rec_stop();
            self.started = false;
        }
        while self.len != 0 {
            self.finish();
        }
        self.bytes = 0;
    }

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
