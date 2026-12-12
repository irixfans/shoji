//! The Octane PROM's environment as the stage reads it: the 242 battery-backed bytes of the DS1687 (layout revision 7) and the
//! variables in the boot flash's PDS block (chips `platforms/ip30/prom-environment.md`, established from the 6.5.30 image).
//! The stage only reads, except that it formats an NVRAM the PROM would reject: NT writes the store through the HAL, which has the flash's command sequence.
use crate::env::{Env, Store};

/// Bytes of the NVRAM image: store offset n is DS1687 register 0x0e + n.
pub const NVRAM_LEN: usize = 242;
const SUM_OFF: usize = 1;
const REV_OFF: usize = 2;
const REV: u8 = 7;

pub struct Field {
    pub name: &'static str,
    pub off: usize,
    pub len: usize,
}

const fn f(name: &'static str, off: usize, len: usize) -> Field {
    Field { name, off, len }
}

/// The variable table's NVRAM fields. `eaddr` has none (the PROM reads it from the IOC3's ID part), and the CPU-disable word, flash
/// counters, uptime and PROM flags are not variables.
pub const FIELDS: &[Field] = &[
    f("console", 3, 2),
    f("pagecolor", 5, 6),
    f("dbaud", 11, 8),
    f("diskless", 19, 1),
    f("AutoLoad", 20, 1),
    f("diagmode", 21, 8),
    f("netaddr", 29, 20),
    f("nogfxkbd", 49, 1),
    f("keybd", 50, 5),
    f("passwd_key", 55, 17),
    f("volume", 72, 3),
    f("sgilogo", 75, 1),
    f("rbaud", 76, 8),
    f("bootmaster", 84, 1),
    f("monitor", 85, 8),
    f("rebound", 93, 1),
    f("boottune", 94, 1),
    f("ef0mode", 95, 6),
    f("autopower", 103, 1),
    f("uncachedprom", 120, 1),
];

/// The PROM's rule: seed 0xa5, then xor and rotate left one bit for each byte from the revision to the end.
pub fn checksum(img: &[u8; NVRAM_LEN]) -> u8 {
    img[REV_OFF..].iter().fold(0xa5u8, |s, &b| (s ^ b).rotate_left(1))
}

/// Revision 7 and a matching checksum. The PROM's tolerance for a crash in the middle of a CPU-mask update is not applied.
pub fn valid(img: &[u8; NVRAM_LEN]) -> bool {
    img[REV_OFF] == REV && img[SUM_OFF] == checksum(img)
}

/// A revision 7 store with every field empty. The PROM writes its defaults over a store it rejects; the stage models none of them, so
/// the HAL's writes (Setup sets `AutoLoad`) have a valid store to change.
pub fn empty_image() -> [u8; NVRAM_LEN] {
    let mut img = [0u8; NVRAM_LEN];
    img[REV_OFF] = REV;
    img[SUM_OFF] = checksum(&img);
    img
}

/// Byte-at-a-time reads of one of the stores: the NVRAM image by store offset, the PDS block by offset from its start. A byte the
/// hardware cannot give reads as 0xff, which both stores treat as erased.
pub trait Bytes {
    fn byte(&mut self, off: usize) -> u8;
}

const PDS_LEN: usize = 0x1_0000;
const HEADER: usize = 24;
const MAGIC: [u8; 4] = *b"FPDS";
const ENV: u8 = 0x01;

/// The Internet one's-complement sum of `bytes` as big-endian 16-bit words.
fn sum16(bytes: &[u8]) -> u16 {
    let mut s = 0u32;
    for w in bytes.chunks(2) {
        s += u32::from(u16::from_be_bytes([w[0], w.get(1).copied().unwrap_or(0)]));
    }
    while s > 0xffff {
        s = (s & 0xffff) + (s >> 16);
    }
    s as u16
}

/// What a load found, for the stage to say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Variables taken from the NVRAM: none when its revision or checksum is wrong (the PROM would reinitialise it).
    pub nvram: usize,
    pub nvram_valid: bool,
    /// Valid environment entries taken from the PDS block: none when its header is blank or bad.
    pub pds: usize,
}

pub struct Ip30Env<N: Bytes, P: Bytes> {
    pub nvram: N,
    pub pds: P,
}

