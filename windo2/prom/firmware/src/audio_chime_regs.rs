//! The audio block, its codec and the numbers of the start-up tunes.

/// Codec command word: register number at bit 17, data in the low half; bit 16 asks for a read.
pub const CODEC_COMMAND: u32 = 0xbf30_0008;
/// The codec's answer to a read command, in the low half.
pub const CODEC_REPLY: u32 = 0xbf30_0018;
pub const CODEC_REG_SHIFT: u32 = 17;
pub const CODEC_READ: u32 = 0x1_0000;

/// Output ring: its control word, the write position and the register that takes the ring's physical address.
pub const RING_CONTROL: u32 = 0xbf30_0040;
pub const RING_WRITE_POS: u32 = 0xbf30_0050;
pub const RING_BASE: u32 = 0xbf31_0000;
pub const RING_RESET: u32 = 0x400;
pub const RING_RUN: u32 = 0x200;
/// The ring is 4 KiB, the first 4 KiB past the tile; bits 4 up of the status word hold the play position.
pub const RING_BYTES: i32 = 0x1000;
pub const RING_OFFSET: usize = 0x1000;
pub const POSITION_MASK: i32 = 0xfe0;
/// Most the player puts into the ring in one go (the ring less 16 bytes).
pub const RING_CHUNK: i32 = 0xff0;
pub const PHYS_MASK: u32 = 0x1fff_ffff;

/// Codec register 0 bits: set while the codec is initialising, and while it powers up.
pub const STATUS_INIT: u32 = 0x8000;
pub const STATUS_POWER: u32 = 0x4000;

pub const REG_STATUS: u32 = 0x00;
pub const REG_04: u32 = 0x04;
pub const REG_08: u32 = 0x08;
pub const REG_09: u32 = 0x09;
pub const REG_0A: u32 = 0x0a;
pub const REG_0F: u32 = 0x0f;
pub const REG_11: u32 = 0x11;
pub const REG_19: u32 = 0x19;
pub const REG_1A: u32 = 0x1a;
pub const REG_1B: u32 = 0x1b;
pub const REG_1C: u32 = 0x1c;

/// Bits the power-up sequence sets in registers 0x1a, 0x19, 0x1b and 0x1c, and clears in 0x1c and 8.
pub const REG_1A_SET: u32 = 0x595;
pub const REG_19_SET: u32 = 0x4000;
pub const REG_1B_SET: u32 = 0x3d3;
pub const REG_1C_CLEAR: u32 = 0x8000;
pub const REG_1C_SET: u32 = 0x3800;
pub const REG_08_KEEP: u32 = 0xff9f;
pub const REG_04_AUDIOPASS: u32 = 0x808;
pub const REG_0F_VALUE: u32 = 0xd0a;
pub const REG_11_VALUE: u32 = 0x84d0;

/// Settling times (microseconds) and the base unit the register accesses scale.
pub const UNIT_FIRST: u32 = 0x2a;
pub const UNIT_SECOND: u32 = 0x20;
pub const RESET_PULSE_US: u32 = 1;
pub const RETRY_US: [u32; 2] = [500, 300];
pub const AFTER_FIRST_WRITE_US: u32 = 294;
pub const POWER_WAIT_US: u32 = 480_000;
pub const POWER_RETRY_US: u32 = 100_000;
pub const RING_RESET_US: u32 = 1000;
pub const RING_STEP_US: u32 = 1000;

/// The codec registers' contents at start: a shadow the writes and reads keep (halfwords, by register).
pub const SHADOW_RESET: [u16; 32] = [
    0xc001, 0x0000, 0x0000, 0x8888, 0x8888, 0x8888, 0x8888, 0x8888, 0x8860, 0x8888, 0x8888, 0x0000, 0x0000, 0x8080,
    0x8080, 0x0000, 0x00ff, 0xbb80, 0x0000, 0x00ff, 0xbb80, 0x0000, 0x00ff, 0xbb80, 0x0000, 0x0000, 0x0000, 0x00c0,
    0xc400, 0x0000, 0x0000, 0x0000,
];

