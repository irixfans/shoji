//! The RAD1 audio ASIC (PCI `10a9:0005`), from the chips register contract for `rad1` and the Linux and BSD facts it cites
//! (see the README for what each settles). [`Chip`] is the part of the board a wave driver needs: start-up for board 12 (the
//! Octane's), board 7 (the Origin 2000's MediaIO) and board 13 (the PCI Digital Audio Board, which has no analog part, so its AES3
//! output plays and its AES3 input records), the output and input rings, a clock generator and the engine's position. [`Player`] is the queue of buffers a
//! wave driver feeds the ring with. The chip raises no interrupt, so both are driven from a timer.
#![no_std]

mod player;
mod record;
mod resources;
mod scan;

pub use player::{Done, Format, Player, SLOTS};
pub use record::Recorder;
pub use resources::{assign_bar0, memory_bar, ring_fits, STATUS_INVALID_PARAMETER};
pub use scan::{find_on_buses, MAX_BUSES, SLOTS_PER_BUS};

use core::ptr::write_volatile;
use mmio::Io;

pub const VENDOR: u16 = 0x10a9;
pub const DEVICE: u16 = 0x0005;
/// BAR0 bytes the shipped drivers map.
pub const BAR0_BYTES: u32 = 0x2000;

/// The analog output ring: 8192 frames of two 32-bit words, 64 KiB (186 ms at 44.1 kHz). It is as long as the position counter
/// lets an overrun be seen: the counter wraps at 16384 frames, so a refill later than that cannot be measured, and a ring of that
/// length or more would leave no refill late enough to pass the write point and still be counted.
pub const RING_FRAMES: u32 = 8192;
pub const RING_BYTES: usize = RING_FRAMES as usize * 8;
/// The longest input ring (analog, or AES3 on board 13), after the output ring: 16 KiB, 46 ms at 44.1 kHz.
pub const IN_RING_FRAMES: u32 = 2048;
pub const IN_RING_BYTES: usize = IN_RING_FRAMES as usize * 8;
const IN_AT: usize = RING_BYTES;
/// A status slot for the start-up probe sits after the rings in the same allocation.
pub const SLOT_BYTES: usize = 0x80;
const SLOT_AT: usize = RING_BYTES + IN_RING_BYTES;
pub const DMA_BYTES: usize = SLOT_AT + SLOT_BYTES;

/// Output rates reached by dividing a 176.4 kHz or 192 kHz master by an eight-bit divisor.
pub const RATE_MIN: u32 = 8000;
/// The rate the player starts with, programmed before the first format arrives.
pub const START_RATE: u32 = 44100;
pub const RATE_MAX: u32 = 48000;

