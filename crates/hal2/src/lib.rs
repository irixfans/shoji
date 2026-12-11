//! HAL2, the audio chip of the Indy (IP24) and Indigo2 (IP22), and the HPC3 peripheral-bus DMA channel 0 that feeds its
//! codec A, and channel 1 that carries codec B's input. [`Hal2`] is the chip and the channels: bring-up, the clock generators,
//! one looping playback ring and one looping record ring. [`Player`] is the queue of buffers a wave-out driver gives it and
//! [`Recorder`] the queue a wave-in driver gets filled. Registers are 32-bit words at physical addresses, in the CPU's order
//! (HPC3 words are not byte-order sensitive); see the README for what each fact rests on.
#![no_std]

mod player;
mod record;

pub use player::{Done, Format, Player, SLOTS};
pub use record::Recorder;

use core::ptr::{read_volatile, write_volatile};

use mmio::Io;

pub const HPC3: u64 = 0x1fb8_0000;
/// Bytes of the HPC3 block a driver maps: through the last PBUS PIO configuration word.
pub const WINDOW: u32 = 0x5e000;

const PBUS_BP: u64 = HPC3;
const PBUS_DP: u64 = HPC3 + 4;
const PBUS_CTRL: u64 = HPC3 + 0x1000;
/// PBUS channel 1, which carries codec B (the ADC): the channels sit 0x2000 apart.
const REC_BP: u64 = HPC3 + 0x2000;
const REC_DP: u64 = HPC3 + 0x2004;
const REC_CTRL: u64 = HPC3 + 0x3000;
/// Descriptor byte order, shared by every channel; the HAL sets it for a little-endian CPU and the driver only checks it.
const GIO_MISC: u64 = HPC3 + 0x30004;
const MISC_DES_LITTLE: u32 = 1 << 1;
const CFGDMA: u64 = HPC3 + 0x5c000;
const CFGDMA_REC: u64 = CFGDMA + 0x200;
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
const ADC_C1: u16 = 0x1504;
const ADC_C2: u16 = 0x1508;
/// Generator 1's pair; generator n is at +0x100 (n - 1).
const BRES_C1: u16 = 0x2104;
const BRES_C2: u16 = 0x2108;
const BRES_STRIDE: u16 = 0x100;
const PORT_CODEC_RX: u16 = 1 << 4;
const PORT_CODEC_TX: u16 = 1 << 3;

/// PBUS channel 0 carries codec A, and generator 1 clocks it (the two public drivers' choice; the generator is software's pick).
const CHANNEL: u16 = 0;
const GENERATOR: u16 = 1;
const STEREO: u16 = 2;
/// Codec B on PBUS channel 1, clocked by generator 2 so a recording keeps its own rate beside a playing stream (the shipped
/// kernel driver gives the ADC a generator of its own, and Linux the same one).
const REC_CHANNEL: u16 = 1;
const REC_GENERATOR: u16 = 2;

/// PBUS DMA control word (write layout).
const CTRL_RECEIVE: u32 = 1 << 2;
const CTRL_LITTLE: u32 = 1 << 1;
const CTRL_ACT: u32 = 1 << 4;
/// Receive channels only: drain the FIFO to memory through the descriptors, then the channel deactivates itself.
const CTRL_FLUSH: u32 = 1 << 3;
/// The read layout of the control word: the channel-active flag (bit 0 is the interrupt flag).
const CTRL_ACTIVE_READ: u32 = 1 << 1;
const CTRL_ACT_LD: u32 = 1 << 5;
const CTRL_REAL_TIME: u32 = 1 << 6;
/// The shipped kernel driver's FIFO rows and highwater for channel 0.
const CTRL_FIFO: u32 = 8 << 24 | 1 << 16 | 16 << 8;
/// And for channel 1: rows 9 to 16, highwater 16.
const CTRL_FIFO_REC: u32 = 16 << 24 | 9 << 16 | 16 << 8;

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
/// What the common buffer holds: the playback descriptor page and ring, then the record descriptor page and ring. Page aligned.
const REC_DESCS_AT: usize = 4096 + RING_BYTES;
const REC_RING_AT: usize = REC_DESCS_AT + 4096;
pub const SHARED_BYTES: usize = REC_RING_AT + RING_BYTES;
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
    /// What `dma_drv` holds: the PBUS channels the chip may request service for.
    drive: u16,
    /// A busy wait ran out; nothing the chip did after it is trusted.
    fault: bool,
    /// Codec B input gain, 4 bits a side.
    gain: (u8, u8),
}

