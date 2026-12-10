//! Who owns the pipe, and the privileged packets that hand it from one GL context to another. IRIX's kernel switches lazily at a
//! client's first access: deactivate the outgoing context and wait for the pipe's event, then load a context seen before or
//! initialise a new one, then the clip packets (kona `platforms/ir/x-tokens-and-gl-contexts.md`, "Two GL contexts back to
//! back"; established for the sequence). This module plans that sequence as data and runs it over a [`Bus`]; it sends nothing
//! the pages do not give, and what they leave unknown is a refusal.
//!
//! Unknown, so refused: where a context's save area and return page come from (pinned memory, graphics-kona open question 2:
//! a [`Slot`] carries their addresses and a context with none cannot be switched in), the pipe-side address format of the
//! pair (carried as two words, as the pages give it), what the pipe does with an X token in a GL context (K8: the desktop is
//! given no context, so a switch back to it is refused), and the register the deactivate event arrives on (the bus
//! supplies the wait, and one that cannot wait refuses the switch).
use kona_defs::token as t;

/// The event the pipe raises when a deactivate is done (kona `x-tokens-and-gl-contexts.md`, step 2).
pub const EVENT_DEACTIVATED: u32 = 0x101;
/// Words the pipe's context-image-load handler checks last (step 3).
pub const IMAGE_END_MARKER: u32 = 0xeded_eded;
/// The size word `CONTEXT_INIT` carries after the save area's address (step 3).
pub const SAVE_AREA_WORDS: u32 = 0x1_0000;
/// The size word `RDATA_SETUP` carries after the return page's address (step 3).
pub const RDATA_WORDS: u32 = 0x4000;

/// A pipe-space address as the packets give it: two words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Addr {
    pub hi: u32,
    pub lo: u32,
}

/// What a GL context owns on the pipe: its slot number, the 64 KiB save area and the 16 KiB return page, both pinned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub index: u32,
    pub save: Addr,
    pub rdata: Addr,
}

/// The window's words for the packets that follow a switch-in, as the window manager's record gives them (their fields are
/// not decoded here: the page lists 11, 3 and 2 words).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub clip: [u32; 11],
    pub read_clip: [u32; 3],
    pub bank: [u32; 2],
}

/// What the pipe left in a context's save area when it last ran it, read by the caller: the image length word the load
/// packet repeats (the pipe checks it against its header and hangs on a mismatch) and the activate token in word 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resume {
    pub image_len: u32,
    pub activate: u32,
}

/// One privileged packet: the token and its payload, framed by the caller's kicks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet {
    pub token: u32,
    pub payload: [u32; 11],
    pub len: u8,
}

impl Packet {
    fn new(token: u32, words: &[u32]) -> Packet {
        let mut payload = [0; 11];
        payload[..words.len()].copy_from_slice(words);
        Packet { token, payload, len: words.len() as u8 }
    }

    pub fn words(&self) -> &[u32] {
        &self.payload[..self.len as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Send(Packet),
    /// Wait, bounded, for the pipe's event of this code.
    Wait(u32),
}

/// A switch: at most deactivate and its wait, then the load, the three window packets and the activate (or the two initialising packets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    ops: [Op; 8],
    n: usize,
}

impl Plan {
    pub fn ops(&self) -> &[Op] {
        &self.ops[..self.n]
    }

    fn push(&mut self, op: Op) {
        self.ops[self.n] = op;
        self.n += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The context has no save area or return page, so the pipe cannot be told where to keep it.
    NoSlot,
    /// A switch back to the desktop: it has no context on the pipe (K8).
    NoDesktopContext,
    /// A context seen before needs what its last run left in its save area, and the caller did not read it.
    NoResume,
    /// The context is the one the pipe runs: the pipe holds it until a switch or the cleanup packets, which this does not send.
    Running,
    /// The bus could not carry the packet or wait for the event, so the pipe is given up.
    Bus,
}

/// What a plan runs over: the privileged packet framing and the bounded wait.
pub trait Bus {
    /// Sends `token` and `payload` as one privileged packet. False: not sent.
    fn packet(&mut self, token: u32, payload: &[u32]) -> bool;
    /// Waits for the event, within the bus's bound. False: it did not come, and the pipe is dead.
    fn wait(&mut self, event: u32) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    /// The pipe as attach left it: no context was ever initialised by us.
    Boot,
    Gl(u32),
}

/// The switch bookkeeping: the context the pipe runs, and which contexts it has seen.
pub struct Owner<const N: usize> {
    now: Who,
    /// Bring-up on a pipe that draws from power-up (QEMU's model): one context with no slot runs with no packets at all.
    /// Off by default: whether a real pipe takes GL tokens before a context is initialised is unknown.
    pub power_up_only: bool,
    /// Per context id: its slot, and whether the pipe has run it before.
    ctx: [Option<(u32, Slot, bool)>; N],
    pub switches: u32,
}

impl<const N: usize> Default for Owner<N> {
    fn default() -> Self {
        Owner { now: Who::Boot, power_up_only: false, ctx: [None; N], switches: 0 }
    }
}

impl<const N: usize> Owner<N> {
    /// Records a context's slot. False: the table is full or `id` is 0.
    pub fn create(&mut self, id: u32, slot: Slot) -> bool {
        if id == 0 || self.ctx.iter().flatten().any(|c| c.0 == id) {
            return false;
        }
        match self.ctx.iter_mut().find(|c| c.is_none()) {
            Some(c) => {
                *c = Some((id, slot, false));
                true
            }
            None => false,
        }
    }