mod reg {
    pub const POS_AES_IN_A: u64 = 0x0c;
    pub const POS_ANALOG_IN_A: u64 = 0x14;
    pub const POS_AES_OUT_A: u64 = 0x24;
    pub const POS_ANALOG_OUT_A: u64 = 0x2c;
    pub const ADAT_IN_CTRL: u64 = 0x44;
    pub const AES_IN_CTRL: u64 = 0x48;
    pub const ANALOG_IN_CTRL: u64 = 0x4c;
    pub const ADAT_OUT_CTRL: u64 = 0x50;
    pub const AES_OUT_CTRL: u64 = 0x54;
    pub const ANALOG_OUT_CTRL: u64 = 0x58;
    pub const STATUS_CTRL: u64 = 0x5c;
    pub const OUTPUT_MISC: u64 = 0x70;
    pub const CONFIG_74: u64 = 0x74;
    pub const CONFIG_78: u64 = 0x78;
    pub const GAIN: u64 = 0x7c;
    pub const CENTRAL_CTRL: u64 = 0x80;
    pub const MODE_84: u64 = 0x84;
    pub const GPIO_RELAY: u64 = 0x88;
    pub const GPIO_DATA: u64 = 0x8c;
    pub const ANALOG_OUT_MODE: u64 = 0x90;
    pub const CLOCKGEN_LOAD: u64 = 0xa0;
    pub const CLOCKGEN_FRAC: u64 = 0xa4;
    /// Master select of generator n is `CLOCKGEN_MASTER - 4 * n`.
    pub const CLOCKGEN_MASTER: u64 = 0xb4;
    pub const CONFIG_B8: u64 = 0xb8;
    pub const CONFIG_BC: u64 = 0xbc;
    /// Descriptor RAM entry 0, the analog input's link.
    pub const DESC_ENTRY_0: u64 = 0x400;
    /// Descriptor RAM entry 2, the AES3 input's link.
    pub const DESC_ENTRY_2: u64 = 0x418;
    pub const WORK_AES_IN_LO: u64 = 0x4c8;
    pub const WORK_AES_IN_CTRL: u64 = 0x4cc;
    pub const WORK_AES_IN_HI: u64 = 0x50c;
    pub const WORK_ANALOG_IN_LO: u64 = 0x4d0;
    pub const WORK_ANALOG_IN_CTRL: u64 = 0x4d4;
    pub const WORK_ANALOG_IN_HI: u64 = 0x510;
    /// Descriptor RAM entry 1 (entries are 12 bytes from 0x400): where the analog output's control word links to.
    pub const DESC_ENTRY_1: u64 = 0x40c;
    /// Descriptor RAM entry 3, the AES3 output's link.
    pub const DESC_ENTRY_3: u64 = 0x424;
    pub const WORK_AES_OUT_LO: u64 = 0x4f0;
    pub const WORK_AES_OUT_CTRL: u64 = 0x4f4;
    pub const WORK_AES_OUT_HI: u64 = 0x520;
    pub const WORK_ANALOG_OUT_LO: u64 = 0x4f8;
    pub const WORK_ANALOG_OUT_CTRL: u64 = 0x4fc;
    pub const STATUS_LO: u64 = 0x500;
    pub const STATUS_LIMIT: u64 = 0x504;
    pub const WORK_ANALOG_OUT_HI: u64 = 0x524;
    pub const STATUS_HI: u64 = 0x528;
    /// The status ring's second descriptor set, which the driver writes the same as the first.
    pub const STATUS_B_LO: u64 = 0x4b4;
    pub const STATUS_B_HI: u64 = 0x4b8;
    pub const STATUS_B_LIMIT: u64 = 0x4bc;
}

const OUT_IDLE: u32 = 0x2000_0000;
const OUT_RUN: u32 = 0x2000_0001;
const STATUS_ONE_SHOT: u32 = 0x4_0001;
const STATUS_ONE_SHOT_LIMIT: u32 = 0xffff_fffc;
const SLOT_DONE: usize = 0x7c;
const DONE_BIT: u32 = 1 << 31;

/// The output channel a board plays through: the analog output where there is one, else the AES3 output. A channel's type
/// is also its descriptor RAM entry, and its clock generator is the one its control word's bit 28 + n names.
struct Out {
    tag: u32,
    gen: u32,
    ctrl: u64,
    idle: u32,
    run: u32,
    pos: u64,
    /// The working descriptor's low, control and high words, and the descriptor RAM entry it links to.
    work: (u64, u64, u64),
    entry: u64,
}

const ANALOG_OUT: Out = Out {
    tag: 1, gen: 1, ctrl: reg::ANALOG_OUT_CTRL, idle: OUT_IDLE, run: OUT_RUN, pos: reg::POS_ANALOG_OUT_A,
    work: (reg::WORK_ANALOG_OUT_LO, reg::WORK_ANALOG_OUT_CTRL, reg::WORK_ANALOG_OUT_HI), entry: reg::DESC_ENTRY_1,
};

// bit 30 of the control word picks clock generator 2, which the public Linux driver pairs with 0x40000000
const AES_OUT: Out = Out {
    tag: 3, gen: 2, ctrl: reg::AES_OUT_CTRL, idle: 0x4000_0000, run: 0x4000_0001, pos: reg::POS_AES_OUT_A,
    work: (reg::WORK_AES_OUT_LO, reg::WORK_AES_OUT_CTRL, reg::WORK_AES_OUT_HI), entry: reg::DESC_ENTRY_3,
};

