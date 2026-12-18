//! The O2's MACE audio interface and the Analog Devices AD1843 codec on its serial link, from the MACE
//! specification's audio chapter, the AD1843 data sheet and OpenBSD's `mavb(4)` (see the README for what each
//! settles). [`Audio`] is the chip: codec bring-up, one playback ring, the threshold interrupt. [`Player`] is the
//! queue of buffers a wave driver feeds it. Both run with the interrupt held off except [`Audio::isr`].
#![no_std]

mod player;
mod record;

pub use player::{Done, Format, Player, SLOTS};
pub use record::Recorder;

use core::ptr::write_volatile;

use crime::rule;
use mmio::Io;

/// The audio block's physical address in the MACE window; the ISA block (ring base, interrupt status) is 64 KiB above.
pub const BASE: u64 = 0x1f30_0000;
/// Bytes of the window a driver maps: the audio block and the ISA block's first page.
pub const WINDOW: u32 = 0x2_0000;

const ISA: u64 = 0x1_0000;
const RING_BASE: u64 = ISA;
const ISA_STATUS: u64 = ISA + 0x10;
/// Playback 1's threshold and memory-error causes in the ISA status register (slot 6 of CRIME's groups).
const ST_PLAY_THRESHOLD: u64 = 1 << 4;
const ST_PLAY_ERROR: u64 = 1 << 5;
/// The capture channel's threshold and memory-error causes (ISA status bits 2 and 3).
const ST_REC_THRESHOLD: u64 = 1 << 2;
const ST_REC_ERROR: u64 = 1 << 3;

const CONTROL: u64 = 0x00;
const CODEC_CONTROL: u64 = 0x08;
const CODEC_STATUS: u64 = 0x18;
const CTL_RESET: u64 = 1;
const CTL_CODEC_PRESENT: u64 = 2;
const CODEC_READ: u64 = 1 << 16;

/// Playback 1: the channel at block offset 0x40, ring ID 1.
const CH: u64 = 0x40;
const CH_CONTROL: u64 = CH;
const CH_WRITE: u64 = CH + 0x10;
const CH_DEPTH: u64 = CH + 0x18;
const CH_RESET: u64 = 1 << 10;
const CH_DMA: u64 = 1 << 9;

/// Capture: the channel at block offset 0x20, ring ID 0 (the first 4 KiB of the block).
const RC: u64 = 0x20;
const RC_CONTROL: u64 = RC;
const RC_READ: u64 = RC + 8;
const RC_DEPTH: u64 = RC + 0x18;
const REC_RING_AT: usize = 0;

/// The ring: 128 blocks of 32 bytes (four stereo frames), one block never used. Ring IDs 0 to 2 are
/// the capture and the two playback channels, each 4 KiB, in a block the ring base register names.
pub const RING_BYTES: usize = 4096;
const BLOCK: usize = 32;
const BLOCKS: u32 = 128;
const FRAMES_PER_BLOCK: u32 = 4;
const PLAY_RING_AT: usize = RING_BYTES;
/// What the three rings take; the base register holds bits 31:15, so the block is 32 KiB aligned.
pub const SHARED_BYTES: usize = 3 * RING_BYTES;
pub const SHARED_ALIGN: usize = 0x8000;

/// What the chip code needs beyond register access.
pub trait Bus: Io {
    fn stall_us(&mut self, us: u32);
}

/// The ring memory: `va` and `bus` name the same `SHARED_ALIGN`-aligned memory of `SHARED_BYTES`.
#[derive(Clone, Copy)]
pub struct Block {
    pub va: *mut u8,
    pub bus: u32,
}

/// AD1843 register numbers (data sheet register map).
mod ad {
    pub const STATUS: u8 = 0;
    pub const ADC_INPUT: u8 = 2;
    pub const MONO_CONTROL: u8 = 8;
    pub const DAC1_OUTPUT: u8 = 9;
    pub const DAC2_OUTPUT: u8 = 10;
    pub const DAC1_DIGITAL: u8 = 11;
    pub const CLOCK_SELECT: u8 = 15;
    /// The generators' Hz registers (crystal reference): 1 paces DAC1, 2 both ADCs, 3 DAC2.
    pub const CLOCK1_HZ: u8 = 17;
    pub const CLOCK2_HZ: u8 = 20;
    pub const CLOCK3_HZ: u8 = 23;
    pub const FORMAT: u8 = 26;
    pub const ENABLES: u8 = 27;
    pub const POWER_CLOCK: u8 = 28;