    /// Forgets a context. Refused for the one the pipe runs: freeing its save area under it is the caller's cleanup to do.
    pub fn delete(&mut self, id: u32) -> Result<(), Refused> {
        if self.now == Who::Gl(id) {
            return Err(Refused::Running);
        }
        if let Some(c) = self.ctx.iter_mut().find(|c| c.is_some_and(|c| c.0 == id)) {
            *c = None;
        }
        Ok(())
    }

    pub fn current(&self) -> Option<u32> {
        match self.now {
            Who::Gl(id) => Some(id),
            Who::Boot => None,
        }
    }

    /// The packets that make `id` the context the pipe runs. `resume` is what its save area holds, for a context the pipe has
    /// run before; `window` is for the packets after such a switch-in (the page gives a new context none: how its first clip
    /// reaches the pipe is open). An empty plan when `id` already runs.
    pub fn plan(&self, id: u32, window: &Window, resume: Option<Resume>) -> Result<Plan, Refused> {
        let &(_, slot, seen) = self.ctx.iter().flatten().find(|c| c.0 == id).ok_or(Refused::NoSlot)?;
        let mut p = Plan { ops: [Op::Wait(0); 8], n: 0 };
        if self.now == Who::Gl(id) {
            return Ok(p);
        }
        if slot.save == Addr::default() || slot.rdata == Addr::default() {
            return if self.power_up_only && self.now == Who::Boot { Ok(p) } else { Err(Refused::NoSlot) };
        }
        if seen && resume.is_none() {
            return Err(Refused::NoResume);
        }
        if let Who::Gl(out) = self.now {
            let out = self.ctx.iter().flatten().find(|c| c.0 == out).map_or(0, |c| c.1.index);
            p.push(Op::Send(Packet::new(t::CONTEXT_DEACTIVATE, &[out])));
            p.push(Op::Wait(EVENT_DEACTIVATED));
        }
        if let Some(r) = resume.filter(|_| seen) {
            p.push(Op::Send(Packet::new(t::CONTEXT_IMAGE_LOAD, &[r.image_len, slot.save.hi, slot.save.lo, IMAGE_END_MARKER])));
            p.push(Op::Send(Packet::new(t::WINDOW_CLIP_SET_UP, &window.clip)));
            p.push(Op::Send(Packet::new(t::WINDOW_READ_CLIP_SET_UP, &window.read_clip)));
            p.push(Op::Send(Packet::new(t::DISPLAY_BANK_SET_UP, &window.bank)));
            p.push(Op::Send(Packet::new(t::CONTEXT_ACTIVATE, &[r.activate])));
        } else {
            p.push(Op::Send(Packet::new(t::CONTEXT_INITIALISE, &[slot.save.hi, slot.save.lo, SAVE_AREA_WORDS])));
            p.push(Op::Send(Packet::new(t::SET_UP_OUTPUT_DMA_HOST_READ, &[slot.rdata.hi, slot.rdata.lo, RDATA_WORDS])));
        }
        Ok(p)
    }

    /// Switches `id` in over `bus`. A failed packet or wait leaves the owner unchanged and says `Bus`: the pipe is then in an
    /// unknown state and the caller gives it up.
    pub fn enter<B: Bus>(&mut self, bus: &mut B, id: u32, window: &Window, resume: Option<Resume>) -> Result<(), Refused> {
        let plan = self.plan(id, window, resume)?;
        for op in plan.ops() {
            let ok = match op {
                Op::Send(p) => bus.packet(p.token, p.words()),
                Op::Wait(e) => bus.wait(*e),
            };
            if !ok {
                return Err(Refused::Bus);
            }
        }
        if !plan.ops().is_empty() {
            self.switches += 1;
            if let Some(c) = self.ctx.iter_mut().flatten().find(|c| c.0 == id) {
                c.2 = true;
            }
        }
        self.now = Who::Gl(id);
        Ok(())
    }

    /// A switch back to the desktop: refused, the desktop has no context on the pipe.
    pub fn enter_desktop(&mut self) -> Result<(), Refused> {
        match self.now {
            Who::Boot => Ok(()),
            Who::Gl(_) => Err(Refused::NoDesktopContext),
        }
    }
}
