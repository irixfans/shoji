//! The os_type early check of the ship build (feature `os-type`, docs/designs/os-type.md): the logic and the flash steps
//! first, so a host test runs them; the board part follows the `---- the board` line, and the text above it is the same in both ports.
#![allow(dead_code)]

/// NVRAM offset of the os_type byte; `0` is irix, `1` is nt. A byte of any other value reads as irix.
pub const NVRAM_AT: u32 = 0x7c00;
/// The table's revision byte: the byte is believed only in a revision 4 table, the one both Origin families use.
pub const TABLE_REV_AT: u32 = 0x0e;
pub const TABLE_REV: u8 = 4;
/// The node flash's mode word, whose bit 15 is set for a big-endian start; it is in the third byte, bit 7.
pub const MODE_WORD_AT: u32 = 0x64;
pub const MODE_BYTE_AT: u32 = MODE_WORD_AT + 2;
/// The credit byte's armed value; see `CREDIT`.
pub const CREDIT_ARMED: u8 = 0x80;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OsType {
    Irix,
    Nt,
}

#[inline(always)]
pub const fn os_type(rev: u8, byte: u8) -> OsType {
    if rev == TABLE_REV && byte == 1 { OsType::Nt } else { OsType::Irix }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The mode word already asks for little-endian, yet the processor started big-endian: a restart did not latch it.
    NotLatched,
    /// No byte of the image holds the program-only credit, so clearing bit 15 would break the PROM's byte sum.
    NoCredit,
    /// The flash has no start-up block, so a big-endian start would run the little-endian code.
    NoBigEndian,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Run,
    Switch,
    /// A little-endian start that wants IRIX: the way back (`ostype_le`).
    Back,
    Stop(Why),
}

/// A switch is written only while the flash mode word still says big-endian, so a restart that does not take effect is
/// never answered by a second write.
#[inline(always)]
pub const fn decide(want: OsType, running_big: bool, word_big: bool, credit: u8) -> Action {
    match (want, running_big) {
        (OsType::Irix, true) | (OsType::Nt, false) => Action::Run,
        (OsType::Irix, false) => Action::Back,
        (OsType::Nt, true) if !word_big => Action::Stop(Why::NotLatched),
        (OsType::Nt, true) if credit != CREDIT_ARMED => Action::Stop(Why::NoCredit),
        (OsType::Nt, true) => Action::Switch,
    }
}

/// Console lines, NUL-ended for the PROM's printf, kept in code pieces: `.rodata` lands past the end of the PROM's RAM copy.
#[macro_export]
macro_rules! text {
    ($name:ident, $s:expr) => {
        #[cfg_attr(not(test), unsafe(link_section = ".text.ovf.fn_05594.osdata"))]
        pub static $name: [u8; $s.len()] = *$s;
    };
}
text!(SWITCHING, b"os_type is \"nt\" and this machine started in IRIX mode.\nSwitching to Windows NT mode and restarting...\n\0");
text!(NOT_LATCHED, b"os_type is \"nt\" but the last restart did not change the byte order: power off and on, or setenv os_type irix.\n\0");
text!(NO_CREDIT, b"os_type is \"nt\" but this image has no program-only switch: staying in IRIX mode.\n\0");
text!(NO_BIG_ENDIAN, b"os_type is \"irix\" but this flash holds no big-endian PROM: staying in Windows NT mode.\n\0");
text!(FLASH_FAILED, b"os_type is \"nt\" but the flash write failed: staying in IRIX mode.\n\0");
/// The credit: its top bit is in the image's byte sum (the overlay balances it) and goes with bit 15, so the sum stays zero.
/// Its own piece and symbol: the little-endian link pins it to an even offset in sector 0, where the flash maker clears it.
#[cfg_attr(not(test), unsafe(link_section = ".text.ovf.fn_05594.oscredit"))]
#[cfg_attr(not(test), unsafe(export_name = "rb_os_type_credit"))]
pub static CREDIT: [u8; 4] = [CREDIT_ARMED, 0, 0, 0];

impl Why {
    #[inline(always)]
    pub fn text(self) -> &'static [u8] {
        match self {
            Why::NotLatched => &NOT_LATCHED,
            Why::NoCredit => &NO_CREDIT,
            Why::NoBigEndian => &NO_BIG_ENDIAN,
        }
    }
}

