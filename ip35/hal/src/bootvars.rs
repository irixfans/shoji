//! `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the page the ARC stage keeps in firmware-permanent RAM
//! (the stage's own data pages are firmware-temporary, which NT frees), and the stage's entry for the way back to IRIX.
use arcfw::env::{ByteMem, Env, Ip27Nvram, NvAndPage, NvBlock, Store};
use arcfw::ostype;
use m48t35::Lanes;
use mmio::Io;

pub const ESUCCESS: u32 = 0;
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;

/// The uncached window the HAL reaches the stage's RAM through, and the first 256 MiB of it.
pub const KSEG1: u32 = 0xa000_0000;
const RAM_LIMIT: u32 = 256 << 20;

/// The words the stage appends to the platform block after the ones `Platform` reads: the page's physical address and size,
/// the KSEG1 address of its return-to-IRIX service (zero: the stage has none), then the RAM it left out, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageWords {
    pub page: (u32, u32),
    pub irix_entry: u32,
    /// `(end page, pages)` of RAM the stage left out past its last described one (`arcfw::memdesc::ram_following`).
    pub more_ram: Option<(u32, u32)>,
}

impl StageWords {
    /// From the system node's configuration data (see `Platform::from_resource_list`). `None` for a block that has no such words
    /// or names a page outside RAM or an entry outside KSEG1.
    pub fn from_resource_list(data: &[u8]) -> Option<StageWords> {
        use crate::platform::{PIC2_VERSION, PIC2_WORDS, PIC3_VERSION, PIC3_WORDS, PIC4_VERSION, PIC4_WORDS, PIC_VERSION, PIC_WORDS, VERSION, WORDS};
        let word = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if word(1)? != 1 || word(2)? as u8 != 5 {
            return None;
        }
        let at = match word(6)? {
            VERSION => WORDS,
            PIC_VERSION => PIC_WORDS,
            PIC2_VERSION => PIC2_WORDS,
            PIC3_VERSION => PIC3_WORDS,
            PIC4_VERSION => PIC4_WORDS,
            _ => return None,
        };
        let (phys, size, entry) = (word(6 + at)?, word(7 + at)?, word(8 + at)?);
        let size_words = word(3)? as usize / 4;
        let more_ram = if size_words >= at + 5 { Some((word(9 + at)?, word(10 + at)?)) } else { None };
        (size_words >= at + 3
            && phys % 4 == 0
            && size >= 16
            && phys.checked_add(size)? <= RAM_LIMIT
            && (entry == 0 || (entry % 4 == 0 && (KSEG1..KSEG1 + (512 << 20)).contains(&entry))))
        .then_some(StageWords { page: (phys, size), irix_entry: entry, more_ram })
    }
}

/// Copy `name`'s value and a NUL into `out`. A value that does not fit is truncated and gets `ENOMEM`.
pub fn get(page: &mut [u8], env: &mut Env, name: &[u8], out: &mut [u8]) -> u32 {
    env.clear();
    if !(NvBlock { page }).restore(env) {
        return ENOENT;
    }
    let Some(v) = env.get(name) else { return ENOENT };
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// Set `name` to `value` in the page. A page that is not intact (never written, or voided) is started empty.
pub fn set(page: &mut [u8], env: &mut Env, name: &[u8], value: &[u8]) -> u32 {
    env.clear();
    let mut b = NvBlock { page };
    b.restore(env);
    if name.is_empty() || name.contains(&b'=') || !env.set(name, value) {
        return ENOMEM;
    }
    if b.write(env) { ESUCCESS } else { ENOMEM }
}

/// The Timekeeper NVRAM's bytes behind the little-endian XBridge: each at its offset XOR 3, as the clock's are.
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

fn nvram<B: Io>(b: &mut B, bar0: u64) -> Ip27Nvram<Nv<'_, B>> {
    Ip27Nvram { m: Nv { b: Lanes(b, crate::rtc::BYTE_XOR), base: bar0 + crate::rtc::NVRAM } }
}

