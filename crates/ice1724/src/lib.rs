//! The IC Ensemble ICE1724 (Envy24HT) audio controller as the DMediaPro DM8 PCI audio option carries it, from the chips register
//! contract for `ice1724` (`src/ice1724.rs` is its generated header, copied unchanged) and the shipped IRIX `mad_dd.o` accesses it
//! lists. [`Chip`] is what a wave driver needs: configuration from the board's EEPROM, the sample rate, the two AKM converters on
//! the GPIO pins, the 8-channel interleaved playback engine and the stereo record engine. The chip raises no interrupt in this
//! use, so the position is polled: the engines count a ring down and [`Chip::frames_played`] unwraps it. The README says what each
//! rule rests on.
#![no_std]

mod ac97;
mod converter;
mod eeprom;
mod player;
mod rate;
mod record;
mod resources;
mod scan;

#[path = "ice1724.rs"]
pub mod defs;

pub use converter::Attenuation;
pub use eeprom::{ConfigSource, EEPROM_BYTES};
pub use player::{Done, Format, Player, SLOTS};
pub use rate::{caps_formats, i16_from_word, i24_from_word, rate_ok, snap_rate, word_from_i16, word_from_i24, MAX_RATE, MIN_RATE};
pub use record::Recorder;
pub use resources::{bars, dma_fits, Bar, Bars};
pub use scan::{find_on_buses, Found, MAX_BUSES, SLOTS_PER_BUS};

use core::ptr::{read_volatile, write_volatile};
use defs::{mt_ac97_command, mt_dma_start, mt_pdmai_count, mt_pdmai_streams, mt_rdma0_count};

pub const VENDOR: u16 = 0x1412;
pub const DEVICE: u16 = 0x1724;
/// The sub-device ID `mad_attach` tests: equal takes the GPIO-converter (Revolution 7.1) path. That the DM8 carries it is inferred.
pub const SUBSYSTEM_REVOLUTION: u16 = 0x3630;
/// Bytes of BAR0 (controller registers, "CCS") and BAR1 (multi-channel registers, "MT") the shipped driver maps.
pub const CCS_BYTES: u32 = 0x20;
pub const MT_BYTES: u32 = 0x80;

/// The longest playback ring: the interleaved engine's count register is 19 bits of dwords less one.
pub const PLAY_MAX_BYTES: usize = 4 << 19;
/// The longest record ring: the record engines' count register is 16 bits.
pub const RECORD_MAX_BYTES: usize = 4 << 16;
/// The stereo playback ring a wave driver gives the engine: 8192 frames of two dwords, 64 KiB (170 ms at 48 kHz, 43 ms at 192 kHz, so
/// the driver's timer has to fire at least that often). The record ring follows it in the same allocation: 4096 frames, 32 KiB.
pub const PLAY_RING_FRAMES: u32 = 8192;
pub const PLAY_RING_BYTES: usize = PLAY_RING_FRAMES as usize * 8;
pub const RECORD_RING_FRAMES: u32 = 4096;
pub const RECORD_RING_BYTES: usize = RECORD_RING_FRAMES as usize * 8;
pub const DMA_BYTES: usize = PLAY_RING_BYTES + RECORD_RING_BYTES;
/// The rate [`Chip::init`] leaves the board at, which a player starts with.
pub const START_RATE: u32 = 48_000;
/// A record frame is two dwords (stereo, a 24-bit sample left-justified in each).
pub const RECORD_FRAME_BYTES: usize = 8;

/// A register block of the controller.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Space {
    Ccs,
    Mt,
}

/// Register access in the CPU's byte order at natural offsets (the driver maps both BARs and handles the bus's byte lanes).
/// `bytes` is 1, 2 or 4.
pub trait Regs {
    fn read(&mut self, space: Space, off: u32, bytes: u8) -> u32;
    fn write(&mut self, space: Space, off: u32, bytes: u8, v: u32);
    fn stall_us(&mut self, us: u32);
}

/// How the engine's own DMA writes appear to the CPU: as native words, or with the bytes of each reversed. Sample words go into
/// the ring the same way round. No source says which a Tezro gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lanes {
    Native,
    Reversed,
}

/// Which board the sub-device ID says this is, as `mad_attach` decides it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    /// Sub-device `0x3630`: two AKM converters on the GPIO pins, I2S. That the DM8 carries it is inferred.
    Revolution,
    /// Any other: the shipped driver writes four AC'97 registers. The codec, and whether the Tezro's card is this, are unknown.
    Ac97,
}

