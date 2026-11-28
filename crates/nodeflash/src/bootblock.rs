//! The dual-order boot block and the little-endian stub. What a little-endian CPU reads from a
//! flash word is unknown (chips `platforms/ip35/dual-boot.md`), so it is built for a named `Lane`.
use alloc::vec::Vec;

/// What a little-endian CPU reads when it fetches a word at flash offset `A`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    /// The bytes at `A` to `A+3`, least significant first. This is what QEMU's flash model does
    /// (an approximation of the hardware, which is unknown).
    Bytes,
    /// The image word at `A` (the node controller follows the CPU's order). Inferred as one of two readings.
    Words,
    /// The image word at `A ^ 4` (the controller hands the doubleword over unchanged). Inferred as the other.
    WordPairs,
    /// Not a reading: a block and stub built to run under both `Words` and `WordPairs`, so the build needs no answer.
    Either,
}

impl Lane {
    /// The word a little-endian CPU gets at flash offset `off` from the stored image.
    pub fn le_fetch(self, flash: &[u8], off: usize) -> u32 {
        let be = |o: usize| u32::from_be_bytes(flash[o..o + 4].try_into().unwrap());
        match self {
            Lane::Bytes => u32::from_le_bytes(flash[off..off + 4].try_into().unwrap()),
            Lane::Words => be(off),
            Lane::WordPairs => be(off ^ 4),
            Lane::Either => panic!("Either names a build that runs under both readings, not a reading"),
        }
    }
}

/// One-instruction encoders for the words the block and the stub use.
pub mod asm {
    pub const ZERO: u32 = 0;
    pub const A0: u32 = 4;
    pub const T0: u32 = 8;
    pub const T1: u32 = 9;
    pub const T2: u32 = 10;
    pub const T3: u32 = 11;
    pub const T4: u32 = 12;
    pub const T5: u32 = 13;
    pub const T6: u32 = 14;
    pub const T7: u32 = 15;
    pub const T8: u32 = 24;
    pub const T9: u32 = 25;

    pub const NOP: u32 = 0;

    fn r(rs: u32, rt: u32, rd: u32, sa: u32, funct: u32) -> u32 {
        rs << 21 | rt << 16 | rd << 11 | sa << 6 | funct
    }
    fn i(op: u32, rs: u32, rt: u32, imm: u32) -> u32 {
        op << 26 | rs << 21 | rt << 16 | (imm & 0xffff)
    }
    pub fn sll(rd: u32, rt: u32, sa: u32) -> u32 {
        r(0, rt, rd, sa, 0)
    }
    pub fn srl(rd: u32, rt: u32, sa: u32) -> u32 {
        r(0, rt, rd, sa, 2)
    }
    pub fn jr(rs: u32) -> u32 {
        r(rs, 0, 0, 0, 8)
    }
    pub fn dsll32(rd: u32, rt: u32, sa: u32) -> u32 {
        r(0, rt, rd, sa, 0x3c)
    }
    pub fn dsrl32(rd: u32, rt: u32, sa: u32) -> u32 {
        r(0, rt, rd, sa, 0x3e)
    }
    pub fn sync() -> u32 {
        0xf
    }
    pub fn and(rd: u32, rs: u32, rt: u32) -> u32 {
        r(rs, rt, rd, 0, 0x24)
    }
    pub fn or(rd: u32, rs: u32, rt: u32) -> u32 {
        r(rs, rt, rd, 0, 0x25)
    }
    pub fn j(target: u32) -> u32 {
        0x0800_0000 | (target >> 2) & 0x03ff_ffff
    }
    /// `beq`/`bne` with the offset in words from the delay slot.
    pub fn beq(rs: u32, rt: u32, off: i32) -> u32 {
        i(4, rs, rt, off as u32)
    }
    pub fn bne(rs: u32, rt: u32, off: i32) -> u32 {
        i(5, rs, rt, off as u32)
    }
    pub fn addiu(rt: u32, rs: u32, imm: u32) -> u32 {
        i(9, rs, rt, imm)
    }
    pub fn daddiu(rt: u32, rs: u32, imm: u32) -> u32 {
        i(0x19, rs, rt, imm)
    }
    pub fn andi(rt: u32, rs: u32, imm: u32) -> u32 {
        i(0xc, rs, rt, imm)
    }
    pub fn ori(rt: u32, rs: u32, imm: u32) -> u32 {
        i(0xd, rs, rt, imm)
    }
    pub fn lui(rt: u32, imm: u32) -> u32 {
        i(0xf, 0, rt, imm)
    }
    pub fn lw(rt: u32, base: u32, off: u32) -> u32 {
        i(0x23, base, rt, off)
    }
    pub fn sw(rt: u32, base: u32, off: u32) -> u32 {
        i(0x2b, base, rt, off)
    }
    pub fn sd(rt: u32, base: u32, off: u32) -> u32 {
        i(0x3f, base, rt, off)
    }
    pub fn ld(rt: u32, base: u32, off: u32) -> u32 {
        i(0x37, base, rt, off)
    }
    /// `mfc0 rt, Status` (register 12).
    pub fn mfc0_status(rt: u32) -> u32 {
        0x4000_0000 | rt << 16 | 12 << 11
    }
    /// `mtc0 rt, Status`.
    pub fn mtc0_status(rt: u32) -> u32 {
        0x4080_0000 | rt << 16 | 12 << 11
    }
    /// `mfc0 rt, Config` (register 16, select 0).
    pub fn mfc0_config(rt: u32) -> u32 {
        0x4000_0000 | rt << 16 | 16 << 11
    }
}
use asm::*;

