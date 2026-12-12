//! The pipe as a display driver DLL's head: an image-write push and solid fills over the command FIFO. Copies, text,
//! patterns, the pointer and the 8-bit palette are declined (K9, K10); the platform pushes those from the mirror.
use crate::attach::Pipe;
use crate::events::EventPage;
use crate::lanes::Rule;
use crate::glwire;
use crate::stop;
use crate::tokens::{self as tk, Mode};
use crate::wire::{Level, XFramer};
use cmd_core::{Accounting, LaneRule, Stall, SyncPolicy, Writer};
use gdi_core::{stopblock, Mirror, Rect, StopBlock};
use mmio::Io;

/// The miniport's private request for the display driver: the pipe window and what the attach found.
pub const IOCTL_REGS: u32 = 0x0023_2000;
pub use gdi_core::IOCTL_SAY;

/// What `IOCTL_REGS` returns: the window's address where the KX window reaches it (the widget number shifted left 24),
/// the lane rule as [`crate::display::lane_code`] gives it, `SYS_END` and the map RAM's entry count.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegsReply {
    pub base: u32,
    pub lane: u32,
    pub sys_end: u32,
    pub map_entries: u32,
}

impl RegsReply {
    pub fn of(p: &Pipe) -> RegsReply {
        RegsReply { base: p.base as u32, lane: crate::display::lane_code(p.lanes.lane), sys_end: p.lanes.sys_end as u32, map_entries: p.map_entries }
    }

    /// The attached pipe this reply describes, `None` for a lane code that is no rule.
    pub fn pipe(&self) -> Option<Pipe> {
        let lane = crate::display::lane_from_code(self.lane)?;
        Some(Pipe { base: self.base as u64, lanes: crate::Lanes { lane, sys_end: self.sys_end != 0 }, revision: 0, map_entries: self.map_entries })
    }
}

/// Why the last drawing call stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Bus(cmd_core::Error),
    /// The mirror's pixel size is not the pixel mode's.
    Format,
}

/// Why a GL run did not go out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlFault {
    /// The run is not whole commands of the wire table; nothing was stored.
    Bad(glwire::Bad),
    Bus(cmd_core::Error),
}

pub struct Chip<B: Io + Stall> {
    pub io: B,
    /// The open command, kept here until a STOP block takes over the count.
    acct: Accounting,
    /// The accounting in the STOP block's tail, updated in place by the writer.
    live: *mut Accounting,
    pub fault: Option<Fault>,
    writer: Writer<Level, XFramer, Rule>,
    mode: Mode,
    width: i32,
    height: i32,
    /// `X_LOADPOS` is sent with the first push, or the first fill.
    pos_loaded: bool,
    sent_at_reset: u64,
    on_dead: (fn(usize), usize),
    /// The kick register of the command port, where a privileged packet's framing goes.
    kick: u64,
    /// Where the pipe's events arrive, for the waits of a context switch and a swap; none on a pipe with no firmware.
    events: Option<EventPage>,
}

/// The accounting the writer updates: the block's when attached, else the chip's own.
fn acct_of<'a>(live: *mut Accounting, own: &'a mut Accounting) -> &'a mut Accounting {
    // SAFETY: `with_stop` vouched for the pointer
    unsafe { live.as_mut() }.unwrap_or(own)
}

impl<B: Io + Stall> Chip<B> {
    pub fn new(io: B, pipe: &Pipe, mode: Mode, width: i32, height: i32) -> Self {
        Chip { io, acct: Accounting::new(), live: core::ptr::null_mut(), fault: None, writer: pipe.writer(), mode, width, height, pos_loaded: false, sent_at_reset: 0, on_dead: (|_| {}, 0), kick: pipe.base + crate::xg::KICK, events: None }
    }

    /// Keeps the writer's accounting in `block`'s tail, where a bug check reads it exact, and marks the block alive. A null,
    /// misaligned or foreign block is left alone, and the take-back then counts the accounting as lost.
    ///
    /// # Safety
    /// `block` is null or stays valid and writable for the chip's life, and nothing else writes its tail.
    pub unsafe fn with_stop(mut self, block: *mut StopBlock) -> Self {
        use core::ptr::{addr_of, addr_of_mut};
        if block.is_null() || block as usize % core::mem::align_of::<Accounting>() != 0 || addr_of!((*block).version).read_volatile() != stopblock::VERSION {
            return self;
        }
        if let Some(a) = stop::published(&*block) {
            self.acct = a;
        }
        self.sent_at_reset = self.acct.sent;
        let tail = addr_of_mut!((*block).tail) as *mut Accounting;
        tail.write_volatile(self.acct);
        addr_of_mut!((*block).tail_len).write_volatile(stop::ACCT_WORDS as u32);
        addr_of_mut!((*block).state).write_volatile(stopblock::STATE_ALIVE);
        self.live = tail;
        self
    }