/// One flash part: the cycle width and the two unlock addresses in units, as `crates/nodeflash` has them from the shipped PROMs.
pub struct Part {
    /// 16-bit units addressed by unit (IP35), else bytes (IP27).
    pub wide: bool,
    pub unlock0: u32,
    pub unlock1: u32,
    pub probe: Probe,
    /// Where `tools/pack/startblock.py` puts the stub of a flash that holds both byte orders.
    pub stub_at: u32,
}

/// How the shipped PROMs identify the part (`nodeflash::install::Probe`).
pub enum Probe {
    /// Autoselect, with the manufacturer and device identifiers the IP27 PROM accepts.
    Ids(&'static [(u16, u16)]),
    /// A CFI query that names the AMD command set (IP35).
    Cfi,
}

pub const IP27_PART: Part = Part { wide: false, unlock0: 0x5555, unlock1: 0x2aaa, probe: Probe::Ids(&[(0x01, 0xd5), (0x01, 0xad), (0x01, 0x22da)]), stub_at: 0xdde00 };
pub const IP35_PART: Part = Part { wide: true, unlock0: 0x555, unlock1: 0x2aa, probe: Probe::Cfi, stub_at: 0x110 };

/// The cycle-level access to the part: values carry one unit, and a read gives the unit as the part holds it.
pub trait Bus {
    fn write(&mut self, unit: u32, value: u16);
    fn read(&mut self, unit: u32) -> u16;
    fn delay_us(&mut self, us: u32);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Timeout,
    Verify,
}

const PROGRAM_TIMEOUT_US: u32 = 5_000;
const DQ5: u16 = 0x20;

impl Part {
    #[inline(always)]
    pub fn mask(&self) -> u16 {
        if self.wide { 0xffff } else { 0xff }
    }
}

/// The byte at flash `offset`.
#[inline(always)]
pub fn read_byte<B: Bus>(b: &mut B, part: &Part, offset: u32) -> u8 {
    if part.wide {
        let w = b.read(offset / 2);
        if offset & 1 == 0 { (w >> 8) as u8 } else { w as u8 }
    } else {
        b.read(offset) as u8
    }
}

/// Whether the reset vector is the start-up block's `j stub`, the only way a big-endian start finds big-endian code.
#[inline(always)]
pub fn holds_big_endian<B: Bus>(b: &mut B, part: &Part) -> bool {
    let vector = (0..4).fold(0, |w, i| w << 8 | u32::from(read_byte(b, part, i)));
    vector == 0x0800_0000 | ((0xbfc0_0000 + part.stub_at) >> 2 & 0x03ff_ffff)
}

#[inline(always)]
pub fn reset<B: Bus>(b: &mut B) {
    b.write(0, 0xf0);
}

/// Waits until a read returns `want`; a set DQ5 with another read, or `timeout_us` running out, is a failure.
#[inline(always)]
pub fn poll<B: Bus>(b: &mut B, part: &Part, unit: u32, want: u16, timeout_us: u32) -> Result<(), Error> {
    let mut waited = 0;
    loop {
        let v = b.read(unit) & part.mask();
        if v == want {
            return Ok(());
        }
        if v & DQ5 != 0 && b.read(unit) & part.mask() == want {
            return Ok(());
        }
        if v & DQ5 != 0 || waited >= timeout_us {
            reset(b);
            return Err(Error::Timeout);
        }
        b.delay_us(1);
        waited += 1;
    }
}

/// One program cycle: the unlock, the unit, and the wait for it to read back as written.
#[inline(always)]
pub fn program_unit<B: Bus>(b: &mut B, part: &Part, unit: u32, want: u16) -> Result<(), Error> {
    b.write(part.unlock0, 0xaa);
    b.write(part.unlock1, 0x55);
    b.write(part.unlock0, 0xa0);
    b.write(unit, want);
    poll(b, part, unit, want, PROGRAM_TIMEOUT_US)
}

/// Clears the top bit of the byte at `offset` (an even offset on a wide part, whose unit holds it as bit 15), as
/// `nodeflash::driver::program` does for a unit that only loses bits.
#[inline(always)]
fn clear_top_bit<B: Bus>(b: &mut B, part: &Part, offset: u32) -> Result<(), Error> {
    let (unit, bit) = if part.wide { (offset / 2, 0x8000) } else { (offset, 0x80) };
    let cur = b.read(unit) & part.mask();
    let want = cur & !bit;
    if want != cur {
        program_unit(b, part, unit, want)?;
    }
    if b.read(unit) & part.mask() != want {
        return Err(Error::Verify);
    }
    Ok(())
}

/// The program-only IRIX-to-NT switch of `nodeflash::install::commit`: bit 15 of the mode word and the credit byte at
/// `credit_at` (an even offset) lose their top bit together, two cycles that cancel in the byte sum. The part is left in read mode.
#[inline(always)]
pub fn commit<B: Bus>(b: &mut B, part: &Part, credit_at: u32) -> Result<(), Error> {
    let r = clear_top_bit(b, part, MODE_BYTE_AT).and_then(|()| clear_top_bit(b, part, credit_at));
    reset(b);
    r
}

/// What the check needs of the board.
pub trait Platform: Bus {
    /// A byte of the Timekeeper table, or `None` when no base I/O board is there to read it from.
    fn nvram(&mut self, off: u32) -> Option<u8>;
    fn running_big(&self) -> bool;
    /// The flash offset of the credit byte.
    fn credit_at(&self) -> u32;
    fn say(&mut self, text: &'static [u8]);
    /// Stops the node's other processors, which would fetch from the flash while it is programmed.
    fn halt_others(&mut self);
    /// Cold-resets the node. A board never comes back from it.
    fn reset(&mut self);
    /// The way back to IRIX from a little-endian start, apart so a board can keep it in a piece of its own.
    fn back(&mut self, part: &Part);
    /// The switch itself, apart so a board can keep it in a piece of its own.
    #[inline(always)]
    fn switch(&mut self, part: &Part)
    where
        Self: Sized,
    {
        switch(self, part)
    }
}

/// What to do now; nothing is changed. A stored irix on a big-endian start never touches the flash.
#[inline(always)]
pub fn check<P: Platform>(p: &mut P, part: &Part) -> Action {
    let (Some(rev), Some(byte)) = (p.nvram(TABLE_REV_AT), p.nvram(NVRAM_AT)) else { return Action::Run };
    let want = os_type(rev, byte);
    let big = p.running_big();
    if want == OsType::Irix && big {
        return Action::Run;
    }
    if want == OsType::Irix && !holds_big_endian(p, part) {
        return Action::Stop(Why::NoBigEndian);
    }
    let word_big = read_byte(p, part, MODE_BYTE_AT) & 0x80 != 0;
    let at = p.credit_at();
    let credit = read_byte(p, part, at);
    decide(want, big, word_big, credit)
}

#[inline(always)]
pub fn switch<P: Platform>(p: &mut P, part: &Part) {
    p.say(&SWITCHING);
    p.halt_others();
    let at = p.credit_at();
    match commit(p, part, at) {
        Ok(()) => p.reset(),
        Err(_) => p.say(&FLASH_FAILED),
    }
}

/// The check, once per start.
#[inline(always)]
pub fn early_check<P: Platform>(p: &mut P, part: &Part) {
    match check(p, part) {
        Action::Run => {}
        Action::Stop(why) => p.say(why.text()),
        Action::Switch => p.switch(part),
        Action::Back => p.back(part),
    }
}

// ---- the board: Origin 300, 350, Fuel and Tezro

/// The Timekeeper's offset in the base I/O chip's register window (chips `devices/ioc4/bytebus-clock.md`).
const TIMEKEEPER_AT: u64 = 0x8_0000;
/// The address of Timekeeper byte `off` on the chip whose registers start at `ioc`, on either start: SGI's own byte reads of this
/// window, which the little-endian build leaves alone, use the same offsets.
#[inline(always)]
pub const fn nvram_address(ioc: u64, off: u32) -> u64 {
    ioc + TIMEKEEPER_AT + off as u64
}

/// The registers of the base I/O chip: the IOC3's lookup first, then the IOC4's, the order the base I/O monitor tries them in
/// (`prom-baseio-io9-init.md`); each gives 0 when the node has none.
#[inline(always)]
pub fn base_io(ioc3: impl FnOnce() -> u64, ioc4: impl FnOnce() -> u64) -> Option<u64> {
    let found = ioc3();
    let found = if found != 0 { found } else { ioc4() };
    (found != 0).then_some(found)
}

/// Where the way back keeps sector 0's image: 64 KiB of the staging area the chain loader's shim and the hand-over already
/// use (docs/designs/chain-load.md), which nothing has put anything in by the time this half runs.
pub const WAY_BACK_PHYS: u64 = 0x41_1000;
/// The end of that area: 256 KiB from `0x410000`.
pub const STAGING_END: u64 = 0x45_0000;

#[cfg(not(test))]
mod board {
    use super::*;
    use crate::hw::{rd16, rd8, wr64, wr_bedrock};
    use crate::klconfig::{flagged_slot_address, node_or_local};

