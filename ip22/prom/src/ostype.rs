//! The Indy's os_type check (docs/designs/os-type.md): the logic comes first, for host tests, the board after `---- the board`. SGI's half runs no check: it boots
//! the program `OSLoader` names, and `nt` there is our program that flips the CPU. The little-endian half runs this from `le.rs` and flips back when `OSLoader`
//! names anything else. The Indy keeps the table in battery RAM, the Indigo2 in the HPC3's 93CS56 (`Settings`); the byte order is in the CPU board's EEROM on the MC on both.
#![allow(dead_code)]

/// The `OSLoader` field of the 256-byte settings table (offset 52, 18 bytes, chips platforms/ip22/prom-environment.md, established): SGI's PROM boots
/// the program it names from the volume header, `sash` for IRIX. `nt` is our boot program, any other name reads as irix.
pub const OSLOADER_AT: u32 = 52;
pub const OSLOADER_LEN: u32 = 18;
pub const NT_LOADER: &[u8] = b"nt";
pub const IRIX_LOADER: &[u8] = b"sash";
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
    pub const fn loader(self) -> &'static [u8] {
        match self {
            OsType::Irix => IRIX_LOADER,
            OsType::Nt => NT_LOADER,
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

/// Whether `OSLoader` holds exactly `name`, NUL-filled as the PROM writes a field.
fn loader_is<P: Platform>(p: &mut P, name: &[u8]) -> bool {
    (0..OSLOADER_LEN).all(|i| p.nvram(OSLOADER_AT + i) == name.get(i as usize).copied().unwrap_or(0))
}

/// What the table asks for; a table the stock PROM would reinitialise reads as irix.
pub fn stored<P: Platform>(p: &mut P) -> OsType {
    if table_valid(p) && loader_is(p, NT_LOADER) { OsType::Nt } else { OsType::Irix }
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

/// Stores the choice in `OSLoader`: nt writes our program's name, irix puts `sash` back only over our name. The changed bytes go first and the checksum last, so
/// a loss of power between them leaves a table the stock PROM reinitialises to irix.
pub fn store<P: Platform>(p: &mut P, os: OsType) -> Result<(), Error> {
    if !table_valid(p) {
        return Err(Error::Table);
    }
    if stored(p) != os {
        for i in 0..OSLOADER_LEN {
            let want = os.loader().get(i as usize).copied().unwrap_or(0);
            if p.nvram(OSLOADER_AT + i) != want {
                p.nvram_write(OSLOADER_AT + i, want)?;
            }
        }
        let sum = checksum(p);
        p.nvram_write(0, sum)?;
    }
    if stored(p) == os && table_valid(p) { Ok(()) } else { Err(Error::Verify) }
}

// A 93CS56 on a register of the MC (the CPU board's EEROM, read through `0xbfa00034` by a big-endian CPU) or of the HPC3 (the Indigo2's settings, `0xbfbb0008`): the
// two registers have one pin layout. Pins and opcodes: established (stock routines `0x0a83c`, `0x0a864`, `0x0a89c`; chips platforms/ip22/reset-byte-order.md section 2).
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

/// The pins of one 93CS56 and a clock to pace them.
pub trait Pins {
    fn pins(&mut self) -> u32;
    fn set_pins(&mut self, value: u32);
    fn delay_us(&mut self, us: u32);
}

/// The CPU board's EEROM, through the platform's MC register.
pub struct Cpu<'a, P>(pub &'a mut P);

impl<P: Platform> Pins for Cpu<'_, P> {
    fn pins(&mut self) -> u32 {
        self.0.eerom()
    }
    fn set_pins(&mut self, value: u32) {
        self.0.set_eerom(value)
    }
    fn delay_us(&mut self, us: u32) {
        self.0.delay_us(us)
    }
}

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

fn put<R: Pins>(p: &mut R, v: u32) {
    p.set_pins(v);
    p.delay_us(1);
}

fn select<R: Pins>(p: &mut R) {
    put(p, 0);
    put(p, CS);
    put(p, CS | SCK);
}

fn deselect<R: Pins>(p: &mut R) {
    let mut v = p.pins();
    v &= !SCK;
    put(p, v);
    v &= !CS;
    put(p, v);
    v |= SCK;
    put(p, v);
}

