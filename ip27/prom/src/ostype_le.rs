//! The way back to IRIX from a little-endian start (os_type irix), used by the IP27: sector 0 is read into RAM, mode-word bit 15 and the
//! credit's top bit are set in the image, and the sector is erased and programmed back as `nodeflash::install::switch_to_irix` rebuilds it
//! (docs/decisions/D-0032). The IP35 half keeps its own way back (the stage). The IP27 board in `ostype.rs` hands it the RAM buffer.
#![allow(dead_code)]
#[cfg(test)]
#[path = "ostype.rs"]
mod ostype;

use crate::ostype::{poll, program_unit, read_byte, reset, Bus, Error, Part, Platform, Probe, MODE_BYTE_AT};

/// The erase unit and the only sector the way back touches: sector 0, which holds the code the CPU boots from.
pub const SECTOR: usize = 0x1_0000;
/// The configuration record's `ip27conf` signature, at this offset of a stock sector 0.
const SIGNATURE_AT: usize = 0x68;
const SIGNATURE: [u8; 8] = *b"ip27conf";
const ERASE_TIMEOUT_US: u32 = 30_000_000;
const TOP_BIT: u8 = 0x80;
/// A failed erase or program is tried again from the erase while the image is still in RAM.
const ATTEMPTS: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// No RAM is known to hold the sector image, or the buffer is not one sector.
    NoBuffer,
    /// The part does not identify as one the stock PROM accepts.
    Part,
    /// Sector 0 has no `ip27conf` record.
    NotStock,
    /// Bit 15 is already set: the last restart did not latch it.
    Latched,
    /// The credit is outside sector 0, on the mode byte, on an odd offset of a wide part, or not clear.
    Credit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The sector is rewritten and the node was reset (a board does not see this).
    Done,
    Refused(Refusal),
    /// The part did not take the erase or a program, or reads back wrong: it needs reprogramming outside the machine.
    Failed,
}

crate::text!(BACK_SWITCHING, b"os_type is \"irix\" and this machine started in Windows NT mode.\nSwitching to IRIX mode and restarting...\nDo not power off until it restarts: a power loss now leaves the boot flash needing reprogramming outside the machine.\n\0");
crate::text!(BACK_NOT_LATCHED, b"os_type is \"irix\" but the last restart did not change the byte order: power off and on, or setenv os_type nt.\n\0");
crate::text!(BACK_NO_BUFFER, b"os_type is \"irix\" but no RAM is known for the flash sector image: staying in Windows NT mode.\n\0");
crate::text!(BACK_REFUSED, b"os_type is \"irix\" but this flash sector 0 is not one the way back can rewrite: staying in Windows NT mode.\n\0");
crate::text!(BACK_FAILED, b"os_type is \"irix\" but the flash write failed: the boot flash needs reprogramming outside the machine.\n\0");

/// A node's memory directory: sixteen 64-byte entries at node offset 0x2000, each opening with this signature.
const DIRECTORY_AT: u64 = 0x2000;
const DIRECTORY_ENTRY: u64 = 64;
const DIRECTORY_SIGNATURE: u64 = 0x434d_5f53_505f_5357;
/// The entry for first free memory: the node's RAM from its offset up is the guest's to allocate.
const FREE_MEMORY_ENTRY: u64 = 4;

/// Node offset of the RAM for the sector image: first free memory, which the PROM has put nothing in. `read` is the
/// doubleword of the node's RAM at an offset; `None` when the directory entry is invalid or leaves under a sector.
pub fn free_memory(mut read: impl FnMut(u64) -> u64) -> Option<u64> {
    let entry = DIRECTORY_AT + FREE_MEMORY_ENTRY * DIRECTORY_ENTRY;
    let (signature, at, size) = (read(entry), read(entry + 8), read(entry + 0x18));
    // a node's RAM window is 4 GiB
    let fits = at.checked_add(SECTOR as u64).is_some_and(|end| end <= 1 << 32);
    (signature == DIRECTORY_SIGNATURE && at != 0 && at % 4096 == 0 && size >= SECTOR as u64 && fits).then_some(at)
}