/// Where the player builds its sound: the start of the free RAM it hands out in order.
pub const PCM_BASE: usize = 0xa140_0400;

/// The noise generator: seed = ((seed * MUL + ADD) >> 1) - 1, scaled to [-2, 0).
pub const NOISE_MUL: u32 = 0x41c6_4e6d;
pub const NOISE_ADD: u32 = 0x3039;
pub const NOISE_SCALE: f32 = 1.0 / 2_147_483_648.0;
/// The stale stack word stock starts its first voice from at the start-up chime: the last store to that
/// slot in a stock text-console boot (a code address, 0x81044878 wrote it). Other boots and `play` find others.
pub const NOISE_SEED_FIRST: u32 = 0x8104_43f0;

/// The tune data in the stock segment: 32-byte voice records, tunes back to back.
/// A voice: delay-line length, samples, output offset (words), amplitude, then four filter terms (floats).
pub const VOICE_BYTES: u32 = 0x20;
pub const VOICE_LENGTH: u32 = 0x00;
pub const VOICE_SAMPLES: u32 = 0x04;
pub const VOICE_OFFSET: u32 = 0x08;
pub const VOICE_AMPLITUDE: u32 = 0x0c;
pub const VOICE_TERM_A: u32 = 0x10;
pub const VOICE_TERM_B: u32 = 0x14;
pub const VOICE_TERM_C: u32 = 0x18;
pub const VOICE_TERM_D: u32 = 0x1c;

/// One tune: where its voices are, the size term of its buffer (the buffer is four times this, rounded up
/// to 64 bytes), how many voices it has and the longest delay line among them.
pub struct Tune {
    pub voices_at: u32,
    pub size: u32,
    pub voices: u32,
    pub longest: u32,
}

/// Tunes 0 to 10, as the `play` command numbers them.
pub const TUNES: [Tune; 11] = [
    Tune { voices_at: 0x8105_4ab4, size: 0x1e576, voices: 7, longest: 0xa8 },
    Tune { voices_at: 0x8105_44f4, size: 0x1ec2f, voices: 5, longest: 0x53 },
    Tune { voices_at: 0x8105_46b4, size: 0x22740, voices: 6, longest: 0x70 },
    Tune { voices_at: 0x8105_4434, size: 0x21f4b, voices: 6, longest: 0x53 },
    Tune { voices_at: 0x8105_4394, size: 0x1eb23, voices: 5, longest: 0x37 },
    Tune { voices_at: 0x8105_4594, size: 0x1ec2f, voices: 5, longest: 0x53 },
    Tune { voices_at: 0x8105_4634, size: 0x1ef43, voices: 4, longest: 0x63 },
    Tune { voices_at: 0x8105_4774, size: 0x21119, voices: 5, longest: 0xa8 },
    Tune { voices_at: 0x8105_4814, size: 0x1e576, voices: 7, longest: 0xa8 },
    Tune { voices_at: 0x8105_48f4, size: 0x1e576, voices: 7, longest: 0xa8 },
    Tune { voices_at: 0x8105_49d4, size: 0x1e576, voices: 7, longest: 0xa8 },
];

/// The configuration node the installer adds: controller class, audio type, input and output, with
/// the identifier "A3".
pub const NODE_CLASS: u32 = 5;
pub const NODE_TYPE: u32 = 0x19;
pub const NODE_FLAGS: u32 = 0x60;
pub const NODE_VERSION_REVISION: u32 = 1 << 16 | 10;
pub const NODE_AFFINITY: u32 = 1;
pub const NODE_ID_LENGTH: u32 = 3;
pub const NODE_KEY: u32 = 1;

/// Blocks of 16 bytes between the byte swap's pauses when the two scale words are unset.
pub const SWAP_PERIOD_DEFAULT: u32 = 0xc350;
