//! `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the PROM's environment in the Timekeeper NVRAM, the store the
//! ARC stage reads at start. NT's boot paths (`OSLOADER` and the rest, whose fields IRIX boots from) and a name the PROM keeps no
//! field for (`LASTKNOWNGOOD`, `LOADIDENTIFIER`) live in RAM until restart; the stage derives the paths from the disk at each start.
use m48t35::Lanes;
use mmio::Io;
use arcfw::env::{ByteMem, Env, Ip27Nvram, Store, IRIX_BOOT_ROWS};
use arcfw::ostype;

pub const ESUCCESS: u32 = 0;
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;

/// Each byte of the window sits at its offset XOR `ioc3::SUPERIO_BYTE_XOR` once the Bridge is little-endian, as the clock's do, so a
/// big-endian PROM reads the table the HAL writes.
struct Nv<'a, B: Io> {
    b: Lanes<'a, B>,
    base: u64,
}

impl<B: Io> ByteMem for Nv<'_, B> {
    fn rd(&mut self, off: u32) -> u8 {
        self.b.read8(self.base + off as u64)
    }
    fn wr(&mut self, off: u32, v: u8) {
        self.b.write8(self.base + off as u64, v)
    }
}

fn table<B: Io>(b: &mut B, base: u64) -> Ip27Nvram<Nv<'_, B>> {
    Ip27Nvram { m: Nv { b: Lanes(b, ioc3::SUPERIO_BYTE_XOR), base } }
}

/// One byte of the NVRAM outside the PROM's variable rows, with the checksum moved to match.
pub fn store_byte<B: Io>(b: &mut B, nvram: u64, off: u32, v: u8) {
    table(b, nvram).store_byte(off, v)
}

/// Runs `f`, which is [`get`] or [`set`], through `high` with every interrupt off, telling it whether the PROM's checksum holds. The
/// checksum is about 32,000 byte-bus reads, so it is taken before `high`.
pub fn with_table<B: Io>(b: &mut B, nvram: u64, high: impl FnOnce(&mut dyn FnMut() -> u32) -> u32, mut f: impl FnMut(&mut B, bool) -> u32) -> u32 {
    let checked = table(b, nvram).valid();
    high(&mut || f(b, checked))
}

/// The table's variables into `env`. A table that failed its check is checked again, as another processor may have been writing it, and
/// started over if it is bad.
fn load<B: Io>(b: &mut B, nvram: u64, checked: bool, env: &mut Env) {
    if checked {
        table(b, nvram).load_rows(env, IRIX_BOOT_ROWS);
    } else {
        table(b, nvram).load(env);
    }
}

/// Copy `name`'s value and a NUL into `out`; a value that does not fit is cut and gets `ENOMEM`.
pub fn get<B: Io>(b: &mut B, nvram: u64, checked: bool, env: &mut Env, name: &[u8], out: &mut [u8]) -> u32 {
    if ostype::is_name(name) {
        return ostype::read(&mut table(b, nvram), out);
    }
    load(b, nvram, checked, env);
    let Some(v) = env.get(name) else { return ENOENT };
    copy_out(v, out)
}