/// The top `bits` of `word`, most significant first, each on a rising clock edge.
fn shift_out<R: Pins>(p: &mut R, bits: u32, word: u16) {
    let mut v = p.pins();
    for i in 0..bits {
        v = if word & (0x8000 >> i) != 0 { v | SO } else { v & !SO };
        put(p, v);
        put(p, v & !SCK);
        put(p, v | SCK);
    }
    put(p, v & !SO);
}

fn command<R: Pins>(p: &mut R, op: u16, word: u32) {
    shift_out(p, COMMAND_BITS, op | (word << 5) as u16);
}

pub fn eeprom_read<R: Pins>(p: &mut R, word: u32) -> u16 {
    select(p);
    command(p, READ, word);
    let mut v = 0u16;
    for _ in 0..16 {
        let reg = p.pins();
        put(p, reg & !SCK);
        put(p, reg | SCK);
        v = v << 1 | (p.pins() & SI != 0) as u16;
    }
    deselect(p);
    v
}

fn bare<R: Pins>(p: &mut R, op: u16) {
    select(p);
    command(p, op, 0);
    deselect(p);
}

/// Writes one word and waits, with a timeout, for the part to say it is done. Writing is enabled only for the write.
pub fn eeprom_write<R: Pins>(p: &mut R, word: u32, value: u16) -> Result<(), Error> {
    bare(p, EWEN);
    select(p);
    command(p, WRITE, word);
    shift_out(p, 16, value);
    deselect(p);
    select(p);
    let mut waited = 0;
    let done = loop {
        if p.pins() & SI != 0 {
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
    let want = with_order(eeprom_read(&mut Cpu(p), 0), little);
    eeprom_write(&mut Cpu(p), 0, want)?;
    if eeprom_read(&mut Cpu(p), 0) == want { Ok(()) } else { Err(Error::Verify) }
}

/// The Indigo2's settings table: the HPC3's 93CS56, 128 words with the high byte of each first (chips platforms/ip22/prom-environment.md, established). It is read and
/// written a word at a time, and the word last read is kept so a pass over the table reads each word once.
pub struct Settings {
    word: Option<(u32, u16)>,
}

impl Settings {
    pub const fn new() -> Settings {
        Settings { word: None }
    }

    pub fn byte<R: Pins>(&mut self, r: &mut R, index: u32) -> u8 {
        let n = index >> 1;
        let w = match self.word {
            Some((m, w)) if m == n => w,
            _ => {
                let w = eeprom_read(r, n);
                self.word = Some((n, w));
                w
            }
        };
        (w >> (8 - 8 * (index & 1))) as u8
    }

    /// Replaces one byte of its word, which is written only when it changes.
    pub fn write_byte<R: Pins>(&mut self, r: &mut R, index: u32, value: u8) -> Result<(), Error> {
        let n = index >> 1;
        self.word = None;
        let old = eeprom_read(r, n);
        let new = if index & 1 == 0 { old & 0x00ff | u16::from(value) << 8 } else { old & 0xff00 | u16::from(value) };
        if new == old { Ok(()) } else { eeprom_write(r, n, new) }
    }
}

// MC CPUCTRL0 (established, MC specification 5.1): SIN resets the machine, WR_ST restarts the R4000 as a new reset sequence, LITTLE is the MC's byte order.
const CPUCTRL0_SIN: u32 = 1 << 9;
const CPUCTRL0_WR_ST: u32 = 1 << 16;
const CPUCTRL0_LITTLE: u32 = 1 << 18;
const CPUCTRL0_WRST: u32 = 1 << 19;

/// CPUCTRL0 as stored to restart in the byte order `little` says: the other bits kept, `LITTLE` as wanted (as `chainload/ip22` stores it
/// for NT, and the stock flip's whole-register store leaves it clear for IRIX), and `WR_ST` set. unknown: whether `WR_ST` re-reads the EEPROM and `LITTLE`.
pub const fn restart_value(cpuctrl0: u32, little: bool) -> u32 {
    let v = cpuctrl0 & !(CPUCTRL0_SIN | CPUCTRL0_WRST | CPUCTRL0_LITTLE) | CPUCTRL0_WR_ST;
    if little { v | CPUCTRL0_LITTLE } else { v }
}

/// Which way a switch goes: to NT (the CPU starts big-endian) or to IRIX (it starts little-endian).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    ToNt,
    ToIrix,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The EEPROM already asks for the wanted order, yet the CPU started in the other: a restart did not latch it.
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

/// A switch is written only while the EEPROM still says the order the CPU started in, so a restart that does not take effect is never answered by
/// a second write. A start in the wanted order runs on.
pub const fn decide(want: OsType, running_big: bool, word0_order: Order) -> Action {
    let want_big = matches!(want, OsType::Irix);
    if want_big == running_big {
        return Action::Run;
    }
    match (word0_order, running_big) {
        (Order::Big, true) | (Order::Little, false) => Action::Switch,
        (Order::Mixed, _) => Action::Stop(Why::Mixed),
        _ => Action::Stop(Why::NotLatched),
    }
}

/// Console lines, NUL-ended for the PROM's printf.
pub const SWITCHING_NT: &[u8] = b"os_type is \"nt\" and this machine started in IRIX mode.\nSwitching to Windows NT mode and restarting...\n\0";
pub const SWITCHING_IRIX: &[u8] = b"os_type is \"irix\" and this machine started in Windows NT mode.\nSwitching to IRIX mode and restarting...\n\0";
pub const NOT_LATCHED_NT: &[u8] = b"os_type is \"nt\" but the last restart did not change the byte order: power off and on, or setenv os_type irix.\n\0";
pub const NOT_LATCHED_IRIX: &[u8] = b"os_type is \"irix\" but the last restart did not change the byte order: power off and on, or setenv os_type nt.\n\0";
pub const MIXED_NT: &[u8] = b"os_type is \"nt\" but the CPU board's byte-order bits disagree: staying in IRIX mode.\n\0";
pub const MIXED_IRIX: &[u8] = b"os_type is \"irix\" but the CPU board's byte-order bits disagree: staying in Windows NT mode.\n\0";
pub const WRITE_FAILED_NT: &[u8] = b"os_type is \"nt\" but the CPU board's EEPROM write failed: staying in IRIX mode.\n\0";
pub const WRITE_FAILED_IRIX: &[u8] = b"os_type is \"irix\" but the CPU board's EEPROM write failed: staying in Windows NT mode.\n\0";

impl Dir {
    pub const fn of(want: OsType) -> Dir {
        match want {
            OsType::Nt => Dir::ToNt,
            OsType::Irix => Dir::ToIrix,
        }
    }
    pub const fn switching(self) -> &'static [u8] {
        match self {
            Dir::ToNt => SWITCHING_NT,
            Dir::ToIrix => SWITCHING_IRIX,
        }
    }
    pub const fn write_failed(self) -> &'static [u8] {
        match self {
            Dir::ToNt => WRITE_FAILED_NT,
            Dir::ToIrix => WRITE_FAILED_IRIX,
        }
    }
    pub const fn stopped(self, why: Why) -> &'static [u8] {
        match (self, why) {
            (Dir::ToNt, Why::NotLatched) => NOT_LATCHED_NT,
            (Dir::ToNt, Why::Mixed) => MIXED_NT,
            (Dir::ToIrix, Why::NotLatched) => NOT_LATCHED_IRIX,
            (Dir::ToIrix, Why::Mixed) => MIXED_IRIX,
        }
    }
}

