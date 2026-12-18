//! The os_type check of the Indy's ship build (feature `os-type`, docs/designs/os-type.md); the logic comes first, for host tests, the board after `---- the board`.
//! Not hooked in: the little-endian build's reset path does not call it and the stock reset routine flips a little-endian start back. The Indigo2's EEPROM table is not covered.
#![allow(dead_code)]

/// The os_type byte in the 256-byte settings table: `0` is irix, `1` is nt, anything else reads as irix. The table lists
/// bytes 242 to 249 as free (chips platforms/ip22/prom-environment.md, observed); whether IRIX uses them is unknown.
pub const OS_TYPE_AT: u32 = 242;
const TABLE_LEN: u32 = 256;
/// Byte 0 is the checksum and byte 1 the layout revision, of which the stock validity check (`0x116e8`) compares the low six bits with 8.
const REV_AT: u32 = 1;
const REV_MASK: u8 = 0x3f;
const REV: u8 = 8;
const SUM_SEED: u8 = 0xa5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OsType {
    Irix,
    Nt,
}

impl OsType {
    pub const fn byte(self) -> u8 {
        match self {
            OsType::Irix => 0,
            OsType::Nt => 1,
        }
    }
}

/// The checksum the stock routine (`0x11050`) computes over bytes 1 to 255: xor each in, rotate left after every odd one.
pub fn checksum<P: Platform>(p: &mut P) -> u8 {
    let mut v = SUM_SEED;
    for i in 1..TABLE_LEN {
        v ^= p.nvram(i);
        if i & 1 == 1 {
            v = v.rotate_left(1);
        }
    }
    v
}

pub fn table_valid<P: Platform>(p: &mut P) -> bool {
    p.nvram(REV_AT) & REV_MASK == REV && p.nvram(0) == checksum(p)
}

/// What the table asks for; a table the stock PROM would reinitialise reads as irix.
pub fn stored<P: Platform>(p: &mut P) -> OsType {
    if table_valid(p) && p.nvram(OS_TYPE_AT) == OsType::Nt.byte() { OsType::Nt } else { OsType::Irix }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The table fails its own checksum or revision: nothing is written into it.
    Table,
    /// A write did not read back.
    Verify,
    /// The EEPROM did not finish a write in time.
    Timeout,
}

/// Stores the choice: the byte, then the checksum, so a loss of power between them leaves a table the stock PROM reinitialises to irix.
pub fn store<P: Platform>(p: &mut P, os: OsType) -> Result<(), Error> {
    if !table_valid(p) {
        return Err(Error::Table);
    }
    p.nvram_write(OS_TYPE_AT, os.byte());
    let sum = checksum(p);
    p.nvram_write(0, sum);
    if p.nvram(OS_TYPE_AT) == os.byte() && table_valid(p) { Ok(()) } else { Err(Error::Verify) }
}

// The CPU-board EEPROM on the MC's EEROM register, in the view a big-endian CPU reaches (`0xbfa00034`).
// Pins and opcodes: established (stock routines `0x0a83c`, `0x0a864`, `0x0a89c`; chips platforms/ip22/reset-byte-order.md section 2).
const CS: u32 = 0x02;
const SCK: u32 = 0x04;
const SO: u32 = 0x08;
const SI: u32 = 0x10;
const COMMAND_BITS: u32 = 11;
const READ: u16 = 0xc000;
const EWEN: u16 = 0x9800;
const WRITE: u16 = 0xa000;
const EWDS: u16 = 0x8000;
/// The stock write wait has none; the chips page puts the worst write at about 10 ms (established), so five times that.
const WRITE_TIMEOUT_US: u32 = 50_000;
const POLL_US: u32 = 10;

/// Word 0 holds the byte order: bit 15 is the MC's (1 = little) and bit 10 the R4000's EndBit (1 = big), and they must agree.
const WORD0_LITTLE: u16 = 0x8000;
const WORD0_BIG: u16 = 0x0400;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Big,
    Little,
    /// The two bits disagree; the MC spec says the machine will not work.
    Mixed,
}