impl<N: Bytes, P: Bytes> Ip30Env<N, P> {
    pub fn read(&mut self, env: &mut Env) -> Report {
        let mut r = Report::default();
        let mut img = [0u8; NVRAM_LEN];
        for (i, b) in img.iter_mut().enumerate() {
            *b = self.nvram.byte(i);
        }
        r.nvram_valid = valid(&img);
        if r.nvram_valid {
            for fld in FIELDS {
                let v = &img[fld.off..fld.off + fld.len];
                let v = &v[..v.iter().position(|&c| c == 0).unwrap_or(v.len())];
                // a string variable is unset when its first byte is NUL
                if v.is_empty() {
                    continue;
                }
                // AutoLoad is kept as its upper-cased first letter; ARC's value is Yes or No
                let set = if fld.name == "AutoLoad" { if v[0].eq_ignore_ascii_case(&b'y') { &b"Yes"[..] } else { b"No" } } else { v };
                if env.set(fld.name.as_bytes(), set) {
                    r.nvram += 1;
                }
            }
        }
        r.pds = self.read_pds(env);
        r
    }

    fn read_pds(&mut self, env: &mut Env) -> usize {
        let mut h = [0u8; HEADER];
        for (i, b) in h.iter_mut().enumerate() {
            *b = self.pds.byte(i);
        }
        // a header is good when the complement of the sum over all 24 bytes, its own checksum included, is 0 (inferred: chips)
        if h[..4] != MAGIC || !sum16(&h) != 0 {
            return 0;
        }
        let (mut at, mut n) = (HEADER, 0);
        while at + 4 <= PDS_LEN {
            let (w0, w1) = ([self.pds.byte(at), self.pds.byte(at + 1)], [self.pds.byte(at + 2), self.pds.byte(at + 3)]);
            if w0 == [0xff, 0xff] {
                break;
            }
            let len = 2 * usize::from(w0[1]);
            if at + 4 + len > PDS_LEN {
                break;
            }
            // type in the high byte; the valid word is 0xffff, and 0x0000 once the entry was replaced or unset
            if w0[0] == ENV && w1 == [0xff, 0xff] && len <= 128 {
                let mut data = [0u8; 128];
                for (i, b) in data[..len].iter_mut().enumerate() {
                    *b = self.pds.byte(at + 4 + i);
                }
                let data = &data[..len];
                let data = &data[..data.iter().position(|&c| c == 0).unwrap_or(len)];
                if let Some(eq) = data.iter().position(|&c| c == b'=') {
                    if eq > 0 && env.set(&data[..eq], &data[eq + 1..]) {
                        n += 1;
                    }
                }
            }
            at += 4 + len;
        }
        n
    }
}

impl<N: Bytes, P: Bytes> Store for Ip30Env<N, P> {
    fn load(&mut self, env: &mut Env) {
        self.read(env);
    }

    /// Never written from the stage: the HAL's `HalSetEnvironmentVariable` is the writer, so the value lives in RAM until restart.
    fn save(&mut self, _env: &Env, _name: &[u8], _value: &[u8]) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    struct Mem(Vec<u8>);
    impl Bytes for Mem {
        fn byte(&mut self, off: usize) -> u8 {
            self.0.get(off).copied().unwrap_or(0xff)
        }
    }

    /// The 6.5.30 blank store of the chips page's worked example, with its checksum.
    fn blank() -> [u8; NVRAM_LEN] {
        let mut img = [0u8; NVRAM_LEN];
        img[REV_OFF] = REV;
        for (name, v) in [("console", &b"g"[..]), ("dbaud", b"9600"), ("diskless", b"0"), ("netaddr", b"192.0.2.1"), ("volume", b"80"), ("sgilogo", b"y"), ("boottune", b"1"), ("autopower", b"y")] {
            let fld = FIELDS.iter().find(|x| x.name == name).unwrap();
            img[fld.off..fld.off + v.len()].copy_from_slice(v);
        }
        img[20] = b'Y';
        img[101] = 0xb2;
        img[102] = 0x10;
        seal(&mut img);
        img
    }

    fn seal(img: &mut [u8; NVRAM_LEN]) {
        img[SUM_OFF] = checksum(img);
    }

    fn pds(entries: &[(u8, bool, &[u8])]) -> Vec<u8> {
        let mut h = vec![0u8; HEADER];
        h[..4].copy_from_slice(&MAGIC);
        h[4..8].copy_from_slice(&3u32.to_be_bytes());
        let c = !sum16(&h[..HEADER - 2]);
        h[HEADER - 2..].copy_from_slice(&c.to_be_bytes());
        for (kind, valid, text) in entries {
            let mut d = text.to_vec();
            d.push(0);
            if d.len() % 2 == 1 {
                d.push(0);
            }
            h.extend([*kind, (d.len() / 2) as u8]);
            h.extend(if *valid { [0xff, 0xff] } else { [0, 0] });
            h.extend(d);
        }
        h
    }

