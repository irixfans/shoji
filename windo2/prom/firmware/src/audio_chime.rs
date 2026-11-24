//! The audio block: the presence test, the configuration node, the codec power-up, the `play`
//! command and the plucked-string synthesiser behind it, which fills a buffer that the block's
//! 4 KiB output ring drains. Also the byte-pair swap the disk driver calls.

use crate::assets;
use crate::audio_chime_regs::*;
use crate::regs::{AUDIO_PRESENT, MACE_AUDIO};
use crate::rt::Global;

#[cfg(target_arch = "mips")]
mod ext {
    pub use crate::cpu::flush_all;
    pub use crate::hw_primitives::{delay_us, io_sync_stub as sync, read64_split as read64, write64_join as write64};
    pub use crate::libc_string_mem::{memmove, memset_zero};

    pub fn getenv(name: &'static [u8]) -> *const u8 {
        crate::env_core::getenv(name.as_ptr())
    }
    pub fn strtoul(s: *const u8) -> u32 {
        let mut v = 0;
        crate::libc_strtol::strtoul_base(s, &mut v);
        v
    }
    pub fn atoi(s: *const u8) -> u32 {
        crate::libc_strtol::atoi_hex_or_dec(s)
    }
    pub fn tile() -> usize {
        crate::dma_tile_pool::dma_tile_pool_fn_002bac() as usize
    }
    pub fn message(text: &'static [u8]) {
        unsafe { crate::libc_stdio::printf_console(text.as_ptr()) };
    }
    pub fn pcm_base() -> usize {
        crate::audio_chime_regs::PCM_BASE
    }
    pub fn lock_release() {
        crate::print_lock::empty_lock_release(0);
    }
    pub fn divide_by_zero() -> ! {
        unsafe { core::arch::asm!("break 7, 0", options(noreturn)) }
    }
}

#[cfg(test)]
use tests::ext;

const VOLUME_NAME: &[u8] = b"volume\0";
const AUDIOPASS_NAME: &[u8] = b"audiopass\0";
const MSG_POWER_UP: &[u8] = b"audio failed power-up to standby\n\0";

/// The codec registers as last written or read, so a write can OR into what was there.
static SHADOW: Global<[u16; 32]> = Global::new(SHADOW_RESET);
/// Microseconds the register accesses scale: twice this after a write, four times after a read.
static UNIT: Global<u32> = Global::new(0);
/// The next free byte of the player's RAM.
static BUMP: Global<usize> = Global::new(0);
/// The ring's tile, taken once and kept.
static RING: Global<usize> = Global::new(0);
/// Noise generator state. Stock leaves it on the stack, so its first value is stale there.
static NOISE_SEED: Global<u32> = Global::new(NOISE_SEED_FIRST);
/// Stock scales the swap's pause by two words nothing writes; both stay zero.
static SWAP_SCALE_ON: Global<u32> = Global::new(0);
static SWAP_SCALE: Global<u32> = Global::new(0);

/// True when bit 1 of the audio block's first doubleword is set.
pub fn audio_present() -> bool {
    ext::read64(MACE_AUDIO) & AUDIO_PRESENT != 0
}

/// Tree installer: the audio controller node under `parent` when the block is there.
pub extern "C" fn install_audio(parent: u32) {
    use crate::config_tree_core::ext::{component_template, static_addr, w32};
    use crate::config_tree_core::{AddChild, KEY};
    const NAME: &[u8] = b"audio\0";
    const IDENT: &[u8] = b"A3\0";
    if !audio_present() {
        return;
    }
    let words = [
        NODE_CLASS, NODE_TYPE, NODE_FLAGS, NODE_VERSION_REVISION, 0, NODE_AFFINITY, 0, NODE_ID_LENGTH,
        static_addr(IDENT),
    ];
    let node = AddChild(parent, component_template(words), 0);
    if node == 0 {
        crate::config_ip32::config_malloc_failed(static_addr(NAME));
        // Stock goes on to store through the null node; here the installer stops.
        return;
    }
    w32(node + KEY, NODE_KEY);
}

fn shadow(reg: u32) -> u32 {
    u32::from(SHADOW.get()[reg as usize])
}

