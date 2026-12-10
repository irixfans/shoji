//! A video timing as the miniport takes it: the 320-byte structure IRIX's board manager loads (odsy `devices/display/README.md`,
//! "The 320-byte timing structure"), with its frame and line tables inline instead of by pointer, collected into one registry
//! value that `tools/odsy-modes` writes from the user's `.vfo` files. Every word the loader does not use, and every case whose
//! board behaviour is not published, is refused here, so the mode set never sees one.
//!
//! The value (little-endian fields): `"ODSM"`, version, mode count; then per mode its refresh rate in hertz, the frame table's
//! and the line table's entry counts, the 320-byte record (words big-endian, as the structure is), the frame table and the line
//! table as 16-bit little-endian entries, each table padded to a word.

pub const RECORD_LEN: usize = 320;
pub const MAGIC: [u8; 4] = *b"ODSM";
pub const VERSION: u32 = 1;
/// The shipped ODSY directory converts to 18 modes at most; the miniport keeps no copy, so the cap bounds only the walk.
pub const MAX_MODES: usize = 32;
/// The frame table's area is 128 words at display address 0x2400, the line table's 1024 at 0x2000 (README, "Frame and line tables").
pub const FRAME_MAX: usize = 256;
pub const LINE_MAX: usize = 2048;
/// The scan-out the firmware sized the surfaces for; the drawable's pitch is fixed at 80 tiles (`setup`).
pub const MAX_WIDTH: u32 = 1280;
pub const MAX_HEIGHT: u32 = 1024;

const HEADER: usize = 12;
const ENTRY_HEADER: usize = 12;

/// Byte offsets of the record's words (README table).
pub mod at {
    pub const FRAME_PTR: usize = 0;
    pub const FRAME_LEN: usize = 8;
    pub const LINE_PTR: usize = 16;
    pub const LINE_LEN: usize = 24;
    pub const VTG_CONTROL: usize = 28;
    pub const VTG_INIT: usize = 32;
    pub const VTG_CHAN_EN: usize = 36;
    /// Twelve words for display addresses 0x27c0 to 0x27cb.
    pub const GENLOCK: usize = 40;
    pub const GENLOCK_WORDS: usize = 12;
    pub const GENLOCK_CONTROL: usize = 88;
    /// Eight clock-part register bytes for the part at two-wire address 0x26, in the order they are written (registers 5, 4, 2, 3, 0, 1, 7, 6).
    pub const CLOCK_A: usize = 96;
    /// Eight bytes for the part at 0x58, registers 0 to 7.
    pub const CLOCK_B: usize = 128;
    pub const DAC_CONTROL: usize = 160;
    pub const DATA_PATH: usize = 164;
    pub const SM_CONTROL: usize = 168;
    pub const WIDTH: usize = 176;
    pub const HEIGHT: usize = 180;
    pub const FLAGS: usize = 200;
    pub const DCB_CLOCK: usize = 208;
    pub const DDC_CLOCK: usize = 212;
    pub const I2C_CLOCK: usize = 216;
    pub const SYNC_MODE: usize = 220;
    pub const GENLOCK_FLAG: usize = 224;
}

/// Bits of the flags word (offset 200), from the X module's builder (README, "The 320-byte structure builder").
pub mod flag {
    pub const INTERLACED: u32 = 1 << 0;
    pub const STEREO: u32 = 1 << 2;
    pub const FULL_SCREEN_STEREO: u32 = 1 << 3;
    pub const DUAL_HEAD: u32 = 1 << 4;
    pub const FIELD_SEQUENTIAL: u32 = 1 << 5;
}

