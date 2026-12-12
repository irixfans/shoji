//! The OpenGL sub-escapes the ICD sends the display DLL for the pipe, and the server that answers them: create a context, say where its
//! window is, submit a run of its GL commands, swap its buffers. Escapes are ours (graphics-shared design 8.1); `OPENGL_CMD` itself is Microsoft's. The numbers
//! are internal to `konagl.dll` and `kona.dll`, which are built together.
//!
//! Return values follow SGI's: 1 done, -1 a bad argument or a pipe that is given up, 0 unsupported (cobalt `opengl-escapes.md`,
//! observed).
use crate::gdi::Chip;
use crate::glctx::{Addr, Bus, Owner, Refused, Resume, Slot, Window};
use crate::glwire;
use crate::pool::{SlotInfo, StartReply, POOL};
use crate::window::{self, Dids, Place, Rect};
use cmd_core::Stall;
use mmio::{Io, Lane};

/// Creates a context; the escape returns its id, or 0 when the table is full.
pub const CREATE: u32 = 0x60;
/// Runs a submit: `ctx`, `flags`, the word count, then the words, each little-endian.
pub const SUBMIT: u32 = 0x61;
/// Frees a context: the body is its id. Refused for the one the pipe runs (see `Owner::delete`).
pub const DELETE: u32 = 0x62;
/// Says where a context's window is: `ctx`, `x`, `y`, `width`, `height` (screen pixels from the top left, `x` and `y` signed) and `flags`.
pub const WINDOW: u32 = 0x63;
/// `WINDOW`'s `flags`: the window is double-buffered; it is partly covered.
pub const WINDOW_DOUBLE: u32 = 1;
pub const WINDOW_OBSCURED: u32 = 2;
/// The body of a `WINDOW` escape.
pub fn window_body(ctx: u32, r: Rect, flags: u32) -> [u8; 24] {
    let mut b = [0u8; 24];
    for (i, w) in [ctx, r.x as u32, r.y as u32, r.w, r.h, flags].iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    b
}

/// `flags`: the run ends in a `glFinish`; the server sends it like any other command and does not wait for the pipe (the return
/// page the reply needs is not built).
pub const FLAG_FINISH: u32 = 1;
/// The most words one submit carries: the ICD's 8 KiB chunk less the header words.
pub const MAX_WORDS: usize = 2048 - 3;
/// Contexts the server keeps.
pub const CONTEXTS: usize = 16;
/// The screen the windows sit on; the one mode the miniport drives.
pub const SCREEN: (u32, u32) = (1280, 1024);

/// A decoded `SUBMIT` body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Submit<'a> {
    pub ctx: u32,
    pub flags: u32,
    words: &'a [u8],
}