/// What the check needs of the board.
pub trait Platform {
    /// A byte of the settings table (DS1386 battery RAM).
    fn nvram(&mut self, index: u32) -> u8;
    fn nvram_write(&mut self, index: u32, value: u8) -> Result<(), Error>;
    /// The MC's EEROM register and a store to it.
    fn eerom(&mut self) -> u32;
    fn set_eerom(&mut self, value: u32);
    fn delay_us(&mut self, us: u32);
    fn running_big(&self) -> bool;
    fn say(&mut self, text: &'static [u8]);
    /// Stores `restart_value` to CPUCTRL0 for a start in the given order. A board does not come back from it.
    fn restart(&mut self, little: bool);
}

/// What to do now; nothing is changed. A table the stock PROM would reinitialise asks for nothing (a little-endian start there stays little-endian),
/// and a start already in the stored order never touches the EEPROM.
pub fn check<P: Platform>(p: &mut P) -> Action {
    if !table_valid(p) {
        return Action::Run;
    }
    let want = stored(p);
    let big = p.running_big();
    if (want == OsType::Irix) == big {
        return Action::Run;
    }
    let w0 = eeprom_read(&mut Cpu(p), 0);
    decide(want, big, order(w0))
}

pub fn switch<P: Platform>(p: &mut P, dir: Dir) {
    p.say(dir.switching());
    match set_order(p, dir == Dir::ToNt) {
        Ok(()) => p.restart(dir == Dir::ToNt),
        Err(_) => p.say(dir.write_failed()),
    }
}

/// The check, once per start.
pub fn early_check<P: Platform>(p: &mut P) {
    let dir = Dir::of(stored(p));
    match check(p) {
        Action::Run => {}
        Action::Stop(why) => p.say(dir.stopped(why)),
        Action::Switch => switch(p, dir),
    }
}

// ---- the board: Indy and Indigo2

/// The two boards as the PROM's halves reach them. The MC's registers are 64 bits wide: a big-endian CPU reaches the odd word of one, a
/// little-endian CPU the even word. The HPC3's EEPROM register is one word, the same to both. Not built for the host tests.
#[cfg(not(test))]
pub mod board {
    use super::*;
    use core::ptr::{read_volatile, write_volatile};