    /// The writer's accounting now.
    pub fn accounting(&self) -> Accounting {
        // SAFETY: `with_stop` vouched for the pointer
        unsafe { self.live.as_ref() }.copied().unwrap_or(self.acct)
    }

    /// Where the pipe's events arrive, once the start-up named the page to it.
    pub fn with_events(mut self, events: EventPage) -> Self {
        self.events = Some(events);
        self
    }

    /// The retrace sequence number the pipe has reached (`HH_SEQID`); 0 with no event page.
    pub fn retrace_seq(&mut self) -> u32 {
        match self.events {
            Some(e) => crate::events::seqid(&mut self.io, e.base, &e.lanes),
            None => 0,
        }
    }

    /// Calls `f(ctx)` once, when a wait on the full command FIFO runs out and the pipe is given up: every later call draws
    /// nothing. `ctx` is whatever `f` needs, since a display driver DLL may not have a `.bss` for a static.
    pub fn on_dead(mut self, f: fn(usize), ctx: usize) -> Self {
        self.on_dead = (f, ctx);
        self
    }

    /// Finishes a command a bug check cut off, with the zero words it owes (the STOP path).
    pub fn pad(&mut self) -> Result<(), cmd_core::Error> {
        let acct = acct_of(self.live, &mut self.acct);
        self.writer.pad(&mut self.io, acct)
    }

    fn send(&mut self, words: &[u32]) -> bool {
        let acct = acct_of(self.live, &mut self.acct);
        let r = self.writer.send(&mut self.io, acct, words);
        self.ok(r)
    }

    fn ok(&mut self, r: Result<(), cmd_core::Error>) -> bool {
        if let Err(e) = r {
            self.fault = Some(Fault::Bus(e));
            if e == cmd_core::Error::Timeout {
                (self.on_dead.0)(self.on_dead.1);
            }
        }
        r.is_ok()
    }

    /// One pixel-write command, its words polled and stored in bursts of at most the FIFO's size. `Writer::send`
    /// refuses a command longer than that, which an image write usually is; the accounting stays exact per word.
    fn stream(&mut self, head: [u32; 3], pixels: impl Iterator<Item = u32>, count: u32) -> Result<(), cmd_core::Error> {
        use cmd_core::Error;
        let acct = acct_of(self.live, &mut self.acct);
        if acct.is_dead() {
            return Err(Error::Dead);
        }
        if acct.is_open() {
            return Err(Error::Open);
        }
        let mut words = head.into_iter().chain(pixels);
        let mut left = head.len() as u32 + count;
        let (w, b) = (&mut self.writer, &mut self.io);
        let mut first = true;
        while left != 0 {
            let room = w.poll(b, acct, 1)?.min(left);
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

    /// Writes a run of X commands (fills, a clip, a position), whole commands of the writer's table: the desktop's drawing and a window's
    /// ID painting. True: written.
    pub fn x_run(&mut self, words: &[u32]) -> bool {
        self.fault = None;
        self.send(words)
    }

    /// The next push or fill sends `X_LOADPOS` again: the desktop's context was just initialised, or the pipe's state is not the one it left.
    pub fn forget_position(&mut self) {
        self.pos_loaded = false;
    }

    /// Writes a run of an ICD's GL commands, whole commands of the [`glwire`] table, to the command page; the run is checked
    /// before any word is stored. Returns the number of commands.
    pub fn gl_run(&mut self, words: &[u32]) -> Result<u32, GlFault> {
        let n = glwire::check(words).map_err(GlFault::Bad)?;
        self.fault = None;
        let acct = acct_of(self.live, &mut self.acct);
        match self.writer.send(&mut self.io, acct, words) {
            Ok(()) => Ok(n as u32),
            Err(e) => {
                self.ok(Err(e));
                Err(GlFault::Bus(e))
            }
        }
    }

    /// One privileged packet inside its kick sequence: 0x30000, token, 0x10000, payload, 0 (kona `swap-and-retrace-completion.md`).
    /// Token and payload count as one command in the accounting.
    pub fn privileged(&mut self, token: u32, payload: &[u32]) -> bool {
        use crate::xg;
        use cmd_core::{Error, LaneRule};
        self.fault = None;
        let kick = self.kick;
        let acct = acct_of(self.live, &mut self.acct);
        if acct.is_dead() || acct.is_open() {
            self.fault = Some(Fault::Bus(if acct.is_dead() { Error::Dead } else { Error::Open }));
            return false;
        }
        if let Err(e) = self.writer.poll(&mut self.io, acct, 1 + payload.len() as u32) {
            self.ok(Err(e));
            return false;
        }
        let (w, b) = (&mut self.writer, &mut self.io);
        let kick_to = |b: &mut B, v: u32| {
            w.lane.store32(b, kick, v);
            b.sync();
        };
        kick_to(b, xg::KICK_PRIV | xg::KICK_FORCE);
        let total = 1 + payload.len() as u32;
        for (i, &v) in core::iter::once(&token).chain(payload).enumerate() {
            if i == 1 {
                kick_to(b, xg::KICK_PRIV);
            }
            w.lane.store32(b, w.port, v);
            b.sync();
            acct.sent += 1;
            if i == 0 {
                acct.first = v;
            }
            acct.owed = total - 1 - i as u32;
            acct.burst_open = 1;
        }
        if payload.is_empty() {
            kick_to(b, xg::KICK_PRIV);
        }
        acct.burst_open = 0;
        kick_to(b, 0);
        true
    }

    fn load_pos(&mut self) -> bool {
        self.pos_loaded = true;
        self.send(&tk::loadpos(self.width as u32, self.height as u32))
    }
}

/// The mirror's pixel words of a rectangle in wire order: rows padded to whole words with zeros. A 32-bit pixel is the word
/// `0x00RRGGBB` as NT's little-endian mirror holds it, which QEMU's model draws as that colour whatever lane rule stores it;
/// 8-bit pixels pack first pixel in the high byte (K3: the 8-bit order on a little-endian host is inferred, not run).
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
        Some(if self.m.bytes_per_pixel() == 4 { u32::from_le_bytes(w) & 0x00ff_ffff } else { u32::from_be_bytes(w) })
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
        ((self.accounting().sent - self.sent_at_reset) as u32, 0)
    }

