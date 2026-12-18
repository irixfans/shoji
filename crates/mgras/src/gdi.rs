//! IMPACT as a display driver DLL's head: the hooks `gdi-core` calls. Only the solid fill is taken on the board;
//! every other call returns the punt answer, and `push` writes the mirror as runs of one colour, the path known to
//! work with no microcode loaded. 32-bit mirrors only, the one mode the board is driven in.
use cmd_core::{Accounting, Stall};
use gdi_core::{Chip, Mirror, Rect};
use mgras_defs::re4;
use mmio::{Io, Lane};

use crate::display::lane_from_code;
use crate::fifo::Fifo;
use crate::layout::Host;
use crate::loader::{UcodeState, HEAD_INFO};
use crate::packet::{fill, packet, Block, Op};

/// The miniport's private request for the display driver: the board window and the lane rule the stage found.
pub const IOCTL_REGS: u32 = 0x0023_2000;
pub use gdi_core::IOCTL_SAY;

/// What `IOCTL_REGS` returns: the window's address where the KX window reaches it (the widget number shifted left 24), or
/// when `mapped` is set the pointer the OS mapped for it (the Octane's and the Indigo2's), the lane rule as [`crate::display::lane_code`]
/// gives it and the host as [`Host::code`] gives it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RegsReply {
    pub base: u32,
    pub lane: u32,
    pub mapped: u32,
    pub host: u32,
}

impl RegsReply {
    pub fn lane(&self) -> Option<Lane> {
        lane_from_code(self.lane)
    }

    pub fn host(&self) -> Option<Host> {
        Host::from_code(self.host)
    }
}

/// Counts the 32- and 64-bit accesses of the bus under it, for the store numbers a speed claim needs.
pub struct Tally<B> {
    pub inner: B,
    writes: u32,
    reads: u32,
}

impl<B: Io> Io for Tally<B> {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.reads = self.reads.wrapping_add(1);
        self.inner.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.writes = self.writes.wrapping_add(1);
        self.inner.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.inner.sync()
    }
}

impl<B: Stall> Stall for Tally<B> {
    fn stall_us(&mut self, us: u32) {
        self.inner.stall_us(us)
    }
}

pub struct Gdi<B: Io + Stall> {
    bus: Tally<B>,
    fifo: Fifo,
    acct: Accounting,
    microcode: bool,
    state: UcodeState,
}

impl<B: Io + Stall> Gdi<B> {
    /// `base` is the board window's physical address and `lane` the rule the attach probe found.
    pub fn new(bus: B, base: u64, lane: Lane) -> Self {
        Self::for_host(bus, Host::Xio, base, lane)
    }

    pub fn for_host(bus: B, host: Host, base: u64, lane: Lane) -> Self {
        Gdi { bus: Tally { inner: bus, writes: 0, reads: 0 }, fifo: Fifo::for_host(host, base, lane), acct: Accounting::new(), microcode: false, state: UcodeState::NONE }
    }

    /// The miniport reports the host-interface microcode loaded and started: GL tokens are taken from now on, and the ICD's information
    /// query answers from `state`.
    pub fn set_microcode(&mut self, state: &UcodeState) {
        self.microcode = state.loaded != 0;
        self.state = *state;
    }

    #[cfg(test)]
    pub(crate) fn set_microcode_loaded(&mut self, loaded: bool) {
        self.microcode = loaded;
    }

    #[cfg(test)]
    pub(crate) fn bus_inner(&self) -> &B {
        &self.bus.inner
    }

    /// The command left open and the dead flag, for the STOP block.
    pub fn accounting(&self) -> &Accounting {
        &self.acct
    }

    fn fill_block(&mut self, b: Block, color: u32) -> bool {
        self.fifo.send(&mut self.bus, &mut self.acct, &fill(b, color, Op::Copy)).is_ok()
    }
}

fn block(r: Rect) -> Option<Block> {
    let ok = |v: i32| u16::try_from(v).ok();
    let (w, h) = (ok(r.right.checked_sub(r.left)?)?, ok(r.bottom.checked_sub(r.top)?)?);
    Block::new(ok(r.left)?, ok(r.top)?, w, h)
}

impl<B: Io + Stall> Chip for Gdi<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        if m.bytes_per_pixel() != 4 {
            return;
        }
        for y in r.top..r.bottom {
            let row = m.row(y, r.left, r.right);
            let mut px = row.chunks_exact(4).map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]])).enumerate().peekable();
            while let Some((i, c)) = px.next() {
                let mut n = 1;
                while px.next_if(|&(_, d)| d == c).is_some() {
                    n += 1;
                }
                let x = r.left + i as i32;
                // a rejected run (off the board's 16-bit range) or a dead board draws nothing; the call has no way to report it
                if let Some(b) = block(Rect::new(x, y, x + n, y + 1)) {
                    if !self.fill_block(b, c) {
                        return;
                    }
                }
            }
        }
    }

    fn fence(&mut self) {
        let _ = self.fifo.wait_idle(&mut self.bus);
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        block(r).is_some_and(|b| self.fill_block(b, color))
    }

    /// Whole GL commands to the board's own GL port. Refused until the host-interface microcode has been loaded and started: IRIX never
    /// sends a token before it, and what the board does with one at level A is unknown.
    fn gl_tokens(&mut self, words: &[u32]) -> bool {
        self.microcode && self.fifo.send_stream(&mut self.bus, &mut self.acct, words).is_ok()
    }

    /// The head's information query: `body` is the word's index, the answer is [`UcodeState::word`] or -1 past the end.
    fn gl_escape(&mut self, sub: u32, body: &[u8]) -> Option<i32> {
        if sub != HEAD_INFO {
            return None;
        }
        let index = u32::from_le_bytes(body.get(..4)?.try_into().ok()?);
        Some(self.state.word(index).map_or(-1, |w| w as i32))
    }

    /// The header of a raster register write whose value never follows: a command the board holds open (gr4 `hq4-host-interface.md`,
    /// "A command cut short"), unlike a whole 64-bit packet, which cannot be cut.
    fn cut_command(&mut self) -> bool {
        let header = (packet(re4::block_xy_start::OFFSET, 0, false) >> 32) as u32;
        self.fifo.send_cut(&mut self.bus, &mut self.acct, &[header]).is_ok()
    }

    fn bus(&self) -> (u32, u32) {
        (self.bus.writes, self.bus.reads)
    }

    fn bus_reset(&mut self) {
        self.bus.writes = 0;
        self.bus.reads = 0;
    }
}