    const MC: u32 = 0xbfa0_0000;
    const VIEW: u32 = if cfg!(target_endian = "big") { 4 } else { 0 };
    const CPUCTRL0: u32 = MC + VIEW;
    const EEROM: u32 = MC + 0x30 + VIEW;
    /// DS1386 battery RAM: one byte per 32-bit word, in the low byte (the stock reader `0x110b0`).
    const NVRAM: u32 = 0xbfbe_0100;
    /// The HPC3's EEPROM register, which the Indigo2's settings hang on (chips platforms/ip22/prom-environment.md).
    const HPC3_EEPROM: u32 = 0xbfbb_0008;
    /// The IOC's system ID byte, in the byte lane of the CPU's order; bit 0 is set on an Indigo2.
    const SYSID: u32 = 0xbfbd_9858 + if cfg!(target_endian = "big") { 3 } else { 0 };

    /// How a half writes to the console.
    pub trait Console {
        fn say(&mut self, text: &'static [u8]);
    }

    pub fn indigo2() -> bool {
        unsafe { read_volatile(SYSID as *const u8) & 1 != 0 }
    }

    pub struct Ip22<C: Console> {
        console: C,
        settings: Option<Settings>,
    }

    impl<C: Console> Ip22<C> {
        pub fn new(console: C, indigo2: bool) -> Self {
            Ip22 { console, settings: if indigo2 { Some(Settings::new()) } else { None } }
        }
    }

    struct Hpc3;

    impl Pins for Hpc3 {
        fn pins(&mut self) -> u32 {
            unsafe { read_volatile(HPC3_EEPROM as *const u32) }
        }
        fn set_pins(&mut self, value: u32) {
            unsafe { write_volatile(HPC3_EEPROM as *mut u32, value) }
        }
        fn delay_us(&mut self, us: u32) {
            delay_us(us)
        }
    }

    impl<C: Console> Platform for Ip22<C> {
        fn nvram(&mut self, index: u32) -> u8 {
            match &mut self.settings {
                Some(s) => s.byte(&mut Hpc3, index),
                None => unsafe { read_volatile((NVRAM + 4 * index) as *const u32) as u8 },
            }
        }
        /// software expectation: a word store, as Linux's DS1286 driver writes the same part's registers.
        fn nvram_write(&mut self, index: u32, value: u8) -> Result<(), Error> {
            match &mut self.settings {
                Some(s) => s.write_byte(&mut Hpc3, index, value),
                None => Ok(unsafe { write_volatile((NVRAM + 4 * index) as *mut u32, u32::from(value)) }),
            }
        }
        fn eerom(&mut self) -> u32 {
            unsafe { read_volatile(EEROM as *const u32) }
        }
        fn set_eerom(&mut self, value: u32) {
            unsafe { write_volatile(EEROM as *mut u32, value) }
        }
        fn delay_us(&mut self, us: u32) {
            delay_us(us)
        }
        fn running_big(&self) -> bool {
            let v: u32;
            unsafe { core::arch::asm!(".set push", ".set noat", "mfc0 {v}, $16", ".set pop", v = out(reg) v, options(nomem, nostack)) };
            v & 0x8000 != 0
        }
        fn say(&mut self, text: &'static [u8]) {
            self.console.say(text)
        }
        fn restart(&mut self, little: bool) {
            unsafe { write_volatile(CPUCTRL0 as *mut u32, restart_value(read_volatile(CPUCTRL0 as *const u32), little)) };
            loop {}
        }
    }