    pub const INIT: u16 = 1 << 15;
    pub const PDNO: u16 = 1 << 14;
    pub const REVISION: u16 = 0xf;
    pub const PDNI: u16 = 1 << 15;
    pub const C1EN: u16 = 1 << 11;
    pub const C2EN: u16 = 1 << 12;
    pub const C3EN: u16 = 1 << 13;
    pub const ADTLK: u16 = 1 << 4;
    pub const DA1F_MASK: u16 = 3 << 8;
    /// The two ADC format fields, left (1:0) and right (3:2): both signed 16-bit.
    pub const ADF_MASK: u16 = 0xf;
    pub const ADF_PCM16: u16 = PCM16 << 2 | PCM16;
    /// Signed 16-bit two's complement; the ring always carries it.
    pub const PCM16: u16 = 1;
    /// Register 15's converter-to-generator selectors as IRIX writes them once (`a3_init_codec`, software expectation; the right ADC's is
    /// inferred from the left): DAC1 on generator 1, both ADCs on 2, DAC2 on 3 (bits 11:10, 9:8, 3:2, 1:0).
    pub const CLOCK_SELECT_IRIX: u16 = 3 << 10 | 1 << 8 | 2 << 2 | 2;
    pub const DA1EN: u16 = 1 << 8;
    pub const DA2EN: u16 = 1 << 9;
    /// The stereo headphone driver's power: the IRIX start-up sets it with both DACs (`a3_init_codec`).
    pub const HPEN: u16 = 1 << 6;
    pub const ANAEN: u16 = 1 << 7;
    pub const AAMEN: u16 = 1 << 4;
    pub const ADREN: u16 = 1 << 1;
    pub const ADLEN: u16 = 1;
    pub const HPOM: u16 = 1 << 5;
    pub const MNOM: u16 = 1 << 6;
    /// DAC1 analog and digital mute bits, left and right.
    pub const DAC1_MUTES: u16 = 1 << 15 | 1 << 7;
    /// The analog output registers' mute bits, left and right (registers 9 and 10).
    pub const OUT_MUTES: u16 = 0x8080;
    /// The left (15:13) and right (7:5) ADC analog source fields of register 2; the gains and microphone boosts around them are kept.
    pub const ADC_SOURCES: u16 = 0xe0e0;
    /// The gain code of 0 dB, and the code for the lowest gain.
    pub const GAIN_0DB: u16 = 8;
}

/// The two analog output interfaces IRIX drives (`a3_set_analog_out_if_params`): the first is DAC1's gain (register 9) and the mono and
/// headphone mutes (register 8 bits 6:5), the second DAC2's gain and mutes (register 10). The connectors each feeds are [`Output::jacks`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    First,
    Second,
}

impl Output {
    /// The connectors the interface's converter drives: DAC1 the side headphone socket (HPOUT), the internal speaker (MOUT) and the side RCA line
    /// out (LOUT1); DAC2 the rear 3.5 mm line out (LOUT2). Inferred from the codec's block diagram and IRIX's port names; no board schematic is held.
    pub const fn jacks(self) -> &'static str {
        match self {
            Output::First => "headphone, speaker and line out 1",
            Output::Second => "line out 2",
        }
    }
}

/// The O2's capture ports, as IRIX's driver selects them (`a3`, software expectation): the line input is on the AUX1 pins, the microphone on the
/// microphone pins and the camera microphone (a machine with the video board only) on the line pins, which is the codec's reset source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Line,
    Mic,
    CameraMic,
}

impl Input {
    /// The codec's analog source code (register 2: line 0, microphone 1, AUX1 2).
    const fn source(self) -> u16 {
        match self {
            Input::Line => 2,
            Input::Mic => 1,
            Input::CameraMic => 0,
        }
    }
}

