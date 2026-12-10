//! The rate code table and the sample word layout.

pub const MIN_RATE: u32 = 8000;
pub const MAX_RATE: u32 = 192_000;

/// `mad_set_rate`'s rows, tested in order: a request below `limit` snaps to `hz` and writes `code` to MT01. Code 13 is not produced.
/// The codes equal the datasheet's table; the limits are the shipped driver's alone.
const ROWS: [(u32, u32, u8); 14] = [
    (8800, 8000, 6),
    (10312, 9600, 3),
    (11512, 11025, 10),
    (14000, 12000, 2),
    (19025, 16000, 5),
    (23025, 22050, 9),
    (28000, 24000, 1),
    (38050, 32000, 4),
    (46050, 44100, 8),
    (56000, 48000, 0),
    (76100, 64000, 15),
    (91076, 88200, 11),
    (136200, 96000, 7),
    (184200, 176400, 12),
];

/// The rate the chip is set to for a request of `hz`, and its MT01 code. `None` for 0 (no rate asked for).
pub fn snap_rate(hz: u32) -> Option<(u32, u8)> {
    if hz == 0 {
        return None;
    }
    Some(ROWS.iter().find(|r| hz < r.0).map_or((MAX_RATE, 14), |r| (r.1, r.2)))
}

/// A 16-bit sample as the engine takes it: a 24-bit sample sits in bits 31:8 of a 32-bit word, so 16 bits go in 31:16.
pub const fn word_from_i16(s: i16) -> u32 {
    (s as u16 as u32) << 16
}

/// The top 16 bits of a sample word.
pub const fn i16_from_word(w: u32) -> i16 {
    (w >> 16) as u16 as i16
}

pub const fn word_from_i24(s: i32) -> u32 {
    (s << 8) as u32
}

/// A recorded word as a signed 24-bit sample (the shipped driver shifts right by 8, arithmetically).
pub const fn i24_from_word(w: u32) -> i32 {
    (w as i32) >> 8
}

/// Whether a wave format at `hz` can be played: one of the shipped driver's own rates (not a snapped neighbour), and on a board that
/// takes the AC'97 path only 48 kHz, which is all [`crate::Chip::set_rate`] accepts there.
pub fn rate_ok(variant: crate::Variant, hz: u32) -> bool {
    snap_rate(hz).is_some_and(|(r, _)| r == hz) && (variant == crate::Variant::Revolution || hz == 48_000)
}

/// `WAVEOUTCAPS.dwFormats` for the board: every PCM format of the 11.025, 22.05 and 44.1 kHz groups NT 4.0's structure can name. Other
/// rates the chip plays are reached by format queries. A board on the AC'97 path plays 48 kHz only, which the structure cannot name.
pub fn caps_formats(variant: crate::Variant) -> u32 {
    if variant == crate::Variant::Revolution { 0xfff } else { 0 }
}