/// The input channel a board records through, as `Out` is for output: the analog input where there is one, else the AES3 input.
struct In {
    tag: u32,
    ctrl: u64,
    pos: u64,
    work: (u64, u64, u64),
    entry: u64,
}

const ANALOG_IN: In = In {
    tag: 0, ctrl: reg::ANALOG_IN_CTRL, pos: reg::POS_ANALOG_IN_A,
    work: (reg::WORK_ANALOG_IN_LO, reg::WORK_ANALOG_IN_CTRL, reg::WORK_ANALOG_IN_HI), entry: reg::DESC_ENTRY_0,
};

const AES_IN: In = In {
    tag: 2, ctrl: reg::AES_IN_CTRL, pos: reg::POS_AES_IN_A,
    work: (reg::WORK_AES_IN_LO, reg::WORK_AES_IN_CTRL, reg::WORK_AES_IN_HI), entry: reg::DESC_ENTRY_2,
};

/// What the chip code needs beyond register access.
pub trait Bus: Io {
    fn stall_us(&mut self, us: u32);
}

/// The board number in the high nibble of the PCI revision byte (`hinv` prints it as "RAD revision 12.0").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Board {
    /// The Origin 2000 and Onyx2 MediaIO daughtercard.
    MediaIo = 7,
    /// The Octane and Octane2 base board.
    Octane = 12,
    /// The PCI Digital Audio Board: no analog section.
    Pci = 13,
}

impl Board {
    pub fn from_revision(rev: u8) -> Option<Board> {
        match rev >> 4 {
            7 => Some(Board::MediaIo),
            12 => Some(Board::Octane),
            13 => Some(Board::Pci),
            _ => None,
        }
    }

    /// A late 10 ms timer must not lap the input ring. The QEMU model takes only 4 KiB for the Octane's.
    pub fn in_ring_frames(self) -> u32 {
        if self == Board::Octane { 512 } else { IN_RING_FRAMES }
    }

    pub fn has_analog(self) -> bool {
        self != Board::Pci
    }

    /// Whether the board plays `hz` at that rate. The PCI board's AES3 output is only known to run at 44.1 kHz (the model fixes it;
    /// no source says how its generator 2 is set for others), so it takes no other rate.
    pub fn rate_ok(self, hz: u32) -> bool {
        match self {
            Board::Pci => hz == START_RATE,
            _ => rate_words(hz, 1).is_some(), // every generator divides alike
        }
    }

    /// The `WAVEOUTCAPS` and `WAVEINCAPS` format bits for the rates `rate_ok` accepts: 11.025, 22.05 and 44.1 kHz groups, or 44.1 kHz alone.
    pub fn caps_formats(self) -> u32 {
        if self == Board::Pci { 0xf00 } else { 0xfff }
    }
}

/// How the engine's own DMA writes appear to the CPU: as native words, or with the bytes of each reversed. Sample words go
/// into the ring the same way round.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lanes {
    Native,
    Reversed,
}

/// The DMA memory: `va` and `bus` name the same `DMA_BYTES` of uncached memory, page aligned.
#[derive(Clone, Copy)]
pub struct Dma {
    pub va: *mut u8,
    pub bus: u32,
}

pub struct Chip<B: Bus> {
    io: B,
    board: Board,
    dma: Dma,
    lanes: Lanes,
    out: &'static Out,
    inp: &'static In,
    /// The position counter at the last look, and the frames counted since `begin`.
    last: u32,
    total: u64,
    /// The same for the input, since `begin_in`.
    in_last: u32,
    in_total: u64,
}

/// The descriptor control word of a ring: the channel type in bits 6:3 (also the entry the ring links to, so it loops on
/// itself) and the length as a negative count of 128-byte units from bit 7.
pub const fn desc_ctrl(tag: u32, bytes: u32) -> u32 {
    (0u32.wrapping_sub(bytes / 128) << 7) | (tag & 0xf) << 3
}