/// The sample rates the clock generators reach with every resource on (data sheet: 4 to 49 kHz; the output
/// stays at or below the fixed 48 kHz clock).
pub const RATE_MIN: u32 = 4000;
pub const RATE_MAX: u32 = 48000;

/// Interrupt condition of the playback channel, the threshold field of its control register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Off = 0,
    Half = 2,
    Empty = 4,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    NoCodec,
    /// INIT stayed set after reset.
    NotReady,
    /// PDNO stayed set after PDNI was cleared.
    PowerUp,
}

pub struct Audio<B: Bus> {
    io: B,
    bar: u64,
    blk: Block,
    /// The write pointer, in blocks.
    wp: u32,
    /// The capture ring's read pointer, in blocks.
    rp: u32,
    staged: [u64; FRAMES_PER_BLOCK as usize],
    nstaged: usize,
    /// Frames in blocks given to the chip since the player was created.
    committed: u64,
    volume: (u32, u32),
    volume2: (u32, u32),
    input: Input,
}

impl<B: Bus> Audio<B> {
    /// `bar` is where the audio block is in `io`'s address space (`BASE` for the physical address).
    pub fn new(io: B, bar: u64, blk: Block) -> Self {
        Audio { io, bar, blk, wp: 0, rp: 0, staged: [0; 4], nstaged: 0, committed: 0, volume: (u32::MAX, u32::MAX), volume2: (u32::MAX, u32::MAX), input: Input::CameraMic }
    }

    fn rd(&mut self, r: u64) -> u64 {
        rule::read64(&mut self.io, self.bar + r)
    }

    fn wr(&mut self, r: u64, v: u64) {
        rule::write64(&mut self.io, self.bar + r, v)
    }

    pub fn bus(&mut self) -> &mut B {
        &mut self.io
    }

    // ---- codec ----

    /// The command word repeats on every serial frame; the reply is in the status register after a frame or two.
    fn codec_read(&mut self, reg: u8) -> u16 {
        self.wr(CODEC_CONTROL, (reg as u64) << 17 | CODEC_READ);
        self.io.stall_us(200);
        self.rd(CODEC_STATUS) as u16
    }

    fn codec_write(&mut self, reg: u8, v: u16) {
        self.wr(CODEC_CONTROL, (reg as u64) << 17 | v as u64);
        self.io.stall_us(200);
    }

    fn codec_update(&mut self, reg: u8, clear: u16, set: u16) {
        let v = self.codec_read(reg);
        self.codec_write(reg, v & !clear | set);
    }

    /// The data sheet's start-up order, with OpenBSD's delays and the enables and unmutes IRIX's start-up makes (`a3_init_codec`: both DACs, the
    /// headphone driver, all three clock generators, both outputs unmuted at 0 dB, register 8 cleared); returns the codec revision. 48 kHz,
    /// signed 16-bit.
    pub fn init(&mut self) -> Result<u8, InitError> {
        if self.rd(CONTROL) & CTL_CODEC_PRESENT == 0 {
            return Err(InitError::NoCodec);
        }
        // the base register keeps bit 0, the reset of the serial and parallel controller, as the firmware left it
        let old = rule::read64(&mut self.io, self.bar + RING_BASE);
        rule::write64(&mut self.io, self.bar + RING_BASE, old & 1 | self.blk.bus as u64 & !0x7fff);

        self.wr(CONTROL, CTL_RESET);
        self.io.stall_us(1);
        self.wr(CONTROL, 0);
        self.io.stall_us(800);
        if self.codec_read(ad::STATUS) & ad::INIT != 0 {
            return Err(InitError::NotReady);
        }
        self.codec_update(ad::POWER_CLOCK, ad::PDNI, 0);
        // about 474 ms in the data sheet; poll PDNO rather than sleep that long when it clears sooner
        let mut up = false;
        for _ in 0..1000 {
            self.io.stall_us(1000);
            if self.codec_read(ad::STATUS) & ad::PDNO == 0 {
                up = true;
                break;
            }
        }
        if !up {
            return Err(InitError::PowerUp);
        }
        self.codec_update(ad::POWER_CLOCK, 0, ad::C1EN | ad::C2EN | ad::C3EN);
        self.codec_update(ad::FORMAT, ad::DA1F_MASK, ad::ADTLK | ad::PCM16 << 8);
        self.codec_write(ad::CLOCK_SELECT, ad::CLOCK_SELECT_IRIX);
        for reg in [ad::CLOCK1_HZ, ad::CLOCK2_HZ, ad::CLOCK3_HZ] {
            self.codec_write(reg, RATE_MAX as u16);
        }
        self.codec_update(ad::ENABLES, 0, ad::DA1EN | ad::DA2EN | ad::ANAEN | ad::HPEN | ad::AAMEN | ad::ADREN | ad::ADLEN);
        self.codec_update(ad::DAC1_DIGITAL, ad::DAC1_MUTES | 0x3f3f, 0);
        self.codec_write(ad::MONO_CONTROL, 0);
        // the reset source is the camera microphone's pins, which a machine without the video board has nothing on
        self.set_input(Input::Line);
        self.set_output_mute(Output::Second, false);
        self.set_output_gain(Output::Second, ad::GAIN_0DB as u8, ad::GAIN_0DB as u8);
        self.set_volume(u32::MAX, u32::MAX);
        Ok((self.codec_read(ad::STATUS) & ad::REVISION) as u8)
    }