#[inline(always)]
fn sum(buf: &[u8]) -> u8 {
    let mut s = 0u8;
    for b in buf {
        s = s.wrapping_add(*b);
    }
    s
}

/// Whether the part identifies as the stock PROMs expect (`nodeflash::install::identify`); it is left in read mode.
#[inline(always)]
fn known_part<B: Bus>(b: &mut B, part: &Part) -> bool {
    reset(b);
    let known = match part.probe {
        Probe::Ids(ids) => {
            b.write(part.unlock0, 0xaa);
            b.write(part.unlock1, 0x55);
            b.write(part.unlock0, 0x90);
            let id = (b.read(0) & part.mask(), b.read(1) & part.mask());
            ids.contains(&id)
        }
        Probe::Cfi => {
            b.write(0x55, 0x98);
            (b.read(0x10), b.read(0x11), b.read(0x12), b.read(0x13), b.read(0x14)) == (0x51, 0x52, 0x59, 2, 0)
        }
    };
    reset(b);
    known
}

/// Reads sector 0 into `buf` and builds the image to program back; the flash is only read. Everything that can refuse
/// is here, before the erase window opens.
#[inline(always)]
pub fn plan<P: Platform>(p: &mut P, part: &Part, buf: &mut [u8]) -> Result<(), Refusal> {
    if buf.len() != SECTOR {
        return Err(Refusal::NoBuffer);
    }
    if !known_part(p, part) {
        return Err(Refusal::Part);
    }
    let (at, mode) = (p.credit_at() as usize, MODE_BYTE_AT as usize);
    // the credit is a 4-byte word; a wide part holds its top bit as bit 15 of a unit only at an even offset
    if at + 4 > SECTOR || (mode >= at && mode < at + 4) || (part.wide && at % 2 != 0) {
        return Err(Refusal::Credit);
    }
    for (i, slot) in buf.iter_mut().enumerate() {
        *slot = read_byte(p, part, i as u32);
    }
    if buf[SIGNATURE_AT..SIGNATURE_AT + SIGNATURE.len()] != SIGNATURE {
        return Err(Refusal::NotStock);
    }
    if buf[mode] & TOP_BIT != 0 {
        return Err(Refusal::Latched);
    }
    // the switch to NT cleared the credit's top bit and left the rest of its word zero
    if buf[at..at + 4].iter().any(|b| *b != 0) {
        return Err(Refusal::Credit);
    }
    let before = sum(buf);
    buf[mode] |= TOP_BIT;
    buf[at] |= TOP_BIT;
    if sum(buf) != before {
        return Err(Refusal::Credit);
    }
    Ok(())
}

/// One try: erases sector 0, programs every unit of `image` that is not erased state, and reads all of it back. The
/// window is the erase and those programs, nothing else. Runs from RAM: nothing may fetch from the flash in here.
#[inline(always)]
fn rewrite<B: Bus>(b: &mut B, part: &Part, image: &[u8]) -> Result<(), Error> {
    b.write(part.unlock0, 0xaa);
    b.write(part.unlock1, 0x55);
    b.write(part.unlock0, 0x80);
    b.write(part.unlock0, 0xaa);
    b.write(part.unlock1, 0x55);
    b.write(0, 0x30);
    poll(b, part, 0, part.mask(), ERASE_TIMEOUT_US)?;
    let step = if part.wide { 2 } else { 1 };
    for (i, c) in image.chunks(step).enumerate() {
        let v = if part.wide { u16::from(c[0]) << 8 | u16::from(c[1]) } else { u16::from(c[0]) };
        if v != part.mask() {
            program_unit(b, part, i as u32, v)?;
        }
    }
    reset(b);
    for (i, v) in image.iter().enumerate() {
        if read_byte(b, part, i as u32) != *v {
            return Err(Error::Verify);
        }
    }
    Ok(())
}