/// Words nothing published gives a value to, by byte offset. The builder stores 0 in 92, 188, 204, 228, 232, 256, 284, 312 and 316;
/// 260, 292 and 304 come from the pixel clock by constants and a divider search that are not published.
const UNKNOWN_WORDS: [usize; 12] = [92, 188, 204, 228, 232, 256, 260, 284, 292, 304, 312, 316];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The value is cut short, has another magic or version, or a count or length points past its end.
    Blob,
    TooManyModes,
    /// A table is empty, longer than the board's area, or the frame table is not (position, repeat) pairs ending in (0, 0).
    Table,
    /// A pointer word is set: pointers mean nothing inside a registry value.
    Pointer,
    /// The length words disagree with the tables that follow.
    Length,
    /// A word nothing published gives a value to is not zero (its byte offset).
    UnknownWord(usize),
    /// Flags other than interlaced and field-sequential: stereo and dual-head need board state this driver does not set.
    Flags(u32),
    /// Word 220 is -2: the external-sync form, which needs the genlock interrupt and the second clock programming.
    ExternalSync,
    /// Word 224 is set: the genlock enable, with its interrupt.
    Genlock,
    /// Zero, or larger than the 1280 x 1024 the surfaces are sized for.
    Size,
}

/// One mode's view into the value.
#[derive(Clone, Copy, Debug)]
pub struct Mode<'a> {
    pub hz: u32,
    record: &'a [u8],
    frame: &'a [u8],
    line: &'a [u8],
}

impl<'a> Mode<'a> {
    /// The big-endian word at byte offset `off` of the record.
    pub fn word(&self, off: usize) -> u32 {
        u32::from_be_bytes([self.record[off], self.record[off + 1], self.record[off + 2], self.record[off + 3]])
    }

    pub fn width(&self) -> u32 {
        self.word(at::WIDTH)
    }

    pub fn height(&self) -> u32 {
        self.word(at::HEIGHT)
    }

    pub fn frame_entries(&self) -> usize {
        self.frame.len() / 2
    }

    pub fn line_entries(&self) -> usize {
        self.line.len() / 2
    }

    pub fn frame_entry(&self, i: usize) -> u16 {
        u16::from_le_bytes([self.frame[2 * i], self.frame[2 * i + 1]])
    }

    pub fn line_entry(&self, i: usize) -> u16 {
        u16::from_le_bytes([self.line[2 * i], self.line[2 * i + 1]])
    }

    /// The clock register bytes the mode set writes: (register, value) in write order, for the part at 0x26 or at 0x58.
    pub fn clock(&self, second_part: bool) -> [(u8, u8); 8] {
        const ORDER_A: [u8; 8] = [5, 4, 2, 3, 0, 1, 7, 6];
        core::array::from_fn(|i| {
            if second_part {
                (i as u8, self.word(at::CLOCK_B + 4 * i) as u8)
            } else {
                (ORDER_A[i], self.word(at::CLOCK_A + 4 * i) as u8)
            }
        })
    }

    /// What the mode set can and cannot do with this record. Everything it refuses is a case whose board behaviour is not published.
    pub fn check(&self) -> Result<(), Refusal> {
        let (fl, ll) = (self.frame_entries(), self.line_entries());
        if fl == 0 || ll == 0 || fl > FRAME_MAX || ll > LINE_MAX || fl % 2 != 0 || self.frame_entry(fl - 2) != 0 || self.frame_entry(fl - 1) != 0 {
            return Err(Refusal::Table);
        }
        if (0..8).any(|i| self.record[at::FRAME_PTR + i] != 0 || self.record[at::LINE_PTR + i] != 0) {
            return Err(Refusal::Pointer);
        }
        if self.word(at::FRAME_LEN) as usize != fl || self.word(at::LINE_LEN) as usize != ll {
            return Err(Refusal::Length);
        }
        if let Some(&off) = UNKNOWN_WORDS.iter().find(|&&o| self.word(o) != 0) {
            return Err(Refusal::UnknownWord(off));
        }
        let flags = self.word(at::FLAGS);
        let known = flag::INTERLACED | flag::FIELD_SEQUENTIAL;
        if flags & !known != 0 {
            return Err(Refusal::Flags(flags & !known));
        }
        if self.word(at::SYNC_MODE) as i32 == -2 {
            return Err(Refusal::ExternalSync);
        }
        if self.word(at::GENLOCK_FLAG) != 0 {
            return Err(Refusal::Genlock);
        }
        let (w, h) = (self.width(), self.height());
        if w == 0 || h == 0 || w > MAX_WIDTH || h > MAX_HEIGHT {
            return Err(Refusal::Size);
        }
        Ok(())
    }
}

/// The registry value, walked by entry. Nothing is copied.
#[derive(Clone, Copy, Debug)]
pub struct Modes<'a> {
    data: &'a [u8],
    count: usize,
}