    pub fn rate_ok(hz: u32) -> bool {
        (RATE_MIN..=RATE_MAX).contains(&hz)
    }

    /// The playback sample rate, from clock generator 1, which paces DAC1 (data sheet: the Hz register is the rate).
    pub fn set_rate(&mut self, hz: u32) -> bool {
        if !Self::rate_ok(hz) {
            return false;
        }
        self.codec_write(ad::CLOCK1_HZ, hz as u16);
        true
    }

    /// Output level, 32-bit per side as the wave driver interface gives it (0xffffffff is full scale): DAC1's analog
    /// gain code, mutes clear. Code 8 is 0 dB (0 is +12 dB, data sheet p. 34), and each step above it is 1.5 dB less up to 63.
    pub fn set_volume(&mut self, left: u32, right: u32) {
        self.set_dac_volume(ad::DAC1_OUTPUT, left, right);
        self.volume = (left, right);
    }

    /// [`Audio::set_volume`] for DAC2, the rear line out (register 10).
    pub fn set_volume2(&mut self, left: u32, right: u32) {
        self.set_dac_volume(ad::DAC2_OUTPUT, left, right);
        self.volume2 = (left, right);
    }

    fn set_dac_volume(&mut self, reg: u8, left: u32, right: u32) {
        let code = |v: u32| (8 + ((u32::MAX - v) as u64 * 56 >> 32)) as u16;
        let kept = self.codec_read(reg) & 0xc0c0;
        self.codec_write(reg, kept & !ad::OUT_MUTES | code(left) << 8 | code(right));
    }

    /// An output interface's gain codes (0 is +12 dB, 8 is 0 dB, 63 the lowest), keeping the mute bits as they are (IRIX keeps the shadow's
    /// `0xc0c0`).
    pub fn set_output_gain(&mut self, out: Output, left: u8, right: u8) {
        let reg = if out == Output::First { ad::DAC1_OUTPUT } else { ad::DAC2_OUTPUT };
        let kept = self.codec_read(reg) & 0xc0c0;
        self.codec_write(reg, kept | (left as u16 & 0x3f) << 8 | right as u16 & 0x3f);
    }

    /// An output interface's mute: the first sets or clears the mono-output and headphone mutes (register 8 bits 6:5) and leaves DAC1's gain
    /// mutes alone; the second sets or clears register 10's two mute bits.
    pub fn set_output_mute(&mut self, out: Output, mute: bool) {
        let (reg, bits) = match out {
            Output::First => (ad::MONO_CONTROL, ad::HPOM | ad::MNOM),
            Output::Second => (ad::DAC2_OUTPUT, ad::OUT_MUTES),
        };
        let (clear, set) = if mute { (0, bits) } else { (bits, 0) };
        self.codec_update(reg, clear, set);
    }

    /// Selects the ADC source of both sides (`rec_start` leaves it alone).
    pub fn set_input(&mut self, input: Input) {
        let code = input.source();
        self.codec_update(ad::ADC_INPUT, ad::ADC_SOURCES, code << 13 | code << 5);
        self.input = input;
    }