    fn bus_reset(&mut self) {
        self.sent_at_reset = self.accounting().sent;
    }
}

/// The context switch runs its packets here. The deactivate event arrives in the event page the start-up named to the pipe; a chip
/// with no event page (a pipe with no firmware) cannot wait, and the switch that needs one is refused.
impl<B: Io + Stall> crate::glctx::Bus for Chip<B> {
    fn packet(&mut self, token: u32, payload: &[u32]) -> bool {
        self.privileged(token, payload)
    }

    fn wait(&mut self, event: u32) -> bool {
        match self.events {
            Some(e) => e.wait_event(&mut self.io, event),
            None => false,
        }
    }

    fn tag(&mut self, tag: u32) -> bool {
        match self.events {
            Some(e) => e.wait_tag(&mut self.io, tag),
            None => false,
        }
    }
}

/// The chip with the GL sub-escape server beside it: `CREATE`, `SUBMIT` and `DELETE` of [`crate::glsub`] reach the pipe through
/// `gl_escape`. The port is 8 KB, so the display driver allocates it and builds it in place with [`crate::glsub::Port::init_zeroed`].
pub struct GlChip<B: Io + Stall> {
    pub chip: Chip<B>,
    port: *mut crate::glsub::Port,
}

impl<B: Io + Stall> GlChip<B> {
    /// # Safety
    /// `port` must point at an initialised `Port` that outlives the chip and that nothing else uses.
    pub unsafe fn new(chip: Chip<B>, port: *mut crate::glsub::Port) -> Self {
        GlChip { chip, port }
    }
}

impl<B: Io + Stall> gdi_core::Chip for GlChip<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        self.chip.push(m, r)
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        self.chip.fill(r, color)
    }

    fn gl_escape(&mut self, sub: u32, body: &[u8]) -> Option<i32> {
        // SAFETY: `new`'s contract
        unsafe { (*self.port).escape(&mut self.chip, sub, body) }
    }

    fn gl_swap(&mut self, r: Rect, obscured: bool) -> bool {
        let bounds = crate::window::Rect { x: r.left, y: r.top, w: (r.right - r.left).max(0) as u32, h: (r.bottom - r.top).max(0) as u32 };
        // SAFETY: `new`'s contract
        unsafe { (*self.port).swap_at(&mut self.chip, bounds, obscured) }
    }

    /// The desktop's 2D work follows a GL context's: the desktop's context has to run first, or its X tokens would run in the GL one.
    fn owner_changed(&mut self, _from: gdi_core::Owner, to: gdi_core::Owner) {
        if to == gdi_core::Owner::Desktop {
            // SAFETY: `new`'s contract
            unsafe { (*self.port).ensure_desktop(&mut self.chip) };
        }
    }

    fn bus(&self) -> (u32, u32) {
        gdi_core::Chip::bus(&self.chip)
    }

    fn bus_reset(&mut self) {
        gdi_core::Chip::bus_reset(&mut self.chip)
    }
}
