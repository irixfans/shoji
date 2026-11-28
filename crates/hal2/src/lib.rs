//! HAL2, the audio chip of the Indy (IP24) and Indigo2 (IP22), and the HPC3 peripheral-bus DMA channel 0 that feeds its
//! codec A. [`Hal2`] is the chip and the channel: bring-up, the clock generators, one looping playback ring. [`Player`] is
//! the queue of buffers a wave driver gives it. Registers are 32-bit words at physical addresses, in the CPU's order
//! (HPC3 words are not byte-order sensitive); see the README for what each fact rests on.
#![no_std]

mod player;

pub use player::{Done, Format, Player, SLOTS};

use core::ptr::write_volatile;

use mmio::Io;

pub const HPC3: u64 = 0x1fb8_0000;
/// Bytes of the HPC3 block a driver maps: through the last PBUS PIO configuration word.
pub const WINDOW: u32 = 0x5e000;

const PBUS_BP: u64 = HPC3;
const PBUS_DP: u64 = HPC3 + 4;
const PBUS_CTRL: u64 = HPC3 + 0x1000;
/// Descriptor byte order, shared by every channel; the HAL sets it for a little-endian CPU and the driver only checks it.
const GIO_MISC: u64 = HPC3 + 0x30004;
const MISC_DES_LITTLE: u32 = 1 << 1;
const CFGDMA: u64 = HPC3 + 0x5c000;
const CFGPIO: u64 = HPC3 + 0x5d000;
const PIO: u64 = HPC3 + 0x58000;

const ISR: u64 = PIO + 0x10;
const REV: u64 = PIO + 0x20;
const IAR: u64 = PIO + 0x30;
const IDR: u64 = PIO + 0x40;
const VOL_RIGHT: u64 = PIO + 0x800;
const VOL_LEFT: u64 = PIO + 0x804;

const ISR_BUSY: u32 = 1;
const ISR_GLOBAL_RESET_N: u32 = 1 << 3;
const ISR_CODEC_RESET_N: u32 = 1 << 4;
const REV_ABSENT: u32 = 1 << 15;
const IAR_READ: u16 = 0x80;

const RELAY_C: u16 = 0x9100;
const DMA_PORT_EN: u16 = 0x9104;
const DMA_END: u16 = 0x9108;
const DMA_DRV: u16 = 0x910c;
const DAC_C1: u16 = 0x1404;
const DAC_C2: u16 = 0x1408;
const BRES_C1: u16 = 0x2104;
const BRES_C2: u16 = 0x2108;
const PORT_CODEC_TX: u16 = 1 << 3;

/// PBUS channel 0 carries codec A, and generator 1 clocks it (the two public drivers' choice; the generator is software's pick).
const CHANNEL: u16 = 0;
const GENERATOR: u16 = 1;
const STEREO: u16 = 2;

/// PBUS DMA control word (write layout).
const CTRL_LITTLE: u32 = 1 << 1;
const CTRL_ACT: u32 = 1 << 4;
const CTRL_ACT_LD: u32 = 1 << 5;
const CTRL_REAL_TIME: u32 = 1 << 6;
/// The shipped kernel driver's FIFO rows and highwater for channel 0.
const CTRL_FIFO: u32 = 8 << 24 | 1 << 16 | 16 << 8;

/// `cfgdma` word of channel 0: 16-bit device (the HPC3 specification, the shipped driver and the PROM) or 8-bit (Linux, NetBSD).
pub const CFGDMA_16BIT: u32 = 0x0824_8844;
pub const CFGDMA_8BIT: u32 = 0x0820_8844;
/// What the shipped driver and the PROM write to `cfgpio` of windows 0 (control) and 2 (volume).
const CFGPIO_CONTROL: u32 = 0x0004_8a45;
const CFGPIO_VOLUME: u32 = 0x0001_1289;

/// The masters' rates, `bres_c1` select 0 and 1.
const MASTERS: [u32; 2] = [48000, 44100];