pub const fn order(word0: u16) -> Order {
    match (word0 & WORD0_LITTLE != 0, word0 & WORD0_BIG != 0) {
        (false, true) => Order::Big,
        (true, false) => Order::Little,
        _ => Order::Mixed,
    }
}

/// Word 0 with both byte-order bits set for `little`, the rest kept.
pub const fn with_order(word0: u16, little: bool) -> u16 {
    if little { (word0 | WORD0_LITTLE) & !WORD0_BIG } else { (word0 & !WORD0_LITTLE) | WORD0_BIG }
}

fn put<P: Platform>(p: &mut P, v: u32) {
    p.set_eerom(v);
    p.delay_us(1);
}

fn select<P: Platform>(p: &mut P) {
    put(p, 0);
    put(p, CS);
    put(p, CS | SCK);
}

fn deselect<P: Platform>(p: &mut P) {
    let mut v = p.eerom();
    v &= !SCK;
    put(p, v);
    v &= !CS;
    put(p, v);
    v |= SCK;
    put(p, v);
}

/// The top `bits` of `word`, most significant first, each on a rising clock edge.
fn shift_out<P: Platform>(p: &mut P, bits: u32, word: u16) {
    let mut v = p.eerom();
    for i in 0..bits {
        v = if word & (0x8000 >> i) != 0 { v | SO } else { v & !SO };
        put(p, v);
        put(p, v & !SCK);
        put(p, v | SCK);
    }
    put(p, v & !SO);
}

fn command<P: Platform>(p: &mut P, op: u16, word: u32) {
    shift_out(p, COMMAND_BITS, op | (word << 5) as u16);
}

pub fn eeprom_read<P: Platform>(p: &mut P, word: u32) -> u16 {
    select(p);
    command(p, READ, word);
    let mut v = 0u16;
    for _ in 0..16 {
        let reg = p.eerom();
        put(p, reg & !SCK);
        put(p, reg | SCK);
        v = v << 1 | (p.eerom() & SI != 0) as u16;
    }
    deselect(p);
    v
}

fn bare<P: Platform>(p: &mut P, op: u16) {
    select(p);
    command(p, op, 0);
    deselect(p);
}

/// Writes one word and waits, with a timeout, for the part to say it is done. Writing is enabled only for the write.
pub fn eeprom_write<P: Platform>(p: &mut P, word: u32, value: u16) -> Result<(), Error> {
    bare(p, EWEN);
    select(p);
    command(p, WRITE, word);
    shift_out(p, 16, value);
    deselect(p);
    select(p);
    let mut waited = 0;
    let done = loop {
        if p.eerom() & SI != 0 {
            break true;
        }
        if waited >= WRITE_TIMEOUT_US {
            break false;
        }
        p.delay_us(POLL_US);
        waited += POLL_US;
    };
    deselect(p);
    bare(p, EWDS);
    if done { Ok(()) } else { Err(Error::Timeout) }
}

/// Sets both byte-order bits of word 0 and reads them back; the next restart that reloads the EEPROM starts in that order.
pub fn set_order<P: Platform>(p: &mut P, little: bool) -> Result<(), Error> {
    let want = with_order(eeprom_read(p, 0), little);
    eeprom_write(p, 0, want)?;
    if eeprom_read(p, 0) == want { Ok(()) } else { Err(Error::Verify) }
}

// MC CPUCTRL0 (established, MC specification 5.1): SIN resets the machine, WR_ST restarts the R4000 as a new reset sequence, LITTLE is the MC's byte order.
const CPUCTRL0_SIN: u32 = 1 << 9;
const CPUCTRL0_WR_ST: u32 = 1 << 16;
const CPUCTRL0_LITTLE: u32 = 1 << 18;
const CPUCTRL0_WRST: u32 = 1 << 19;