fn copy_out(v: &[u8], out: &mut [u8]) -> u32 {
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// The station address is not in the PROM's table: it comes from the IOC3's one-wire part ([`crate::onewire`]).
pub fn is_eaddr(name: &[u8]) -> bool {
    name.eq_ignore_ascii_case(b"eaddr")
}

/// `eaddr`'s value as `xx:xx:xx:xx:xx:xx`; `ENOENT` when no part gave an address.
pub fn eaddr(addr: Option<[u8; 6]>, out: &mut [u8]) -> u32 {
    match addr {
        Some(a) => copy_out(&crate::onewire::format(&a), out),
        None => ENOENT,
    }
}

pub fn set<B: Io>(b: &mut B, nvram: u64, checked: bool, env: &mut Env, name: &[u8], value: &[u8]) -> u32 {
    if ostype::is_name(name) {
        return ostype::write(&mut table(b, nvram), value);
    }
    load(b, nvram, checked, env); // starts a store that is not valid, as the PROM does, before the checksum is updated in place
    if name.is_empty() || name.contains(&b'=') || !env.set(name, value) {
        return ENOMEM;
    }
    table(b, nvram).save(env, name, value);
    ESUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::vec::Vec;

    /// A byte-addressed NVRAM for the host: reads and writes land in a vector at `BASE`.
    struct Ram(Vec<u8>);
    const BASE: u64 = 0x100;
    impl Io for Ram {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            self.0[(pa - BASE) as usize] as u64
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            self.0[(pa - BASE) as usize] = v as u8;
        }
        fn sync(&mut self) {}
    }

    fn get_s(r: &mut Ram, env: &mut Env, name: &[u8]) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 140];
        let s = get(r, BASE, false, env, name, &mut out);
        (s, out.iter().take_while(|&&c| c != 0xaa && c != 0).copied().collect())
    }

    #[test]
    fn a_variable_set_is_there_for_the_next_boot() {
        let mut r = Ram(std::vec![0; 0x8000]);
        assert_eq!(set(&mut r, BASE, false, &mut Env::new(), b"TimeZone", b"EST5EDT"), ESUCCESS);
        // a fresh RAM copy, as after a restart: the NVRAM still has it, under any spelling
        assert_eq!(get_s(&mut r, &mut Env::new(), b"timezone"), (ESUCCESS, b"EST5EDT".to_vec()));
        let mut stage = Env::new();
        Ip27Nvram { m: Prom(&mut r) }.load(&mut stage);
        assert_eq!(stage.get(b"TimeZone"), Some(&b"EST5EDT"[..]));
    }

    #[test]
    fn nts_boot_paths_are_read_back_and_the_fields_irix_boots_from_are_untouched() {
        let mut r = Ram(std::vec![0; 0x8000]);
        Ip27Nvram { m: Prom(&mut r) }.reinit();
        let before = r.0.clone();
        // the stage's environment, which the HAL takes over at its start
        let mut env = Env::new();
        env.set(b"SYSTEMPARTITION", b"scsi(0)disk(1)rdisk(0)partition(1)");
        assert_eq!(get_s(&mut r, &mut env, b"SystemPartition"), (ESUCCESS, b"scsi(0)disk(1)rdisk(0)partition(1)".to_vec()));
        assert_eq!(set(&mut r, BASE, false, &mut env, b"OSLOADOPTIONS", b"/SOS"), ESUCCESS);
        assert_eq!(get_s(&mut r, &mut env, b"OSLOADOPTIONS"), (ESUCCESS, b"/SOS".to_vec()));
        assert!(r.0 == before);
    }

    /// Counts the byte-bus reads made while `high` is set, as they are with every interrupt off.
    struct Counted<'a>(Ram, &'a Cell<bool>, usize);
    impl Io for Counted<'_> {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.2 += self.1.get() as usize;
            self.0.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.0.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {}
    }

    #[test]
    fn the_checksum_is_not_read_with_interrupts_off() {
        let masked = Cell::new(false);
        let mut r = Counted(Ram(std::vec![0; 0x8000]), &masked, 0);
        Ip27Nvram { m: Prom(&mut r.0) }.reinit();
        let mut env = Env::new();
        let mut out = [0u8; 16];
        let high = |f: &mut dyn FnMut() -> u32| {
            masked.set(true);
            let s = f();
            masked.set(false);
            s
        };
        assert_eq!(with_table(&mut r, BASE, high, |b, ok| get(b, BASE, ok, &mut env, b"TimeZone", &mut out)), ESUCCESS);
        assert_eq!(with_table(&mut r, BASE, high, |b, ok| set(b, BASE, ok, &mut env, b"TimeZone", b"EST5EDT")), ESUCCESS);
        assert!(r.2 > 0 && r.2 < 2048, "{} reads", r.2);
        assert!(valid(&mut r.0));
    }

    #[test]
    fn a_name_the_prom_has_no_field_for_is_kept_for_this_boot_only() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        assert_eq!(set(&mut r, BASE, false, &mut env, b"LASTKNOWNGOOD", b"True"), ESUCCESS);
        assert_eq!(get_s(&mut r, &mut env, b"LASTKNOWNGOOD"), (ESUCCESS, b"True".to_vec()));
        assert_eq!(get_s(&mut r, &mut Env::new(), b"LASTKNOWNGOOD").0, ENOENT);
    }

    #[test]
    fn eaddr_reads_as_colon_separated_hex_and_is_enoent_without_a_part() {
        let mut out = [0xaau8; 20];
        assert_eq!(eaddr(Some([0x08, 0, 0x69, 0x0c, 0x4c, 0x3b]), &mut out), ESUCCESS);
        assert_eq!(&out[..18], b"08:00:69:0c:4c:3b\0");
        assert_eq!(eaddr(None, &mut out), ENOENT);
        let mut small = [0xffu8; 6];
        assert_eq!(eaddr(Some([1; 6]), &mut small), ENOMEM);
        assert_eq!(small, *b"01:01\0");
        assert!(is_eaddr(b"EADDR") && is_eaddr(b"eaddr") && !is_eaddr(b"eaddr2"));
    }

    #[test]
    fn an_unknown_name_is_enoent_and_a_small_buffer_cuts_the_value() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        assert_eq!(get_s(&mut r, &mut env, b"NOSUCH").0, ENOENT);
        set(&mut r, BASE, false, &mut env, b"OSLOADFILENAME", b"\\WINNT");
        let mut out = [0xffu8; 4];
        assert_eq!(get(&mut r, BASE, false, &mut env, b"OSLOADFILENAME", &mut out), ENOMEM);
        assert_eq!(out, *b"\\WI\0");
        assert_eq!(set(&mut r, BASE, false, &mut env, b"A=B", b"1"), ENOMEM);
    }

    /// The table as the big-endian PROM reads it: logical offset `n` is the window's byte `n ^ XOR`, where the model's byte bus puts it.
    struct Prom<'a>(&'a mut Ram);
    impl ByteMem for Prom<'_> {
        fn rd(&mut self, off: u32) -> u8 {
            self.0 .0[(off as u64 ^ ioc3::SUPERIO_BYTE_XOR) as usize]
        }
        fn wr(&mut self, off: u32, v: u8) {
            self.0 .0[(off as u64 ^ ioc3::SUPERIO_BYTE_XOR) as usize] = v;
        }
    }

    fn valid(r: &mut Ram) -> bool {
        Ip27Nvram { m: Prom(r) }.valid()
    }

    fn byte(r: &mut Ram, off: u32) -> u8 {
        Prom(r).rd(off)
    }

    #[test]
    fn a_table_the_prom_wrote_is_read_and_written_at_the_lanes_the_model_gives_its_bytes() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut prom = Ip27Nvram { m: Prom(&mut r) };
        prom.reinit();
        let mut env = Env::new();
        assert_eq!(get_s(&mut r, &mut env, b"root"), (ESUCCESS, b"dks0d1s0".to_vec()), "the PROM's own default");
        assert_eq!(set(&mut r, BASE, false, &mut env, b"ROOT", b"x"), ESUCCESS);
        assert!(valid(&mut r), "the PROM's checksum rule still holds");
        assert_eq!(byte(&mut r, 0x3a6), b'x');
    }

    #[test]
    fn os_type_set_from_nt_is_one_byte_at_0x7c00_under_the_checksum_the_prom_checks() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        assert_eq!(set(&mut r, BASE, false, &mut env, b"OS_TYPE", b"nt"), ESUCCESS);
        assert_eq!(byte(&mut r, 0x7c00), 1);
        assert!(valid(&mut r));
        assert_eq!(get_s(&mut r, &mut Env::new(), b"os_type"), (ESUCCESS, b"nt".to_vec()));
        assert_eq!(set(&mut r, BASE, false, &mut env, b"os_type", b"irix"), ESUCCESS);
        assert_eq!(byte(&mut r, 0x7c00), 0);
        assert!(valid(&mut r));
        assert_eq!(get_s(&mut r, &mut Env::new(), b"OS_TYPE"), (ESUCCESS, b"irix".to_vec()));
        assert!(env.get(b"os_type").is_none(), "the byte is the store, not a RAM variable");
    }

    #[test]
    fn a_refused_os_type_value_changes_nothing() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        set(&mut r, BASE, false, &mut env, b"os_type", b"nt");
        let before = r.0.clone();
        assert_eq!(set(&mut r, BASE, false, &mut env, b"os_type", b"linux"), EINVAL);
        assert_eq!(r.0, before);
    }

    #[test]
    fn a_boot_variable_set_after_os_type_keeps_the_byte_and_the_checksum() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        set(&mut r, BASE, false, &mut env, b"os_type", b"nt");
        assert_eq!(set(&mut r, BASE, false, &mut env, b"TimeZone", b"EST5EDT"), ESUCCESS);
        assert_eq!(byte(&mut r, 0x7c00), 1);
        assert!(valid(&mut r));
    }
}