pub const RATE_MIN: u32 = 4000;
pub const RATE_MAX: u32 = 48000;
/// The ring: sixteen 4 KiB blocks, one HPC3 descriptor each, looping, none with its interrupt bit set (the shipped driver
/// polls, and so does ours). Descriptors sit in a page before it.
pub const RING_BYTES: usize = 64 * 1024;
const BLOCK_BYTES: u32 = 4096;
const DESCS: usize = RING_BYTES / BLOCK_BYTES as usize;
const DESC_BYTES: u32 = 16;
/// What the common buffer holds: the descriptor page, then the ring. Page aligned.
pub const SHARED_BYTES: usize = 4096 + RING_BYTES;
pub const SHARED_ALIGN: usize = 4096;
/// Frames left unwritten ahead of the chip's read point, so a write never meets the block it is fetching.
const MARGIN: u32 = 256;

/// How a frame sits in the ring. The two are what the sources disagree on (README, "Unsure").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// Each sample a 32-bit word with the 16 bits at 23:8, left then right: 8 bytes a frame, `cfgdma` for a 16-bit device.
    Words,
    /// Interleaved 16-bit samples, left then right: 4 bytes a frame, `cfgdma` for an 8-bit device.
    Packed,
}

impl Layout {
    pub const fn frame_bytes(self) -> u32 {
        match self {
            Layout::Words => 8,
            Layout::Packed => 4,
        }
    }

    pub const fn cfgdma(self) -> u32 {
        match self {
            Layout::Words => CFGDMA_16BIT,
            Layout::Packed => CFGDMA_8BIT,
        }
    }
}

/// What the chip code needs beyond register access.
pub trait Bus: Io {
    fn stall_us(&mut self, us: u32);
}

/// The common buffer: `va` and `bus` name the same page-aligned memory of `SHARED_BYTES`, uncached.
#[derive(Clone, Copy)]
pub struct Block {
    pub va: *mut u8,
    pub bus: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    /// `rev` bit 15: no audio module.
    Absent,
    /// The busy flag stayed set.
    Stuck,
    /// A configuration word read back differently from what was written.
    Config,
}

/// How the output rate is made: master select, and the increment and modulus of the Bresenham generator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rate {
    pub master: u32,
    pub inc: u16,
    pub modulus: u16,
}

impl Rate {
    /// The generator's second word: increment low, `inc - modulus - 1` high.
    pub fn word(self) -> u32 {
        (self.inc.wrapping_sub(self.modulus).wrapping_sub(1) as u32) << 16 | self.inc as u32
    }

    pub fn hz(self) -> u32 {
        (self.master as u64 * self.inc as u64 / self.modulus as u64) as u32
    }

    /// `rate / master` reduced to two 16-bit numbers, as the shipped driver does it; the 44.1 kHz master first when its
    /// remainder is smaller (Linux's pick). `None` when the rate is out of range or neither master reaches it exactly.
    pub fn for_hz(hz: u32) -> Option<Rate> {
        if !(RATE_MIN..=RATE_MAX).contains(&hz) {
            return None;
        }
        let order = if 44100 % hz < 48000 % hz { [1, 0] } else { [0, 1] };
        order.into_iter().find_map(|i| {
            let m = MASTERS[i];
            let g = gcd(m, hz);
            let (inc, modulus) = (hz / g, m / g);
            (inc <= modulus && modulus <= 0xffff).then_some(Rate { master: m, inc: inc as u16, modulus: modulus as u16 })
        })
    }
}

