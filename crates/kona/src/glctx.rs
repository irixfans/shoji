//! Who owns the pipe, and the privileged packets that hand it from one GL context to another. IRIX's kernel switches lazily at a
//! client's first access: deactivate the outgoing context and wait for the pipe's event, then load a context seen before or
//! initialise a new one, then the clip packets (kona `platforms/ir/x-tokens-and-gl-contexts.md`, "Two GL contexts back to
//! back"; established for the sequence). This module plans that sequence as data and runs it over a [`Bus`]; it sends nothing
//! the pages do not give, and what they leave unknown is a refusal.
//!
//! A context's save area and return page are pinned memory the miniport hands out ([`crate::hostmem`] makes their address pairs, a
//! [`Slot`] carries them) and a context with none cannot be switched in. The desktop is a context of its own (id 0), because what an X
//! token does inside a GL context is unknown (kona `x-tokens-and-gl-contexts.md`): a GL context never receives one. The deactivate event
//! is waited for by the bus, and a bus that cannot wait refuses the switch.
use crate::events::HostPage;
use crate::window;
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

impl Window {
    /// The packets' words for a window at `place` whose displayed bank is `bank`.
    pub fn of(place: &window::Place, bank: u32) -> Window {
        Window { clip: window::clip(place), read_clip: window::read_clip(place), bank: window::bank(bank, bank) }
    }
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
    ops: [Op; 9],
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
    /// Waits, within the bus's bound, for the retrace tag of a swap to be reached. False: it was not (IRIX prints and carries on).
    fn tag(&mut self, _tag: u32) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    /// The pipe as attach left it: no context was ever initialised by us.
    Boot,
    /// A context by id; 0 is the desktop's.
    Gl(u32),
}

/// What the owner keeps of a context beyond its slot.
#[derive(Clone, Copy)]
struct Entry {
    id: u32,
    slot: Slot,
    /// The pipe has run it before, so its save area holds an image.
    seen: bool,
    /// Its save area as the host reads it, for the image length and the activate token the pipe leaves there.
    page: Option<HostPage>,
    window: Window,
    /// The displayed bank of its window: the parity of its swaps.
    bank: u32,
    /// The window packets the pipe holds are not the window's.
    dirty: bool,
}

/// The switch bookkeeping: the context the pipe runs, and which contexts it has seen.
pub struct Owner<const N: usize> {
    now: Who,
    /// Bring-up on a pipe that draws from power-up (QEMU's model): one context with no slot runs with no packets at all.
    /// Off by default: whether a real pipe takes GL tokens before a context is initialised is unknown.
    pub power_up_only: bool,
    /// Per context id: its slot, and whether the pipe has run it before.
    ctx: [Option<Entry>; N],
    desktop: Option<Entry>,
    pub switches: u32,
}

impl<const N: usize> Default for Owner<N> {
    fn default() -> Self {
        Owner { now: Who::Boot, power_up_only: false, ctx: [None; N], desktop: None, switches: 0 }
    }
}

impl<const N: usize> Owner<N> {
    fn entry(&self, id: u32) -> Option<&Entry> {
        if id == 0 {
            self.desktop.as_ref()
        } else {
            self.ctx.iter().flatten().find(|c| c.id == id)
        }
    }

    fn entry_mut(&mut self, id: u32) -> Option<&mut Entry> {
        if id == 0 {
            self.desktop.as_mut()
        } else {
            self.ctx.iter_mut().flatten().find(|c| c.id == id)
        }
    }

    fn new_entry(id: u32, slot: Slot) -> Entry {
        Entry { id, slot, seen: false, page: None, window: Window::default(), bank: 0, dirty: false }
    }

    /// Records a context's slot. False: the table is full or `id` is 0 (the desktop's, see [`Owner::create_desktop`]).
    pub fn create(&mut self, id: u32, slot: Slot) -> bool {
        if id == 0 || self.entry(id).is_some() {
            return false;
        }
        match self.ctx.iter_mut().find(|c| c.is_none()) {
            Some(c) => {
                *c = Some(Self::new_entry(id, slot));
                true
            }
            None => false,
        }
    }