    unsafe extern "C" {
        #[link_name = "fn_680cc"]
        fn printf(fmt: u64, ...) -> u64;
        /// 0x3084: index writeback-invalidate of the secondary cache.
        #[link_name = "fn_03084"]
        fn flush_scache();
    }

    const IO: u64 = 0x9200_0000_0000_0000;
    /// The node's boot flash through the Bedrock's node-local boot space, uncached (the chain loader's shim writes it the same way).
    const FLASH: u64 = 0x9000_0000_1800_0000;
    const MAPPED: u64 = 0xc000_0000_1fc0_0000;
    const HUB: u64 = 0x0100_0000;
    const NI_RESET_ENABLE: u64 = HUB + 0x68_0010;
    const NI_PORT_RESET: u64 = HUB + 0x68_0008;
    /// Uncached node memory.
    const RAM: u64 = 0x9000_0000_0000_0000;

    /// The part sits in a code piece like the console lines: the way back takes it by reference, and a `.rodata` copy lands
    /// past the PROM's RAM copy.
    #[unsafe(link_section = ".text.ovf.fn_05594.osdata")]
    static PART: Part = IP35_PART;

    /// The local node's slot of `kind`, found before the base I/O PROM runs: SGI's lookups also want bit 5 of the slot's flags,
    /// which is clear until that PROM has set the chip up (observed on the Origin 300 model: the flags are 0x11 here).
    #[inline(never)]
    #[unsafe(link_section = ".text.ovf.fn_05594.osslot")]
    unsafe extern "C" fn base_io_slot(kind: u64) -> u64 {
        unsafe { flagged_slot_address(node_or_local(u64::MAX), kind, 0) }
    }