/// A DMA ring: `va` and `bus` name the same uncached, dword-aligned memory.
#[derive(Clone, Copy)]
pub struct Dma {
    pub va: *mut u8,
    pub bus: u32,
}

impl Dma {
    /// The playback and record rings of one [`DMA_BYTES`] allocation, playback first.
    pub fn rings(self) -> (Dma, Dma) {
        (self, Dma { va: unsafe { self.va.add(PLAY_RING_BYTES) }, bus: self.bus + PLAY_RING_BYTES as u32 })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// A rate of 0 (the S/PDIF-master hint), or on an AC'97 board any rate but 48 kHz.
    BadRate,
    /// The AC'97 codec did not answer a register write.
    Ac97Timeout,
    /// The rate cannot change while a stream runs (what the clock does mid-stream is unknown).
    Busy,
    /// A channel count other than 2, 4, 6 or 8.
    BadChannels,
    /// A ring that is empty, too long for the count register, not a whole number of frames or not dword aligned, or one the
    /// engine could not address.
    BadRing,
    /// The stream is already running.
    Running,
}

struct Stream {
    dma: Dma,
    dwords: u32,
    frame_dwords: u32,
    /// The ring position at the last look, and the dwords moved since the start.
    last: u32,
    total: u64,
}

pub struct Chip<R: Regs> {
    regs: R,
    lanes: Lanes,
    /// The last rate set (snapped), 0 before the first.
    rate: u32,
    /// What the driver last wrote to MT18: start and stop are read-modify-write, and this is the value kept.
    start: u8,
    /// The GPIO data pins as last written (bits 22:0).
    gpio: u32,
    att: Attenuation,
    channels: u8,
    variant: Variant,
    play: Option<Stream>,
    record: Option<Stream>,
}

impl<R: Regs> Chip<R> {
    pub fn new(regs: R) -> Self {
        Chip {
            regs,
            lanes: Lanes::Native,
            rate: 0,
            start: 0,
            gpio: 0,
            att: Attenuation::default(),
            channels: 2,
            variant: Variant::Ac97,
            play: None,
            record: None,
        }
    }

    pub fn regs(&mut self) -> &mut R {
        &mut self.regs
    }

    pub fn lanes(&self) -> Lanes {
        self.lanes
    }

    pub fn set_lanes(&mut self, lanes: Lanes) {
        self.lanes = lanes;
    }

    /// The rate last set, after snapping; 0 before the first.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn variant(&self) -> Variant {
        self.variant
    }

    /// The analog output's channel count from the board configuration: 8 when CCS04 bits 1:0 are 3, else 2 (as `mad_dd.o` reads it).
    pub fn analog_channels(&self) -> u8 {
        self.channels
    }

    fn ccs8(&mut self, off: u64) -> u8 {
        self.regs.read(Space::Ccs, off as u32, 1) as u8
    }

    fn put_ccs8(&mut self, off: u64, v: u8) {
        self.regs.write(Space::Ccs, off as u32, 1, v as u32)
    }

    fn mt8(&mut self, off: u64) -> u8 {
        self.regs.read(Space::Mt, off as u32, 1) as u8
    }

    fn put_mt8(&mut self, off: u64, v: u8) {
        self.regs.write(Space::Mt, off as u32, 1, v as u32)
    }

    /// Brings the board up as the shipped driver does: configuration (EEPROM or defaults), then the converters, 48 kHz and unmute
    /// on the Revolution board or the four AC'97 registers on any other. No interrupt register is written.
    pub fn init(&mut self, subsystem_device: u16) -> Result<ConfigSource, Error> {
        self.variant = if subsystem_device == SUBSYSTEM_REVOLUTION { Variant::Revolution } else { Variant::Ac97 };
        let source = self.load_config();
        self.channels = if self.ccs8(defs::ccs_system_config::OFFSET) & 3 == 3 { 8 } else { 2 };
        self.rate = 0;
        match self.variant {
            Variant::Revolution => {
                self.wire_converter_pins();
                self.set_rate(48_000)?;
                self.set_mute(false);
            }
            Variant::Ac97 => {
                self.init_ac97()?;
                self.set_rate(48_000)?;
            }
        }
        Ok(source)
    }

