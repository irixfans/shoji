//! `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the Octane PROM's environment in the DS1687's 242 battery-backed
//! bytes, the store the PROM reads at start (layout revision 7, chips `platforms/ip30/prom-environment.md` at e6d0131f). The six
//! variables the PROM keeps in its flash PDS (the load variables NT's Setup writes) cannot be written from here and are refused. A name
//! no field exists for (`LASTKNOWNGOOD`, `LOADIDENTIFIER`) lives in RAM until restart.
use crate::nic;
use arcfw::env::Env;
use ds1687::{ADDRESS_PORT, DATA_PORT};
use mmio::Io;

pub const ESUCCESS: u32 = 0;
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;
pub const EROFS: u32 = 21;

/// Store offsets 0 to 241 are DS1687 registers 0x0e to 0xff.
const SIZE: usize = 242;
const FIRST_REG: u8 = 0x0e;
/// Registers 0x80 to 0xff are extended RAM: an index in 0x50, the byte through 0x53, with Control A's bank bit set.
const EXT_INDEX: u8 = 0x50;
const EXT_DATA: u8 = 0x53;
const CONTROL_A: u8 = 0x0a;
const BANK1: u8 = 0x10;
const SUM_REG: u8 = 0x0f;
const SUM_OFF: usize = 1;
const REV_OFF: usize = 2;
const REV: u8 = 7;

struct Row {
    name: &'static str,
    off: usize,
    len: usize,
}

const fn row(name: &'static str, off: usize, len: usize) -> Row {
    Row { name, off, len }
}

/// The variable table's NVRAM fields. `eaddr` has none (the PROM reads it from the IOC3's ID part, see `nic`) and the CPU-disable word, flash
/// counters, uptime and PROM flags are not variables.
const ROWS: &[Row] = &[
    row("console", 3, 2),
    row("pagecolor", 5, 6),
    row("dbaud", 11, 8),
    row("diskless", 19, 1),
    row("AutoLoad", 20, 1),
    row("diagmode", 21, 8),
    row("netaddr", 29, 20),
    row("nogfxkbd", 49, 1),
    row("keybd", 50, 5),
    row("passwd_key", 55, 17),
    row("volume", 72, 3),
    row("sgilogo", 75, 1),
    row("rbaud", 76, 8),
    row("bootmaster", 84, 1),
    row("monitor", 85, 8),
    row("rebound", 93, 1),
    row("boottune", 94, 1),
    row("ef0mode", 95, 6),
    row("autopower", 103, 1),
    row("uncachedprom", 120, 1),
];

/// Kept in the PROM's flash PDS, whose write sequence is unknown here.
const FLASH_PDS: &[&str] = &["OSLoadOptions", "SystemPartition", "OSLoadPartition", "OSLoader", "OSLoadFilename", "fastfan"];

fn is(name: &[u8], s: &str) -> bool {
    name.eq_ignore_ascii_case(s.as_bytes())
}

enum Kind {
    Nvram(&'static Row),
    Flash,
    /// Read from the IOC3's serial ID part.
    Eaddr,
    /// The Octane has no firmware path that changes byte order (design `os-type.md`).
    OsType,
    Ram,
}

fn classify(name: &[u8]) -> Kind {
    if let Some(r) = ROWS.iter().find(|r| is(name, r.name)) {
        Kind::Nvram(r)
    } else if FLASH_PDS.iter().any(|n| is(name, n)) {
        Kind::Flash
    } else if is(name, "eaddr") {
        Kind::Eaddr
    } else if is(name, "os_type") {
        Kind::OsType
    } else {
        Kind::Ram
    }
}

/// The 242 bytes as the PROM keeps them in its memory copy.
struct Image([u8; SIZE]);

impl Image {
    /// The PROM's rule: seed 0xa5, then xor and rotate left one bit for each byte from the revision to the end.
    fn checksum(&self) -> u8 {
        self.0[REV_OFF..].iter().fold(0xa5u8, |s, &b| (s ^ b).rotate_left(1))
    }

    /// The revision and checksum agree. The PROM's tolerance for a crash mid CPU-mask update is not applied: such a store is refused.
    fn valid(&self) -> bool {
        self.0[REV_OFF] == REV && self.0[SUM_OFF] == self.checksum()
    }

    fn field(&self, r: &Row) -> &[u8] {
        let f = &self.0[r.off..r.off + r.len];
        &f[..f.iter().position(|&c| c == 0).unwrap_or(f.len())]
    }