fn command(word: u32) {
    ext::write64(((word as i32) >> 31) as u32, word, CODEC_COMMAND);
    ext::sync();
}

/// Write a codec register: keep it in the shadow, send it, wait twice the unit.
fn codec_write(reg: u32, value: u32) {
    let value = value & 0xffff;
    SHADOW.get()[reg as usize] = value as u16;
    command(reg << CODEC_REG_SHIFT | value);
    ext::delay_us(*UNIT.get() << 1);
}

/// Read a codec register: ask, wait four units, keep the answer's low half in the shadow.
fn codec_read(reg: u32) -> u32 {
    command(reg << CODEC_REG_SHIFT | CODEC_READ);
    ext::delay_us(*UNIT.get() << 2);
    let value = ext::read64(CODEC_REPLY) as u16;
    SHADOW.get()[reg as usize] = value;
    u32::from(value)
}

/// Reset the codec, wait for it to leave initialisation, power it up and set the volume (the attenuation
/// in both halves of `volume`). 0, or -1 when it stays in initialisation or powers up too slowly.
fn codec_power_up(volume: u32) -> i32 {
    ext::write64(0, 1, MACE_AUDIO);
    ext::delay_us(RESET_PULSE_US);
    ext::write64(0, 0, MACE_AUDIO);
    *UNIT.get() = UNIT_FIRST;
    let mut ready = codec_read(REG_STATUS) & STATUS_INIT == 0;
    for us in RETRY_US {
        if ready {
            break;
        }
        ext::delay_us(us);
        ready = codec_read(REG_STATUS) & STATUS_INIT == 0;
    }
    if !ready {
        return -1;
    }
    codec_write(REG_1A, shadow(REG_1A) | REG_1A_SET);
    ext::delay_us(AFTER_FIRST_WRITE_US);
    *UNIT.get() = UNIT_SECOND;
    codec_write(REG_1C, shadow(REG_1C) & !REG_1C_CLEAR);
    ext::delay_us(POWER_WAIT_US);
    if codec_read(REG_STATUS) & STATUS_POWER != 0 {
        ext::delay_us(POWER_RETRY_US);
        if codec_read(REG_STATUS) & STATUS_POWER != 0 {
            ext::message(MSG_POWER_UP);
            return -1;
        }
    }
    codec_write(REG_19, shadow(REG_19) | REG_19_SET);
    codec_write(REG_1B, shadow(REG_1B) | REG_1B_SET);
    let audiopass = ext::getenv(AUDIOPASS_NAME);
    if !audiopass.is_null() && ext::strtoul(audiopass) != 0 {
        codec_write(REG_04, REG_04_AUDIOPASS);
    }
    codec_write(REG_1C, shadow(REG_1C) | REG_1C_SET);
    codec_write(REG_0F, REG_0F_VALUE);
    codec_write(REG_11, REG_11_VALUE);
    codec_write(REG_09, volume & 0xffff);
    codec_write(REG_0A, volume & 0xffff);
    codec_write(REG_08, shadow(REG_08) & REG_08_KEEP);
    0
}

/// Hand out `n` bytes of the player's RAM, in steps of 8.
fn bump_alloc(n: u32) -> usize {
    let old = *BUMP.get();
    *BUMP.get() = old.wrapping_add(n as usize).wrapping_add(7) & !7;
    old
}

// The synthesiser works on raw words: a voice's output overruns its buffer into the delay line that
// follows (as stock's does), so the two must not be borrowed apart.
unsafe fn load(p: usize) -> f32 {
    f32::from_bits(unsafe { core::ptr::read_volatile(p as *const u32) })
}

unsafe fn store(p: usize, v: f32) {
    unsafe { core::ptr::write_volatile(p as *mut u32, v.to_bits()) }
}

/// `trunc.w.s`: toward zero, and the largest positive word for NaN and for anything out of range.
fn trunc_w_s(x: f32) -> i32 {
    if (-2147483648.0..2147483648.0).contains(&x) { x as i32 } else { i32::MAX }
}

/// The noise generator's step: each result is also the next input.
fn noise_step(v: u32) -> u32 {
    (((v.wrapping_mul(NOISE_MUL).wrapping_add(NOISE_ADD)) as i32 >> 1) - 1) as u32
}