    /// Count runs at half the CPU clock; 150 ticks a microsecond waits at least that long on any CPU up to 300 MHz.
    fn delay_us(us: u32) {
        let t0 = count();
        while count().wrapping_sub(t0) < us * 150 {}
    }

    fn count() -> u32 {
        let v: u32;
        unsafe { core::arch::asm!(".set push", ".set noat", "mfc0 {v}, $9", ".set pop", v = out(reg) v, options(nomem, nostack)) };
        v
    }
}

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
        /// The words written, in order, and how many reads ran to the end.
        written: Vec<usize>,
        reads: u32,
    }

    impl Chip {
        fn new() -> Chip {
            let mut words = [0u16; 128];
            for (i, w) in words.iter_mut().enumerate() {
                *w = (i as u16).wrapping_mul(0x1357) ^ 0x5a5a;
            }
            // the big bit set, the little bit clear, the GIO width bit off and a few others on
            words[0] = 0x44a5;
            Chip { words, we: false, cs: false, sck: false, count: 0, cmd: 0, data: 0, busy_until: None, time: 0, hung: false, dead: false, writes: 0, ewds: 0, written: Vec::new(), reads: 0 }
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
            } else if self.count == COMMAND_BITS + 16 && op == 0b110 {
                self.reads += 1;
            } else if self.count == COMMAND_BITS + 16 && op == 0b101 && self.we {
                if !self.dead {
                    self.words[addr] = self.data;
                }
                self.writes += 1;
                self.written.push(addr);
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
        /// The byte order of the last restart asked for.
        last_little: Option<bool>,
        said: Vec<&'static [u8]>,
        /// Table writes that do not stick.
        stuck: bool,
        /// The Indigo2's settings: the table is the HPC3's part and `table` is not used.
        hpc: Option<Hpc>,
    }

    /// The HPC3's EEPROM register and the part behind it, as the Indigo2's table is reached.
    struct Hpc {
        chip: Chip,
        reg: u32,
        settings: Settings,
    }

    struct HpcPins<'a>(&'a mut Chip, &'a mut u32);