    /// Store `value` in `r`'s field, NUL padded, or return the status that refuses it.
    fn put(&mut self, r: &Row, value: &[u8]) -> Result<(), u32> {
        let room = if r.len == 1 { 1 } else { r.len - 1 };
        let mut buf = [0u8; 1];
        let value = match r.name {
            // the PROM replaces an invalid rate with a default; its list of valid rates is unknown
            "dbaud" => return Err(EROFS),
            "AutoLoad" => match value.first().map(u8::to_ascii_uppercase) {
                None => &[][..],
                Some(c @ (b'Y' | b'N')) => {
                    buf[0] = c;
                    &buf[..1]
                }
                Some(_) => return Err(EINVAL),
            },
            "nogfxkbd" if !matches!(value, b"" | b"0" | b"1") => return Err(EINVAL),
            "volume" if !value.first().is_some_and(u8::is_ascii_digit) => return Err(EINVAL),
            _ => value,
        };
        if value.len() > room {
            return Err(ENOMEM);
        }
        let f = &mut self.0[r.off..r.off + r.len];
        f.fill(0);
        f[..value.len()].copy_from_slice(value);
        Ok(())
    }
}

/// The ports as the PROM drives them: an address latch and a data port, Control A's bank bit around the extended RAM.
struct Bus<'a, B: Io> {
    b: &'a mut B,
    bar0: u64,
}

impl<B: Io> Bus<'_, B> {
    fn rd(&mut self, reg: u8) -> u8 {
        self.b.write8(self.bar0 + ADDRESS_PORT, reg);
        self.b.read8(self.bar0 + DATA_PORT)
    }

    fn wr(&mut self, reg: u8, v: u8) {
        self.b.write8(self.bar0 + ADDRESS_PORT, reg);
        self.b.write8(self.bar0 + DATA_PORT, v);
    }

    fn bank(&mut self, a: u8, one: bool) {
        self.wr(CONTROL_A, if one { a | BANK1 } else { a & !BANK1 });
    }

    /// Control A as found, minus the read-only update-in-progress bit.
    fn a(&mut self) -> u8 {
        self.rd(CONTROL_A) & 0x7f
    }

    fn read_image(&mut self) -> Image {
        let a = self.a();
        let mut img = Image([0; SIZE]);
        self.bank(a, false);
        for off in 0..128 - FIRST_REG as usize {
            img.0[off] = self.rd(FIRST_REG + off as u8);
        }
        self.bank(a, true);
        for i in 0..128u8 {
            self.wr(EXT_INDEX, i);
            img.0[114 + i as usize] = self.rd(EXT_DATA);
        }
        self.wr(CONTROL_A, a);
        img
    }

    /// Writes the bytes that differ, ascending, then the new checksum last: an interrupted write leaves data the PROM rejects and
    /// reinitialises on, never a checksum for data that is not there.
    fn write_changes(&mut self, old: &Image, new: &Image) {
        let a = self.a();
        self.bank(a, false);
        let mut in_ext = false;
        for off in (REV_OFF..SIZE).filter(|&o| old.0[o] != new.0[o]) {
            if off >= 114 {
                if !in_ext {
                    self.bank(a, true);
                    in_ext = true;
                }
                self.wr(EXT_INDEX, (off - 114) as u8);
                self.wr(EXT_DATA, new.0[off]);
            } else {
                self.wr(FIRST_REG + off as u8, new.0[off]);
            }
        }
        self.wr(CONTROL_A, a);
        let sum = new.checksum();
        if sum != old.0[SUM_OFF] {
            self.wr(SUM_REG, sum);
        }
    }
}