/// The clock generator `gen`'s programming for `hz`, which only exact divisions of a master reach: which master (0 is the 176.4 kHz
/// crystal, 1 the 192 kHz one) and the load word with the divisor less one in the low byte. The fraction word then says no
/// remainder over a denominator of one. Fractional rates are not tried: no source says what the generator does with them.
pub fn rate_words(hz: u32, gen: u32) -> Option<(u32, u32)> {
    if !(RATE_MIN..=RATE_MAX).contains(&hz) {
        return None;
    }
    let (sel, master) = if 176_400 % hz == 0 { (0, 176_400) } else if 192_000 % hz == 0 { (1, 192_000) } else { return None };
    let div = master / hz;
    // bits 10:9 are what both public drivers write for a divisor with no remainder
    (div <= 256).then_some((sel, 1 << (28 + gen) | 0x600 | (div - 1)))
}

impl<B: Bus> Chip<B> {
    pub fn new(io: B, board: Board, dma: Dma) -> Self {
        let (out, inp) = if board.has_analog() { (&ANALOG_OUT, &ANALOG_IN) } else { (&AES_OUT, &AES_IN) };
        Chip { io, board, dma, lanes: Lanes::Native, out, inp, last: 0, total: 0, in_last: 0, in_total: 0 }
    }

    pub fn bus(&mut self) -> &mut B {
        &mut self.io
    }

    pub fn board(&self) -> Board {
        self.board
    }

    pub fn lanes(&self) -> Lanes {
        self.lanes
    }

    fn wr(&mut self, r: u64, v: u32) {
        self.io.write32(r, v)
    }

    fn rd(&mut self, r: u64) -> u32 {
        self.io.read32(r)
    }

    /// The driver's start-up writes for board 12 or 7, in the order the chips page lists them, ending with the relay and DAC mute
    /// release. Board 7 differs in the analog input word and a write of zero to `0x84`; its video-clock mux word is left alone,
    /// since audio does not use it. Board 13 (no analog part) has its own, shorter list. The status ring and the UST counter are
    /// left off: the driver needs neither.
    pub fn init(&mut self) {
        // block resets held, then released in steps
        for v in [0xffff_ffff, 0xffe3_cffe, 0xffe3_c0fe, 0xffe2_4070, 0xffe2_0000] {
            self.wr(reg::CENTRAL_CTRL, v);
            self.io.stall_us(1000);
        }
        self.wr(reg::CONFIG_74, 0x0800_0010);
        self.wr(reg::CONFIG_78, 0x00fa_c688);
        self.wr(reg::CONFIG_B8, 0x9fff_ffff);
        self.wr(reg::CONFIG_BC, 0x9fff_ffff);
        self.wr(reg::CLOCKGEN_LOAD, 0x0200_0001);
        self.wr(reg::ADAT_IN_CTRL, 0xa000_0008);
        self.wr(reg::AES_IN_CTRL, 0x10);
        match self.board {
            Board::Pci => {
                // chips: boards 7 and 13 share the analog input word; 13 writes 0 to the AES3 output control and
                // 0x20000000 to the ADAT output's, has no analog output to idle and takes no gain (0x7c is a video-clock word there)
                self.wr(reg::ANALOG_IN_CTRL, 0x0500_0000);
                self.wr(reg::ADAT_OUT_CTRL, 0x2000_0000);
                self.wr(reg::AES_OUT_CTRL, 0);
                self.wr(reg::OUTPUT_MISC, 0x1500);
                for r in [reg::MODE_84, reg::GPIO_RELAY, reg::GPIO_DATA, reg::ANALOG_OUT_MODE] {
                    self.wr(r, 0);
                }
            }
            board => {
                let analog_in = if board == Board::MediaIo { 0x0500_0000 } else { 0x0300_0000 };
                self.wr(reg::ANALOG_IN_CTRL, analog_in);
                self.wr(reg::ADAT_OUT_CTRL, 0x6000_0000);
                self.wr(reg::AES_OUT_CTRL, 0x4000_0000);
                self.wr(reg::ANALOG_OUT_CTRL, OUT_IDLE);
                self.wr(reg::OUTPUT_MISC, 0x1500);
                self.wr(reg::GAIN, 0xd6d6_d6d6);
                self.wr(reg::GPIO_DATA, 2);
                self.wr(reg::ANALOG_OUT_MODE, 2);
                self.wr(reg::GPIO_RELAY, 3);
                if board == Board::MediaIo {
                    self.wr(reg::MODE_84, 0);
                }
            }
        }
    }