/// Whether a name lives in the Timekeeper NVRAM (`os_type`) rather than in the stage's page.
pub fn in_nvram(name: &[u8]) -> bool {
    ostype::is_name(name)
}

/// `HalGetEnvironmentVariable` for an NVRAM name; `bar0` is the IOC's memory BAR0.
pub fn get_nvram<B: Io>(b: &mut B, bar0: u64, out: &mut [u8]) -> u32 {
    ostype::read(&mut nvram(b, bar0), out)
}

/// `HalSetEnvironmentVariable` for an NVRAM name.
pub fn set_nvram<B: Io>(b: &mut B, bar0: u64, value: &[u8]) -> u32 {
    ostype::write(&mut nvram(b, bar0), value)
}

/// The PROM's table and the stage's page as one store: a name the PROM has a row for (`TimeZone`, `AutoLoad`) is kept in the table, so a
/// power cycle does not lose it, and the rest, with the rows IRIX boots from, in the page.
fn store<'a, B: Io>(b: &'a mut B, bar0: u64, page: &'a mut [u8]) -> NvAndPage<'a, Nv<'a, B>> {
    NvAndPage { nv: nvram(b, bar0), page: NvBlock { page } }
}

/// [`get`] with the PROM's table consulted first; a table that is not valid is not read.
pub fn get_var<B: Io>(b: &mut B, bar0: u64, page: &mut [u8], env: &mut Env, name: &[u8], out: &mut [u8]) -> u32 {
    env.clear();
    store(b, bar0, page).load(env);
    let Some(v) = env.get(name) else { return ENOENT };
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// [`set`] with the PROM's table written too, under its checksum, when `name` has a row there and the value fits it.
pub fn set_var<B: Io>(b: &mut B, bar0: u64, page: &mut [u8], env: &mut Env, name: &[u8], value: &[u8]) -> u32 {
    env.clear();
    let mut s = store(b, bar0, page);
    s.load(env);
    if name.is_empty() || name.contains(&b'=') || !env.set(name, value) {
        return ENOMEM;
    }
    if s.save(env, name, value) { ESUCCESS } else { ENOMEM }
}

/// Whether `OSMODE` in the page asks for IRIX at the next restart; the stage's own rule (`Stage::wants_irix`).
pub fn wants_irix(page: &mut [u8], env: &mut Env) -> bool {
    let mut v = [0u8; 8];
    get(page, env, b"OSMODE", &mut v) == ESUCCESS && v[..5].eq_ignore_ascii_case(b"irix\0")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn list(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_words_come_after_the_platform_block_of_either_version() {
        // what devarc's Origin 300 and PIC builds publish: header, platform words, page, size, entry
        let d = list(&[0x0002_0001, 1, 5, 56, 0, 0, 4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0x02, 0x32, 0x3000, 0x1000, 0xa041_1100]);
        assert_eq!(StageWords::from_resource_list(&d), Some(StageWords { page: (0x3000, 0x1000), irix_entry: 0xa041_1100, more_ram: None }));
        assert_eq!(crate::platform::Platform::from_resource_list(&d).map(|p| p.io_present), Some(0x32), "the platform words read as before");
        let p = list(&[0x0002_0001, 1, 5, 52, 0, 0, 5, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0x3000, 0x1000, 0]);
        assert_eq!(StageWords::from_resource_list(&p), Some(StageWords { page: (0x3000, 0x1000), irix_entry: 0, more_ram: None }));
        assert_eq!(crate::platform::Platform::from_resource_list(&p).map(|p| p.board), Some(crate::platform::Board::Origin350));
        // a Tezro with its PCI2050 publishes version 7; without its words text mode finds no SYSTEMPARTITION
        let t = list(&[0x0002_0001, 1, 5, 76, 0, 0, 7, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0, 0, 0, 2, 16, 0x04, 0x3000, 0x1000, 0xa041_1100]);
        assert_eq!(StageWords::from_resource_list(&t), Some(StageWords { page: (0x3000, 0x1000), irix_entry: 0xa041_1100, more_ram: None }));
        // the function masks add four words to the block, and the stage's words follow them
        let o = list(&[0x0002_0001, 1, 5, 96, 0, 0, 8, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0, 0, 0, 0, 0, 0, 0x06, 0, 0, 0, 0x3000, 0x1000, 0xa041_1100]);
        assert_eq!(StageWords::from_resource_list(&o), Some(StageWords { page: (0x3000, 0x1000), irix_entry: 0xa041_1100, more_ram: None }));
    }

    #[test]
    fn a_block_without_the_words_or_with_bad_ones_has_none() {
        let base = [0x0002_0001, 1, 5, 44, 0, 0, 4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0x02, 0x32];
        assert_eq!(StageWords::from_resource_list(&list(&base)), None, "the block before the words existed");
        let pic = [0x0002_0001, 1, 5, 40, 0, 0, 5, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0];
        assert_eq!(StageWords::from_resource_list(&list(&pic)), None, "the same for a PIC board");
        let with = |p: u32, s: u32, e: u32| {
            let mut w = std::vec::Vec::from(base);
            w[3] = 56;
            w.extend_from_slice(&[p, s, e]);
            StageWords::from_resource_list(&list(&w))
        };
        assert!(with(0x3000, 0x1000, 0).is_some());
        assert_eq!(with(0x3002, 0x1000, 0), None, "unaligned page");
        assert_eq!(with(0x3000, 8, 0), None, "a page too small for a header");
        assert_eq!(with(0x0fff_f000, 0x2000, 0), None, "a page past the KSEG1 window");
        assert_eq!(with(0x3000, 0x1000, 0x8041_1100), None, "an entry in KSEG0");
        assert_eq!(with(0x3000, 0x1000, 0xa041_1102), None, "an unaligned entry");
    }

    #[test]
    fn the_ram_left_out_follows_the_three_words_when_the_stage_names_it() {
        let d = list(&[0x0002_0001, 1, 5, 64, 0, 0, 4, 3, 14, 15, 0xa, 0, 1, 0, 4, 0x02, 0x32, 0x3000, 0x1000, 0, 0xf_f000, 0x10_0c00]);
        assert_eq!(StageWords::from_resource_list(&d).and_then(|w| w.more_ram), Some((0xf_f000, 0x10_0c00)));
        assert_eq!(crate::platform::Platform::from_resource_list(&d).map(|p| p.io_present), Some(0x32));
        let p = list(&[0x0002_0001, 1, 5, 60, 0, 0, 5, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0x3000, 0x1000, 0, 0xf_f000, 0x10_0c00]);
        assert_eq!(StageWords::from_resource_list(&p).and_then(|w| w.more_ram), Some((0xf_f000, 0x10_0c00)));
    }

    #[test]
    fn a_variable_set_is_read_back_in_any_case_and_replaced_by_a_later_set() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        assert_eq!(set(&mut page, &mut env, b"OSMODE", b"irix"), ESUCCESS);
        let mut out = [0xaau8; 8];
        assert_eq!(get(&mut page, &mut env, b"osmode", &mut out), ESUCCESS);
        assert_eq!(&out[..5], b"irix\0");
        assert_eq!(set(&mut page, &mut env, b"OsMode", b"nt"), ESUCCESS);
        assert_eq!(get(&mut page, &mut env, b"OSMODE", &mut out), ESUCCESS);
        assert_eq!(&out[..3], b"nt\0");
    }

    #[test]
    fn osmode_asks_for_irix_only_when_it_says_so() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        assert!(!wants_irix(&mut page, &mut env), "an empty page");
        for (v, want) in [(&b"irix"[..], true), (b"IRIX", true), (b"nt", false), (b"irixx", false), (b"", false)] {
            set(&mut page, &mut env, b"OSMODE", v);
            assert_eq!(wants_irix(&mut page, &mut env), want, "{v:?}");
        }
    }

    #[test]
    fn a_set_keeps_what_the_stage_wrote_and_the_stage_reads_what_the_hal_wrote() {
        let mut page = vec![0u8; 0x1000];
        let mut stage = Env::new();
        stage.set(b"OSLOADER", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe");
        assert!(NvBlock { page: &mut page }.write(&stage));
        let mut env = Env::new();
        assert_eq!(set(&mut page, &mut env, b"OSMODE", b"irix"), ESUCCESS);
        let mut after = Env::new();
        assert!(NvBlock { page: &mut page }.restore(&mut after));
        assert_eq!(after.get(b"osmode"), Some(&b"irix"[..]));
        assert!(after.get(b"osloader").is_some());
    }

    #[test]
    fn an_unknown_name_or_an_unwritten_page_is_enoent_and_a_short_buffer_is_enomem() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        let mut out = [0u8; 8];
        assert_eq!(get(&mut page, &mut env, b"X", &mut out), ENOENT);
        set(&mut page, &mut env, b"A", b"123456");
        assert_eq!(get(&mut page, &mut env, b"X", &mut out), ENOENT);
        let mut small = [0xffu8; 4];
        assert_eq!(get(&mut page, &mut env, b"A", &mut small), ENOMEM);
        assert_eq!(small, *b"123\0");
        assert_eq!(get(&mut page, &mut env, b"A", &mut []), ENOMEM);
    }

    #[test]
    fn the_stages_eaddr_is_answered_from_its_page_and_is_enoent_when_it_published_none() {
        let mut page = vec![0u8; 0x1000];
        let mut stage = Env::new();
        stage.set(b"OSLOADER", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe");
        let mut env = Env::new();
        let mut out = [0xaau8; 18];
        assert!(NvBlock { page: &mut page }.write(&stage));
        assert_eq!(get(&mut page, &mut env, b"eaddr", &mut out), ENOENT, "a stage with no source publishes none");
        stage.set(b"eaddr", b"08:00:69:12:34:56");
        assert!(NvBlock { page: &mut page }.write(&stage));
        assert!(!in_nvram(b"eaddr"), "the page, not the Timekeeper, holds it");
        assert_eq!(get(&mut page, &mut env, b"eaddr", &mut out), ESUCCESS);
        assert_eq!(&out, b"08:00:69:12:34:56\0");
        let mut short = [0u8; 17];
        assert_eq!(get(&mut page, &mut env, b"EADDR", &mut short), ENOMEM, "no room for the NUL");
    }

    #[test]
    fn a_name_with_an_equals_sign_or_a_value_the_page_cannot_hold_leaves_the_page_as_it_was() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        set(&mut page, &mut env, b"A", b"1");
        let before = page.clone();
        assert_eq!(set(&mut page, &mut env, b"A=B", b"1"), ENOMEM);
        assert_eq!(set(&mut page, &mut env, b"", b"1"), ENOMEM);
        assert_eq!(set(&mut page, &mut env, b"B", &[b'x'; 3000]), ENOMEM);
        assert_eq!(page, before);
    }

    /// A Timekeeper window for the host: each byte access lands at its address, so the XOR 3 the HAL applies shows in the vector.
    struct Window {
        mem: Vec<u8>,
        accesses: Vec<(u64, u8)>,
    }
    const BAR0: u64 = 0x1000_0000;
    const AT: u64 = BAR0 + crate::rtc::NVRAM;
    impl Io for Window {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.accesses.push((pa, bytes));
            self.mem[(pa - AT) as usize] as u64
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.accesses.push((pa, bytes));
            self.mem[(pa - AT) as usize] = v as u8;
        }
        fn sync(&mut self) {}
    }
    fn window() -> Window {
        Window { mem: vec![0; 0x8000], accesses: Vec::new() }
    }

    /// The table as the big-endian PROM reads it: logical offset `n` is the window's byte `n ^ 3`.
    struct Prom<'a>(&'a mut Vec<u8>);
    impl ByteMem for Prom<'_> {
        fn rd(&mut self, off: u32) -> u8 {
            self.0[(off ^ 3) as usize]
        }
        fn wr(&mut self, off: u32, v: u8) {
            self.0[(off ^ 3) as usize] = v;
        }
    }

    fn get_s(w: &mut Window) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 8];
        let s = get_nvram(w, BAR0, &mut out);
        (s, out.iter().take_while(|&&c| c != 0xaa && c != 0).copied().collect())
    }

    #[test]
    fn os_type_lands_at_the_lane_a_little_endian_xbridge_gives_its_byte_and_the_prom_sees_it_at_0x7c00() {
        let mut w = window();
        assert_eq!(set_nvram(&mut w, BAR0, b"nt"), ESUCCESS);
        assert_eq!((w.mem[0x7c03], w.mem[0x7c00]), (1, 0), "the byte is at 0x7c00 ^ 3 in the window");
        let mut prom = Ip27Nvram { m: Prom(&mut w.mem) };
        assert_eq!(prom.m.rd(0x7c00), 1);
        assert!(prom.valid(), "the checksum as the PROM reads the table");
        assert_eq!(get_s(&mut w), (ESUCCESS, b"nt".to_vec()));
        assert_eq!(set_nvram(&mut w, BAR0, b"IRIX"), ESUCCESS);
        assert!(Ip27Nvram { m: Prom(&mut w.mem) }.valid());
        assert_eq!(get_s(&mut w), (ESUCCESS, b"irix".to_vec()));
    }

    #[test]
    fn a_table_the_prom_wrote_with_the_byte_set_reads_back_and_keeps_its_rows() {
        let mut w = window();
        let mut prom = Ip27Nvram { m: Prom(&mut w.mem) };
        prom.reinit();
        assert!(ostype::set(&mut prom, b"nt"));
        let rows = w.mem.clone();
        assert_eq!(get_s(&mut w), (ESUCCESS, b"nt".to_vec()));
        assert_eq!(set_nvram(&mut w, BAR0, b"irix"), ESUCCESS);
        let changed = (0..0x8000).filter(|&i| w.mem[i] != rows[i]).map(|i| i as u32 ^ 3).collect::<Vec<_>>();
        assert_eq!(changed, [0x04bc, 0x7c00], "the checksum byte and os_type, no other byte");
    }

    #[test]
    fn every_access_is_one_byte_inside_the_window() {
        let mut w = window();
        set_nvram(&mut w, BAR0, b"nt");
        get_s(&mut w);
        assert!(w.accesses.iter().all(|&(pa, bytes)| bytes == 1 && (AT..AT + 0x8000).contains(&pa)));
    }

    #[test]
    fn a_value_that_is_neither_mode_is_einval_and_changes_nothing() {
        let mut w = window();
        set_nvram(&mut w, BAR0, b"nt");
        let before = w.mem.clone();
        assert_eq!(set_nvram(&mut w, BAR0, b"openbsd"), EINVAL);
        assert_eq!(w.mem, before);
    }

    const PATH: &[u8] = b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe";

    /// A table the PROM made, as a power cycle leaves it: the page is zeroed, the table is as it was.
    fn proms_table() -> Window {
        let mut w = window();
        Ip27Nvram { m: Prom(&mut w.mem) }.reinit();
        w
    }

    fn get_v(w: &mut Window, page: &mut [u8], name: &[u8]) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 140];
        let s = get_var(w, BAR0, page, &mut Env::new(), name, &mut out);
        (s, out.iter().take_while(|&&c| c != 0xaa && c != 0).copied().collect())
    }

    #[test]
    fn a_boot_variable_nt_sets_is_still_there_after_a_power_cycle() {
        let mut w = proms_table();
        let mut page = vec![0u8; 0x1000];
        assert_eq!(set_var(&mut w, BAR0, &mut page, &mut Env::new(), b"TimeZone", b"EST5EDT"), ESUCCESS);
        assert_eq!(set_var(&mut w, BAR0, &mut page, &mut Env::new(), b"AutoLoad", b"Yes"), ESUCCESS);
        let mut cold = vec![0u8; 0x1000];
        assert_eq!(get_v(&mut w, &mut cold, b"timezone"), (ESUCCESS, b"EST5EDT".to_vec()));
        assert_eq!(get_v(&mut w, &mut cold, b"AUTOLOAD"), (ESUCCESS, b"Yes".to_vec()));
        let mut prom = Ip27Nvram { m: Prom(&mut w.mem) };
        assert!(prom.valid(), "the checksum as the PROM reads the table");
        assert_eq!((prom.m.rd(0x31d), prom.m.rd(0x3a5)), (b'E', b'Y'), "the PROM's own rows, TimeZone and AutoLoad");
    }

    #[test]
    fn the_loader_nt_sets_stays_in_the_page_and_the_proms_rows_for_irix_are_untouched() {
        let mut w = proms_table();
        let before = w.mem.clone();
        let mut page = vec![0u8; 0x1000];
        assert_eq!(set_var(&mut w, BAR0, &mut page, &mut Env::new(), b"OSLOADER", PATH), ESUCCESS);
        assert_eq!(get_v(&mut w, &mut page, b"OSLOADER"), (ESUCCESS, PATH.to_vec()));
        assert_eq!(w.mem, before);
    }

    #[test]
    fn a_name_the_prom_has_no_row_for_is_gone_after_a_power_cycle_and_changes_no_table_byte() {
        let mut w = proms_table();
        let before = w.mem.clone();
        let mut page = vec![0u8; 0x1000];
        assert_eq!(set_var(&mut w, BAR0, &mut page, &mut Env::new(), b"COUNTDOWN", b"7"), ESUCCESS);
        assert_eq!(get_v(&mut w, &mut page, b"COUNTDOWN"), (ESUCCESS, b"7".to_vec()));
        assert_eq!(w.mem, before);
        assert_eq!(get_v(&mut w, &mut vec![0u8; 0x1000], b"COUNTDOWN").0, ENOENT);
    }

    #[test]
    fn a_table_the_prom_has_not_made_valid_is_left_alone_and_the_page_serves() {
        let mut w = window();
        let mut page = vec![0u8; 0x1000];
        assert_eq!(set_var(&mut w, BAR0, &mut page, &mut Env::new(), b"TimeZone", b"EST5EDT"), ESUCCESS);
        assert!(w.mem.iter().all(|&b| b == 0));
        assert_eq!(get_v(&mut w, &mut page, b"TimeZone"), (ESUCCESS, b"EST5EDT".to_vec()));
    }

    #[test]
    fn a_value_too_long_for_its_row_is_refused_and_changes_nothing() {
        let mut w = proms_table();
        let before = w.mem.clone();
        let mut page = vec![0u8; 0x1000];
        assert_eq!(set_var(&mut w, BAR0, &mut page, &mut Env::new(), b"TimeZone", &[b'x'; 40]), ENOMEM);
        assert_eq!(w.mem, before);
        assert_eq!(page, vec![0u8; 0x1000]);
        assert_eq!(get_v(&mut w, &mut page, b"TimeZone"), (ESUCCESS, b"PST8PDT".to_vec()));
    }

    #[test]
    fn only_os_type_is_an_nvram_name() {
        assert!(in_nvram(b"OS_TYPE") && in_nvram(b"os_type"));
        assert!(!in_nvram(b"OSMODE") && !in_nvram(b"OSLOADER"));
    }
}