fn le(b: &[u8], i: usize) -> Option<u32> {
    b.get(i * 4..i * 4 + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

impl<'a> Submit<'a> {
    /// The body after the escape's header; `None` for one whose count disagrees with its length or is over [`MAX_WORDS`].
    pub fn parse(body: &'a [u8]) -> Option<Submit<'a>> {
        let (ctx, flags, n) = (le(body, 0)?, le(body, 1)?, le(body, 2)? as usize);
        let words = body.get(12..)?;
        (n <= MAX_WORDS && words.len() == n * 4).then_some(Submit { ctx, flags, words })
    }

    pub fn len(&self) -> usize {
        self.words.len() / 4
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Copies the words out, where the escape's buffer is not word-aligned.
    pub fn copy_to(&self, out: &mut [u32]) -> usize {
        let n = self.len().min(out.len());
        for (i, o) in out.iter_mut().enumerate().take(n) {
            *o = le(self.words, i).unwrap_or(0);
        }
        n
    }
}

/// The server's answer to a `SUBMIT`.
pub const DONE: i32 = 1;
pub const BAD: i32 = -1;
pub const UNSUPPORTED: i32 = 0;

/// The window of a context: its display ID and where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Win {
    id: u32,
    did: u32,
    rect: Rect,
    double: bool,
    obscured: bool,
}

/// The contexts and which one the pipe runs.
pub struct Server {
    pub owner: Owner<CONTEXTS>,
    next: u32,
    /// The pipe was given up: a switch or a write ran out. Every later submit says so.
    pub dead: bool,
    pub submits: u32,
    pub commands: u32,
    pub swaps: u32,
    wins: [Win; CONTEXTS],
    dids: Dids,
    /// The last retrace tag handed out.
    seq: u32,
}

impl Default for Server {
    fn default() -> Self {
        Server { owner: Owner::default(), next: 1, dead: false, submits: 0, commands: 0, swaps: 0, wins: [Win::default(); CONTEXTS], dids: Dids::new(), seq: 0 }
    }
}

/// The part of `r` on the screen, `None` when none is.
fn on_screen(r: Rect) -> Option<Rect> {
    let (x0, y0) = (r.x.max(0), r.y.max(0));
    let x1 = (r.x as i64 + r.w as i64).min(SCREEN.0 as i64);
    let y1 = (r.y as i64 + r.h as i64).min(SCREEN.1 as i64);
    (x1 > x0 as i64 && y1 > y0 as i64).then(|| Rect { x: x0, y: y0, w: (x1 - x0 as i64) as u32, h: (y1 - y0 as i64) as u32 })
}

impl Server {
    /// `CREATE`: a context with the slot the miniport gave it (all zero where it has none, which only a power-up-only owner runs).
    pub fn create(&mut self, slot: Slot) -> u32 {
        let id = self.next;
        if !self.owner.create(id, slot) {
            return 0;
        }
        self.next += 1;
        id
    }

    /// `DELETE`: forgets a context so its slot and display ID can be used again.
    pub fn delete(&mut self, id: u32) -> i32 {
        match self.owner.delete(id) {
            Ok(()) => {
                if let Some(w) = self.wins.iter_mut().find(|w| w.id == id) {
                    self.dids.free(w.did);
                    *w = Win::default();
                }
                DONE
            }
            Err(_) => BAD,
        }
    }

    fn win(&self, id: u32) -> Option<Win> {
        self.wins.iter().copied().find(|w| w.id == id && id != 0)
    }

    /// `WINDOW`: records where a context's window is and, on a pipe that runs the firmware, paints its display ID over the visible part
    /// and gives the ID its mode, which are X tokens and so run in the desktop's context. The window's packets follow with the context's
    /// next switch-in. A pipe that draws from power-up has no windows to tell.
    pub fn window<B: Io + Stall>(&mut self, chip: &mut Chip<B>, id: u32, rect: Rect, flags: u32) -> i32 {
        if self.dead || self.owner.window(id).is_none() {
            return BAD;
        }
        if !self.owner.has_desktop() {
            return DONE;
        }
        let (double, obscured) = (flags & WINDOW_DOUBLE != 0, flags & WINDOW_OBSCURED != 0);
        let old = self.win(id);
        let did = match old {
            Some(w) => w.did,
            None => match self.dids.alloc() {
                Some(d) => d,
                None => return UNSUPPORTED,
            },
        };
        let new = Win { id, did, rect, double, obscured };
        if old == Some(new) {
            return DONE;
        }
        let slot = self.wins.iter().position(|w| w.id == id).or_else(|| self.wins.iter().position(|w| w.id == 0));
        let Some(slot) = slot else { return UNSUPPORTED };
        self.wins[slot] = new;
        let bank = self.owner.bank(id);
        let vis = on_screen(rect);
        let place = Place { rect: vis.unwrap_or_default(), screen_h: SCREEN.1, wid: did, obscured };
        self.owner.set_window(id, Window::of(&place, bank));
        let Some(vis) = vis.filter(|_| old.map_or(true, |o| o.rect != rect)) else { return DONE };
        match self.paint(chip, did, bank, &vis) {
            Ok(()) => DONE,
            Err(_) => {
                self.dead = true;
                BAD
            }
        }
    }

    fn paint<B: Io + Stall>(&mut self, chip: &mut Chip<B>, did: u32, bank: u32, vis: &Rect) -> Result<(), Refused> {
        self.owner.enter(chip, 0, &Window::default(), self.owner.resume_of(0))?;
        if !chip.packet(crate::tokens::DISPMODE, &window::dispmode(did, bank)[1..]) {
            return Err(Refused::Bus);
        }
        let mut run = [0; 6 + 5 + 14 + 3];
        window::paint(did, vis, SCREEN.0, SCREEN.1, &mut run);
        chip.x_run(&run).then_some(()).ok_or(Refused::Bus)
    }

    /// The context whose window holds `bounds`, the visible rectangle the window system reports for a swap: the smallest such window.
    pub fn context_at(&self, bounds: Rect) -> Option<u32> {
        let inside = |w: &Win| w.id != 0 && w.double && on_screen(w.rect).is_some_and(|v| bounds.x >= v.x && bounds.y >= v.y && bounds.x as i64 + bounds.w as i64 <= v.x as i64 + v.w as i64 && bounds.y as i64 + bounds.h as i64 <= v.y as i64 + v.h as i64);
        self.wins.iter().filter(|w| inside(w)).min_by_key(|w| w.rect.w as u64 * w.rect.h as u64).map(|w| w.id)
    }

    /// Swaps the buffers of context `id`'s window: the context is switched in, its bank flips and the four swap packets go out, then the
    /// wait for the retrace tag, which IRIX also carries on past when it runs out. A single-buffered window swaps nothing.
    pub fn swap<B: Io + Stall>(&mut self, chip: &mut Chip<B>, id: u32) -> i32 {
        if self.dead {
            return BAD;
        }
        let Some(w) = self.win(id) else { return if self.owner.window(id).is_some() { DONE } else { BAD } };
        if !self.owner.has_desktop() || !w.double {
            return DONE;
        }
        let window = self.owner.window(id).unwrap_or_default();
        match self.owner.enter(chip, id, &window, self.owner.resume_of(id)) {
            Ok(()) => {}
            Err(Refused::Bus) => {
                self.dead = true;
                return BAD;
            }
            Err(_) => return UNSUPPORTED,
        }
        self.seq = self.seq.max(chip.retrace_seq()).wrapping_add(1);
        if self.owner.swap(chip, id, w.did, self.seq).is_err() {
            self.dead = true;
            return BAD;
        }
        chip.tag(self.seq);
        self.swaps += 1;
        DONE
    }

    /// `SUBMIT`: checks the run, switches the context in if it is not the one the pipe runs, writes the run.
    pub fn submit<B: Io + Stall>(&mut self, chip: &mut Chip<B>, s: &Submit, words: &mut [u32], window: &Window, resume: Option<Resume>) -> i32 {
        self.submits += 1;
        let n = s.copy_to(words);
        let run = &words[..n];
        if self.dead || n != s.len() {
            return BAD;
        }
        let Ok(commands) = glwire::check(run) else { return BAD };
        match self.owner.enter(chip, s.ctx, window, resume) {
            Ok(()) => {}
            Err(Refused::Bus) => {
                self.dead = true;
                return BAD;
            }
            Err(_) => return UNSUPPORTED,
        }
        match chip.gl_run(run) {
            Ok(_) => {
                self.commands += commands as u32;
                DONE
            }
            Err(_) => {
                self.dead = true;
                BAD
            }
        }
    }
}

/// The server with the words buffer and, on a pipe that runs the firmware, the memory the miniport pinned for its contexts. Without
/// that memory the owner is power-up-only: one context runs and a second is `UNSUPPORTED`.
pub struct Port {
    pub server: Server,
    pub window: Window,
    pub resume: Option<Resume>,
    /// The miniport's context memory, and the context (id) holding each entry; all zero until [`Port::start`].
    pool: [SlotInfo; POOL],
    held: [u32; POOL],
    lane: Lane,
    words: [u32; MAX_WORDS],
}

impl Default for Port {
    fn default() -> Self {
        let mut server = Server::default();
        server.owner.power_up_only = true;
        Port { server, window: Window::default(), resume: None, pool: [SlotInfo::default(); POOL], held: [0; POOL], lane: Lane::Through, words: [0; MAX_WORDS] }
    }
}

impl Port {
    /// The firmware runs and the start-up left the desktop's context running: GL contexts now take a slot of the pool each, and
    /// the owner no longer lets one run with none.
    ///
    /// # Safety
    /// The addresses in `r` are the miniport's pinned memory, valid as long as the port is used.
    pub unsafe fn start(&mut self, r: &StartReply, lane: Lane) -> bool {
        let (save, _) = r.desktop.pages(lane);
        if r.started == 0 || !self.server.owner.adopt_desktop(r.desktop.slot(), save) {
            return false;
        }
        self.server.owner.power_up_only = false;
        self.pool = r.pool;
        self.lane = lane;
        true
    }

    fn started(&self) -> bool {
        self.server.owner.has_desktop()
    }

    fn create(&mut self) -> u32 {
        if !self.started() {
            return self.server.create(Slot { index: 0, save: Addr::default(), rdata: Addr::default() });
        }
        let Some(i) = self.held.iter().position(|&h| h == 0) else { return 0 };
        let id = self.server.create(self.pool[i].slot());
        if id != 0 {
            self.held[i] = id;
            // SAFETY: `start`'s contract
            let (save, _) = unsafe { self.pool[i].pages(self.lane) };
            self.server.owner.set_page(id, save);
        }
        id
    }

    fn delete(&mut self, id: u32) -> i32 {
        let r = self.server.delete(id);
        if r == DONE {
            self.held.iter_mut().filter(|h| **h == id).for_each(|h| *h = 0);
        }
        r
    }

    /// One `OPENGL_CMD` sub-escape's body (after the header). `None` for a sub-escape that is not ours; else the value the escape returns.
    pub fn escape<B: Io + Stall>(&mut self, chip: &mut Chip<B>, sub: u32, body: &[u8]) -> Option<i32> {
        match sub {
            CREATE => Some(self.create() as i32),
            SUBMIT => Some(match Submit::parse(body) {
                Some(s) => {
                    let window = self.server.owner.window(s.ctx).unwrap_or(self.window);
                    let resume = if self.started() { self.server.owner.resume_of(s.ctx) } else { self.resume };
                    self.server.submit(chip, &s, &mut self.words, &window, resume)
                }
                None => BAD,
            }),
            DELETE => Some(match le(body, 0) {
                Some(id) if body.len() == 4 => self.delete(id),
                _ => BAD,
            }),
            WINDOW => Some(match (le(body, 0), body.len()) {
                (Some(id), 24) => {
                    let at = |i| le(body, i).unwrap_or(0);
                    self.server.window(chip, id, Rect { x: at(1) as i32, y: at(2) as i32, w: at(3), h: at(4) }, at(5))
                }
                _ => BAD,
            }),
            _ => None,
        }
    }

    /// The window system swapped a window whose visible part is `bounds` (`obscured`: others cover part of it): the swap of the double-buffered
    /// context in it. False: no context's window holds it, or the pipe could not take the swap.
    pub fn swap_at<B: Io + Stall>(&mut self, chip: &mut Chip<B>, bounds: Rect, obscured: bool) -> bool {
        let Some(id) = self.server.context_at(bounds) else { return false };
        if let Some(w) = self.server.win(id).filter(|w| w.obscured != obscured) {
            let flags = WINDOW_DOUBLE | if obscured { WINDOW_OBSCURED } else { 0 };
            self.server.window(chip, id, w.rect, flags);
        }
        self.server.swap(chip, id) == DONE
    }

    /// The desktop's X tokens are about to go out: its context has to be the one the pipe runs, or they would run in a GL context's.
    pub fn ensure_desktop<B: Io + Stall>(&mut self, chip: &mut Chip<B>) {
        if !self.started() || self.server.owner.current() == Some(0) || self.server.dead {
            return;
        }
        let resume = self.server.owner.resume_of(0);
        if self.server.owner.enter(chip, 0, &Window::default(), resume).is_err() {
            self.server.dead = true;
        }
    }

    /// A port built in place at `p`, which holds zeroed memory the size of a `Port`: the words buffer is 8 KB, too much to build on a
    /// kernel stack and move.
    ///
    /// # Safety
    /// `p` must be valid, aligned, zero-filled storage for a `Port`.
    pub unsafe fn init_zeroed(p: *mut Port) {
        core::ptr::addr_of_mut!((*p).server).write(Server::default());
        (*p).server.owner.power_up_only = true;
        core::ptr::addr_of_mut!((*p).window).write(Window::default());
        core::ptr::addr_of_mut!((*p).resume).write(None);
        core::ptr::addr_of_mut!((*p).lane).write(Lane::Through);
    }
}