    /// Records the desktop's context: the one the X tokens run in, switched like any other. False: it has one already.
    pub fn create_desktop(&mut self, slot: Slot) -> bool {
        if self.desktop.is_some() {
            return false;
        }
        self.desktop = Some(Self::new_entry(0, slot));
        true
    }

    /// The desktop's context as the start-up left it: initialised and running, so a later switch back loads its image from `page`.
    pub fn adopt_desktop(&mut self, slot: Slot, page: HostPage) -> bool {
        if !self.create_desktop(slot) {
            return false;
        }
        self.set_page(0, page);
        self.now = Who::Gl(0);
        if let Some(e) = self.desktop.as_mut() {
            e.seen = true;
        }
        true
    }

    /// Where the host reads a context's save area: its image length and activate token, which a switch back needs.
    pub fn set_page(&mut self, id: u32, page: HostPage) -> bool {
        self.entry_mut(id).map(|e| e.page = Some(page)).is_some()
    }

    /// What a context's save area holds once the pipe has run it, `None` for one it has not or one with no page to read.
    pub fn resume_of(&self, id: u32) -> Option<Resume> {
        let e = self.entry(id).filter(|e| e.seen)?;
        let p = e.page?;
        Some(Resume { image_len: p.word(0), activate: p.word(2) })
    }

    /// Records where the context's window is. The packets follow with the context's next switch-in or [`Owner::revalidate`].
    pub fn set_window(&mut self, id: u32, window: Window) -> bool {
        self.entry_mut(id).map(|e| (e.window, e.dirty) = (window, true)).is_some()
    }

    pub fn window(&self, id: u32) -> Option<Window> {
        self.entry(id).map(|e| e.window)
    }