    pub struct Ip35;

    impl Bus for Ip35 {
        /// A write is a 16-bit unit in a doubleword store at eight times the unit address, as the PROM's flash writer does.
        #[inline(always)]
        fn write(&mut self, unit: u32, value: u16) {
            unsafe { wr64(FLASH + 8 * u64::from(unit), u64::from(value)) }
        }
        /// A read is the 16-bit unit at twice its address.
        #[inline(always)]
        fn read(&mut self, unit: u32) -> u16 {
            unsafe { rd16(FLASH + 2 * u64::from(unit)) }
        }
        /// Count runs at half the CPU clock; 50 ticks a microsecond is under that for any clock over 100 MHz.
        #[inline(always)]
        fn delay_us(&mut self, us: u32) {
            let t0 = crate::mfc0!("9") as u32;
            while (crate::mfc0!("9") as u32).wrapping_sub(t0) < us * 50 {}
        }
    }

    impl Platform for Ip35 {
        #[inline(always)]
        fn nvram(&mut self, off: u32) -> Option<u8> {
            // The console may be the L1, so the base I/O chip is found as the base I/O monitor does, in this node's board records.
            let ioc = base_io(|| unsafe { base_io_slot(6) }, || unsafe { base_io_slot(41) })?;
            let v = unsafe { rd8(nvram_address(ioc, off)) };
            self.delay_us(200);
            Some(v)
        }
        #[inline(always)]
        fn running_big(&self) -> bool {
            !crate::hw::LE
        }
        #[inline(always)]
        fn credit_at(&self) -> u32 {
            (core::ptr::addr_of!(CREDIT) as u64 - MAPPED) as u32
        }
        #[inline(always)]
        fn say(&mut self, text: &'static [u8]) {
            unsafe { printf(text.as_ptr() as u64) };
        }
        /// The PROM and its other processor run from the RAM copy by now, so nothing fetches from the flash while it is programmed.
        #[inline(always)]
        fn halt_others(&mut self) {}
        #[inline(always)]
        fn reset(&mut self) {
            // the stock PROM's and IRIX's own restart stores: reset enable 1, then a local port reset (6)
            unsafe {
                wr_bedrock(IO + NI_RESET_ENABLE, 1);
                wr_bedrock(IO + NI_PORT_RESET, 6);
            }
            loop {}
        }
        #[inline(always)]
        fn switch(&mut self, _part: &Part) {
            flip();
        }
        #[inline(always)]
        fn back(&mut self, _part: &Part) {
            back_to_irix();
        }
    }