/// CPUCTRL0 as a big-endian CPU stores it to restart little-endian, as `chainload/ip22` does. unknown: whether `WR_ST` re-reads the EEPROM and the `LITTLE` bit.
pub const fn restart_value(cpuctrl0: u32) -> u32 {
    cpuctrl0 & !(CPUCTRL0_SIN | CPUCTRL0_WRST) | CPUCTRL0_LITTLE | CPUCTRL0_WR_ST
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The EEPROM already asks for little-endian, yet the CPU started big-endian: a restart did not latch it.
    NotLatched,
    /// Word 0's two byte-order bits disagree, so which way they were meant is unknown.
    Mixed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Run,
    Switch,
    Stop(Why),
}

/// A switch is written only while the EEPROM still says big-endian, so a restart that does not take effect is never answered by a second write.
/// A little-endian start runs on: the stock reset routine flips it back itself, and nothing here can start little-endian yet.
pub const fn decide(want: OsType, running_big: bool, word0_order: Order) -> Action {
    match (want, running_big, word0_order) {
        (OsType::Irix, _, _) | (OsType::Nt, false, _) => Action::Run,
        (OsType::Nt, true, Order::Big) => Action::Switch,
        (OsType::Nt, true, Order::Little) => Action::Stop(Why::NotLatched),
        (OsType::Nt, true, Order::Mixed) => Action::Stop(Why::Mixed),
    }
}

/// Console lines, NUL-ended for the PROM's printf.
pub const SWITCHING: &[u8] = b"os_type is \"nt\" and this machine started in IRIX mode.\nSwitching to Windows NT mode and restarting...\n\0";
pub const NOT_LATCHED: &[u8] = b"os_type is \"nt\" but the last restart did not change the byte order: power off and on, or setenv os_type irix.\n\0";
pub const MIXED: &[u8] = b"os_type is \"nt\" but the CPU board's byte-order bits disagree: staying in IRIX mode.\n\0";
pub const WRITE_FAILED: &[u8] = b"os_type is \"nt\" but the CPU board's EEPROM write failed: staying in IRIX mode.\n\0";

impl Why {
    pub fn text(self) -> &'static [u8] {
        if self == Why::NotLatched { NOT_LATCHED } else { MIXED }
    }
}

/// What the check needs of the board.
pub trait Platform {
    /// A byte of the settings table (DS1386 battery RAM).
    fn nvram(&mut self, index: u32) -> u8;
    fn nvram_write(&mut self, index: u32, value: u8);
    /// The MC's EEROM register and a store to it.
    fn eerom(&mut self) -> u32;
    fn set_eerom(&mut self, value: u32);
    fn delay_us(&mut self, us: u32);
    fn running_big(&self) -> bool;
    fn say(&mut self, text: &'static [u8]);
    /// Stores `restart_value` to CPUCTRL0. A board does not come back from it.
    fn restart_little(&mut self);
}

/// What to do now; nothing is changed. A stored irix never touches the EEPROM.
pub fn check<P: Platform>(p: &mut P) -> Action {
    let want = stored(p);
    if want == OsType::Irix || !p.running_big() {
        return Action::Run;
    }
    let w0 = eeprom_read(p, 0);
    decide(want, true, order(w0))
}

pub fn switch<P: Platform>(p: &mut P) {
    p.say(SWITCHING);
    match set_order(p, true) {
        Ok(()) => p.restart_little(),
        Err(_) => p.say(WRITE_FAILED),
    }
}

/// The check, once per start.
pub fn early_check<P: Platform>(p: &mut P) {
    match check(p) {
        Action::Run => {}
        Action::Stop(why) => p.say(why.text()),
        Action::Switch => switch(p),
    }
}

// ---- the board: Indy

#[cfg(not(test))]
mod board {
    use super::*;
    use crate::hw::{rd32, wr32};