/// The way back, with `buf` the RAM that holds the sector image (`None` when none is known). A refusal changes
/// nothing; a success cold-resets the node, which a board does not return from.
#[inline(always)]
pub fn back<P: Platform>(p: &mut P, part: &Part, buf: Option<&mut [u8]>) -> Outcome {
    let Some(buf) = buf else {
        p.say(&BACK_NO_BUFFER);
        return Outcome::Refused(Refusal::NoBuffer);
    };
    if let Err(why) = plan(p, part, buf) {
        p.say(match why {
            Refusal::NoBuffer => &BACK_NO_BUFFER[..],
            Refusal::Latched => &BACK_NOT_LATCHED[..],
            _ => &BACK_REFUSED[..],
        });
        return Outcome::Refused(why);
    }
    p.say(&BACK_SWITCHING);
    p.halt_others();
    let mut tries = 0;
    while rewrite(p, part, buf).is_err() {
        tries += 1;
        if tries == ATTEMPTS {
            p.say(&BACK_FAILED);
            return Outcome::Failed;
        }
    }
    p.reset();
    Outcome::Done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ostype::{early_check, IP27_PART, IP35_PART, NVRAM_AT, TABLE_REV, TABLE_REV_AT};

    static PARTS: [Part; 2] = [IP27_PART, IP35_PART];
    /// A flash of two sectors; only sector 0 is the way back's.
    const SECTORS: usize = 2;
    const MODE_BYTE: usize = MODE_BYTE_AT as usize;
    /// Where the credit word sits in the test sector 0 (even, as a wide part needs).
    const CREDIT_AT: usize = 0x96;

    /// An AMD part of either width that programs 1 to 0 only and erases a sector to all ones, driven by the unlock sequences
    /// the PROMs use. Every write cycle is logged so a power loss can be replayed from the start.
    #[derive(Clone)]
    struct Flash {
        wide: bool,
        mem: Vec<u8>,
        seq: u8,
        mode: Mode,
        ids: (u8, u8),
        cfi_ok: bool,
        busy: u32,
        fault: Fault,
        log: Vec<(u32, u16)>,
        erases: u32,
        programs: u32,
        erase_at: Option<usize>,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Mode {
        Read,
        Autoselect,
        Cfi,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Fault {
        None,
        /// Programs change nothing.
        ProgramIgnored,
        /// An erase never finishes and sets DQ5.
        EraseHangs,
        /// The first erase hangs, later ones work.
        FirstEraseHangs,
        /// A unit that is never programmed reads wrong once the sector is erased.
        BadReadback,
    }

    impl Flash {
        /// Sector 0 as the switch to NT leaves it: the record, bit 15 and the credit clear.
        fn new(wide: bool) -> Flash {
            let mut mem = vec![0u8; SECTORS * SECTOR];
            for (i, b) in mem.iter_mut().enumerate() {
                *b = (i as u32).wrapping_mul(2654435761).to_be_bytes()[0];
            }
            mem[0x1000..0x1100].fill(0xff);
            mem[0x64..0x68].copy_from_slice(&[0x12, 0x11, 0x27, 0x85]);
            mem[SIGNATURE_AT..SIGNATURE_AT + 8].copy_from_slice(b"ip27conf");
            mem[CREDIT_AT..CREDIT_AT + 4].fill(0);
            Flash { wide, mem, seq: 0, mode: Mode::Read, ids: (0x01, 0xd5), cfi_ok: true, busy: 0, fault: Fault::None, log: Vec::new(), erases: 0, programs: 0, erase_at: None }
        }

        fn unlocks(&self) -> (u32, u32) {
            if self.wide { (0x555, 0x2aa) } else { (0x5555, 0x2aaa) }
        }

        fn write_cycle(&mut self, unit: u32, value: u16) {
            self.log.push((unit, value));
            let (u0, u1) = self.unlocks();
            match (self.seq, unit, value) {
                // the data cycle of a program is data even when it equals a command
                (3, u, v) => {
                    self.seq = 0;
                    if self.fault != Fault::ProgramIgnored {
                        self.programs += 1;
                        if self.wide {
                            self.mem[2 * u as usize] &= (v >> 8) as u8;
                            self.mem[2 * u as usize + 1] &= v as u8;
                        } else {
                            self.mem[u as usize] &= v as u8;
                        }
                    }
                }
                (_, _, 0xf0) => {
                    self.seq = 0;
                    self.mode = Mode::Read;
                }
                (0, 0x55, 0x98) => self.mode = Mode::Cfi,
                (0, u, 0xaa) if u == u0 => self.seq = 1,
                (1, u, 0x55) if u == u1 => self.seq = 2,
                (2, u, 0xa0) if u == u0 => self.seq = 3,
                (2, u, 0x80) if u == u0 => self.seq = 4,
                (2, u, 0x90) if u == u0 => {
                    self.seq = 0;
                    self.mode = Mode::Autoselect;
                }
                (4, u, 0xaa) if u == u0 => self.seq = 5,
                (5, u, 0x55) if u == u1 => self.seq = 6,
                (6, u, 0x30) => {
                    self.seq = 0;
                    self.erases += 1;
                    self.erase_at.get_or_insert(self.log.len() - 1);
                    let s = u as usize * if self.wide { 2 } else { 1 } / SECTOR * SECTOR;
                    self.mem[s..s + SECTOR].fill(0xff);
                    self.busy = 3;
                }
                _ => self.seq = 0,
            }
        }

        fn read_cycle(&mut self, unit: u32) -> u16 {
            match self.mode {
                Mode::Autoselect => return u16::from(if unit == 0 { self.ids.0 } else { self.ids.1 }),
                Mode::Cfi => {
                    let q = [0x51, 0x52, 0x59, 2, 0];
                    return if (0x10..0x15).contains(&unit) && self.cfi_ok { q[unit as usize - 0x10] } else { 0 };
                }
                Mode::Read => {}
            }
            if self.busy > 0 {
                if self.fault == Fault::EraseHangs || (self.fault == Fault::FirstEraseHangs && self.erases == 1) {
                    return 0x20;
                }
                self.busy -= 1;
                return 0;
            }
            if self.fault == Fault::BadReadback && self.erases > 0 && unit as usize * if self.wide { 2 } else { 1 } == 0x1000 {
                return 0;
            }
            if self.wide {
                u16::from_be_bytes([self.mem[2 * unit as usize], self.mem[2 * unit as usize + 1]])
            } else {
                u16::from(self.mem[unit as usize])
            }
        }

        /// The flash as power left it after `k` write cycles of `self.log`; `torn` says the last one was an erase that did
        /// not finish, which leaves the sector in no defined state.
        fn after(&self, k: usize, torn: bool) -> Vec<u8> {
            let mut f = Flash::new(self.wide);
            for (u, v) in &self.log[..k] {
                f.write_cycle(*u, *v);
            }
            if torn {
                assert_eq!(self.log[k - 1].1, 0x30);
                f.mem[..SECTOR].iter_mut().enumerate().for_each(|(i, b)| *b = 0xa5 ^ i as u8);
            }
            f.mem
        }
    }

    struct Board {
        fl: Flash,
        part: &'static Part,
        buf: Option<Vec<u8>>,
        big: bool,
        nv_byte: u8,
        credit_at: u32,
        says: Vec<&'static [u8]>,
        halts: u32,
        resets: u32,
    }

    impl Board {
        fn new(i: usize) -> Board {
            let part = &PARTS[i];
            Board { fl: Flash::new(part.wide), part, buf: Some(vec![0; SECTOR]), big: false, nv_byte: 0, credit_at: CREDIT_AT as u32, says: Vec::new(), halts: 0, resets: 0 }
        }
        fn run(&mut self) -> Outcome {
            let mut buf = self.buf.take();
            let part = self.part;
            let r = back(self, part, buf.as_deref_mut());
            self.buf = buf;
            r
        }
        fn untouched(&self) -> bool {
            (self.fl.erases, self.fl.programs, self.halts, self.resets) == (0, 0, 0, 0) && self.fl.log.iter().all(|(_, v)| matches!(*v, 0xaa | 0x55 | 0x90 | 0x98 | 0xf0))
        }
    }

    impl Bus for Board {
        fn write(&mut self, unit: u32, value: u16) {
            self.fl.write_cycle(unit, value)
        }
        fn read(&mut self, unit: u32) -> u16 {
            self.fl.read_cycle(unit)
        }
        fn delay_us(&mut self, _us: u32) {}
    }

    impl Platform for Board {
        fn nvram(&mut self, off: u32) -> Option<u8> {
            Some(if off == TABLE_REV_AT { TABLE_REV } else if off == NVRAM_AT { self.nv_byte } else { 0 })
        }
        fn running_big(&self) -> bool {
            self.big
        }
        fn credit_at(&self) -> u32 {
            self.credit_at
        }
        fn say(&mut self, text: &'static [u8]) {
            self.says.push(text);
        }
        fn halt_others(&mut self) {
            self.halts += 1;
        }
        fn reset(&mut self) {
            self.resets += 1;
        }
        fn back(&mut self, part: &Part) {
            let mut buf = self.buf.take();
            back(self, part, buf.as_deref_mut());
            self.buf = buf;
        }
    }

    #[test]
    fn irix_on_a_little_endian_start_sets_two_bits_in_sector_0_and_resets_once() {
        for i in 0..2 {
            let mut b = Board::new(i);
            let (old, sum0) = (b.fl.mem.clone(), sum(&b.fl.mem[..SECTOR]));
            assert_eq!(b.run(), Outcome::Done);
            assert_eq!((b.fl.erases, b.halts, b.resets), (1, 1, 1));
            assert_eq!(b.says, [&BACK_SWITCHING[..]]);
            let new = &b.fl.mem;
            let changed: Vec<usize> = (0..old.len()).filter(|k| old[*k] != new[*k]).collect();
            assert_eq!(changed, [MODE_BYTE, CREDIT_AT]);
            assert_eq!((new[MODE_BYTE], new[CREDIT_AT]), (old[MODE_BYTE] | 0x80, 0x80));
            assert_eq!(sum(&new[..SECTOR]), sum0);
            assert_eq!(&new[SECTOR..], &old[SECTOR..]);
        }
    }

    #[test]
    fn the_window_is_the_erase_and_the_programs_of_non_erased_units_and_nothing_else() {
        for i in 0..2 {
            let mut b = Board::new(i);
            let wide = b.fl.wide;
            b.run();
            let at = b.fl.erase_at.unwrap();
            let step = if wide { 2 } else { 1 };
            let programs = b.fl.mem[..SECTOR].chunks(step).filter(|c| c.iter().any(|x| *x != 0xff)).count();
            assert_eq!(b.fl.programs as usize, programs);
            let window = &b.fl.log[at - 5..];
            // five unlock and command cycles, the erase, four cycles per programmed unit, the closing reset
            assert_eq!(window.len(), 6 + 4 * programs + 1);
            assert_eq!(window.last(), Some(&(0, 0xf0)));
            let (u0, u1) = b.fl.unlocks();
            for (n, c) in window[6..window.len() - 1].chunks(4).enumerate() {
                assert_eq!((c[0], c[1], c[2]), ((u0, 0xaa), (u1, 0x55), (u0, 0xa0)), "program {n}");
                assert!((c[3].0 as usize) < SECTOR / step);
            }
            // before the window the part saw only its identification
            let id: Vec<_> = b.fl.log[..at - 5].iter().filter(|(_, v)| !matches!(*v, 0xaa | 0x55 | 0x90 | 0x98 | 0xf0)).collect();
            assert!(id.is_empty(), "{id:?}");
        }
    }

    #[test]
    fn a_power_loss_leaves_the_old_sector_before_the_erase_the_new_one_after_the_last_program_and_neither_between() {
        for i in 0..2 {
            let mut run = Board::new(i);
            let old = run.fl.mem.clone();
            run.run();
            let new = run.fl.mem.clone();
            let (start, total) = (run.fl.erase_at.unwrap(), run.fl.log.len());
            // the last program cycle is the one before the closing reset
            let last = total - 1;
            // every cycle around the window's edges, and one in 509 across it
            let mut ks: Vec<usize> = (0..=start + 2).chain(last - 6..=total).collect();
            ks.extend((start..total).step_by(509));
            for k in ks {
                for torn in [false, true].into_iter().filter(|t| !t || k == start + 1) {
                    let state = run.fl.after(k, torn);
                    assert_eq!(state[SECTOR..], old[SECTOR..], "k {k}");
                    if k <= start {
                        assert_eq!(state, old, "k {k}: nothing is touched until the erase starts");
                    } else if k >= last {
                        assert_eq!(state, new, "k {k}: every program is in");
                    } else {
                        assert_ne!(state[..SECTOR], old[..SECTOR], "k {k}");
                        assert_ne!(state[..SECTOR], new[..SECTOR], "k {k}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_start_after_a_power_loss_before_the_erase_does_the_whole_way_back() {
        for i in 0..2 {
            let mut run = Board::new(i);
            run.run();
            let start = run.fl.erase_at.unwrap();
            for k in [0, 1, 3, start] {
                let mut b = Board::new(i);
                b.fl.mem = run.fl.after(k, false);
                assert_eq!(b.run(), Outcome::Done, "k {k}");
                assert_eq!(b.fl.mem, run.fl.mem, "k {k}");
            }
        }
    }

    #[test]
    fn a_restart_that_does_not_take_is_never_answered_by_a_second_write() {
        for i in 0..2 {
            let mut b = Board::new(i);
            b.run();
            let (programs, erases) = (b.fl.programs, b.fl.erases);
            // the node comes up little-endian again with the flash as the first pass left it
            for start in 0..4 {
                assert_eq!(b.run(), Outcome::Refused(Refusal::Latched));
                assert_eq!(b.says[1 + start], &BACK_NOT_LATCHED[..]);
                assert_eq!((b.fl.programs, b.fl.erases, b.resets, b.halts), (programs, erases, 1, 1), "start {start}");
            }
        }
    }

    #[test]
    fn an_unknown_ram_buffer_is_refused_and_says_so_with_the_flash_untouched() {
        for i in 0..2 {
            let mut b = Board::new(i);
            b.buf = None;
            assert_eq!(b.run(), Outcome::Refused(Refusal::NoBuffer));
            let mut c = Board::new(i);
            c.buf = Some(vec![0; SECTOR - 1]);
            assert_eq!(c.run(), Outcome::Refused(Refusal::NoBuffer));
            for x in [&b, &c] {
                assert_eq!(x.says, [&BACK_NO_BUFFER[..]]);
                assert!(x.untouched());
            }
        }
    }

    #[test]
    fn a_sector_the_way_back_cannot_rebuild_is_refused_before_the_erase() {
        let cases: [(&str, Refusal, fn(&mut Board)); 8] = [
            ("unknown part", Refusal::Part, |b| {
                b.fl.ids = (0x01, 0x22);
                b.fl.cfi_ok = false;
            }),
            ("no record", Refusal::NotStock, |b| b.fl.mem[SIGNATURE_AT] = 0),
            ("bit 15 already set", Refusal::Latched, |b| b.fl.mem[MODE_BYTE] |= 0x80),
            ("credit armed", Refusal::Credit, |b| b.fl.mem[CREDIT_AT] = 0x80),
            ("credit word has other bytes", Refusal::Credit, |b| b.fl.mem[CREDIT_AT + 3] = 1),
            ("credit outside sector 0", Refusal::Credit, |b| b.credit_at = SECTOR as u32 + 8),
            ("credit on the mode byte", Refusal::Credit, |b| b.credit_at = MODE_BYTE as u32),
            ("credit past the end of sector 0", Refusal::Credit, |b| b.credit_at = SECTOR as u32 - 2),
        ];
        for i in 0..2 {
            for (name, why, break_it) in cases {
                let mut b = Board::new(i);
                break_it(&mut b);
                let before = b.fl.mem.clone();
                assert_eq!(b.run(), Outcome::Refused(why), "{name}");
                assert!(b.untouched(), "{name}");
                assert_eq!(b.fl.mem, before, "{name}");
                assert_eq!(b.says.len(), 1, "{name}");
            }
        }
        // an odd credit offset cannot be one top bit of a 16-bit unit
        let mut w = Board::new(1);
        w.credit_at = CREDIT_AT as u32 + 1;
        assert_eq!(w.run(), Outcome::Refused(Refusal::Credit));
        assert!(w.untouched());
    }

    #[test]
    fn a_part_that_does_not_finish_says_so_and_does_not_reset() {
        for i in 0..2 {
            for fault in [Fault::ProgramIgnored, Fault::EraseHangs, Fault::BadReadback] {
                let mut b = Board::new(i);
                b.fl.fault = fault;
                assert_eq!(b.run(), Outcome::Failed);
                assert_eq!((b.resets, b.halts, b.fl.erases as usize), (0, 1, ATTEMPTS as usize));
                assert_eq!(b.says, [&BACK_SWITCHING[..], &BACK_FAILED[..]]);
            }
        }
    }

    #[test]
    fn an_erase_that_fails_once_is_tried_again_from_the_image_in_ram() {
        for i in 0..2 {
            let mut clean = Board::new(i);
            clean.run();
            let mut b = Board::new(i);
            b.fl.fault = Fault::FirstEraseHangs;
            assert_eq!(b.run(), Outcome::Done);
            assert_eq!((b.fl.erases, b.resets), (2, 1));
            assert_eq!(b.fl.mem, clean.fl.mem);
        }
    }

    #[test]
    fn the_early_check_reaches_the_way_back_only_on_a_little_endian_start_that_wants_irix() {
        for i in 0..2 {
            let mut b = Board::new(i);
            let part = b.part;
            early_check(&mut b, part);
            assert_eq!(b.resets, 1);
            // IRIX stored and a big-endian start: the early check leaves the flash alone
            let mut c = Board::new(i);
            c.big = true;
            early_check(&mut c, part);
            assert!(c.untouched() && c.says.is_empty() && c.fl.log.is_empty());
            // NT stored and a little-endian start is where it should be
            let mut d = Board::new(i);
            d.nv_byte = 1;
            early_check(&mut d, part);
            assert!(d.untouched() && d.says.is_empty() && d.fl.log.is_empty());
        }
    }

    /// The directory of a node that has run the PROM: entry 4 is first free memory at 0x19000, size -1.
    fn directory(entry: [u64; 3]) -> impl FnMut(u64) -> u64 {
        move |off| match off - 0x2100 {
            0 => entry[0],
            8 => entry[1],
            0x18 => entry[2],
            _ => panic!("read outside entry 4: {off:#x}"),
        }
    }

    #[test]
    fn the_buffer_is_where_the_directory_puts_first_free_memory() {
        assert_eq!(free_memory(directory([0x434d_5f53_505f_5357, 0x1_9000, u64::MAX])), Some(0x1_9000));
        assert_eq!(free_memory(directory([0x434d_5f53_505f_5357, 0x1_9000, SECTOR as u64])), Some(0x1_9000));
    }

    #[test]
    fn an_entry_that_is_not_valid_names_no_buffer() {
        let sig: u64 = 0x434d_5f53_505f_5357;
        for (why, e) in [
            ("no signature", [0, 0x1_9000, u64::MAX]),
            ("signature of another byte order", [sig.swap_bytes(), 0x1_9000, u64::MAX]),
            ("offset zero", [sig, 0, u64::MAX]),
            ("offset not a page", [sig, 0x1_9010, u64::MAX]),
            ("smaller than a sector", [sig, 0x1_9000, SECTOR as u64 - 1]),
            ("past the node's window", [sig, 0x1_ffff_f000, u64::MAX]),
            ("offset wraps", [sig, u64::MAX & !0xfff, u64::MAX]),
        ] {
            assert_eq!(free_memory(directory(e)), None, "{why}");
        }
    }

    #[test]
    fn every_line_ends_in_one_nul_and_has_no_format() {
        for t in [&BACK_SWITCHING[..], &BACK_NOT_LATCHED[..], &BACK_NO_BUFFER[..], &BACK_REFUSED[..], &BACK_FAILED[..]] {
            assert_eq!(t.iter().filter(|c| **c == 0).count(), 1);
            assert_eq!(t.last(), Some(&0));
            assert!(!t.contains(&b'%'));
        }
    }
}