    /// Forgets a context. Refused for the one the pipe runs: freeing its save area under it is the caller's cleanup to do.
    pub fn delete(&mut self, id: u32) -> Result<(), Refused> {
        if self.now == Who::Gl(id) {
            return Err(Refused::Running);
        }
        if let Some(c) = self.ctx.iter_mut().find(|c| c.is_some_and(|c| c.id == id)) {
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

    fn slot_index(&self, id: u32) -> u32 {
        self.entry(id).map_or(0, |c| c.slot.index)
    }

    /// The window's three packets, each its own privileged packet (`KONAvalidateclip` sends them outside a switch; the draw clip only
    /// when the window changed, the bank always). The desktop is the manager: its node sends no window packets.
    fn push_window(p: &mut Plan, w: &Window) {
        p.push(Op::Send(Packet::new(t::WINDOW_CLIP_SET_UP, &w.clip)));
        p.push(Op::Send(Packet::new(t::WINDOW_READ_CLIP_SET_UP, &w.read_clip)));
        p.push(Op::Send(Packet::new(t::DISPLAY_BANK_SET_UP, &w.bank)));
    }

    /// The packets that make `id` the context the pipe runs (0 is the desktop's). `resume` is what its save area holds, for a context
    /// the pipe has run before; `window` is for the packets that follow the switch-in, which a new context gets after its
    /// initialisation (`KONAvalidateclip`), a seen one between its load and its activate token (`kona_act_pcx`). An empty plan when
    /// `id` already runs.
    pub fn plan(&self, id: u32, window: &Window, resume: Option<Resume>) -> Result<Plan, Refused> {
        let &Entry { slot, seen, .. } = self.entry(id).ok_or(Refused::NoSlot)?;
        let mut p = Plan { ops: [Op::Wait(0); 9], n: 0 };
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
            p.push(Op::Send(Packet::new(t::CONTEXT_DEACTIVATE, &[self.slot_index(out)])));
            p.push(Op::Wait(EVENT_DEACTIVATED));
        }
        match resume.filter(|_| seen) {
            Some(r) => {
                p.push(Op::Send(Packet::new(t::CONTEXT_IMAGE_LOAD, &[r.image_len, slot.save.hi, slot.save.lo, IMAGE_END_MARKER])));
                if id != 0 {
                    Self::push_window(&mut p, window);
                }
                p.push(Op::Send(Packet::new(t::CONTEXT_ACTIVATE, &[r.activate])));
            }
            None => {
                p.push(Op::Send(Packet::new(t::CONTEXT_INITIALISE, &[slot.save.hi, slot.save.lo, SAVE_AREA_WORDS])));
                p.push(Op::Send(Packet::new(t::SET_UP_OUTPUT_DMA_HOST_READ, &[slot.rdata.hi, slot.rdata.lo, RDATA_WORDS])));
                if id != 0 {
                    Self::push_window(&mut p, window);
                }
            }
        }
        Ok(p)
    }

    fn run<B: Bus>(plan: &Plan, bus: &mut B) -> Result<(), Refused> {
        for op in plan.ops() {
            let ok = match op {
                Op::Send(p) => bus.packet(p.token, p.words()),
                Op::Wait(e) => bus.wait(*e),
            };
            if !ok {
                return Err(Refused::Bus);
            }
        }
        Ok(())
    }

    /// Switches `id` in over `bus`. A failed packet or wait leaves the owner unchanged and says `Bus`: the pipe is then in an
    /// unknown state and the caller gives it up.
    pub fn enter<B: Bus>(&mut self, bus: &mut B, id: u32, window: &Window, resume: Option<Resume>) -> Result<(), Refused> {
        let plan = self.plan(id, window, resume)?;
        Self::run(&plan, bus)?;
        if !plan.ops().is_empty() {
            self.switches += 1;
            if let Some(c) = self.entry_mut(id) {
                (c.seen, c.dirty) = (true, false);
            }
        }
        self.now = Who::Gl(id);
        Ok(())
    }

    /// The window packets of a context that already runs, when its window changed since the pipe was told. True: sent. A pipe running
    /// another context is not told (the next switch-in does it).
    pub fn revalidate<B: Bus>(&mut self, bus: &mut B, id: u32) -> Result<bool, Refused> {
        let Some(&Entry { window, dirty, .. }) = self.entry(id) else { return Err(Refused::NoSlot) };
        if id == 0 || !dirty || self.now != Who::Gl(id) {
            return Ok(false);
        }
        let mut p = Plan { ops: [Op::Wait(0); 9], n: 0 };
        Self::push_window(&mut p, &window);
        Self::run(&p, bus)?;
        if let Some(e) = self.entry_mut(id) {
            e.dirty = false;
        }
        Ok(true)
    }

    /// The displayed bank of a context's window.
    pub fn bank(&self, id: u32) -> u32 {
        self.entry(id).map_or(0, |e| e.bank)
    }

    /// A swap of the window of the context that runs: its bank flips, then the four swap packets go out ([`window::swap`]) with the
    /// display ID `did` and the retrace tag `seq`. The caller waits for the tag before it writes the window again.
    pub fn swap<B: Bus>(&mut self, bus: &mut B, id: u32, did: u32, seq: u32) -> Result<(), Refused> {
        if self.now != Who::Gl(id) || id == 0 {
            return Err(Refused::NoSlot);
        }
        let new_bank = self.bank(id) ^ 1;
        let s = window::swap(did, new_bank, seq);
        for (token, words) in window::swap_packets(&s) {
            if !bus.packet(token, words) {
                return Err(Refused::Bus);
            }
        }
        if let Some(e) = self.entry_mut(id) {
            e.bank = new_bank;
            e.window.bank = window::bank(new_bank, new_bank);
        }
        Ok(())
    }

    /// A switch back to the desktop. With no desktop context on the pipe (a pipe that draws from power-up) the desktop's X tokens run
    /// wherever the pipe is, which is only allowed while no GL context ever took it.
    pub fn enter_desktop(&mut self) -> Result<(), Refused> {
        match self.now {
            Who::Boot => Ok(()),
            Who::Gl(_) => Err(Refused::NoDesktopContext),
        }
    }

    /// Whether the desktop has a context of its own.
    pub fn has_desktop(&self) -> bool {
        self.desktop.is_some()
    }
}