    /// DS1386 battery RAM: one byte per 32-bit word (the stock reader `0x110b0`).
    const NVRAM: u32 = 0xbfbe_0100;
    const EEROM: u32 = 0xbfa0_0034;
    const CPUCTRL0: u32 = 0xbfa0_0004;

    unsafe extern "C" {
        /// The PROM's printf.
        fn fn_3cac0(fmt: u32);
    }

    pub struct Indy;

    impl Platform for Indy {
        fn nvram(&mut self, index: u32) -> u8 {
            unsafe { rd32(NVRAM + 4 * index) as u8 }
        }
        /// software expectation: a word store, as Linux's DS1286 driver writes the same part's registers.
        fn nvram_write(&mut self, index: u32, value: u8) {
            unsafe { wr32(NVRAM + 4 * index, u32::from(value)) }
        }
        fn eerom(&mut self) -> u32 {
            unsafe { rd32(EEROM) }
        }
        fn set_eerom(&mut self, value: u32) {
            unsafe { wr32(EEROM, value) }
        }
        /// Count runs at half the CPU clock; 150 ticks a microsecond waits at least that long on any CPU up to 300 MHz.
        fn delay_us(&mut self, us: u32) {
            let t0 = crate::mfc0!("9");
            while crate::mfc0!("9").wrapping_sub(t0) < us * 150 {}
        }
        fn running_big(&self) -> bool {
            crate::mfc0!("16") & 0x8000 != 0
        }
        fn say(&mut self, text: &'static [u8]) {
            unsafe { fn_3cac0(text.as_ptr() as u32) }
        }
        fn restart_little(&mut self) {
            unsafe { wr32(CPUCTRL0, restart_value(rd32(CPUCTRL0))) };
            loop {}
        }
    }

    /// For the stock reset routine to call once the console is up; not called yet.
    pub fn check_entry() {
        early_check(&mut Indy);
    }
}

#[cfg(not(test))]
pub use board::check_entry;

#[cfg(test)]
mod tests {
    use super::*;

    /// A 93CS56 as the commands above expect it: clock edges before the start bit are ignored, rising edges then shift bits in, a
    /// read answers after one dummy bit, a write commits when chip select falls, and the data-out pin reads busy, then ready.
    struct Chip {
        words: [u16; 128],
        we: bool,
        cs: bool,
        sck: bool,
        /// Rising edges since the start bit, which is the first; 0 before it.
        count: u32,
        cmd: u32,
        data: u16,
        busy_until: Option<u64>,
        time: u64,
        /// A write is taken but never reported done.
        hung: bool,
        /// A write is reported done but keeps nothing.
        dead: bool,
        writes: u32,
        ewds: u32,
    }