    /// Called from the base I/O PROM's loader before it loads anything.
    #[inline(never)]
    #[unsafe(export_name = "rb_os_type_check")]
    #[unsafe(link_section = ".text.ovf.fn_05594.ostype")]
    pub extern "C" fn check_entry() {
        early_check(&mut Ip35, &PART);
    }

    /// The sector image goes in the staging area, through the uncached window.
    #[inline(never)]
    #[unsafe(export_name = "rb_os_type_back")]
    #[unsafe(link_section = ".text.ovf.fn_05594.osback")]
    extern "C" fn back_to_irix() {
        // dirty lines the PROM left over the area would be written back over what is stored uncached next
        unsafe { flush_scache() };
        let buf = unsafe { core::slice::from_raw_parts_mut((RAM + WAY_BACK_PHYS) as *mut u8, crate::ostype_le::SECTOR) };
        crate::ostype_le::back(&mut Ip35, &PART, Some(buf));
    }

    #[inline(never)]
    #[unsafe(export_name = "rb_os_type_flip")]
    #[unsafe(link_section = ".text.ovf.fn_05594.osflip")]
    extern "C" fn flip() {
        switch(&mut Ip35, &PART);
    }
}

#[cfg(not(test))]
pub use board::check_entry;

#[cfg(test)]
mod tests {
    use super::*;

    /// A NOR part of 0x200 bytes that only programs 1 to 0, with the AMD unlock sequence and a stuck mode.
    struct Nor {
        mem: [u8; 0x200],
        wide: bool,
        seq: u8,
        programs: u32,
        reads: u32,
        stuck: bool,
    }

    impl Nor {
        fn new(part: &Part) -> Nor {
            let mut mem = [0u8; 0x200];
            // the mode word of the stock image, the credit and a filler, the byte sum zero
            mem[0x64..0x68].copy_from_slice(&[0x12, 0x11, 0xa7, 0x85]);
            mem[0x96] = CREDIT_ARMED;
            mem[0x1ff] = 0u8.wrapping_sub(mem.iter().fold(0u8, |s, b| s.wrapping_add(*b)));
            Nor { mem, wide: part.wide, seq: 0, programs: 0, reads: 0, stuck: false }
        }
        fn sum(&self) -> u8 {
            self.mem.iter().fold(0u8, |s, b| s.wrapping_add(*b))
        }
        fn p(&self) -> (u32, u32) {
            if self.wide { (0x555, 0x2aa) } else { (0x5555, 0x2aaa) }
        }
    }

    impl Bus for Nor {
        #[inline(always)]
        fn write(&mut self, unit: u32, value: u16) {
            let (u0, u1) = self.p();
            match (self.seq, unit, value) {
                (_, _, 0xf0) => self.seq = 0,
                (0, u, 0xaa) if u == u0 => self.seq = 1,
                (1, u, 0x55) if u == u1 => self.seq = 2,
                (2, u, 0xa0) if u == u0 => self.seq = 3,
                (3, u, v) => {
                    self.seq = 0;
                    if self.stuck {
                        return;
                    }
                    self.programs += 1;
                    if self.wide {
                        let [h, l] = v.to_be_bytes();
                        self.mem[2 * u as usize] &= h;
                        self.mem[2 * u as usize + 1] &= l;
                    } else {
                        self.mem[u as usize] &= v as u8;
                    }
                }
                _ => self.seq = 0,
            }
        }
        #[inline(always)]
        fn read(&mut self, unit: u32) -> u16 {
            self.reads += 1;
            let v = if self.wide {
                u16::from_be_bytes([self.mem[2 * unit as usize], self.mem[2 * unit as usize + 1]])
            } else {
                u16::from(self.mem[unit as usize])
            };
            v
        }
        #[inline(always)]
        fn delay_us(&mut self, _us: u32) {}
    }

    struct Board {
        nor: Nor,
        nv_rev: Option<u8>,
        nv_byte: u8,
        big: bool,
        credit_at: u32,
        says: [Option<&'static [u8]>; 8],
        said: usize,
        halts: u32,
        resets: u32,
        backs: u32,
    }

    impl Board {
        fn new(part: &Part, nv_byte: u8) -> Board {
            Board { nor: Nor::new(part), nv_rev: Some(TABLE_REV), nv_byte, big: true, credit_at: 0x96, says: [None; 8], said: 0, halts: 0, resets: 0, backs: 0 }
        }
    }

