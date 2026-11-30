//! The pipe as a display driver DLL's head: an image-write push and solid fills over the command FIFO. Copies, text,
//! patterns, the pointer and the 8-bit palette are declined (K9, K10); the platform pushes those from the mirror.
use crate::attach::Pipe;
use crate::lanes::Rule;
use crate::tokens::{self as tk, Mode};
use crate::wire::{Level, XFramer};
use cmd_core::{Accounting, Flow, LaneRule, Stall, SyncPolicy, Writer};
use gdi_core::{Mirror, Rect};
use mmio::Io;

/// Why the last drawing call stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Bus(cmd_core::Error),
    /// The mirror's pixel size is not the pixel mode's.
    Format,
}

pub struct Chip<B: Io + Stall> {
    pub io: B,
    /// The open command, for the STOP block to embed.
    pub acct: Accounting,
    pub fault: Option<Fault>,
    writer: Writer<Level, XFramer, Rule>,
    mode: Mode,
    width: i32,
    height: i32,
    /// `X_LOADPOS` is sent with the first push, or the first fill.
    pos_loaded: bool,
    sent_at_reset: u64,
}

impl<B: Io + Stall> Chip<B> {
    pub fn new(io: B, pipe: &Pipe, mode: Mode, width: i32, height: i32) -> Self {
        Chip { io, acct: Accounting::new(), fault: None, writer: pipe.writer(), mode, width, height, pos_loaded: false, sent_at_reset: 0 }
    }

    /// Finishes a command a bug check cut off, with the zero words it owes (the STOP path).
    pub fn pad(&mut self) -> Result<(), cmd_core::Error> {
        self.writer.pad(&mut self.io, &mut self.acct)
    }

    fn send(&mut self, words: &[u32]) -> bool {
        let r = self.writer.send(&mut self.io, &mut self.acct, words);
        self.ok(r)
    }

    fn ok(&mut self, r: Result<(), cmd_core::Error>) -> bool {
        if let Err(e) = r {
            self.fault = Some(Fault::Bus(e));
        }
        r.is_ok()
    }

    /// One pixel-write command, its words polled and stored in bursts of at most the FIFO's size. `Writer::send`
    /// refuses a command longer than that, which an image write usually is; the accounting stays exact per word.
    fn stream(&mut self, head: [u32; 3], pixels: impl Iterator<Item = u32>, count: u32) -> Result<(), cmd_core::Error> {
        use cmd_core::Error;
        if self.acct.is_dead() {
            return Err(Error::Dead);
        }
        if self.acct.is_open() {
            return Err(Error::Open);
        }
        let mut words = head.into_iter().chain(pixels);
        let mut left = head.len() as u32 + count;
        let (w, b, acct) = (&mut self.writer, &mut self.io, &mut self.acct);
        let mut first = true;
        while left != 0 {
            let flow = &mut w.flow;
            let room = match w.wait.run(b, |b| Some(flow.free(b)).filter(|&f| f != 0)) {
                Ok(f) => f.min(w.burst_limit).min(left),
                Err(_) => {
                    acct.dead = 1;
                    return Err(Error::Timeout);
                }
            };
            for _ in 0..room {
                let v = words.next().unwrap_or(0);
                w.lane.store32(b, w.port, v);
                left -= 1;
                acct.sent += 1;
                if first {
                    acct.first = v;
                    first = false;
                }
                acct.owed = left;
                acct.burst_open = 1;
                if w.sync == SyncPolicy::PerWord {
                    b.sync();
                }
            }
            if w.sync == SyncPolicy::PerBurst {
                b.sync();
            }
            acct.burst_open = 0;
        }
        Ok(())
    }

    fn load_pos(&mut self) -> bool {
        self.pos_loaded = true;
        self.send(&tk::loadpos(self.width as u32, self.height as u32))
    }
}

/// The mirror's pixel words of a rectangle in wire order: rows padded to whole words with zeros, first pixel in the high
/// byte (a big-endian server's order, inferred; K3 for a little-endian host).
struct Pixels<'a> {
    m: &'a Mirror,
    r: Rect,
    y: i32,
    row: &'a [u8],
    at: usize,
    left: u32,
}

impl<'a> Pixels<'a> {
    fn new(m: &'a Mirror, r: Rect, left: u32) -> Self {
        Pixels { m, r, y: r.top, row: m.row(r.top, r.left, r.right), at: 0, left }
    }
}

impl Iterator for Pixels<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        if self.at >= self.row.len() {
            self.y += 1;
            self.row = self.m.row(self.y, self.r.left, self.r.right);
            self.at = 0;
        }
        let end = (self.at + 4).min(self.row.len());
        let mut w = [0u8; 4];
        w[..end - self.at].copy_from_slice(&self.row[self.at..end]);
        self.at = end;
        Some(u32::from_be_bytes(w))
    }
}

impl<B: Io + Stall> gdi_core::Chip for Chip<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        self.fault = None;
        let Some(r) = r.intersect(&m.bounds()) else { return };
        if m.bytes_per_pixel() != self.mode.bytes_per_pixel() {
            self.fault = Some(Fault::Format);
            return;
        }
        let (w, h) = (r.width(), r.height());
        let count = tk::pixel_words(self.mode.bytes_per_pixel(), w, h);
        let mut run = [0u32; 14 + 8 + 5 + 6];
        let gc = tk::loadgc(self.mode, None);
        let setup = tk::pix_setup(self.mode, w, h);
        let pos = tk::loadpos(self.width as u32, self.height as u32);
        let clip = tk::loadclip(r.left, r.top, r.right, r.bottom);
        let mut n = 0;
        for p in [&gc[..], &setup[..], &pos[..], &clip[..]] {
            run[n..n + p.len()].copy_from_slice(p);
            n += p.len();
        }
        self.pos_loaded = true;
        let ok = self.send(&run) && {
            let res = self.stream(tk::pix_write_head(r.left, r.top), Pixels::new(m, r, count), count);
            self.ok(res)
        };
        if ok {
            self.send(&tk::pix_finish());
        }
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        self.fault = None;
        let Some(r) = r.intersect(&Rect::new(0, 0, self.width, self.height)) else { return true };
        (self.pos_loaded || self.load_pos())
            && self.send(&tk::loadgc(self.mode, Some(color)))
            && self.send(&tk::loadclip(r.left, r.top, r.right, r.bottom))
            && self.send(&tk::fill_box(r.left, r.top, r.right, r.bottom))
    }

    fn bus(&self) -> (u32, u32) {
        ((self.acct.sent - self.sent_at_reset) as u32, 0)
    }

    fn bus_reset(&mut self) {
        self.sent_at_reset = self.acct.sent;
    }
}