    impl Chip {
        fn new() -> Chip {
            let mut words = [0u16; 128];
            for (i, w) in words.iter_mut().enumerate() {
                *w = (i as u16).wrapping_mul(0x1357) ^ 0x5a5a;
            }
            // the big bit set, the little bit clear, the GIO width bit off and a few others on
            words[0] = 0x44a5;
            Chip { words, we: false, cs: false, sck: false, count: 0, cmd: 0, data: 0, busy_until: None, time: 0, hung: false, dead: false, writes: 0, ewds: 0 }
        }
        fn pins(&mut self, v: u32) {
            let (cs, sck, di) = (v & CS != 0, v & SCK != 0, v & SO != 0);
            if cs && !self.cs {
                self.count = 0;
            }
            if !cs && self.cs {
                self.commit();
            }
            if cs && sck && !self.sck {
                self.edge(di);
            }
            self.cs = cs;
            self.sck = sck;
        }
        fn edge(&mut self, di: bool) {
            if self.count == 0 && !di {
                return;
            }
            if self.count == 0 {
                self.busy_until = None;
            }
            self.count += 1;
            if self.count <= COMMAND_BITS {
                self.cmd = self.cmd << 1 | di as u32;
                if self.count == 1 {
                    self.cmd = 1;
                }
            } else if self.count <= COMMAND_BITS + 16 {
                self.data = self.data << 1 | di as u16;
            }
        }
        fn commit(&mut self) {
            let (op, addr) = (self.cmd >> 8, (self.cmd & 0xff) as usize);
            if self.count == COMMAND_BITS && op == 0b100 {
                match (self.cmd >> 6) & 3 {
                    0b11 => self.we = true,
                    0b00 => {
                        self.we = false;
                        self.ewds += 1;
                    }
                    other => panic!("sub-command {other} was not expected"),
                }
            } else if self.count == COMMAND_BITS + 16 && op == 0b101 && self.we {
                if !self.dead {
                    self.words[addr] = self.data;
                }
                self.writes += 1;
                self.busy_until = Some(if self.hung { u64::MAX } else { self.time + 8_000 });
            }
        }
        fn si(&self) -> bool {
            if !self.cs {
                return false;
            }
            if let Some(t) = self.busy_until {
                return self.time >= t;
            }
            let (op, addr) = (self.cmd >> 8, (self.cmd & 0xff) as usize);
            // after the dummy bit the word comes out most significant bit first
            op == 0b110 && self.count > COMMAND_BITS && self.count <= COMMAND_BITS + 16 && self.words[addr] >> (15 - (self.count - COMMAND_BITS - 1)) & 1 != 0
        }
    }

    struct Board {
        table: [u8; 256],
        /// Every table write, in order.
        log: Vec<(u32, u8)>,
        chip: Chip,
        reg: u32,
        eerom_ops: u32,
        big: bool,
        restarts: u32,
        said: Vec<&'static [u8]>,
        /// Table writes that do not stick.
        stuck: bool,
    }

    fn sum_of(table: &[u8; 256]) -> u8 {
        let mut v = 0xa5u8;
        for (i, b) in table.iter().enumerate().skip(1) {
            v ^= b;
            if i & 1 == 1 {
                v = v.rotate_left(1);
            }
        }
        v
    }

    impl Board {
        fn new() -> Board {
            let mut table = [0u8; 256];
            for (i, b) in table.iter_mut().enumerate() {
                *b = (i as u8).wrapping_mul(31) ^ 0x3c;
            }
            table[1] = 8;
            table[OS_TYPE_AT as usize..250].fill(0);
            table[0] = sum_of(&table);
            Board { table, log: Vec::new(), chip: Chip::new(), reg: 0, eerom_ops: 0, big: true, restarts: 0, said: Vec::new(), stuck: false }
        }
        fn want(&mut self, os: u8) {
            self.table[OS_TYPE_AT as usize] = os;
            self.table[0] = sum_of(&self.table);
        }
    }

    impl Platform for Board {
        fn nvram(&mut self, i: u32) -> u8 {
            self.table[i as usize]
        }
        fn nvram_write(&mut self, i: u32, v: u8) {
            self.log.push((i, v));
            if !self.stuck {
                self.table[i as usize] = v;
            }
        }
        fn eerom(&mut self) -> u32 {
            self.eerom_ops += 1;
            self.reg & !SI | if self.chip.si() { SI } else { 0 }
        }
        fn set_eerom(&mut self, v: u32) {
            self.eerom_ops += 1;
            self.reg = v;
            self.chip.pins(v);
        }
        fn delay_us(&mut self, us: u32) {
            self.chip.time += u64::from(us);
        }
        fn running_big(&self) -> bool {
            self.big
        }
        fn say(&mut self, text: &'static [u8]) {
            self.said.push(text);
        }
        fn restart_little(&mut self) {
            self.restarts += 1;
        }
    }