    /// Sets the rate, snapped as `mad_dd.o` does ([`snap_rate`]), and returns the one in effect: the code, the 128x bit, a converter
    /// reset pulse and a reload of their registers. The rate already set writes nothing.
    pub fn set_rate(&mut self, hz: u32) -> Result<u32, Error> {
        let (snapped, code) = snap_rate(hz).ok_or(Error::BadRate)?;
        if snapped == self.rate {
            return Ok(snapped);
        }
        if self.variant == Variant::Ac97 {
            // unknown: what mad_set_rate does for the AC'97 board was not read; the chip's reset (MT01 = 0) is 48 kHz, and MT05
            // bit 7 would reset the AC-link codec
            if snapped != 48_000 {
                return Err(Error::BadRate);
            }
            self.rate = snapped;
            return Ok(snapped);
        }
        if self.start & (PLAY_BIT | RECORD_BIT) != 0 {
            return Err(Error::Busy);
        }
        self.put_mt8(defs::mt_sampling_rate::OFFSET, code);
        let fmt = self.mt8(defs::mt_i2s_format::OFFSET);
        let fmt = defs::mt_i2s_format::mclk_128x::set(fmt as u32, (snapped >= 120_000) as u32) as u8;
        self.put_mt8(defs::mt_i2s_format::OFFSET, fmt);
        // bit 7 of MT05 resets the converters in I2S mode (inferred); both public drivers reload every register after it. Written whole,
        // not read-modify-write: a read returns the cycle status bits, and writing those back would start an AC'97 cycle.
        self.put_mt8(mt_ac97_command::OFFSET, mt_ac97_command::cold_reset::set(0, 1) as u8);
        self.regs.stall_us(10);
        self.put_mt8(mt_ac97_command::OFFSET, 0);
        self.rate = snapped;
        self.program_converters();
        Ok(snapped)
    }

    /// Reads the underrun and overrun flags (MT1A) and clears the ones set; bit positions are MT18's.
    pub fn take_errors(&mut self) -> u8 {
        let f = self.mt8(defs::mt_dma_underrun::OFFSET);
        if f != 0 {
            self.put_mt8(defs::mt_dma_underrun::OFFSET, f);
        }
        f
    }

    /// Writes the start register (MT18) with `bit` set or cleared, keeping the others: the datasheet allows only read-modify-write.
    fn set_started(&mut self, bit: u8, on: bool) {
        self.start = if on { self.start | bit } else { self.start & !bit };
        self.put_mt8(mt_dma_start::OFFSET, self.start);
    }

    fn check_ring(&self, dma: Dma, bytes: usize, frame_bytes: usize, max: usize) -> Result<u32, Error> {
        if bytes == 0 || bytes > max || bytes % frame_bytes != 0 || dma.bus % 4 != 0 || !dma_fits(dma.bus as u64, bytes) {
            return Err(Error::BadRing);
        }
        Ok((bytes / 4) as u32)
    }

    fn zero(dma: Dma, dwords: u32) {
        let p = dma.va.cast::<u32>();
        for i in 0..dwords as usize {
            unsafe { write_volatile(p.add(i), 0) };
        }
    }

    /// Points the interleaved playback engine at `dma` (`bytes` long, whole frames of `channels` dwords) without starting it. The
    /// ring is cleared first, as the shipped driver does; [`Chip::put_frame`] can fill it from here, and [`Chip::start_play`] starts
    /// the engine at its first frame. The frame count starts at zero with that frame.
    pub fn arm_play(&mut self, dma: Dma, bytes: usize, channels: u8) -> Result<(), Error> {
        if !matches!(channels, 2 | 4 | 6 | 8) {
            return Err(Error::BadChannels);
        }
        if self.play.is_some() {
            return Err(Error::Running);
        }
        let dwords = self.check_ring(dma, bytes, 4 * channels as usize, PLAY_MAX_BYTES)?;
        Self::zero(dma, dwords);
        // slots not interleaved are freed for the three extra stereo engines: 0 is all eight, 3 the first pair only
        let streams = mt_pdmai_streams::interleave::set(0, (8 - channels as u32) / 2);
        self.put_mt8(mt_pdmai_streams::OFFSET, streams as u8);
        self.regs.write(Space::Mt, defs::mt_pdmai_address::OFFSET as u32, 4, dma.bus);
        self.regs.write(Space::Mt, mt_pdmai_count::OFFSET as u32, 4, dwords - 1);
        self.play = Some(Stream { dma, dwords, frame_dwords: channels as u32, last: 0, total: 0 });
        Ok(())
    }

    /// Starts the engine [`Chip::arm_play`] pointed at its ring.
    pub fn start_play(&mut self) {
        if self.play.is_some() {
            self.set_started(PLAY_BIT, true);
        }
    }

    /// [`Chip::arm_play`] and [`Chip::start_play`]: the ring plays from the zeroes the arming left.
    pub fn begin_play(&mut self, dma: Dma, bytes: usize, channels: u8) -> Result<(), Error> {
        self.arm_play(dma, bytes, channels)?;
        self.start_play();
        Ok(())
    }