/// Where the two entries are, as flash offsets.
#[derive(Clone, Copy, Debug)]
pub struct Entries {
    /// The stock reset code, the target of the stock first word (`0x800` on IP27, `0x400` on IP35).
    pub stock: u32,
    /// Our little-endian stub.
    pub stub: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TemplateError {
    /// The first words are not the stock `j` and `nop` this layout needs to find.
    StockVector,
    /// Under the byte reading the stock first word, read little-endian, is not a harmless instruction.
    NotHarmless,
}

const KSEG1_FLASH: u32 = 0xbfc0_0000;

fn get(sector0: &[u8], word_index: usize) -> u32 {
    u32::from_be_bytes(sector0[word_index * 4..word_index * 4 + 4].try_into().unwrap())
}

/// A SPECIAL instruction that cannot fault: `movn`, `movz` or a shift.
fn harmless(word: u32) -> bool {
    word >> 26 == 0 && matches!(word & 0x3f, 0 | 2 | 3 | 0xa | 0xb)
}

/// The bytes the template puts at the head of the sector and where: for the byte reading two words
/// at `0x8` (the stock `j` and `nop` at `0x0` stay), for the others a jump to the stub at `0x0`.
pub fn template(sector0: &[u8], lane: Lane, e: Entries) -> Result<(usize, Vec<u8>), TemplateError> {
    let stub = j(KSEG1_FLASH + e.stub);
    let mut out = Vec::new();
    match lane {
        Lane::Bytes => {
            if get(sector0, 0) != j(KSEG1_FLASH + e.stock) || get(sector0, 1) != NOP {
                return Err(TemplateError::StockVector);
            }
            if !harmless(get(sector0, 0).swap_bytes()) {
                return Err(TemplateError::NotHarmless);
            }
            // A little-endian CPU reads word 0 as a harmless instruction and word 1 as the nop,
            // then word 2 swapped: our jump. A big-endian CPU has left at word 0.
            out.extend(stub.swap_bytes().to_be_bytes());
            out.extend(NOP.to_be_bytes());
            Ok((8, out))
        }
        Lane::Words | Lane::WordPairs | Lane::Either => {
            // Only the reset vector changes: the PROM re-enters its table at 0x8 and up (a second processor
            // at 0x10). Read as pairs, the jump runs at 0x4 with the stock nop at 0xc as its delay slot.
            if get(sector0, 0) != j(KSEG1_FLASH + e.stock) || get(sector0, 1) != NOP || get(sector0, 3) != NOP {
                return Err(TemplateError::StockVector);
            }
            out.extend(stub.to_be_bytes());
            out.extend(NOP.to_be_bytes());
            Ok((0, out))
        }
    }
}

/// Writes the entry words into the first sector (big-endian image).
pub fn apply_template(sector0: &mut [u8], lane: Lane, e: Entries) -> Result<(), TemplateError> {
    let (at, bytes) = template(sector0, lane, e)?;
    sector0[at..at + bytes.len()].copy_from_slice(&bytes);
    Ok(())
}

/// Whether the template is already in the sector.
pub fn template_present(sector0: &[u8], lane: Lane, e: Entries) -> bool {
    match lane {
        Lane::Bytes => {
            let stub = j(KSEG1_FLASH + e.stub).swap_bytes();
            get(sector0, 0) == j(KSEG1_FLASH + e.stock) && get(sector0, 2) == stub
        }
        _ => get(sector0, 0) == j(KSEG1_FLASH + e.stub) && get(sector0, 1) == NOP,
    }
}

/// The addresses and constants the stub is built from.
#[derive(Clone, Copy, Debug)]
pub struct StubParams {
    /// Physical address of the saved-data record in RAM.
    pub saved_phys: u32,
    /// The record's first word, as the big-endian shim stores it. The little-endian CPU reads either this or its byte-swap.
    pub magic: u32,
    /// Byte offset of the entry word in the record.
    pub entry_off: u32,
}

/// The stub as the little-endian CPU executes it (values, not stored bytes). It checks the record's
/// magic in both byte orders and jumps to the entry the record holds, with the record in `a0`;
/// with no valid record it parks.
pub fn stub_words(p: StubParams) -> Vec<u32> {
    let rec = 0xa000_0000 | p.saved_phys;
    let (m, ms) = (p.magic, p.magic.swap_bytes());
    let mut w = Vec::new();
    // a0 is set before any branch so every delay slot is a nop, which the lane-neutral encoding needs
    w.extend([lui(T0, rec >> 16), ori(T0, T0, rec & 0xffff), or(A0, T0, ZERO), lw(T1, T0, 0)]);
    w.extend([lui(T2, m >> 16), ori(T2, T2, m & 0xffff)]);
    let native = 25;
    w.extend([beq(T1, T2, native - 7), NOP]);
    w.extend([lui(T3, ms >> 16), ori(T3, T3, ms & 0xffff)]);
    let park = 28;
    w.extend([bne(T1, T3, park - 11), NOP]);
    // swapped record: its entry word is byte-reversed
    w.extend([
        lw(T4, T0, p.entry_off),
        srl(T5, T4, 24),
        srl(T6, T4, 8),
        andi(T6, T6, 0xff00),
        sll(T7, T4, 8),
        lui(T8, 0x00ff),
        and(T7, T7, T8),
        sll(T4, T4, 24),
        or(T4, T4, T5),
        or(T4, T4, T6),
        or(T4, T4, T7),
        jr(T4),
        NOP,
    ]);
    assert_eq!(w.len(), native as usize);
    w.extend([lw(T4, T0, p.entry_off), jr(T4), NOP]);
    assert_eq!(w.len(), park as usize);
    w.extend([beq(ZERO, ZERO, -1), NOP]);
    w
}

/// One instruction to a doubleword, the other word a nop, so a CPU that reads the pair in either order runs the same
/// code. Branch offsets double (plus one, the delay slot being the partner); every delay slot must be a nop.
fn neutral(words: &[u32]) -> Vec<u32> {
    let has_delay = |w: u32| matches!(w >> 26, 4 | 5) || (w >> 26 == 0 && w & 0x3f == 8);
    let mut v = Vec::with_capacity(words.len() * 2);
    for (i, &w) in words.iter().enumerate() {
        assert!(i == 0 || !has_delay(words[i - 1]) || w == NOP, "a lane-neutral delay slot must be a nop");
        let w = if matches!(w >> 26, 4 | 5) { (w & 0xffff_0000) | ((w as u16 as i16 as i32 * 2 + 1) as u32 & 0xffff) } else { w };
        v.extend([w, NOP]);
    }
    v
}

/// What the Origin 300 stub is built from. It runs from sector 0, inside the reset view, before any RAM answers.
#[derive(Clone, Copy, Debug)]
pub struct Ip35Stub {
    /// Flash offset of the record, read through the node-local boot space (the tail is outside the reset view).
    pub blob_flash: u32,
    /// The record's first word as the lane's little-endian fetch returns it.
    pub magic_read: u32,
    /// Physical address of the Bedrock memory configuration doubleword.
    pub md_pa: u32,
    /// Where in RAM the record is copied (physical), the words copied, and the layer's entry address.
    pub ram_phys: u32,
    pub words: u32,
    pub entry: u32,
}

/// Offset in the record of the first register's value: the memory configuration the shim saved.
pub const RECORD_FIRST_VALUE: u32 = 36;

/// The Origin 300 stub, for the byte reading only: restores the memory configuration, copies record and layer to RAM
/// and enters the layer. Both processors run it (same bytes twice); with no valid record it parks.
pub fn ip35_stub_words(p: Ip35Stub) -> Vec<u32> {
    let rec = 0x1800_0000 + p.blob_flash;
    let ram = 0xa000_0000 | p.ram_phys;
    let mut w = Vec::new();
    // KX on, so the boot space and the Bedrock window are reachable through xkphys
    w.extend([mfc0_status(T0), ori(T0, T0, 0x80), mtc0_status(T0), NOP, NOP, NOP, NOP]);
    // t2 = 0x9000_0000_1800_0000 + the record's flash offset: uncached node-local boot space
    w.extend([lui(T2, 0x9000), dsll32(T2, T2, 0), lui(T3, rec >> 16), ori(T3, T3, rec & 0xffff), or(T2, T2, T3)]);
    w.extend([lw(T1, T2, 0), lui(T4, p.magic_read >> 16), ori(T4, T4, p.magic_read & 0xffff)]);
    let to_park = w.len();
    w.extend([0, NOP]);
    // the doubleword the shim saved, as the little-endian CPU stores a big-endian register: its eight bytes, first byte lowest
    w.extend([lw(T4, T2, RECORD_FIRST_VALUE), lw(T5, T2, RECORD_FIRST_VALUE + 4), dsll32(T5, T5, 0), dsll32(T4, T4, 0), dsrl32(T4, T4, 0), or(T4, T4, T5)]);
    w.extend([lui(T6, 0x9200), dsll32(T6, T6, 0), lui(T7, p.md_pa >> 16), ori(T7, T7, p.md_pa & 0xffff), or(T6, T6, T7)]);
    w.extend([sd(T4, T6, 0), sync(), ld(T7, T6, 0)]);
    w.extend([lui(T9, ram >> 16), ori(T9, T9, ram & 0xffff), lui(T5, p.words >> 16), ori(T5, T5, p.words & 0xffff)]);
    let copy = w.len();
    w.extend([lw(T4, T2, 0), sw(T4, T9, 0), daddiu(T2, T2, 4), addiu(T9, T9, 4), addiu(T5, T5, 0xffff)]);
    let at = w.len();
    w.extend([bne(T5, ZERO, copy as i32 - (at as i32 + 1)), NOP]);
    w.extend([lui(T4, p.entry >> 16), ori(T4, T4, p.entry & 0xffff), lui(A0, ram >> 16), jr(T4), ori(A0, A0, ram & 0xffff)]);
    let park = w.len();
    w.extend([beq(ZERO, ZERO, -1), NOP]);
    w[to_park] = bne(T1, T4, park as i32 - (to_park as i32 + 1));
    w
}

/// The stub as the flash holds it. Unless the byte reading keeps the stock first word, both orders arrive here, so a
/// lane-neutral test sends a big-endian CPU on to the stock reset code at `stock` first.
pub fn encode_stub(words: &[u32], lane: Lane, stock: u32) -> Vec<u8> {
    if lane == Lane::Bytes {
        return encode_le_words(words, lane);
    }
    // the branch lands on a nop doubleword, so read as pairs it enters a body that is not lane-neutral at its first word
    let to_stock = [mfc0_config(T0), andi(T0, T0, 0x8000), beq(T0, ZERO, 3), NOP, j(KSEG1_FLASH + stock), NOP, NOP];
    let mut v = encode_le_words(&to_stock, Lane::Either);
    v.extend(encode_le_words(words, lane));
    v
}

/// Stores little-endian code the way the flash must hold it for the lane to deliver it.
pub fn encode_le_words(words: &[u32], lane: Lane) -> Vec<u8> {
    if lane == Lane::Either {
        return neutral(words).iter().flat_map(|w| w.to_be_bytes()).collect();
    }
    let mut v: Vec<u32> = words.to_vec();
    while v.len() % 2 != 0 {
        v.push(NOP);
    }
    let mut out = Vec::with_capacity(v.len() * 4);
    match lane {
        Lane::Bytes => v.iter().for_each(|w| out.extend(w.to_le_bytes())),
        Lane::Words => v.iter().for_each(|w| out.extend(w.to_be_bytes())),
        Lane::WordPairs => v.chunks(2).for_each(|p| {
            out.extend(p[1].to_be_bytes());
            out.extend(p[0].to_be_bytes());
        }),
        Lane::Either => unreachable!(),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::stock_sector;
    use crate::mips::{Machine, Stop};
    use alloc::vec;

    const STUB_AT: u32 = 0xdde00;
    const PARAMS: StubParams = StubParams { saved_phys: 0x6_0000, magic: 0x4e54_4152, entry_off: 4 };
    const ENTRY: u32 = 0xa002_0000;

    /// A flash with a stock sector 0 whose first words are the IP27's, our template and the stub.
    fn flash(lane: Lane, stub_lane: Lane) -> Vec<u8> {
        let mut f = vec![0xffu8; 0x10_0000];
        let mut s0 = stock_sector();
        apply_template(&mut s0, lane, Entries { stock: 0x800, stub: STUB_AT }).unwrap();
        f[..0x1_0000].copy_from_slice(&s0);
        let code = encode_stub(&stub_words(PARAMS), stub_lane, 0x800);
        f[STUB_AT as usize..STUB_AT as usize + code.len()].copy_from_slice(&code);
        f
    }

    fn put_record(m: &mut Machine, little: bool) {
        let at = PARAMS.saved_phys as usize;
        let w = |v: u32| if little { v.to_le_bytes() } else { v.to_be_bytes() };
        m.ram[at..at + 4].copy_from_slice(&w(PARAMS.magic));
        m.ram[at + 4..at + 8].copy_from_slice(&w(ENTRY));
    }

    #[test]
    fn big_endian_cpu_runs_the_stock_reset_code_under_every_reading() {
        for lane in [Lane::Bytes, Lane::Words, Lane::WordPairs] {
            let mut m = Machine::new(flash(lane, lane), false, lane);
            assert_eq!(m.run(), Stop::Left { pc: 0xbfc0_0800, a0: 0 }, "{lane:?}");
        }
    }

    #[test]
    fn little_endian_cpu_reaches_the_staged_layer_under_every_reading() {
        for lane in [Lane::Bytes, Lane::Words, Lane::WordPairs] {
            // a record the big-endian shim wrote, read through the little-endian lane, and one written little-endian
            for rec_little in [false, true] {
                let mut m = Machine::new(flash(lane, lane), true, lane);
                put_record(&mut m, rec_little);
                assert_eq!(m.run(), Stop::Left { pc: ENTRY, a0: 0xa006_0000 }, "{lane:?} record little={rec_little}");
            }
        }
    }

    #[test]
    fn no_record_parks_visibly() {
        let lane = Lane::Bytes;
        let mut m = Machine::new(flash(lane, lane), true, lane);
        assert_eq!(m.run(), Stop::Parked);
    }

    #[test]
    fn a_block_built_for_another_reading_does_not_work() {
        // negative control: the byte-reading block read as word pairs must not reach the layer
        let mut m = Machine::new(flash(Lane::Bytes, Lane::Bytes), true, Lane::WordPairs);
        put_record(&mut m, false);
        assert!(!matches!(m.run(), Stop::Left { pc: ENTRY, .. }));
        let mut m = Machine::new(flash(Lane::Words, Lane::Bytes), true, Lane::Words);
        put_record(&mut m, false);
        assert!(!matches!(m.run(), Stop::Left { pc: ENTRY, .. }));
    }

    #[test]
    fn the_byte_reading_leaves_the_stock_first_word_and_changes_two_words() {
        let mut s0 = stock_sector();
        let stock = s0.clone();
        apply_template(&mut s0, Lane::Bytes, Entries { stock: 0x800, stub: STUB_AT }).unwrap();
        assert_eq!(&s0[..8], &stock[..8]);
        let changed = s0.iter().zip(&stock).filter(|(a, b)| a != b).count();
        assert!(changed <= 8, "{changed}");
    }

    #[test]
    fn the_neutral_build_runs_under_both_hardware_readings() {
        for reading in [Lane::Words, Lane::WordPairs] {
            let f = flash(Lane::Either, Lane::Either);
            let mut be = Machine::new(f.clone(), false, reading);
            assert_eq!(be.run(), Stop::Left { pc: 0xbfc0_0800, a0: 0 }, "{reading:?}");
            for rec_little in [false, true] {
                let mut le = Machine::new(f.clone(), true, reading);
                put_record(&mut le, rec_little);
                assert_eq!(le.run(), Stop::Left { pc: ENTRY, a0: 0xa006_0000 }, "{reading:?} record little={rec_little}");
            }
            assert_eq!(Machine::new(f, true, reading).run(), Stop::Parked, "{reading:?} no record");
        }
    }

    #[test]
    fn the_word_readings_keep_the_stock_entry_table() {
        // a second processor re-enters the stock PROM at 0x10; only the reset vector's two words may change
        for lane in [Lane::Words, Lane::WordPairs, Lane::Either] {
            let mut s0 = stock_sector();
            let stock = s0.clone();
            apply_template(&mut s0, lane, Entries { stock: 0x800, stub: STUB_AT }).unwrap();
            assert_eq!(&s0[8..], &stock[8..], "{lane:?}");
        }
    }

    #[test]
    fn the_neutral_stub_fits_the_room_and_leaves_the_byte_reading_unsupported() {
        assert!(encode_stub(&stub_words(PARAMS), Lane::Either, 0x800).len() <= 0x180);
        let mut m = Machine::new(flash(Lane::Either, Lane::Either), true, Lane::Bytes);
        put_record(&mut m, false);
        assert!(!matches!(m.run(), Stop::Left { pc: ENTRY, .. }));
    }

    #[test]
    fn a_stock_vector_that_is_not_the_expected_jump_is_refused() {
        let mut s0 = stock_sector();
        assert_eq!(apply_template(&mut s0, Lane::Bytes, Entries { stock: 0x400, stub: STUB_AT }), Err(TemplateError::StockVector));
    }
}