    #[test]
    fn checksum_of_an_erased_table_and_the_documented_delta() {
        // chips platforms/ip22/prom-environment.md: an all-0xff store sums to 0x5a, and `setenv console d` moves it by 0x81
        let mut b = Board::new();
        b.table = [0xff; 256];
        assert_eq!(checksum(&mut b), 0x5a);
        let mut b = Board::new();
        b.table[2] = 0x67;
        b.table[3] = 0;
        let before = checksum(&mut b);
        b.table[2] = 0x64;
        assert_eq!(checksum(&mut b), before ^ 0x81);
    }

    #[test]
    fn a_table_is_believed_only_when_valid() {
        let mut b = Board::new();
        assert_eq!(stored(&mut b), OsType::Irix);
        b.want(1);
        assert_eq!(stored(&mut b), OsType::Nt);
        b.want(2);
        assert_eq!(stored(&mut b), OsType::Irix, "any other byte is irix");
        b.want(1);
        b.table[0] ^= 1;
        assert_eq!(stored(&mut b), OsType::Irix, "a bad checksum");
        b.table[0] ^= 1;
        b.table[1] = 9;
        b.table[0] = sum_of(&b.table);
        assert_eq!(stored(&mut b), OsType::Irix, "a wrong revision");
        b.table[1] = 8 | 0x40;
        b.table[0] = sum_of(&b.table);
        assert_eq!(stored(&mut b), OsType::Nt, "only the low six bits of the revision count");
    }

    #[test]
    fn store_writes_the_byte_then_the_checksum_and_nothing_else() {
        let mut b = Board::new();
        let before = b.table;
        store(&mut b, OsType::Nt).unwrap();
        assert_eq!(b.log.iter().map(|w| w.0).collect::<Vec<_>>(), [OS_TYPE_AT, 0], "checksum last");
        assert_eq!(stored(&mut b), OsType::Nt);
        let changed: Vec<usize> = (0..256).filter(|&i| b.table[i] != before[i]).collect();
        assert_eq!(changed, [0, OS_TYPE_AT as usize]);
        store(&mut b, OsType::Irix).unwrap();
        assert_eq!(b.table, before);
    }

    #[test]
    fn store_refuses_an_invalid_table_and_a_write_that_does_not_stick() {
        let mut b = Board::new();
        b.table[0] ^= 0xff;
        assert_eq!(store(&mut b, OsType::Nt), Err(Error::Table));
        assert!(b.log.is_empty());
        let mut b = Board::new();
        b.stuck = true;
        assert_eq!(store(&mut b, OsType::Nt), Err(Error::Verify));
    }

    #[test]
    fn every_eeprom_word_reads_back() {
        let mut b = Board::new();
        for n in 0..128 {
            let want = b.chip.words[n as usize];
            assert_eq!(eeprom_read(&mut b, n), want, "word {n}");
        }
    }

    #[test]
    fn set_order_changes_two_bits_of_word_zero_and_leaves_write_protect_on() {
        let mut b = Board::new();
        let before = b.chip.words;
        set_order(&mut b, true).unwrap();
        assert_eq!(b.chip.words[0], 0xc0a5, "bit 15 on, bit 10 off, the rest as it was");
        assert_eq!(order(b.chip.words[0]), Order::Little);
        assert_eq!(b.chip.words[1..], before[1..]);
        assert_eq!((b.chip.writes, b.chip.ewds, b.chip.we), (1, 1, false));
        set_order(&mut b, false).unwrap();
        assert_eq!(b.chip.words, before);
    }

    #[test]
    fn a_write_that_never_finishes_times_out_and_is_not_restarted() {
        let mut b = Board::new();
        b.chip.hung = true;
        let t0 = b.chip.time;
        assert_eq!(set_order(&mut b, true), Err(Error::Timeout));
        let waited = b.chip.time - t0;
        assert!((u64::from(WRITE_TIMEOUT_US)..u64::from(WRITE_TIMEOUT_US) + 1000).contains(&waited), "{waited}");
        assert!(!b.chip.we, "write is disabled again");
        switch(&mut b);
        assert_eq!(b.restarts, 0);
        assert_eq!(b.said.last(), Some(&WRITE_FAILED));
    }