/// Fill `n` words at `work` with noise, take out its mean and scale its peak to `amp`.
/// `seed` moves on by the `n & 3` leading values only, as the stock stack word does.
unsafe fn fill_noise(work: usize, n: i32, amp: f32, seed: &mut u32) {
    if n <= 0 {
        return;
    }
    let n = n as usize;
    let lead = n & 3;
    let mut v = *seed;
    for i in 0..n {
        v = noise_step(v);
        let t = (v as i32 as f32) * NOISE_SCALE - 0.5;
        unsafe { store(work + 4 * i, t + t) };
        if i + 1 == lead {
            *seed = v;
        }
    }
    let mut sum = 0.0f32;
    for i in 0..n {
        sum += unsafe { load(work + 4 * i) };
    }
    let mean = sum / n as f32;
    let mut peak = 0.0f32;
    for i in 0..n {
        let x = unsafe { load(work + 4 * i) } - mean;
        unsafe { store(work + 4 * i, x) };
        let a = if x < 0.0 { -x } else { x };
        if peak < a {
            peak = a;
        }
    }
    let scale = amp / peak;
    for i in 0..n {
        unsafe { store(work + 4 * i, load(work + 4 * i) * scale) };
    }
}

/// One voice of a tune: a delay line of `length` words, the filter run for `samples` steps and where
/// its frames go in the output (in words), the line's peak level and four filter terms.
pub struct Voice {
    pub length: i32,
    pub samples: i32,
    pub offset: u32,
    pub amplitude: f32,
    pub terms: [f32; 4],
}

impl Voice {
    /// The record at `at` in the stock segment.
    fn from_stock(at: u32) -> Voice {
        let f = |o: u32| assets::word(at + o);
        Voice {
            length: f(VOICE_LENGTH) as i32,
            samples: f(VOICE_SAMPLES) as i32,
            offset: f(VOICE_OFFSET),
            amplitude: f32::from_bits(f(VOICE_AMPLITUDE)),
            terms: [VOICE_TERM_A, VOICE_TERM_B, VOICE_TERM_C, VOICE_TERM_D].map(|o| f32::from_bits(f(o))),
        }
    }
}

/// Fill the delay line with noise, then run the voice: each step is added into both words of the next
/// output frame.
unsafe fn pluck(voice: &Voice, out: usize, work: usize, seed: &mut u32) {
    unsafe { fill_noise(work, voice.length, voice.amplitude, seed) };
    let [a, b, c, d] = voice.terms;
    let samples = voice.samples;
    let mut dst = out.wrapping_add((voice.offset << 2) as usize);
    let last = work.wrapping_add((voice.length as usize) << 2).wrapping_sub(4);
    let mut at = work;
    let (mut x_before, mut u_before, mut w_before) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..samples.max(0) {
        let x = unsafe { load(at) };
        // An odd count starts with a leading step that adds a plain zero where the pair loop multiplies.
        let lead = i == 0 && samples & 1 == 1;
        let u = (c * x + if lead { 0.0 } else { b * x_before }) * a;
        let frame = (trunc_w_s(x) as u32) << 8;
        for off in [0, 4] {
            let p = (dst + off) as *mut u32;
            unsafe { core::ptr::write_volatile(p, core::ptr::read_volatile(p).wrapping_add(frame)) };
        }
        dst = dst.wrapping_add(8);
        let w = (d * u + u_before) - if lead { 0.0 } else { d * w_before };
        unsafe { store(at, w) };
        at = at.wrapping_add(4);
        if at > last {
            at = work;
        }
        (x_before, u_before, w_before) = (x, u, w);
    }
}

/// Build the tune's voices into `out`, with one delay line shared by them.
fn synthesise(tune: &Tune, out: usize) {
    let work = bump_alloc(tune.longest << 2);
    for i in 0..tune.voices {
        unsafe { pluck(&Voice::from_stock(tune.voices_at + i * VOICE_BYTES), out, work, NOISE_SEED.get()) };
    }
}