    pub fn input(&self) -> Input {
        self.input
    }

    pub fn volume(&self) -> (u32, u32) {
        self.volume
    }

    pub fn volume2(&self) -> (u32, u32) {
        self.volume2
    }

    // ---- capture ring ----

    fn rec_ring(&self, off: usize) -> *mut u32 {
        unsafe { self.blk.va.add(REC_RING_AT + off).cast::<u32>() }
    }

    /// Sets the input converters' sample rate (clock generator 2); false when the codec cannot make it.
    pub fn rec_set_rate(&mut self, hz: u32) -> bool {
        if !Self::rate_ok(hz) {
            return false;
        }
        self.codec_write(ad::CLOCK2_HZ, hz as u16);
        true
    }

    /// Resets the capture channel, makes both ADC sides signed 16-bit and leaves the channel with DMA enabled and no interrupt.
    pub fn rec_start(&mut self) {
        self.codec_update(ad::FORMAT, ad::ADF_MASK, ad::ADF_PCM16);
        self.rec_restart();
    }

    /// Pulses the capture channel's reset, which clears its pointers, FIFO and error cause, and leaves DMA enabled with no interrupt.
    pub fn rec_restart(&mut self) {
        self.wr(RC_CONTROL, CH_RESET);
        self.io.stall_us(1000);
        self.wr(RC_CONTROL, 0);
        self.rp = 0;
        self.wr(RC_CONTROL, CH_DMA);
    }

    /// Holds the capture channel in reset.
    pub fn rec_stop(&mut self) {
        self.wr(RC_CONTROL, CH_RESET);
        self.rp = 0;
    }

    /// Interrupts when the ring is half full.
    pub fn rec_arm(&mut self) {
        self.wr(RC_CONTROL, CH_DMA | (Level::Half as u64) << 5);
    }

    pub fn rec_disarm(&mut self) {
        self.wr(RC_CONTROL, CH_DMA);
    }

    /// Blocks (four frames each) the chip has written that software has not taken.
    pub fn rec_blocks(&mut self) -> u32 {
        (self.rd(RC_DEPTH) as u32 >> 5) & 0x7f
    }

    /// The frames of the next block, left then right with each sample taken from bits 23:8 of its word as the playback ring puts it;
    /// `rec_commit` gives the block back.
    pub fn rec_take(&mut self) -> [(i16, i16); 4] {
        let at = self.rp as usize * BLOCK;
        let mut f = [(0i16, 0i16); 4];
        for (i, fr) in f.iter_mut().enumerate() {
            // the chip writes the ring big-endian by byte address
            let (hi, lo) = unsafe {
                (u32::from_be(core::ptr::read_volatile(self.rec_ring(at + i * 8))), u32::from_be(core::ptr::read_volatile(self.rec_ring(at + i * 8 + 4))))
            };
            *fr = ((hi >> 8) as u16 as i16, (lo >> 8) as u16 as i16);
        }
        self.rp = (self.rp + 1) % BLOCKS;
        f
    }

    /// Tells the chip about the blocks taken.
    pub fn rec_commit(&mut self) {
        let rp = (self.rp as u64) << 5;
        self.wr(RC_READ, rp);
    }

    pub fn rec_isr_pending(&mut self) -> bool {
        rule::read64(&mut self.io, self.bar + ISA_STATUS) & (ST_REC_THRESHOLD | ST_REC_ERROR) != 0
    }

    pub fn rec_faulted(&mut self) -> bool {
        rule::read64(&mut self.io, self.bar + ISA_STATUS) & ST_REC_ERROR != 0
    }

    // ---- playback ring ----

    fn ring(&self, off: usize) -> *mut u32 {
        unsafe { self.blk.va.add(PLAY_RING_AT + off).cast::<u32>() }
    }

    fn depth_blocks(&mut self) -> u32 {
        (self.rd(CH_DEPTH) as u32 >> 5) & 0x7f
    }