    #[test]
    fn a_write_that_does_not_read_back_is_not_restarted() {
        let mut b = Board::new();
        b.chip.dead = true;
        assert_eq!(set_order(&mut b, true), Err(Error::Verify));
        switch(&mut b);
        assert_eq!((b.restarts, b.chip.words[0]), (0, 0x44a5));
        assert_eq!(b.said.last(), Some(&WRITE_FAILED));
    }

    #[test]
    fn restart_value_keeps_the_register_and_sets_little_and_wr_st() {
        assert_eq!(restart_value(0x0000_0000), 1 << 18 | 1 << 16);
        assert_eq!(restart_value(0xffff_ffff), 0xffff_ffff & !(1 << 9 | 1 << 19));
        assert_eq!(restart_value(0x0000_2010), 0x0000_2010 | 1 << 18 | 1 << 16);
    }

    #[test]
    fn with_order_touches_only_the_two_bits() {
        for w in [0u16, 0xffff, 0x4400, 0x8000, 0x0400, 0x1234] {
            for little in [false, true] {
                let n = with_order(w, little);
                assert_eq!(n & !0x8400, w & !0x8400);
                assert_eq!(order(n), if little { Order::Little } else { Order::Big });
            }
        }
        assert_eq!(order(0x8400), Order::Mixed);
        assert_eq!(order(0), Order::Mixed);
    }

    #[test]
    fn decide_table() {
        use Action::*;
        for o in [Order::Big, Order::Little, Order::Mixed] {
            for big in [false, true] {
                assert_eq!(decide(OsType::Irix, big, o), Run);
            }
            assert_eq!(decide(OsType::Nt, false, o), Run);
        }
        assert_eq!(decide(OsType::Nt, true, Order::Big), Switch);
        assert_eq!(decide(OsType::Nt, true, Order::Little), Stop(Why::NotLatched));
        assert_eq!(decide(OsType::Nt, true, Order::Mixed), Stop(Why::Mixed));
    }

    #[test]
    fn a_stored_irix_never_touches_the_eeprom() {
        let mut b = Board::new();
        early_check(&mut b);
        assert_eq!((b.eerom_ops, b.restarts, b.said.len()), (0, 0, 0));
        // nor does an nt start that is already little-endian, or a table that fails its checksum
        b.want(1);
        b.big = false;
        early_check(&mut b);
        b.big = true;
        b.table[0] ^= 1;
        early_check(&mut b);
        assert_eq!((b.eerom_ops, b.restarts, b.said.len()), (0, 0, 0));
    }

    #[test]
    fn nt_on_a_big_endian_start_switches_once_and_a_restart_that_does_not_latch_stops() {
        let mut b = Board::new();
        b.want(1);
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes), (1, 1));
        assert_eq!(b.said, [SWITCHING]);
        assert_eq!(order(b.chip.words[0]), Order::Little);
        // the board comes up big-endian again: no second write, a line saying why
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes), (1, 1));
        assert_eq!(b.said, [SWITCHING, NOT_LATCHED]);
    }

    #[test]
    fn mixed_bits_are_left_alone() {
        let mut b = Board::new();
        b.want(1);
        b.chip.words[0] |= 0x8400;
        let w0 = b.chip.words[0];
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes, b.chip.words[0]), (0, 0, w0));
        assert_eq!(b.said, [MIXED]);
    }

    #[test]
    fn the_console_lines_are_nul_ended_text() {
        for t in [SWITCHING, NOT_LATCHED, MIXED, WRITE_FAILED] {
            assert_eq!(t.last(), Some(&0));
            assert!(!t[..t.len() - 1].contains(&0) && !t.contains(&b'%'));
        }
    }
}