/// Play tune `tune` (0 to 10) at the volume the `volume` variable sets. Does nothing without the audio
/// block, with volume 0, or when the codec does not power up.
pub fn av_volume_init(tune: u32) {
    if !audio_present() {
        return;
    }
    let volume = ext::strtoul(ext::getenv(VOLUME_NAME)) as i32;
    if volume == 0 {
        return;
    }
    let level = 17 - volume.min(0xff) / 17;
    let level = level as u32;
    if codec_power_up(level << 8 | level) < 0 {
        return;
    }
    *BUMP.get() = ext::pcm_base();
    let Some(tune) = TUNES.get(tune as usize) else {
        return;
    };
    if *RING.get() == 0 {
        let tile = ext::tile();
        *RING.get() = tile;
        ext::write64(0, tile as u32 & PHYS_MASK, RING_BASE);
        ext::sync();
    }
    let bytes = ((tune.size << 2) + 0x3f) & !0x3f;
    let pcm = bump_alloc(bytes);
    ext::memset_zero(pcm as *mut u8, bytes as i32);
    synthesise(tune, pcm);
    ext::flush_all();
    let ring = *RING.get() | RING_OFFSET;
    ext::write64(0, RING_RESET, RING_CONTROL);
    ext::delay_us(RING_RESET_US);
    ext::write64(0, RING_RUN, RING_CONTROL);
    ext::write64(0, 0, RING_WRITE_POS);
    // Keep the ring topped up: at most RING_CHUNK bytes past the play position, wrapping at its end.
    let (total, mut done, mut pos, mut from) = (bytes as i32, 0i32, 0i32, pcm);
    while done < total {
        let played = ((ext::read64(MACE_AUDIO) as u32 as i32) >> 4) & POSITION_MASK;
        let mut behind = pos - played;
        if behind < 0 {
            behind += RING_BYTES;
        }
        let n = (RING_CHUNK - behind).min(total - done);
        let end = pos + n;
        if end < RING_BYTES {
            ext::memmove(from as *const u8, (ring + pos as usize) as *mut u8, n as u32);
            pos = end;
        } else {
            let first = RING_BYTES - pos;
            ext::memmove(from as *const u8, (ring + pos as usize) as *mut u8, first as u32);
            ext::memmove((from + first as usize) as *const u8, ring as *mut u8, (n - first) as u32);
            pos = end - RING_BYTES;
        }
        from = from.wrapping_add(n as usize);
        ext::write64((pos >> 31) as u32, pos as u32, RING_WRITE_POS);
        ext::delay_us(RING_STEP_US);
        done += n;
    }
}

/// The `play` command: `play <tune #>`; -1 without exactly one argument.
pub fn play_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    if argc != 2 {
        return u32::MAX;
    }
    av_volume_init(ext::atoi(unsafe { *argv.add(1) }));
    0
}

/// Swap each pair of bytes of the `len` bytes at `buf` (an odd last byte stays), letting the lock
/// release hook run every `period` blocks of 16 bytes.
pub fn play_tune_sequence(buf: u32, len: u32) {
    swap_pairs(buf as usize, len);
}

fn swap_pairs(buf: usize, len: u32) {
    let period = if *SWAP_SCALE_ON.get() != 0 {
        (SWAP_SCALE.get().wrapping_mul(80) as i32 / 16) as u32
    } else {
        SWAP_PERIOD_DEFAULT
    };
    let (mut blocks, mut rest, mut p) = (len >> 4, len & 15, buf);
    let swap = |p: usize, n: usize| {
        for i in (0..n).step_by(2) {
            unsafe {
                let (a, b) = ((p + i) as *mut u8, (p + i + 1) as *mut u8);
                let (x, y) = (core::ptr::read_volatile(a), core::ptr::read_volatile(b));
                core::ptr::write_volatile(a, y);
                core::ptr::write_volatile(b, x);
            }
        }
    };
    if blocks != 0 {
        blocks -= 1;
        loop {
            swap(p, 16);
            p += 16;
            if period == 0 {
                ext::divide_by_zero();
            }
            if blocks % period == 0 {
                ext::lock_release();
            }
            if blocks == 0 {
                break;
            }
            blocks -= 1;
        }
    }
    while rest >= 2 {
        swap(p, 2);
        p += 2;
        rest -= 2;
    }
}

#[cfg(test)]
#[path = "audio_chime_tests.rs"]
mod tests;