fn scale(s: i16, v: u32) -> i16 {
    let f = (v >> 16) as i32;
    if f == 0 { 0 } else { ((s as i32 * (f + 1)) >> 16) as i16 }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

pub struct Hal2<B: Bus> {
    io: B,
    blk: Block,
    layout: Layout,
    volume: (u32, u32),
    /// A busy wait ran out; nothing the chip did after it is trusted.
    fault: bool,
}

impl<B: Bus> Hal2<B> {
    pub fn new(io: B, blk: Block, layout: Layout) -> Self {
        Hal2 { io, blk, layout, volume: (u32::MAX, u32::MAX), fault: false }
    }

    pub fn bus(&mut self) -> &mut B {
        &mut self.io
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn faulted(&self) -> bool {
        self.fault
    }

    // ---- indirect registers ----

    fn wait_idle(&mut self) -> bool {
        for _ in 0..20_000 {
            if self.io.read32(ISR) & ISR_BUSY == 0 {
                return true;
            }
            self.io.stall_us(1);
        }
        self.fault = true;
        false
    }

    fn ind_write(&mut self, addr: u16, lo: u16, hi: u16) {
        for (i, v) in [lo, hi, 0, 0].into_iter().enumerate() {
            self.io.write32(IDR + 0x10 * i as u64, v as u32);
        }
        self.io.write32(IAR, addr as u32);
        self.wait_idle();
    }

    /// The low and high words of an indirect register (the high one is only meaningful for a 32-bit register).
    fn ind_read(&mut self, addr: u16) -> (u16, u16) {
        self.io.write32(IAR, (addr | IAR_READ) as u32);
        self.wait_idle();
        (self.io.read32(IDR) as u16, self.io.read32(IDR + 0x10) as u16)
    }

    fn port_enable(&mut self, on: bool) {
        let (v, _) = self.ind_read(DMA_PORT_EN);
        self.ind_write(DMA_PORT_EN, if on { v | PORT_CODEC_TX } else { v & !PORT_CODEC_TX }, 0);
    }

    // ---- bring-up ----

    /// Resets the chip and codec, writes the PBUS configuration of channel 0 and the control window, unmutes the DAC and
    /// returns `rev` (board, chip major and minor). The output is left at full volume, stopped, at 48 kHz stereo.
    pub fn init(&mut self) -> Result<u16, InitError> {
        let rev = self.io.read32(REV);
        if rev & REV_ABSENT != 0 {
            return Err(InitError::Absent);
        }
        // the field diagnostic's reset: both lines low for 990 us, then released and given 70 us
        self.io.write32(ISR, 0);
        self.io.stall_us(990);
        self.io.write32(ISR, ISR_GLOBAL_RESET_N | ISR_CODEC_RESET_N);
        self.io.stall_us(70);

        for (reg, v) in [(CFGPIO, CFGPIO_CONTROL), (CFGPIO + 0x200, CFGPIO_VOLUME), (CFGDMA, self.layout.cfgdma())] {
            self.io.write32(reg, v);
            self.io.sync();
            if self.io.read32(reg) != v {
                return Err(InitError::Config);
            }
        }
        self.ind_write(RELAY_C, 1, 0);
        self.ind_write(DMA_PORT_EN, 0, 0);
        self.ind_write(DMA_END, 0, 0);
        self.ind_write(DMA_DRV, 0, 0);
        // attenuation 0 on both sides, digital outputs and mute clear
        self.ind_write(DAC_C2, 0, 0);
        self.ind_write(DAC_C1, CHANNEL | GENERATOR << 3 | STEREO << 8, 0);
        if self.fault {
            return Err(InitError::Stuck);
        }
        self.set_rate(RATE_MAX);
        // the registers' scale is unknown, so they stay at full and the volume is applied to the samples
        self.io.write32(VOL_LEFT, 0xff);
        self.io.write32(VOL_RIGHT, 0xff);
        self.volume = (u32::MAX, u32::MAX);
        Ok(rev as u16)
    }

    /// Whether the HAL set the descriptor byte order for a little-endian CPU, which the descriptors here assume.
    pub fn descriptors_little(&mut self) -> bool {
        self.io.read32(GIO_MISC) & MISC_DES_LITTLE != 0
    }

    pub fn rate_ok(hz: u32) -> bool {
        Rate::for_hz(hz).is_some()
    }

    /// Programs generator 1 for `hz`: stopped, master selected, then the new increment and modulus (the shipped driver's order).
    pub fn set_rate(&mut self, hz: u32) -> bool {
        let Some(r) = Rate::for_hz(hz) else { return false };
        self.ind_write(BRES_C2, 0, 0xffff);
        self.ind_write(BRES_C1, (MASTERS[0] != r.master) as u16, 0);
        let w = r.word();
        self.ind_write(BRES_C2, w as u16, (w >> 16) as u16);
        true
    }

    /// Output level, 32-bit a side as the wave driver interface gives it (0xffffffff is full scale), applied to each sample
    /// `put` writes: (high word + 1) / 65536.
    pub fn set_volume(&mut self, left: u32, right: u32) {
        self.volume = (left, right);
    }

    pub fn volume(&self) -> (u32, u32) {
        self.volume
    }

    // ---- the ring and its channel ----

    pub fn ring_frames(&self) -> u32 {
        RING_BYTES as u32 / self.layout.frame_bytes()
    }

    /// Frames a writer may have ahead of the chip's read point.
    pub fn capacity(&self) -> u32 {
        self.ring_frames() - MARGIN
    }

    fn ring_at(&self, byte: usize) -> *mut u32 {
        unsafe { self.blk.va.add(4096 + byte).cast::<u32>() }
    }

    /// One stereo frame at ring frame `at`.
    pub fn put(&mut self, at: u32, left: i16, right: i16) {
        let (left, right) = (scale(left, self.volume.0), scale(right, self.volume.1));
        let off = (at % self.ring_frames()) as usize * self.layout.frame_bytes() as usize;
        unsafe {
            match self.layout {
                Layout::Words => {
                    write_volatile(self.ring_at(off), ((left as i32) << 8) as u32);
                    write_volatile(self.ring_at(off + 4), ((right as i32) << 8) as u32);
                }
                Layout::Packed => write_volatile(self.ring_at(off), (right as u16 as u32) << 16 | left as u16 as u32),
            }
        }
    }

    /// Silence over `n` frames from ring frame `at`.
    pub fn zero(&mut self, at: u32, n: u32) {
        for i in 0..n {
            self.put(at.wrapping_add(i), 0, 0);
        }
    }

    /// The ring frame the channel has fetched up to, from its buffer pointer; `None` when the pointer is outside the ring.
    pub fn read_point(&mut self) -> Option<u32> {
        let bp = self.io.read32(PBUS_BP);
        let off = bp.wrapping_sub(self.blk.bus + 4096);
        (off < RING_BYTES as u32).then(|| off / self.layout.frame_bytes())
    }

    fn write_descriptors(&mut self) {
        let (ring, descs) = (self.blk.bus + 4096, self.blk.bus);
        for i in 0..DESCS as u32 {
            let d = self.blk.va.cast::<u32>();
            let at = (i * DESC_BYTES / 4) as usize;
            unsafe {
                write_volatile(d.add(at), ring + i * BLOCK_BYTES);
                write_volatile(d.add(at + 1), BLOCK_BYTES);
                write_volatile(d.add(at + 2), descs + (i + 1) % DESCS as u32 * DESC_BYTES);
                write_volatile(d.add(at + 3), 0);
            }
        }
    }

    /// Starts the ring looping from its first block (the ring's content is the caller's): the PBUS channel is stopped, the
    /// codec's port disabled, the descriptors written, the channel started and the port enabled, in NetBSD's order.
    pub fn start(&mut self) {
        self.io.write32(PBUS_CTRL, CTRL_ACT_LD);
        self.port_enable(false);
        self.write_descriptors();
        self.ind_write(DMA_DRV, 1 << CHANNEL, 0);
        self.io.write32(PBUS_DP, self.blk.bus);
        self.io.sync();
        // the channel's byte order follows the CPU (HPC3: a driver sets it to its CPU's order); the port's own bit stays clear
        self.io.write32(PBUS_CTRL, CTRL_REAL_TIME | CTRL_ACT_LD | CTRL_ACT | CTRL_LITTLE | CTRL_FIFO);
        // the buffer pointer still shows the last run until the channel has loaded its first descriptor
        for _ in 0..2000 {
            if matches!(self.read_point(), Some(f) if f < 64) {
                break;
            }
            self.io.stall_us(5);
        }
        self.port_enable(true);
    }


    /// Stops the channel and the codec's port.
    pub fn stop(&mut self) {
        self.io.write32(PBUS_CTRL, CTRL_ACT_LD);
        self.port_enable(false);
    }
}

#[cfg(test)]
mod tests;