    fn load(nvram: &[u8], pds: Vec<u8>) -> (Env, Report) {
        let mut env = Env::new();
        let r = Ip30Env { nvram: Mem(nvram.to_vec()), pds: Mem(pds) }.read(&mut env);
        (env, r)
    }

    #[test]
    fn an_empty_image_is_a_valid_store_with_no_variables() {
        let img = empty_image();
        assert!(valid(&img));
        let (env, r) = load(&img, vec![0xff; PDS_LEN]);
        assert!(r.nvram_valid);
        assert_eq!((r.nvram, env.iter().count()), (0, 0));
    }

    #[test]
    fn the_blank_store_checksums_to_the_pages_worked_example() {
        let mut img = blank();
        assert_eq!(img[SUM_OFF], 0x9e);
        assert!(valid(&img));
        // the page's second example: console set to d, whose second byte the writer stores as NUL
        img[3] = b'd';
        seal(&mut img);
        assert_eq!(img[SUM_OFF], 0x1f);
    }

    #[test]
    fn a_valid_store_gives_its_variables_and_autoload_as_yes() {
        let (env, r) = load(&blank(), vec![0xff; 64]);
        assert_eq!((r.nvram_valid, r.nvram, r.pds), (true, 9, 0));
        for (n, v) in [("console", "g"), ("dbaud", "9600"), ("diskless", "0"), ("netaddr", "192.0.2.1"), ("volume", "80"), ("AutoLoad", "Yes"), ("sgilogo", "y")] {
            assert_eq!(env.get(n.as_bytes()), Some(v.as_bytes()), "{n}");
        }
        assert_eq!(env.get(b"pagecolor"), None, "an empty field is unset");
        assert_eq!(env.get(b"eaddr"), None, "the station address has no NVRAM field");
    }

    #[test]
    fn autoload_n_is_no() {
        let mut img = blank();
        img[20] = b'N';
        seal(&mut img);
        assert_eq!(load(&img, vec![]).0.get(b"AutoLoad"), Some(&b"No"[..]));
    }

    #[test]
    fn a_wrong_checksum_or_revision_gives_nothing_from_the_nvram() {
        let mut bad_sum = blank();
        bad_sum[SUM_OFF] ^= 1;
        let mut old = blank();
        old[REV_OFF] = 6;
        seal(&mut old);
        for img in [bad_sum, old, [0; NVRAM_LEN], [0xff; NVRAM_LEN]] {
            let (env, r) = load(&img, vec![]);
            assert_eq!((r.nvram_valid, r.nvram), (false, 0));
            assert_eq!(env.get(b"console"), None);
        }
    }

    #[test]
    fn the_flash_pds_gives_its_valid_environment_entries_and_not_the_replaced_ones() {
        let block = pds(&[
            (ENV, false, b"OSLoader=sash"),
            (ENV, true, b"OSLoader=scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"),
            (0x10, true, b"a log entry=not a variable"),
            (ENV, true, b"OSLoadPartition=scsi(0)disk(1)rdisk(0)partition(2)"),
            (ENV, true, b"fastfan=y"),
        ]);
        let (env, r) = load(&[], block);
        assert_eq!(r.pds, 3);
        assert_eq!(env.get(b"osloader"), Some(&b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"[..]));
        assert_eq!(env.get(b"OSLoadPartition"), Some(&b"scsi(0)disk(1)rdisk(0)partition(2)"[..]));
        assert_eq!(env.get(b"fastfan"), Some(&b"y"[..]));
        assert_eq!(env.get(b"a log entry"), None);
    }

    #[test]
    fn a_blank_bad_or_unreadable_pds_header_gives_nothing() {
        let good = pds(&[(ENV, true, b"OSLoader=x")]);
        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        let mut bad_sum = good.clone();
        bad_sum[10] ^= 1;
        for block in [vec![0xff; 1024], bad_magic, bad_sum, vec![]] {
            assert_eq!(load(&[], block).1.pds, 0);
        }
        assert_eq!(load(&[], good).1.pds, 1);
    }

    #[test]
    fn an_entry_longer_than_the_format_allows_is_skipped_and_the_walk_goes_on() {
        let long = [b'x'; 130];
        let mut text = b"big=".to_vec();
        text.extend(long);
        let (env, r) = load(&[], pds(&[(ENV, true, &text), (ENV, true, b"after=1")]));
        assert_eq!((r.pds, env.get(b"big"), env.get(b"after")), (1, None, Some(&b"1"[..])));
    }

    #[test]
    fn the_stage_never_writes_the_store() {
        let mut s = Ip30Env { nvram: Mem(vec![]), pds: Mem(vec![]) };
        assert!(!s.save(&Env::new(), b"console", b"d"));
    }
}