fn le(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl<'a> Modes<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Refusal> {
        if data.get(..4) != Some(&MAGIC[..]) || le(data, 4) != Some(VERSION) {
            return Err(Refusal::Blob);
        }
        let count = le(data, 8).ok_or(Refusal::Blob)? as usize;
        if count > MAX_MODES {
            return Err(Refusal::TooManyModes);
        }
        let m = Modes { data, count };
        // every entry lies inside the value, so `get` cannot fail on a later walk
        (0..count).try_for_each(|i| m.get(i).map(drop))?;
        Ok(m)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Entry `i`, located by walking the entries before it.
    pub fn get(&self, i: usize) -> Result<Mode<'a>, Refusal> {
        if i >= self.count {
            return Err(Refusal::Blob);
        }
        let mut at = HEADER;
        for _ in 0..i {
            at = self.entry(at)?.1;
        }
        Ok(self.entry(at)?.0)
    }

    /// The entry at byte offset `at` and the offset of the next.
    fn entry(&self, at: usize) -> Result<(Mode<'a>, usize), Refusal> {
        let hz = le(self.data, at).ok_or(Refusal::Blob)?;
        let fl = le(self.data, at + 4).ok_or(Refusal::Blob)? as usize;
        let ll = le(self.data, at + 8).ok_or(Refusal::Blob)? as usize;
        if fl > FRAME_MAX || ll > LINE_MAX {
            return Err(Refusal::Table);
        }
        let rec = at + ENTRY_HEADER;
        let frame = rec + RECORD_LEN;
        let line = frame + (fl * 2).next_multiple_of(4);
        let end = line + (ll * 2).next_multiple_of(4);
        if end > self.data.len() {
            return Err(Refusal::Blob);
        }
        let d = self.data;
        Ok((Mode { hz, record: &d[rec..frame], frame: &d[frame..frame + fl * 2], line: &d[line..line + ll * 2] }, end))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::vec::Vec;

    /// A record the checks accept: 1280 x 1024, flags 0, every unknown word 0.
    pub fn record(frame: usize, line: usize) -> [u8; RECORD_LEN] {
        let mut r = [0u8; RECORD_LEN];
        let mut set = |off: usize, v: u32| r[off..off + 4].copy_from_slice(&v.to_be_bytes());
        set(at::FRAME_LEN, frame as u32);
        set(at::LINE_LEN, line as u32);
        set(at::WIDTH, 1280);
        set(at::HEIGHT, 1024);
        r
    }

    pub fn entry(out: &mut Vec<u8>, hz: u32, rec: &[u8; RECORD_LEN], frame: &[u16], line: &[u16]) {
        for v in [hz, frame.len() as u32, line.len() as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(rec);
        for t in [frame, line] {
            t.iter().for_each(|e| out.extend_from_slice(&e.to_le_bytes()));
            out.resize(out.len().next_multiple_of(4), 0);
        }
    }

    pub fn header(count: u32) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&MAGIC);
        v.extend_from_slice(&VERSION.to_le_bytes());
        v.extend_from_slice(&count.to_le_bytes());
        v
    }

    const FRAME: [u16; 4] = [0, 1, 0, 0];
    // odd length: the second table's pad halfword is part of the layout
    const LINE: [u16; 5] = [0x8001, 2, 3, 4, 5];

    fn one(rec: &[u8; RECORD_LEN], frame: &[u16], line: &[u16]) -> Vec<u8> {
        let mut v = header(1);
        entry(&mut v, 60, rec, frame, line);
        v
    }

    fn refuse(rec: [u8; RECORD_LEN], frame: &[u16], line: &[u16]) -> Refusal {
        let v = one(&rec, frame, line);
        Modes::parse(&v).unwrap().get(0).unwrap().check().unwrap_err()
    }

    fn good() -> [u8; RECORD_LEN] {
        record(FRAME.len(), LINE.len())
    }

    fn with(off: usize, v: u32) -> [u8; RECORD_LEN] {
        let mut r = good();
        r[off..off + 4].copy_from_slice(&v.to_be_bytes());
        r
    }

    #[test]
    fn a_good_value_walks_to_each_entry_and_passes_the_checks() {
        let mut v = header(3);
        for (hz, w) in [(60, 1280u32), (72, 1024), (75, 640)] {
            let mut r = good();
            r[at::WIDTH..at::WIDTH + 4].copy_from_slice(&w.to_be_bytes());
            entry(&mut v, hz, &r, &FRAME, &LINE);
        }
        let m = Modes::parse(&v).unwrap();
        assert_eq!(m.len(), 3);
        for (i, (hz, w)) in [(60, 1280), (72, 1024), (75, 640)].into_iter().enumerate() {
            let e = m.get(i).unwrap();
            assert_eq!((e.hz, e.width(), e.height()), (hz, w, 1024));
            assert_eq!((e.frame_entries(), e.line_entries()), (4, 5));
            assert_eq!((e.frame_entry(1), e.line_entry(0), e.line_entry(4)), (1, 0x8001, 5));
            assert_eq!(e.check(), Ok(()));
        }
        assert_eq!(m.get(3).unwrap_err(), Refusal::Blob);
    }

    #[test]
    fn the_clock_bytes_come_in_the_order_each_part_is_written() {
        let mut r = good();
        for i in 0..8 {
            r[at::CLOCK_A + 4 * i + 3] = 0xa0 + i as u8;
            r[at::CLOCK_B + 4 * i + 3] = 0xb0 + i as u8;
        }
        // a word's low byte is the register value; the high bytes are ignored
        r[at::CLOCK_A] = 0xff;
        let v = one(&r, &FRAME, &LINE);
        let e = Modes::parse(&v).unwrap().get(0).unwrap();
        assert_eq!(e.clock(false), [(5, 0xa0), (4, 0xa1), (2, 0xa2), (3, 0xa3), (0, 0xa4), (1, 0xa5), (7, 0xa6), (6, 0xa7)]);
        assert_eq!(e.clock(true), [(0, 0xb0), (1, 0xb1), (2, 0xb2), (3, 0xb3), (4, 0xb4), (5, 0xb5), (6, 0xb6), (7, 0xb7)]);
    }

    #[test]
    fn a_damaged_value_is_refused_whole() {
        let ok = one(&good(), &FRAME, &LINE);
        assert!(Modes::parse(&ok).is_ok());
        let mut bad = ok.clone();
        bad[0] = b'X';
        assert_eq!(Modes::parse(&bad).unwrap_err(), Refusal::Blob);
        let mut bad = ok.clone();
        bad[4] = 2;
        assert_eq!(Modes::parse(&bad).unwrap_err(), Refusal::Blob);
        // cut anywhere short of the last table's pad
        for n in [0, 3, 11, 12, 20, 331, ok.len() - 5] {
            assert_eq!(Modes::parse(&ok[..n]).unwrap_err(), Refusal::Blob, "cut at {n}");
        }
        // a count past what the value holds
        let mut bad = ok.clone();
        bad[8] = 2;
        assert_eq!(Modes::parse(&bad).unwrap_err(), Refusal::Blob);
        let mut bad = ok;
        bad[8] = MAX_MODES as u8 + 1;
        assert_eq!(Modes::parse(&bad).unwrap_err(), Refusal::TooManyModes);
    }

    #[test]
    fn a_table_longer_than_the_boards_area_is_refused_without_reading_it() {
        let mut v = header(1);
        v.extend_from_slice(&60u32.to_le_bytes());
        v.extend_from_slice(&(FRAME_MAX as u32 + 2).to_le_bytes());
        v.extend_from_slice(&5u32.to_le_bytes());
        assert_eq!(Modes::parse(&v).unwrap_err(), Refusal::Table);
    }

    #[test]
    fn the_tables_must_fit_the_boards_areas_and_end_as_the_frame_table_does() {
        assert_eq!(refuse(record(0, 5), &[], &LINE), Refusal::Table);
        assert_eq!(refuse(record(4, 0), &FRAME, &[]), Refusal::Table);
        // an odd frame table is not whole pairs
        assert_eq!(refuse(record(3, 5), &[0, 1, 0], &LINE), Refusal::Table);
        // and must end with the (0, 0) pair
        assert_eq!(refuse(record(4, 5), &[0, 1, 0, 1], &LINE), Refusal::Table);
        let frame = [0u16; FRAME_MAX];
        let line = [0u16; LINE_MAX + 1];
        let v = one(&record(FRAME_MAX, LINE_MAX), &frame, &line[..LINE_MAX]);
        assert_eq!(Modes::parse(&v).unwrap().get(0).unwrap().check(), Ok(()));
        let v = one(&record(FRAME_MAX, LINE_MAX + 1), &frame, &line);
        assert_eq!(Modes::parse(&v).unwrap_err(), Refusal::Table);
    }

    #[test]
    fn pointers_and_wrong_lengths_are_refused() {
        for off in [at::FRAME_PTR, at::FRAME_PTR + 4, at::LINE_PTR, at::LINE_PTR + 4] {
            assert_eq!(refuse(with(off, 1), &FRAME, &LINE), Refusal::Pointer, "word at {off}");
        }
        assert_eq!(refuse(with(at::FRAME_LEN, 2), &FRAME, &LINE), Refusal::Length);
        assert_eq!(refuse(with(at::LINE_LEN, 6), &FRAME, &LINE), Refusal::Length);
    }

    #[test]
    fn every_word_nothing_gives_a_value_to_must_be_zero() {
        for &off in UNKNOWN_WORDS.iter() {
            assert_eq!(refuse(with(off, 1), &FRAME, &LINE), Refusal::UnknownWord(off), "word at {off}");
        }
        // words the builder fills or the loader reads are not on the list
        for off in [at::VTG_CONTROL, at::GENLOCK, at::CLOCK_A, at::CLOCK_B, at::DAC_CONTROL, 172, 184, 192, 196, 252, 264, 296, 308] {
            assert_eq!(UNKNOWN_WORDS.contains(&off), false, "word at {off}");
        }
    }

    #[test]
    fn only_interlace_and_field_sequential_pass_the_flags() {
        let ok = flag::INTERLACED | flag::FIELD_SEQUENTIAL;
        let v = one(&with(at::FLAGS, ok), &FRAME, &LINE);
        assert_eq!(Modes::parse(&v).unwrap().get(0).unwrap().check(), Ok(()));
        for bad in [flag::STEREO, flag::FULL_SCREEN_STEREO, flag::DUAL_HEAD, 1 << 1, 1 << 6, 1 << 31] {
            assert_eq!(refuse(with(at::FLAGS, bad | flag::INTERLACED), &FRAME, &LINE), Refusal::Flags(bad));
        }
    }

    #[test]
    fn external_sync_and_genlock_are_refused() {
        assert_eq!(refuse(with(at::SYNC_MODE, -2i32 as u32), &FRAME, &LINE), Refusal::ExternalSync);
        // every other value is the plain form
        for plain in [0, 1, 2, -1i32 as u32, 0xfffe_0000] {
            let v = one(&with(at::SYNC_MODE, plain), &FRAME, &LINE);
            assert_eq!(Modes::parse(&v).unwrap().get(0).unwrap().check(), Ok(()), "{plain:#x}");
        }
        assert_eq!(refuse(with(at::GENLOCK_FLAG, 1), &FRAME, &LINE), Refusal::Genlock);
    }

    #[test]
    fn a_mode_larger_than_the_surfaces_or_empty_is_refused() {
        for (w, h) in [(0, 1024), (1280, 0), (1281, 1024), (1280, 1025), (1920, 1200)] {
            let mut r = good();
            r[at::WIDTH..at::WIDTH + 4].copy_from_slice(&(w as u32).to_be_bytes());
            r[at::HEIGHT..at::HEIGHT + 4].copy_from_slice(&(h as u32).to_be_bytes());
            assert_eq!(refuse(r, &FRAME, &LINE), Refusal::Size, "{w} x {h}");
        }
        let mut r = good();
        r[at::WIDTH..at::WIDTH + 4].copy_from_slice(&640u32.to_be_bytes());
        r[at::HEIGHT..at::HEIGHT + 4].copy_from_slice(&480u32.to_be_bytes());
        let v = one(&r, &FRAME, &LINE);
        assert_eq!(Modes::parse(&v).unwrap().get(0).unwrap().check(), Ok(()));
    }
}
