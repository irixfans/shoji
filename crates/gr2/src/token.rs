//! Encoders for the console token set that `COLOR` and `RECTI2D` need. A token is a store whose address is
//! the command (slot = offset bits 10:2); the stored word is its first operand and the rest go to the data
//! port. Operand layouts are the PROM routines' as the gr2 pipeline page reads them.
use gr2_defs::hq2::fifo_window;

pub const COLOR_SLOT: u32 = 402;
pub const RECTI2D_SLOT: u32 = 405;

/// A slot's address inside the board window.
pub const fn slot_addr(slot: u32) -> u64 {
    fifo_window::OFFSET + slot as u64 * 4
}

/// The kernel image's and the X server's data port (slot 479). The PROM image's is slot 0, which the
/// start does not use.
pub const DATA_PORT: u64 = fifo_window::OFFSET + 0x77c;

/// The longest command encoded here, in words.
pub const MAX_WORDS: usize = 4;

/// One command: `words[0]` goes to the token's address, the rest to the data port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cmd {
    addr: u64,
    n: u8,
    w: [u32; MAX_WORDS],
}

impl Cmd {
    pub const NONE: Cmd = Cmd { addr: 0, n: 0, w: [0; MAX_WORDS] };

    pub const fn addr(&self) -> u64 {
        self.addr
    }

    pub fn words(&self) -> &[u32] {
        &self.w[..self.n as usize]
    }

    pub const fn len(&self) -> usize {
        self.n as usize
    }
}

/// `COLOR`: the pixel value later drawing uses (its meaning as an index is inferred).
pub const fn color(pixel: u8) -> Cmd {
    Cmd { addr: slot_addr(COLOR_SLOT), n: 1, w: [pixel as u32, 0, 0, 0] }
}

/// `RECTI2D`: the box from (`x1`, `y1`) to (`x2`, `y2`), both corners drawn (the PROM clears with
/// width - 1 and height - 1), y from the top of the screen. The inclusive corner and the top origin are inferred.
pub const fn recti2d(x1: u16, y1: u16, x2: u16, y2: u16) -> Cmd {
    Cmd { addr: slot_addr(RECTI2D_SLOT), n: 4, w: [x1 as u32, y1 as u32, x2 as u32, y2 as u32] }
}