    /// Stops the playback engine.
    pub fn end_play(&mut self) {
        if self.play.take().is_some() {
            self.set_started(PLAY_BIT, false);
        }
    }

    /// Points the first record engine at `dma` and starts it. The count starts at zero with the ring's first frame. The datasheet
    /// says its position is valid only after two sample frames, so this waits that long before it returns.
    pub fn begin_record(&mut self, dma: Dma, bytes: usize) -> Result<(), Error> {
        if self.record.is_some() {
            return Err(Error::Running);
        }
        let dwords = self.check_ring(dma, bytes, RECORD_FRAME_BYTES, RECORD_MAX_BYTES)?;
        self.regs.write(Space::Mt, defs::mt_rdma0_address::OFFSET as u32, 4, dma.bus);
        self.regs.write(Space::Mt, mt_rdma0_count::OFFSET as u32, 2, dwords - 1);
        self.record = Some(Stream { dma, dwords, frame_dwords: 2, last: 0, total: 0 });
        self.set_started(RECORD_BIT, true);
        self.regs.stall_us(2 * 1_000_000 / self.rate.max(MIN_RATE) + 1);
        Ok(())
    }

    pub fn end_record(&mut self) {
        if self.record.take().is_some() {
            self.set_started(RECORD_BIT, false);
        }
    }

    /// The engine's place in its ring, in dwords from the start. The count register holds what is left, less one; a value above the
    /// ring is not one the engine can have produced, and reads as the start.
    fn position(&mut self, record: bool) -> u32 {
        let dwords = if record { self.record.as_ref().map(|s| s.dwords) } else { self.play.as_ref().map(|s| s.dwords) }.unwrap_or(0);
        let left = if record {
            self.regs.read(Space::Mt, mt_rdma0_count::OFFSET as u32, 2) & 0xffff
        } else {
            self.regs.read(Space::Mt, mt_pdmai_count::OFFSET as u32, 4) & 0x7_ffff
        } + 1;
        if left <= dwords { dwords - left } else { 0 }
    }

    fn advance(&mut self, record: bool) -> u64 {
        let p = self.position(record);
        let s = if record { self.record.as_mut() } else { self.play.as_mut() };
        match s {
            Some(s) => {
                // the ring is a lap of `dwords`: a lap or more between two looks cannot be told from less
                s.total += (p + s.dwords - s.last) as u64 % s.dwords as u64;
                s.last = p;
                s.total / s.frame_dwords as u64
            }
            None => 0,
        }
    }

    /// Frames the engine has played since `begin_play`; it must be called at least once per lap of the ring.
    pub fn frames_played(&mut self) -> u64 {
        self.advance(false)
    }

    /// Frames the engine has recorded since `begin_record`; it must be called at least once per lap of the ring.
    pub fn frames_recorded(&mut self) -> u64 {
        self.advance(true)
    }

    fn word(&self, w: u32) -> u32 {
        if self.lanes == Lanes::Reversed { w.swap_bytes() } else { w }
    }

    /// One frame into the playback ring at stream index `i`: a 16-bit sample per channel, left-justified in a 32-bit word.
    pub fn put_frame(&mut self, i: u64, samples: &[i16]) {
        let Some(s) = self.play.as_ref() else { return };
        let at = (i % (s.dwords / s.frame_dwords) as u64) as usize * s.frame_dwords as usize;
        let ring = s.dma.va.cast::<u32>();
        for (k, &v) in samples.iter().take(s.frame_dwords as usize).enumerate() {
            unsafe { write_volatile(ring.add(at + k), self.word(word_from_i16(v))) };
        }
    }

    /// The frame the engine recorded at stream index `i`: the top 16 bits of each 24-bit sample, left first.
    pub fn get_frame(&mut self, i: u64) -> (i16, i16) {
        let Some(s) = self.record.as_ref() else { return (0, 0) };
        let at = (i % (s.dwords / 2) as u64) as usize * 2;
        let ring = s.dma.va.cast::<u32>();
        let sample = |k: usize| i16_from_word(self.word(unsafe { read_volatile(ring.add(at + k)) }));
        (sample(0), sample(1))
    }
}

/// The bits of the interleaved playback engine and of the first record engine in MT18, MT1A and MT1B.
const PLAY_BIT: u8 = 1 << mt_dma_start::pdma0::SHIFT;
const RECORD_BIT: u8 = 1 << mt_dma_start::rdma0::SHIFT;

#[cfg(test)]
mod tests;