    impl Bus for Board {
        #[inline(always)]
        fn write(&mut self, unit: u32, value: u16) {
            self.nor.write(unit, value)
        }
        #[inline(always)]
        fn read(&mut self, unit: u32) -> u16 {
            self.nor.read(unit)
        }
        #[inline(always)]
        fn delay_us(&mut self, _us: u32) {}
    }

    impl Platform for Board {
        #[inline(always)]
        fn nvram(&mut self, off: u32) -> Option<u8> {
            let rev = self.nv_rev?;
            Some(if off == TABLE_REV_AT { rev } else if off == NVRAM_AT { self.nv_byte } else { 0 })
        }
        #[inline(always)]
        fn running_big(&self) -> bool {
            self.big
        }
        #[inline(always)]
        fn credit_at(&self) -> u32 {
            self.credit_at
        }
        #[inline(always)]
        fn say(&mut self, text: &'static [u8]) {
            self.says[self.said] = Some(text);
            self.said += 1;
        }
        #[inline(always)]
        fn halt_others(&mut self) {
            self.halts += 1;
        }
        #[inline(always)]
        fn reset(&mut self) {
            self.resets += 1;
        }
        #[inline(always)]
        fn back(&mut self, _part: &Part) {
            self.backs += 1;
        }
    }

    const PARTS: [Part; 2] = [IP27_PART, IP35_PART];

    #[test]
    fn the_byte_is_believed_only_as_one_in_a_revision_4_table() {
        assert_eq!(os_type(4, 0), OsType::Irix);
        assert_eq!(os_type(4, 1), OsType::Nt);
        for byte in [2, 0x80, 0xff] {
            assert_eq!(os_type(4, byte), OsType::Irix, "{byte:#x}");
        }
        for rev in [0, 3, 5, 0xff] {
            assert_eq!(os_type(rev, 1), OsType::Irix, "rev {rev}");
        }
    }

    #[test]
    fn a_switch_is_decided_only_when_every_condition_holds() {
        use Action::*;
        assert_eq!(decide(OsType::Irix, true, true, CREDIT_ARMED), Run);
        assert_eq!(decide(OsType::Nt, false, false, 0), Run);
        assert_eq!(decide(OsType::Nt, true, true, CREDIT_ARMED), Switch);
        assert_eq!(decide(OsType::Nt, true, false, CREDIT_ARMED), Stop(Why::NotLatched));
        assert_eq!(decide(OsType::Nt, true, true, 0), Stop(Why::NoCredit));
        assert_eq!(decide(OsType::Nt, true, true, 0x7f), Stop(Why::NoCredit));
        assert_eq!(decide(OsType::Irix, false, false, 0), Back);
        // nothing but the one state switches, whatever the other inputs
        for (want, big, word, credit) in [(OsType::Irix, true, true, 0x80), (OsType::Irix, false, true, 0x80), (OsType::Nt, false, true, 0x80)] {
            assert_ne!(decide(want, big, word, credit), Switch);
        }
    }

    #[test]
    fn nt_on_a_big_endian_start_prints_clears_two_bits_and_resets_once() {
        for part in &PARTS {
            let mut b = Board::new(part, 1);
            let sum = b.nor.sum();
            early_check(&mut b, part);
            assert_eq!((b.halts, b.resets), (1, 1));
            assert_eq!(b.says[0], Some(&SWITCHING[..]));
            assert_eq!(b.said, 1);
            // bit 15 of the mode word and the credit are gone, nothing else changed, the sum is as it was
            assert_eq!(&b.nor.mem[0x64..0x68], &[0x12, 0x11, 0x27, 0x85]);
            assert_eq!(b.nor.mem[0x96], 0);
            assert_eq!(b.nor.sum(), sum);
            assert_eq!(b.nor.programs, 2);
        }
    }

    #[test]
    fn a_restart_that_does_not_take_is_never_answered_by_a_second_write() {
        for part in &PARTS {
            let mut b = Board::new(part, 1);
            early_check(&mut b, part);
            assert_eq!(b.resets, 1);
            let (programs, reads) = (b.nor.programs, b.nor.reads);
            // the node comes up big-endian again with the flash as the first pass left it, and each start checks once
            for start in 0..5 {
                early_check(&mut b, part);
                assert_eq!((b.resets, b.nor.programs, b.halts), (1, programs, 1), "start {start}");
                assert_eq!(b.says[1 + start], Some(&NOT_LATCHED[..]));
            }
            assert!(b.nor.reads > reads);
        }
    }