    impl Pins for HpcPins<'_> {
        fn pins(&mut self) -> u32 {
            *self.1 & !SI | if self.0.si() { SI } else { 0 }
        }
        fn set_pins(&mut self, value: u32) {
            *self.1 = value;
            self.0.pins(value);
        }
        fn delay_us(&mut self, us: u32) {
            self.0.time += u64::from(us);
        }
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
            table[52..70].fill(0);
            table[0] = sum_of(&table);
            Board { table, log: Vec::new(), chip: Chip::new(), reg: 0, eerom_ops: 0, big: true, restarts: 0, last_little: None, said: Vec::new(), stuck: false, hpc: None }
        }
        /// The table moved into an Indigo2's 93CS56.
        fn on_hpc(mut self) -> Board {
            let mut chip = Chip::new();
            for (w, pair) in chip.words.iter_mut().zip(self.table.chunks(2)) {
                *w = u16::from(pair[0]) << 8 | u16::from(pair[1]);
            }
            self.hpc = Some(Hpc { chip, reg: 0, settings: Settings::new() });
            self
        }
        /// The Indigo2's table as its words hold it.
        fn settings_table(&self) -> [u8; 256] {
            let mut t = [0u8; 256];
            for (pair, w) in t.chunks_mut(2).zip(&self.hpc.as_ref().unwrap().chip.words) {
                pair.copy_from_slice(&w.to_be_bytes());
            }
            t
        }
        /// The table's `OSLoader`: 0 `sash`, 1 `nt`, 2 a name that only starts with `nt`.
        fn want(&mut self, os: u8) {
            let name: &[u8] = [&b"sash"[..], b"nt", b"ntx"][os as usize];
            self.table[52..70].fill(0);
            self.table[52..52 + name.len()].copy_from_slice(name);
            self.table[0] = sum_of(&self.table);
        }
    }

    impl Platform for Board {
        fn nvram(&mut self, i: u32) -> u8 {
            if let Some(Hpc { chip, reg, settings }) = &mut self.hpc {
                return settings.byte(&mut HpcPins(chip, reg), i);
            }
            self.table[i as usize]
        }
        fn nvram_write(&mut self, i: u32, v: u8) -> Result<(), Error> {
            if let Some(Hpc { chip, reg, settings }) = &mut self.hpc {
                return settings.write_byte(&mut HpcPins(chip, reg), i, v);
            }
            self.log.push((i, v));
            if !self.stuck {
                self.table[i as usize] = v;
            }
            Ok(())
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
        fn restart(&mut self, little: bool) {
            self.restarts += 1;
            self.last_little = Some(little);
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

    // The HAL's tests (ip22/hal/src/ostype.rs) assert the same bytes for what its `write` leaves: revision 8, the station address, checksum 0x23 with `OSLoader` sash and 0x42 with nt.
    #[test]
    fn the_block_the_hal_writes_for_nt_is_one_the_prom_takes_for_nt() {
        let mut b = Board::new();
        b.table = [0; 256];
        b.table[1] = 8;
        b.table[250..].copy_from_slice(&[0x08, 0x00, 0x69, 0x12, 0x34, 0x56]);
        b.table[52..56].copy_from_slice(b"sash");
        b.table[0] = 0x23;
        assert_eq!(stored(&mut b), OsType::Irix);
        assert!(table_valid(&mut b));
        b.table[52..56].copy_from_slice(b"nt\0\0");
        b.table[0] = 0x42;
        assert_eq!(stored(&mut b), OsType::Nt);
    }

    #[test]
    fn only_osloader_nt_by_itself_is_nt_and_the_old_byte_is_ignored() {
        let mut b = Board::new();
        b.want(2);
        assert_eq!(stored(&mut b), OsType::Irix, "a name that only starts with nt");
        b.want(0);
        b.table[242] = 1;
        b.table[0] = sum_of(&b.table);
        assert_eq!(stored(&mut b), OsType::Irix, "byte 242 is not the setting any more");
    }

    #[test]
    fn store_writes_the_loader_name_then_the_checksum_and_nothing_else() {
        let mut b = Board::new();
        let before = b.table;
        store(&mut b, OsType::Nt).unwrap();
        assert_eq!(b.log.iter().map(|w| w.0).collect::<Vec<_>>(), [52, 53, 0], "checksum last");
        assert_eq!(stored(&mut b), OsType::Nt);
        let changed: Vec<usize> = (0..256).filter(|&i| b.table[i] != before[i]).collect();
        assert_eq!(changed, [0, 52, 53]);
        store(&mut b, OsType::Irix).unwrap();
        assert_eq!(&b.table[52..70], b"sash\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(stored(&mut b), OsType::Irix);
        assert!(table_valid(&mut b));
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
            assert_eq!(eeprom_read(&mut Cpu(&mut b), n), want, "word {n}");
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
        switch(&mut b, Dir::ToNt);
        assert_eq!(b.restarts, 0);
        assert_eq!(b.said.last(), Some(&WRITE_FAILED_NT));
    }

    #[test]
    fn a_write_that_does_not_read_back_is_not_restarted() {
        let mut b = Board::new();
        b.chip.dead = true;
        assert_eq!(set_order(&mut b, true), Err(Error::Verify));
        switch(&mut b, Dir::ToNt);
        assert_eq!((b.restarts, b.chip.words[0]), (0, 0x44a5));
        assert_eq!(b.said.last(), Some(&WRITE_FAILED_NT));
    }

    #[test]
    fn restart_value_keeps_the_register_and_sets_wr_st_with_little_as_asked() {
        assert_eq!(restart_value(0x0000_0000, true), 1 << 18 | 1 << 16);
        assert_eq!(restart_value(0xffff_ffff, true), 0xffff_ffff & !(1 << 9 | 1 << 19));
        assert_eq!(restart_value(0x0000_2010, true), 0x0000_2010 | 1 << 18 | 1 << 16);
        // back to big-endian: LITTLE cleared as the stock flip leaves it, the rest kept
        assert_eq!(restart_value(0x0004_2010, false), 0x0000_2010 | 1 << 16);
        assert_eq!(restart_value(0xffff_ffff, false), 0xffff_ffff & !(1 << 9 | 1 << 19 | 1 << 18));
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
            // a start in the wanted order runs, whatever the EEPROM says
            assert_eq!(decide(OsType::Irix, true, o), Run);
            assert_eq!(decide(OsType::Nt, false, o), Run);
        }
        assert_eq!(decide(OsType::Nt, true, Order::Big), Switch);
        assert_eq!(decide(OsType::Nt, true, Order::Little), Stop(Why::NotLatched));
        assert_eq!(decide(OsType::Nt, true, Order::Mixed), Stop(Why::Mixed));
        assert_eq!(decide(OsType::Irix, false, Order::Little), Switch);
        assert_eq!(decide(OsType::Irix, false, Order::Big), Stop(Why::NotLatched));
        assert_eq!(decide(OsType::Irix, false, Order::Mixed), Stop(Why::Mixed));
    }

    #[test]
    fn a_start_in_the_stored_order_never_touches_the_eeprom() {
        let mut b = Board::new();
        early_check(&mut b);
        assert_eq!((b.eerom_ops, b.restarts, b.said.len()), (0, 0, 0));
        // nor does an nt start that is already little-endian
        b.want(1);
        b.big = false;
        early_check(&mut b);
        assert_eq!((b.eerom_ops, b.restarts, b.said.len()), (0, 0, 0));
    }

    #[test]
    fn a_table_that_fails_its_checksum_asks_for_nothing_in_either_order() {
        // the stock PROM would reinitialise it: a little-endian start stays little-endian, as indy-le-prom-desktop's blank store needs
        for (nt, big) in [(0, false), (1, false), (0, true), (1, true)] {
            let mut b = Board::new();
            b.want(nt);
            b.table[0] ^= 1;
            b.big = big;
            b.chip.words[0] = if big { 0x7fff } else { 0xfbff };
            early_check(&mut b);
            assert_eq!((b.eerom_ops, b.restarts, b.said.len()), (0, 0, 0), "os_type {nt}, big {big}");
        }
    }

    #[test]
    fn nt_on_a_big_endian_start_switches_once_and_a_restart_that_does_not_latch_stops() {
        let mut b = Board::new();
        b.want(1);
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes, b.last_little), (1, 1, Some(true)));
        assert_eq!(b.said, [SWITCHING_NT]);
        assert_eq!(order(b.chip.words[0]), Order::Little);
        // the board comes up big-endian again: no second write, a line saying why
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes), (1, 1));
        assert_eq!(b.said, [SWITCHING_NT, NOT_LATCHED_NT]);
    }

    #[test]
    fn irix_on_a_little_endian_start_switches_once_and_a_restart_that_does_not_latch_stops() {
        let mut b = Board::new();
        // the stock flip's word 0 for a little-endian part, os_type irix in a valid table, the CPU started little-endian
        b.chip.words[0] = 0xfbff;
        b.big = false;
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes, b.last_little), (1, 1, Some(false)));
        assert_eq!(b.said, [SWITCHING_IRIX]);
        assert_eq!(b.chip.words[0], 0x7fff, "only the two byte-order bits moved");
        assert_eq!((b.chip.ewds, b.chip.we), (1, false));
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes), (1, 1));
        assert_eq!(b.said, [SWITCHING_IRIX, NOT_LATCHED_IRIX]);
    }

    #[test]
    fn a_failed_write_going_to_irix_leaves_nt_running_and_says_so() {
        let mut b = Board::new();
        b.chip.words[0] = 0xfbff;
        b.chip.dead = true;
        b.big = false;
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.words[0]), (0, 0xfbff));
        assert_eq!(b.said, [SWITCHING_IRIX, WRITE_FAILED_IRIX]);
    }

    #[test]
    fn mixed_bits_are_left_alone() {
        let mut b = Board::new();
        b.want(1);
        b.chip.words[0] |= 0x8400;
        let w0 = b.chip.words[0];
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes, b.chip.words[0]), (0, 0, w0));
        assert_eq!(b.said, [MIXED_NT]);
        let mut b = Board::new();
        b.big = false;
        b.chip.words[0] |= 0x8400;
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes), (0, 0));
        assert_eq!(b.said, [MIXED_IRIX]);
    }

    #[test]
    fn the_indigo2s_table_reads_a_word_at_a_time_high_byte_first() {
        let mut b = Board::new().on_hpc();
        let t = b.table;
        for i in 0..256u32 {
            assert_eq!(b.nvram(i), t[i as usize], "byte {i}");
        }
        assert_eq!(b.hpc.as_ref().unwrap().chip.reads, 128, "each word once for a pass over the table");
        assert!(table_valid(&mut b));
        assert_eq!(stored(&mut b), OsType::Irix);
    }

    #[test]
    fn the_indigo2s_store_writes_the_loader_word_then_the_checksum_and_changes_nothing_else() {
        let mut b = Board::new().on_hpc();
        let before = b.settings_table();
        store(&mut b, OsType::Nt).unwrap();
        let h = b.hpc.as_ref().unwrap();
        assert_eq!(h.chip.written, [26, 26, 0], "the name's word once a byte, then the checksum's");
        assert_eq!((h.chip.ewds, h.chip.we), (3, false), "writing is disabled again after each word");
        let after = b.settings_table();
        let changed: Vec<usize> = (0..256).filter(|&i| after[i] != before[i]).collect();
        assert_eq!(changed, [0, 52, 53]);
        assert_eq!(stored(&mut b), OsType::Nt);
        store(&mut b, OsType::Irix).unwrap();
        assert_eq!(&b.settings_table()[52..56], b"sash");
    }

    #[test]
    fn the_indigo2s_store_leaves_an_invalid_table_and_a_dead_part_alone() {
        let mut b = Board::new();
        b.table[0] ^= 0xff;
        let mut b = b.on_hpc();
        assert_eq!(store(&mut b, OsType::Nt), Err(Error::Table));
        assert_eq!(b.hpc.as_ref().unwrap().chip.writes, 0);
        let mut b = Board::new().on_hpc();
        b.hpc.as_mut().unwrap().chip.dead = true;
        assert_eq!(store(&mut b, OsType::Nt), Err(Error::Verify));
        let mut b = Board::new().on_hpc();
        b.hpc.as_mut().unwrap().chip.hung = true;
        assert_eq!(store(&mut b, OsType::Nt), Err(Error::Timeout));
        assert!(!b.hpc.as_ref().unwrap().chip.we);
    }

    #[test]
    fn a_byte_already_in_the_table_is_not_written_again() {
        let mut b = Board::new().on_hpc();
        store(&mut b, OsType::Irix).unwrap();
        assert_eq!(b.hpc.as_ref().unwrap().chip.writes, 0);
    }

    #[test]
    fn nt_on_an_indigo2_started_big_endian_flips_the_cpu_boards_eerom_and_restarts() {
        let mut b = Board::new();
        b.want(1);
        let mut b = b.on_hpc();
        early_check(&mut b);
        assert_eq!((b.restarts, b.chip.writes, b.last_little), (1, 1, Some(true)));
        assert_eq!(b.said, [SWITCHING_NT]);
        assert_eq!(order(b.chip.words[0]), Order::Little);
        assert_eq!(b.hpc.as_ref().unwrap().chip.writes, 0, "the settings are only read");
    }

    #[test]
    fn irix_on_an_indigo2_started_little_endian_flips_back() {
        let mut b = Board::new().on_hpc();
        b.chip.words[0] = 0xfbff;
        b.big = false;
        early_check(&mut b);
        assert_eq!((b.restarts, b.last_little), (1, Some(false)));
        assert_eq!(b.said, [SWITCHING_IRIX]);
        assert_eq!(b.chip.words[0], 0x7fff);
    }

    #[test]
    fn the_console_lines_are_nul_ended_text() {
        for t in [SWITCHING_NT, SWITCHING_IRIX, NOT_LATCHED_NT, NOT_LATCHED_IRIX, MIXED_NT, MIXED_IRIX, WRITE_FAILED_NT, WRITE_FAILED_IRIX] {
            assert_eq!(t.last(), Some(&0));
            assert!(!t[..t.len() - 1].contains(&0) && !t.contains(&b'%'));
        }
    }
}