    fn slot(&self) -> *mut u32 {
        unsafe { self.dma.va.add(SLOT_AT).cast::<u32>() }
    }

    /// One one-shot status transfer into the slot after the ring, to see which way round the engine's own DMA writes land:
    /// the done word is `0x80080000` as the engine means it, so a CPU load that finds bit 31 set has native lanes and one that
    /// finds it only after reversing the bytes has reversed lanes. `None` when nothing arrives.
    pub fn probe_lanes(&mut self) -> Option<Lanes> {
        let (lo, slot) = (self.dma.bus + SLOT_AT as u32, self.slot());
        for i in 0..SLOT_BYTES / 4 {
            unsafe { write_volatile(slot.add(i), 0) };
        }
        for (a, v) in [
            (reg::STATUS_LO, lo), (reg::STATUS_HI, 0), (reg::STATUS_LIMIT, STATUS_ONE_SHOT_LIMIT),
            (reg::STATUS_B_LO, lo), (reg::STATUS_B_HI, 0), (reg::STATUS_B_LIMIT, STATUS_ONE_SHOT_LIMIT),
        ] {
            self.wr(a, v);
        }
        self.wr(reg::STATUS_CTRL, STATUS_ONE_SHOT);
        for _ in 0..100 {
            let w = unsafe { core::ptr::read_volatile(slot.add(SLOT_DONE / 4)) };
            if w != 0 {
                let (n, r) = (w & DONE_BIT != 0, w.swap_bytes() & DONE_BIT != 0);
                return match (n, r) {
                    (true, false) => Some(Lanes::Native),
                    (false, true) => Some(Lanes::Reversed),
                    _ => None,
                };
            }
            self.io.stall_us(5);
        }
        None
    }

    pub fn set_lanes(&mut self, lanes: Lanes) {
        self.lanes = lanes;
    }

    /// Programs the output's clock generator (1 for the analog output, 2 for the AES3 output) for `hz`; false when it cannot be reached.
    pub fn set_rate(&mut self, hz: u32) -> bool {
        let gen = self.out.gen;
        let Some((sel, load)) = rate_words(hz, gen) else { return false };
        self.wr(reg::CENTRAL_CTRL, 0xffe2_0000 | 0x100 << gen);
        self.wr(reg::CLOCKGEN_FRAC, 0xffff);
        self.wr(reg::CLOCKGEN_MASTER - 4 * gen as u64, sel);
        self.wr(reg::CLOCKGEN_LOAD, load);
        self.wr(reg::CENTRAL_CTRL, 0xffe2_0000);
        true
    }

    /// One stereo frame into the ring at stream index `i`, a 16-bit sample as the low 24 bits of a word with the sign
    /// extended, left first.
    pub fn put_frame(&mut self, i: u64, left: i16, right: i16) {
        let word = |s: i16| {
            let w = ((s as i32) << 8) as u32;
            if self.lanes == Lanes::Reversed { w.swap_bytes() } else { w }
        };
        let at = (i % RING_FRAMES as u64) as usize * 2;
        let ring = self.dma.va.cast::<u32>();
        unsafe {
            write_volatile(ring.add(at), word(left));
            write_volatile(ring.add(at + 1), word(right));
        }
    }

    fn position(&mut self) -> u32 {
        self.rd(self.out.pos) >> 18
    }