impl<B: Bus> Hal2<B> {
    pub fn new(io: B, blk: Block, layout: Layout) -> Self {
        Hal2 { io, blk, layout, volume: (u32::MAX, u32::MAX), drive: 0, fault: false, gain: (0, 0) }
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

    fn port_enable(&mut self, port: u16, on: bool) {
        let (v, _) = self.ind_read(DMA_PORT_EN);
        self.ind_write(DMA_PORT_EN, if on { v | port } else { v & !port }, 0);
    }

    fn drive_channel(&mut self, channel: u16) {
        self.drive |= 1 << channel;
        self.ind_write(DMA_DRV, self.drive, 0);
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
        self.drive = 0;
        // attenuation 0 on both sides, digital outputs and mute clear
        self.ind_write(DAC_C2, 0, 0);
        self.ind_write(DAC_C1, CHANNEL | GENERATOR << 3 | STEREO << 8, 0);
        if self.fault {
            return Err(InitError::Stuck);
        }
        self.set_rate(RATE_MAX);
        self.set_rate_in(RATE_MAX);
        // the registers' scale is unknown, so they stay at full and the volume is applied to the samples
        self.io.write32(VOL_LEFT, 0xff);
        self.io.write32(VOL_RIGHT, 0xff);
        self.volume = (u32::MAX, u32::MAX);
        Ok(rev as u16)
    }

    /// Codec B input gain, 0 to 15 a side (4-bit fields of `adc_c2`; larger values are cut to 15); takes effect at once
    /// once the input has been started, else at the next `start_in`.
    pub fn set_input_gain(&mut self, left: u8, right: u8) {
        self.gain = (left.min(15), right.min(15));
        if self.drive & 1 << REC_CHANNEL != 0 {
            self.write_adc_c2();
        }
    }

    pub fn input_gain(&self) -> (u8, u8) {
        self.gain
    }

    /// `adc_c2`: left gain 7:4, right gain 3:0, both input selects clear (select 0 is the microphone, inferred), unmuted.
    fn write_adc_c2(&mut self) {
        let w = (self.gain.0 as u16) << 4 | self.gain.1 as u16;
        self.ind_write(ADC_C2, w, 0);
    }

    /// Whether the HAL set the descriptor byte order for a little-endian CPU, which the descriptors here assume.
    pub fn descriptors_little(&mut self) -> bool {
        self.io.read32(GIO_MISC) & MISC_DES_LITTLE != 0
    }

    pub fn rate_ok(hz: u32) -> bool {
        Rate::for_hz(hz).is_some()
    }

    /// Programs generator 1, the output's, for `hz`: stopped, master selected, then the new increment and modulus (the shipped
    /// driver's order).
    pub fn set_rate(&mut self, hz: u32) -> bool {
        self.program_generator(1, hz)
    }

    /// The same for generator 2, which clocks codec B.
    pub fn set_rate_in(&mut self, hz: u32) -> bool {
        self.program_generator(REC_GENERATOR, hz)
    }

    fn program_generator(&mut self, generator: u16, hz: u32) -> bool {
        let Some(r) = Rate::for_hz(hz) else { return false };
        let at = (generator - 1) * BRES_STRIDE;
        self.ind_write(BRES_C2 + at, 0, 0xffff);
        self.ind_write(BRES_C1 + at, (MASTERS[0] != r.master) as u16, 0);
        let w = r.word();
        self.ind_write(BRES_C2 + at, w as u16, (w >> 16) as u16);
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

    /// A looping chain of `DESCS` descriptors at byte `desc_at` of the common buffer, over the ring at byte `ring_at`.
    fn write_descriptors(&mut self, desc_at: usize, ring_at: usize) {
        let (ring, descs) = (self.blk.bus + ring_at as u32, self.blk.bus + desc_at as u32);
        for i in 0..DESCS as u32 {
            let d = unsafe { self.blk.va.add(desc_at) }.cast::<u32>();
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
        self.port_enable(PORT_CODEC_TX, false);
        self.write_descriptors(0, 4096);
        self.drive_channel(CHANNEL);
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
        self.port_enable(PORT_CODEC_TX, true);
    }

    /// Stops the channel and the codec's port.
    pub fn stop(&mut self) {
        self.io.write32(PBUS_CTRL, CTRL_ACT_LD);
        self.port_enable(PORT_CODEC_TX, false);
    }

    // ---- codec B and its record ring ----

    fn rec_ring_at(&self, byte: usize) -> *mut u32 {
        unsafe { self.blk.va.add(REC_RING_AT + byte).cast::<u32>() }
    }

    /// One stereo frame at record ring frame `at`, as the chip stored it. Each sample sits where `put` puts it for output:
    /// nothing held says the receive direction differs (README, "Unknown").
    pub fn get(&self, at: u32) -> (i16, i16) {
        let off = (at % self.ring_frames()) as usize * self.layout.frame_bytes() as usize;
        unsafe {
            match self.layout {
                Layout::Words => (
                    (read_volatile(self.rec_ring_at(off)) >> 8) as u16 as i16,
                    (read_volatile(self.rec_ring_at(off + 4)) >> 8) as u16 as i16,
                ),
                Layout::Packed => {
                    let w = read_volatile(self.rec_ring_at(off));
                    (w as u16 as i16, (w >> 16) as u16 as i16)
                }
            }
        }
    }

    /// The record ring frame the channel has stored up to, from its buffer pointer; `None` outside the ring.
    pub fn rec_point(&mut self) -> Option<u32> {
        let off = self.io.read32(REC_BP).wrapping_sub(self.blk.bus + REC_RING_AT as u32);
        (off < RING_BYTES as u32).then(|| off / self.layout.frame_bytes())
    }

    /// Starts codec B storing into the record ring from its first block, in `start`'s order. False when the channel's
    /// configuration word did not stick. Input gain 0, unmuted, select 0 (which jack that is: unknown).
    pub fn start_in(&mut self) -> bool {
        self.io.write32(REC_CTRL, CTRL_ACT_LD);
        self.port_enable(PORT_CODEC_RX, false);
        let want = self.layout.cfgdma();
        self.io.write32(CFGDMA_REC, want);
        self.io.sync();
        if self.io.read32(CFGDMA_REC) != want {
            return false;
        }
        self.write_adc_c2();
        self.ind_write(ADC_C1, REC_CHANNEL | REC_GENERATOR << 3 | STEREO << 8, 0);
        self.write_descriptors(REC_DESCS_AT, REC_RING_AT);
        self.drive_channel(REC_CHANNEL);
        self.io.write32(REC_DP, self.blk.bus + REC_DESCS_AT as u32);
        self.io.sync();
        self.io.write32(REC_CTRL, CTRL_RECEIVE | CTRL_REAL_TIME | CTRL_ACT_LD | CTRL_ACT | CTRL_LITTLE | CTRL_FIFO_REC);
        // the buffer pointer still shows the last run until the channel has loaded its first descriptor
        for _ in 0..2000 {
            if matches!(self.rec_point(), Some(f) if f < 64) {
                break;
            }
            self.io.stall_us(5);
        }
        self.port_enable(PORT_CODEC_RX, true);
        true
    }

    /// Stops codec B's input: the codec's port closes, the flush bit has the channel write what its FIFO holds into the ring and
    /// deactivate, and clearing `ch_act` aborts a channel that has not finished after 10 ms (HPC3 specification 2.2).
    pub fn stop_in(&mut self) {
        self.port_enable(PORT_CODEC_RX, false);
        // ch_act_ld stays clear so only the flush bit changes
        self.io.write32(REC_CTRL, CTRL_RECEIVE | CTRL_REAL_TIME | CTRL_FLUSH | CTRL_LITTLE | CTRL_FIFO_REC);
        for _ in 0..2000 {
            if self.io.read32(REC_CTRL) & CTRL_ACTIVE_READ == 0 {
                break;
            }
            self.io.stall_us(5);
        }
        self.io.write32(REC_CTRL, CTRL_ACT_LD);
    }
}

#[cfg(test)]
mod tests;
