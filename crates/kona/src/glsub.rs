//! The OpenGL sub-escapes the ICD sends the display DLL for the pipe, and the server that answers them: create a context,
//! submit a run of its GL commands. Escapes are ours (graphics-shared design 8.1); `OPENGL_CMD` itself is Microsoft's. The numbers
//! are internal to `konagl.dll` and `kona.dll`, which are built together.
//!
//! Return values follow SGI's: 1 done, -1 a bad argument or a pipe that is given up, 0 unsupported (cobalt `opengl-escapes.md`,
//! observed).
use crate::gdi::Chip;
use crate::glctx::{Addr, Owner, Refused, Resume, Slot, Window};
use crate::glwire;
use cmd_core::Stall;
use mmio::Io;

/// Creates a context; the escape returns its id, or 0 when the table is full.
pub const CREATE: u32 = 0x60;
/// Runs a submit: `ctx`, `flags`, the word count, then the words, each little-endian.
pub const SUBMIT: u32 = 0x61;
/// Frees a context: the body is its id. Refused for the one the pipe runs (see `Owner::delete`).
pub const DELETE: u32 = 0x62;
/// `flags`: the run ends in a `glFinish`; the server sends it like any other command and does not wait for the pipe (the return
/// page the reply needs is not built).
pub const FLAG_FINISH: u32 = 1;
/// The most words one submit carries: the ICD's 8 KiB chunk less the header words.
pub const MAX_WORDS: usize = 2048 - 3;
/// Contexts the server keeps.
pub const CONTEXTS: usize = 16;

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

/// The contexts and which one the pipe runs.
pub struct Server {
    pub owner: Owner<CONTEXTS>,
    next: u32,
    /// The pipe was given up: a switch or a write ran out. Every later submit says so.
    pub dead: bool,
    pub submits: u32,
    pub commands: u32,
}

impl Default for Server {
    fn default() -> Self {
        Server { owner: Owner::default(), next: 1, dead: false, submits: 0, commands: 0 }
    }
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

    /// `DELETE`: forgets a context so its slot can be used again.
    pub fn delete(&mut self, id: u32) -> i32 {
        match self.owner.delete(id) {
            Ok(()) => DONE,
            Err(_) => BAD,
        }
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

/// The server with the words buffer and the window and resume words a switch needs, which nothing supplies yet: the owner is
/// power-up-only, so one context runs and a second is `UNSUPPORTED`.
pub struct Port {
    pub server: Server,
    pub window: Window,
    pub resume: Option<Resume>,
    words: [u32; MAX_WORDS],
}

impl Default for Port {
    fn default() -> Self {
        let mut server = Server::default();
        server.owner.power_up_only = true;
        Port { server, window: Window::default(), resume: None, words: [0; MAX_WORDS] }
    }
}

impl Port {
    /// One `OPENGL_CMD` sub-escape's body (after the header). `None` for a sub-escape that is not ours; else the value the escape returns.
    pub fn escape<B: Io + Stall>(&mut self, chip: &mut Chip<B>, sub: u32, body: &[u8]) -> Option<i32> {
        match sub {
            CREATE => {
                let none = Slot { index: 0, save: Addr::default(), rdata: Addr::default() };
                Some(self.server.create(none) as i32)
            }
            SUBMIT => Some(match Submit::parse(body) {
                Some(s) => self.server.submit(chip, &s, &mut self.words, &self.window, self.resume),
                None => BAD,
            }),
            DELETE => Some(match le(body, 0) {
                Some(id) if body.len() == 4 => self.server.delete(id),
                _ => BAD,
            }),
            _ => None,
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
    }
}