    /// Points the output at the ring and starts it. The count of frames played starts at zero with the ring's first frame.
    pub fn begin(&mut self) {
        self.last = self.position();
        self.total = 0;
        let ctrl = desc_ctrl(self.out.tag, RING_BYTES as u32);
        let (lo, c, hi) = self.out.work;
        for (lo, hi, c) in [(lo, hi, c), (self.out.entry, self.out.entry + 4, self.out.entry + 8)] {
            let bus = self.dma.bus;
            self.wr(lo, bus);
            self.wr(hi, 0);
            self.wr(c, ctrl);
        }
        self.wr(self.out.ctrl, self.out.run);
        // the shipped driver waits up to 500 us for the position to move before it believes the engine runs
        for _ in 0..50 {
            self.io.stall_us(10);
            if self.position() != self.last {
                break;
            }
        }
        // a count that restarted at zero would otherwise be measured from the old stream's last value
        self.last = self.position();
    }

    /// Stops the output, reading the control register back twice as the shipped driver does.
    pub fn end(&mut self) {
        self.wr(self.out.ctrl, self.out.idle);
        self.rd(self.out.ctrl);
        self.rd(self.out.ctrl);
    }

    /// The input's control word with its enable clear: the start-up value, which carries bits the driver never changes.
    fn in_idle(&self) -> u32 {
        match self.board {
            Board::Octane => 0x0300_0000,
            Board::MediaIo => 0x0500_0000,
            Board::Pci => 0x10,
        }
    }

    fn in_position(&mut self) -> u32 {
        self.rd(self.inp.pos) >> 18
    }

    /// Makes the input record at `hz`. The analog input follows the output's clock generator; the AES3 input follows its source, which the
    /// driver cannot read (the received-rate code is in the status ring, never started), so it takes the one rate the model's source runs at.
    pub fn set_in_rate(&mut self, hz: u32) -> bool {
        self.board.rate_ok(hz) && (!self.board.has_analog() || self.set_rate(hz))
    }

    /// Points the input at its ring and starts it. The frame count starts at zero with the ring's first frame.
    pub fn begin_in(&mut self) {
        self.in_last = self.in_position();
        self.in_total = 0;
        let ctrl = desc_ctrl(self.inp.tag, self.board.in_ring_frames() * 8);
        let bus = self.dma.bus + IN_AT as u32;
        let (lo, c, hi) = self.inp.work;
        let entry = self.inp.entry;
        for (lo, hi, c) in [(lo, hi, c), (entry, entry + 4, entry + 8)] {
            self.wr(lo, bus);
            self.wr(hi, 0);
            self.wr(c, ctrl);
        }
        self.wr(self.inp.ctrl, self.in_idle() | 1);
        for _ in 0..50 {
            self.io.stall_us(10);
            if self.in_position() != self.in_last {
                break;
            }
        }
    }

    pub fn end_in(&mut self) {
        self.wr(self.inp.ctrl, self.in_idle());
        self.rd(self.inp.ctrl);
    }

    /// Frames the engine has stored since `begin_in`: the 14-bit counter unwrapped, so it must be read at least every 16384 frames.
    pub fn frames_recorded(&mut self) -> u64 {
        let p = self.in_position();
        self.in_total += (p.wrapping_sub(self.in_last) & 0x3fff) as u64;
        self.in_last = p;
        self.in_total
    }

    /// The frame the engine stored at stream index `i`: a 24-bit sample in each word, left first, of which the top 16 bits are kept.
    pub fn get_frame(&mut self, i: u64) -> (i16, i16) {
        let at = (i % self.board.in_ring_frames() as u64) as usize * 2;
        let ring = unsafe { self.dma.va.add(IN_AT).cast::<u32>() };
        let sample = |w: u32| {
            let w = if self.lanes == Lanes::Reversed { w.swap_bytes() } else { w };
            (w >> 8) as u16 as i16
        };
        unsafe { (sample(core::ptr::read_volatile(ring.add(at))), sample(core::ptr::read_volatile(ring.add(at + 1)))) }
    }

    /// Frames the engine has played since `begin`: the 14-bit counter unwrapped, so it must be read at least every 16384 frames.
    pub fn frames_played(&mut self) -> u64 {
        let p = self.position();
        self.total += (p.wrapping_sub(self.last) & 0x3fff) as u64;
        self.last = p;
        self.total
    }
}

#[cfg(test)]
mod tests;