    /// Resets the channel (pointers and depth to zero) and leaves it with DMA enabled and no interrupt.
    pub fn play_start(&mut self) {
        self.wr(CH_CONTROL, CH_RESET);
        self.io.stall_us(1000);
        self.wr(CH_CONTROL, 0);
        self.wp = 0;
        self.nstaged = 0;
        self.wr(CH_CONTROL, CH_DMA);
    }

    /// Holds the channel in reset: nothing plays and the interrupt is off.
    pub fn play_stop(&mut self) {
        self.wr(CH_CONTROL, CH_RESET);
        self.wp = 0;
        self.nstaged = 0;
    }

    /// Freezes the channel (the engine keeps its state) or lets it run.
    pub fn play_hold(&mut self, hold: bool) {
        self.wr(CH_CONTROL, if hold { 0 } else { CH_DMA });
    }

    pub fn arm(&mut self, level: Level) {
        self.wr(CH_CONTROL, CH_DMA | (level as u64) << 5);
    }

    pub fn disarm(&mut self) {
        self.arm(Level::Off);
    }

    /// Frames the ring and the staging block can take now.
    pub fn free_frames(&mut self) -> u32 {
        let free_blocks = (BLOCKS - 1).saturating_sub(self.depth_blocks());
        (free_blocks * FRAMES_PER_BLOCK).saturating_sub(self.nstaged as u32)
    }

    /// Frames in the ring that the engine has not taken.
    pub fn ring_frames(&mut self) -> u32 {
        self.depth_blocks() * FRAMES_PER_BLOCK
    }

    pub fn staged(&self) -> usize {
        self.nstaged
    }

    /// One stereo frame, in the order it will play. The caller checks `free_frames`. Four make a block, which goes
    /// to the ring at once; `commit` tells the chip about the blocks.
    pub fn push(&mut self, left: i16, right: i16) {
        self.staged[self.nstaged] = ring_word(left, right);
        self.nstaged += 1;
        if self.nstaged == FRAMES_PER_BLOCK as usize {
            let at = self.wp as usize * BLOCK;
            for (i, w) in self.staged.iter().enumerate() {
                let (hi, lo) = ((*w >> 32) as u32, *w as u32);
                // the chip reads the ring big-endian by byte address
                unsafe {
                    write_volatile(self.ring(at + i * 8), hi.to_be());
                    write_volatile(self.ring(at + i * 8 + 4), lo.to_be());
                }
            }
            self.wp = (self.wp + 1) % BLOCKS;
            self.committed += FRAMES_PER_BLOCK as u64;
            self.nstaged = 0;
        }
    }

    /// Silence up to a block boundary; returns the frames added.
    pub fn pad(&mut self) -> u32 {
        let mut n = 0;
        while self.nstaged != 0 {
            self.push(0, 0);
            n += 1;
        }
        n
    }

    /// Forgets the frames counted, after the channel was reset.
    pub fn reset_count(&mut self) {
        self.committed = 0;
        self.wp = 0;
        self.nstaged = 0;
    }

    /// Moves the write pointer past the blocks pushed; the chip starts reading them.
    pub fn commit(&mut self) {
        let wp = (self.wp as u64) << 5;
        self.wr(CH_WRITE, wp);
    }

    /// Frames the engine has taken since the audio started: given to the ring, less what is still in it.
    pub fn played_frames(&mut self) -> u64 {
        self.committed - self.ring_frames() as u64
    }

    /// The channel's interrupt condition or its memory error is set.
    pub fn isr_pending(&mut self) -> bool {
        let st = rule::read64(&mut self.io, self.bar + ISA_STATUS);
        st & (ST_PLAY_THRESHOLD | ST_PLAY_ERROR) != 0
    }

    pub fn faulted(&mut self) -> bool {
        rule::read64(&mut self.io, self.bar + ISA_STATUS) & ST_PLAY_ERROR != 0
    }
}

/// One stereo frame as the ring holds it, left in the upper 32-bit half: each 16-bit sample at bits 23:8 with the
/// sign extended through bits 31:24, and the tag byte (bits 7:0) zero, which the chip ignores on playback.
pub fn ring_word(left: i16, right: i16) -> u64 {
    let half = |s: i16| ((s as i32) << 8) as u32 as u64;
    half(left) << 32 | half(right)
}

#[cfg(test)]
mod tests;