/// Copy `v` and a NUL into `out`; a value that does not fit is cut and gets `ENOMEM`.
fn give(v: &[u8], out: &mut [u8]) -> u32 {
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// `stall` waits the given microseconds, for the one-wire part `eaddr` reads.
pub fn get<B: Io>(b: &mut B, bar0: u64, env: &Env, name: &[u8], out: &mut [u8], stall: &mut impl FnMut(u32)) -> u32 {
    match classify(name) {
        Kind::Nvram(r) => {
            let img = Bus { b, bar0 }.read_image();
            if !img.valid() {
                return EIO;
            }
            match (r.name, img.field(r)) {
                (_, []) => ENOENT,
                ("AutoLoad", f) => give(if f[0] == b'Y' || f[0] == b'y' { b"Yes" } else { b"No" }, out),
                (_, f) => give(f, out),
            }
        }
        Kind::Eaddr => match nic::read_eaddr(b, bar0, stall) {
            Ok(mac) => give(&nic::format(&mac), out),
            Err(_) => EIO,
        },
        Kind::Flash | Kind::OsType => ENOENT,
        Kind::Ram => env.get(name).map_or(ENOENT, |v| give(v, out)),
    }
}

pub fn set<B: Io>(b: &mut B, bar0: u64, env: &mut Env, name: &[u8], value: &[u8]) -> u32 {
    if name.is_empty() || name.contains(&b'=') {
        return EINVAL;
    }
    match classify(name) {
        Kind::Nvram(r) => {
            let mut bus = Bus { b, bar0 };
            let old = bus.read_image();
            if !old.valid() {
                return EIO; // the PROM would reinitialise it, which also needs the flash counters
            }
            let mut new = Image(old.0);
            if let Err(e) = new.put(r, value) {
                return e;
            }
            bus.write_changes(&old, &new);
            ESUCCESS
        }
        Kind::Flash | Kind::Eaddr | Kind::OsType => EROFS,
        Kind::Ram => {
            if env.set(name, value) { ESUCCESS } else { ENOMEM }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const BAR0: u64 = 0x1f60_0000;

    /// The chip behind the two ports: 128 direct registers, 128 extended bytes behind 0x50 and 0x53, Control A's bank bit, and a
    /// log of every data write.
    struct Chip {
        latch: u8,
        a: u8,
        regs: [u8; 128],
        ext: [u8; 128],
        ext_index: u8,
        log: Vec<(u8, u8)>,
    }

    impl Chip {
        fn new() -> Chip {
            Chip { latch: 0, a: 0x26, regs: [0; 128], ext: [0; 128], ext_index: 0, log: Vec::new() }
        }

        /// The store as a flat 242 bytes: offset n is register 0x0e + n.
        fn load(&mut self, img: &[u8; SIZE]) {
            for off in 0..114 {
                self.regs[FIRST_REG as usize + off] = img[off];
            }
            self.ext.copy_from_slice(&img[114..]);
        }

        fn image(&self) -> [u8; SIZE] {
            let mut img = [0; SIZE];
            img[..114].copy_from_slice(&self.regs[FIRST_REG as usize..]);
            img[114..].copy_from_slice(&self.ext);
            img
        }

        fn bank1(&self) -> bool {
            self.a & BANK1 != 0
        }
    }

    impl Io for Chip {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!((pa, bytes), (BAR0 + DATA_PORT, 1));
            (match self.latch {
                CONTROL_A => self.a,
                EXT_DATA if self.bank1() => self.ext[self.ext_index as usize],
                r if r >= 0x40 && self.bank1() => panic!("bank 1 register {r:#x} is not the extended RAM"),
                r => self.regs[r as usize],
            }) as u64
        }

        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 1);
            if pa == BAR0 + ADDRESS_PORT {
                self.latch = v as u8 & 0x7f;
                return;
            }
            assert_eq!(pa, BAR0 + DATA_PORT);
            let v = v as u8;
            self.log.push((self.latch, v));
            match self.latch {
                CONTROL_A => self.a = v & 0x7f,
                EXT_INDEX if self.bank1() => self.ext_index = v & 0x7f,
                EXT_DATA if self.bank1() => self.ext[self.ext_index as usize] = v,
                r if r >= 0x40 && self.bank1() => panic!("bank 1 register {r:#x} is not the extended RAM"),
                r => self.regs[r as usize] = v,
            }
        }

        fn sync(&mut self) {}
    }

    /// A chip that must not be touched: names that live in RAM or in flash never reach the ports.
    struct Untouched;
    impl Io for Untouched {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            panic!("read of {pa:#x}")
        }
        fn io_write(&mut self, pa: u64, _: u8, _: u64) {
            panic!("write of {pa:#x}")
        }
        fn sync(&mut self) {}
    }

    /// The 6.5.30 blank store of the chips page's worked example, checksum included.
    fn blank() -> [u8; SIZE] {
        let mut img = Image([0; SIZE]);
        img.0[REV_OFF] = REV;
        for (name, v) in [
            ("console", &b"g"[..]),
            ("dbaud", b"9600"),
            ("diskless", b"0"),
            ("netaddr", b"192.0.2.1"),
            ("volume", b"80"),
            ("sgilogo", b"y"),
            ("boottune", b"1"),
            ("autopower", b"y"),
        ] {
            let r = ROWS.iter().find(|r| r.name == name).unwrap();
            img.0[r.off..r.off + v.len()].copy_from_slice(v);
        }
        img.0[20] = b'Y';
        img.0[101] = 0xb2;
        img.0[102] = 0x10;
        img.0[SUM_OFF] = img.checksum();
        img.0
    }

    fn chip() -> Chip {
        let mut c = Chip::new();
        c.load(&blank());
        c
    }

    fn get_s(c: &mut Chip, env: &Env, name: &[u8]) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 40];
        let s = get(c, BAR0, env, name, &mut out, &mut |_| {});
        (s, out.iter().take_while(|&&b| b != 0 && b != 0xaa).copied().collect())
    }

    fn set_s(c: &mut Chip, name: &[u8], value: &[u8]) -> u32 {
        set(c, BAR0, &mut Env::new(), name, value)
    }

    fn valid(c: &Chip) -> bool {
        Image(c.image()).valid()
    }

    #[test]
    fn the_blank_store_checksums_to_0x9e() {
        let img = blank();
        assert_eq!(img[SUM_OFF], 0x9e);
        assert!(Image(img).valid());
    }

    #[test]
    fn an_all_zero_or_all_ones_store_fails_the_check() {
        assert!(!Image([0; SIZE]).valid());
        assert!(!Image([0xff; SIZE]).valid());
    }

    #[test]
    fn console_d_changes_the_two_bytes_and_the_checksum_the_page_records() {
        let mut c = chip();
        assert_eq!(set_s(&mut c, b"console", b"d"), ESUCCESS);
        assert_eq!(c.regs[0x11], 0x64);
        assert_eq!(c.regs[0x12], 0);
        assert_eq!(c.regs[0x0f], 0x1f);
        assert!(valid(&c));
        let before = blank();
        let diff: Vec<usize> = (0..SIZE).filter(|&i| before[i] != c.image()[i]).collect();
        assert_eq!(diff, [1, 3]);
    }

    #[test]
    fn a_blank_store_reads_back_its_defaults() {
        let mut c = chip();
        let env = Env::new();
        for (n, v) in [("console", "g"), ("DBAUD", "9600"), ("netaddr", "192.0.2.1"), ("volume", "80"), ("AutoLoad", "Yes"), ("autopower", "y")] {
            assert_eq!(get_s(&mut c, &env, n.as_bytes()), (ESUCCESS, v.as_bytes().to_vec()), "{n}");
        }
        assert_eq!(get_s(&mut c, &env, b"keybd").0, ENOENT, "an empty field is unset");
    }

    #[test]
    fn a_variable_in_each_bank_is_written_through_its_own_registers() {
        let mut c = chip();
        let env = Env::new();
        // store offsets 29 (bank 0, below 0x40), 50 (bank 0, 0x40 up) and 120 (extended RAM index 6)
        assert_eq!(set_s(&mut c, b"netaddr", b"10.1.2.3"), ESUCCESS);
        assert_eq!(set_s(&mut c, b"keybd", b"us"), ESUCCESS);
        assert_eq!(set_s(&mut c, b"uncachedprom", b"y"), ESUCCESS);
        assert_eq!(&c.regs[0x2b..0x2b + 9], b"10.1.2.3\0");
        assert_eq!(&c.regs[0x40..0x43], b"us\0");
        assert_eq!(c.ext[6], b'y');
        assert!(valid(&c));
        assert_eq!(get_s(&mut c, &env, b"netaddr").1, b"10.1.2.3");
        assert_eq!(get_s(&mut c, &env, b"Keybd").1, b"us");
        assert_eq!(get_s(&mut c, &env, b"uncachedprom").1, b"y");
    }

    /// The registers written after the read-out, which ends with a run of extended RAM index writes.
    fn writes_of(c: &Chip) -> Vec<u8> {
        let regs: Vec<u8> = c.log.iter().filter(|w| w.0 != CONTROL_A).map(|w| w.0).collect();
        let first = regs.iter().position(|&r| r != EXT_INDEX).unwrap_or(regs.len());
        regs[first..].to_vec()
    }

    #[test]
    fn data_goes_first_ascending_the_checksum_last_and_control_a_is_left_as_found() {
        let mut c = chip();
        c.log.clear();
        assert_eq!(set_s(&mut c, b"netaddr", b"10.1.2.3"), ESUCCESS);
        let w = writes_of(&c);
        assert_eq!(w.last(), Some(&SUM_REG));
        let data = &w[..w.len() - 1];
        assert!(!data.is_empty() && data.windows(2).all(|p| p[0] < p[1]), "{data:?}");
        assert_eq!(c.a, 0x26);
        c.log.clear();
        assert_eq!(set_s(&mut c, b"uncachedprom", b"y"), ESUCCESS);
        let w: Vec<u8> = c.log.iter().filter(|w| w.0 != CONTROL_A).map(|w| w.0).collect();
        assert!(w.ends_with(&[EXT_INDEX, EXT_DATA, SUM_REG]), "the index goes first, in bank 1, and the checksum last");
        assert_eq!(c.a, 0x26);
    }

    #[test]
    fn only_the_field_and_the_checksum_change() {
        let mut c = chip();
        let before = c.image();
        assert_eq!(set_s(&mut c, b"monitor", b"h"), ESUCCESS);
        let after = c.image();
        let diff: Vec<usize> = (0..SIZE).filter(|&i| before[i] != after[i]).collect();
        assert_eq!(diff, [1, 85]);
        assert_eq!((after[101], after[102]), (0xb2, 0x10), "the CPU-disable word is untouched");
    }

    #[test]
    fn setting_empty_unsets_and_keeps_the_checksum_right() {
        let mut c = chip();
        let env = Env::new();
        assert_eq!(set_s(&mut c, b"netaddr", b""), ESUCCESS);
        assert_eq!(get_s(&mut c, &env, b"netaddr").0, ENOENT);
        assert!(valid(&c));
    }

    #[test]
    fn autoload_stores_the_upper_cased_first_letter_and_reads_as_yes_or_no() {
        let mut c = chip();
        let env = Env::new();
        assert_eq!(set_s(&mut c, b"AUTOLOAD", b"no"), ESUCCESS);
        assert_eq!(c.regs[0x0e + 20], b'N');
        assert_eq!(get_s(&mut c, &env, b"AutoLoad"), (ESUCCESS, b"No".to_vec()));
        assert_eq!(set_s(&mut c, b"AutoLoad", b"yes"), ESUCCESS);
        assert_eq!(c.regs[0x0e + 20], b'Y');
        assert_eq!(get_s(&mut c, &env, b"AutoLoad"), (ESUCCESS, b"Yes".to_vec()));
        assert_eq!(set_s(&mut c, b"AutoLoad", b"maybe"), EINVAL);
        assert_eq!(c.regs[0x0e + 20], b'Y');
    }

    #[test]
    fn a_value_the_prom_would_replace_or_that_does_not_fit_changes_nothing() {
        let mut c = chip();
        let before = c.image();
        assert_eq!(set_s(&mut c, b"nogfxkbd", b"2"), EINVAL);
        assert_eq!(set_s(&mut c, b"volume", b"loud"), EINVAL);
        assert_eq!(set_s(&mut c, b"volume", b""), EINVAL);
        assert_eq!(set_s(&mut c, b"dbaud", b"19200"), EROFS, "its list of valid rates is not known");
        assert_eq!(set_s(&mut c, b"console", b"dd"), ENOMEM, "a field holds its text and a NUL");
        assert_eq!(set_s(&mut c, b"diskless", b"10"), ENOMEM, "a one-byte field holds one byte");
        assert_eq!(set_s(&mut c, b"netaddr", b"1234567890.1234567890"), ENOMEM);
        assert_eq!(c.image(), before);
        assert_eq!(set_s(&mut c, b"nogfxkbd", b"1"), ESUCCESS);
        assert_eq!(set_s(&mut c, b"volume", b"99"), ESUCCESS);
    }

    #[test]
    fn a_full_width_one_byte_field_has_no_terminator() {
        let mut c = chip();
        assert_eq!(set_s(&mut c, b"diskless", b"1"), ESUCCESS);
        assert_eq!(get_s(&mut c, &Env::new(), b"diskless"), (ESUCCESS, b"1".to_vec()));
        assert_eq!(c.image()[19], b'1');
    }

    #[test]
    fn a_small_buffer_cuts_the_value() {
        let mut c = chip();
        let mut out = [0xffu8; 4];
        assert_eq!(get(&mut c, BAR0, &Env::new(), b"netaddr", &mut out, &mut |_| {}), ENOMEM);
        assert_eq!(out, *b"192\0");
        assert_eq!(get(&mut c, BAR0, &Env::new(), b"netaddr", &mut [], &mut |_| {}), ENOMEM);
    }

    #[test]
    fn a_store_the_prom_would_reinitialise_is_refused_and_left_alone() {
        for bad in [[0u8; SIZE], {
            let mut s = blank();
            s[SUM_OFF] ^= 1;
            s
        }, {
            let mut s = blank();
            s[REV_OFF] = 6; // an old layout the PROM converts
            s[SUM_OFF] = Image(s).checksum();
            s
        }] {
            let mut c = Chip::new();
            c.load(&bad);
            assert_eq!(set_s(&mut c, b"console", b"d"), EIO);
            assert_eq!(get_s(&mut c, &Env::new(), b"console").0, EIO);
            assert_eq!(c.image(), bad);
            assert!(c.log.iter().all(|w| w.0 == CONTROL_A || w.0 == EXT_INDEX), "only the bank and index were written: {:?}", c.log);
        }
    }

    #[test]
    fn flash_variables_are_refused_without_touching_the_chip() {
        let mut env = Env::new();
        let mut out = [0u8; 16];
        for n in ["OSLoader", "osloadoptions", "SystemPartition", "OSLOADPARTITION", "OSLoadFilename", "fastfan"] {
            assert_eq!(set(&mut Untouched, BAR0, &mut env, n.as_bytes(), b"x"), EROFS, "{n}");
            assert_eq!(get(&mut Untouched, BAR0, &env, n.as_bytes(), &mut out, &mut |_| {}), ENOENT, "{n}");
        }
        assert!(env.get(b"OSLoader").is_none(), "and not kept in RAM as if stored");
    }

    #[test]
    fn eaddr_and_os_type_are_not_writable() {
        let mut env = Env::new();
        let mut out = [0u8; 16];
        for n in ["eaddr", "os_type", "OS_TYPE"] {
            assert_eq!(set(&mut Untouched, BAR0, &mut env, n.as_bytes(), b"nt"), EROFS, "{n}");
            if n == "eaddr" {
                continue;
            }
            assert_eq!(get(&mut Untouched, BAR0, &env, n.as_bytes(), &mut out, &mut |_| {}), ENOENT, "{n}");
        }
    }

    #[test]
    fn a_name_with_no_field_is_kept_in_ram_for_this_boot_only() {
        let mut env = Env::new();
        assert_eq!(set(&mut Untouched, BAR0, &mut env, b"LASTKNOWNGOOD", b"True"), ESUCCESS);
        let mut out = [0u8; 16];
        assert_eq!(get(&mut Untouched, BAR0, &env, b"lastknowngood", &mut out, &mut |_| {}), ESUCCESS);
        assert_eq!(&out[..5], b"True\0");
        assert_eq!(get(&mut Untouched, BAR0, &Env::new(), b"LASTKNOWNGOOD", &mut out, &mut |_| {}), ENOENT);
    }

    #[test]
    fn an_empty_name_or_one_with_an_equals_sign_is_invalid() {
        let mut env = Env::new();
        assert_eq!(set(&mut Untouched, BAR0, &mut env, b"", b"1"), EINVAL);
        assert_eq!(set(&mut Untouched, BAR0, &mut env, b"A=B", b"1"), EINVAL);
    }

    #[test]
    fn eaddr_is_the_ioc3_parts_address_as_text() {
        use crate::nic::tests::{page_for, Part};
        let mut p = Part::new(page_for([0x08, 0x00, 0x69, 0x0e, 0x9a, 0x12]));
        let mut out = [0xaau8; 18];
        assert_eq!(get(&mut p, BAR0, &Env::new(), b"EADDR", &mut out, &mut |_| {}), ESUCCESS);
        assert_eq!(&out, b"08:00:69:0e:9a:12\0");
    }

    #[test]
    fn eaddr_fails_when_the_part_does_not_answer_and_is_not_invented() {
        use crate::nic::tests::{page_for, Part};
        let mut p = Part::new(page_for([8, 0, 0x69, 1, 2, 3]));
        p.present = false;
        let mut out = [0xaau8; 18];
        assert_eq!(get(&mut p, BAR0, &Env::new(), b"eaddr", &mut out, &mut |_| {}), EIO);
        assert_eq!(out, [0xaau8; 18], "nothing is written for the caller to mistake for an address");
    }

    #[test]
    fn eaddr_in_a_short_buffer_is_truncated_as_every_other_variable() {
        use crate::nic::tests::{page_for, Part};
        let mut p = Part::new(page_for([8, 0, 0x69, 1, 2, 3]));
        assert_eq!(get(&mut p, BAR0, &Env::new(), b"eaddr", &mut [0u8; 8], &mut |_| {}), ENOMEM);
    }
}