    #[test]
    fn irix_on_a_big_endian_start_and_an_unreadable_table_leave_the_flash_alone() {
        for part in &PARTS {
            let mut b = Board::new(part, 0);
            early_check(&mut b, part);
            let mut c = Board::new(part, 1);
            c.nv_rev = None;
            early_check(&mut c, part);
            let mut d = Board::new(part, 1);
            d.nv_rev = Some(0);
            early_check(&mut d, part);
            for x in [&b, &c, &d] {
                assert_eq!((x.nor.reads, x.nor.programs, x.said, x.resets, x.halts), (0, 0, 0, 0, 0));
            }
        }
    }

    #[test]
    fn an_image_without_the_credit_says_so_and_writes_nothing() {
        for part in &PARTS {
            let mut b = Board::new(part, 1);
            b.nor.mem[0x96] = 0;
            early_check(&mut b, part);
            assert_eq!((b.nor.programs, b.resets, b.halts), (0, 0, 0));
            assert_eq!(b.says[0], Some(&NO_CREDIT[..]));
        }
    }

    #[test]
    fn a_part_that_does_not_finish_gives_the_failure_line_and_no_reset() {
        for part in &PARTS {
            let mut b = Board::new(part, 1);
            b.nor.stuck = true;
            early_check(&mut b, part);
            assert_eq!((b.resets, b.halts), (0, 1));
            assert_eq!(b.said, 2);
            assert_eq!(b.says[1], Some(&FLASH_FAILED[..]));
        }
    }

    #[test]
    fn a_little_endian_start_that_wants_irix_goes_to_the_way_back_and_writes_nothing_itself() {
        for part in &PARTS {
            let mut b = Board::new(part, 0);
            b.big = false;
            b.nor.mem[..4].copy_from_slice(&(if part.wide { 0x0bf0_0044u32 } else { 0x0bf3_7780 }).to_be_bytes());
            early_check(&mut b, part);
            assert_eq!((b.nor.programs, b.resets, b.said, b.backs), (0, 0, 0, 1));
            // a stored nt on a little-endian start is where it should be
            let mut c = Board::new(part, 1);
            c.big = false;
            early_check(&mut c, part);
            assert_eq!((c.nor.programs, c.resets, c.said, c.backs), (0, 0, 0, 0));
        }
    }

    #[test]
    fn every_line_ends_in_one_nul_and_the_credit_is_one_top_bit() {
        for t in [&SWITCHING[..], &NOT_LATCHED[..], &NO_CREDIT[..], &FLASH_FAILED[..], &NO_BIG_ENDIAN[..]] {
            assert_eq!(t.iter().filter(|c| **c == 0).count(), 1);
            assert_eq!(t.last(), Some(&0));
            assert!(!t.contains(&b'%'));
        }
        assert_eq!(CREDIT, [0x80, 0, 0, 0]);
    }

    #[test]
    fn a_timekeeper_byte_is_at_its_natural_offset_on_either_start() {
        let ioc = 0x9200_0000_0f80_0000;
        assert_eq!(nvram_address(ioc, NVRAM_AT), ioc + 0x8_0000 + 0x7c00);
        assert_eq!(nvram_address(ioc, TABLE_REV_AT), ioc + 0x8_0000 + 0x0e);
    }

    #[test]
    fn the_base_io_chip_is_the_ioc3_when_there_is_one_else_the_ioc4_else_none() {
        use core::cell::Cell;
        let asked4 = Cell::new(false);
        assert_eq!(base_io(|| 0x3000, || { asked4.set(true); 0x4000 }), Some(0x3000));
        assert!(!asked4.get(), "an IOC3 settles it: the IOC4 is not looked for");
        assert_eq!(base_io(|| 0, || 0x4000), Some(0x4000));
        assert_eq!(base_io(|| 0, || 0), None);
    }

    #[test]
    fn the_way_back_image_lies_inside_the_staging_area_and_clear_of_its_record_page() {
        assert!(WAY_BACK_PHYS >= 0x41_0000 + 0x1000, "the record page is the first 4 KiB");
        assert!(WAY_BACK_PHYS + 0x1_0000 <= STAGING_END);
        assert_eq!(WAY_BACK_PHYS % 4096, 0);
    }
}
