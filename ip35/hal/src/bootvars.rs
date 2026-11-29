//! `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the page the ARC stage keeps in firmware-permanent RAM
//! (the stage's own data pages are firmware-temporary, which NT frees), and the stage's entry for the way back to IRIX.
use arcfw::env::{Env, NvBlock};

pub const ESUCCESS: u32 = 0;
pub const EIO: u32 = 8;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;

/// The uncached window the HAL reaches the stage's RAM through, and the first 256 MiB of it.
pub const KSEG1: u32 = 0xa000_0000;
const RAM_LIMIT: u32 = 256 << 20;

/// The words the stage appends to the platform block after the ones `Platform` reads: the page's physical address and size,
/// and the KSEG1 address of its return-to-IRIX service (zero: the stage has none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageWords {
    pub page: (u32, u32),
    pub irix_entry: u32,
}

impl StageWords {
    /// From the system node's configuration data (see `Platform::from_resource_list`). `None` for a block that has no such words
    /// or names a page outside RAM or an entry outside KSEG1.
    pub fn from_resource_list(data: &[u8]) -> Option<StageWords> {
        use crate::platform::{PIC2_VERSION, PIC2_WORDS, PIC_VERSION, PIC_WORDS, VERSION, WORDS};
        let word = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if word(1)? != 1 || word(2)? as u8 != 5 {
            return None;
        }
        let at = match word(6)? {
            VERSION => WORDS,
            PIC_VERSION => PIC_WORDS,
            PIC2_VERSION => PIC2_WORDS,
            _ => return None,
        };
        let (phys, size, entry) = (word(6 + at)?, word(7 + at)?, word(8 + at)?);
        (word(3)? as usize >= 4 * (at + 3)
            && phys % 4 == 0
            && size >= 16
            && phys.checked_add(size)? <= RAM_LIMIT
            && (entry == 0 || (entry % 4 == 0 && (KSEG1..KSEG1 + (512 << 20)).contains(&entry))))
        .then_some(StageWords { page: (phys, size), irix_entry: entry })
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
        assert_eq!(StageWords::from_resource_list(&d), Some(StageWords { page: (0x3000, 0x1000), irix_entry: 0xa041_1100 }));
        assert_eq!(crate::platform::Platform::from_resource_list(&d).map(|p| p.io_present), Some(0x32), "the platform words read as before");
        let p = list(&[0x0002_0001, 1, 5, 52, 0, 0, 5, 6, 15, 0xa, 0, 1, 0, 1, 0x1a, 0, 0x3000, 0x1000, 0]);
        assert_eq!(StageWords::from_resource_list(&p), Some(StageWords { page: (0x3000, 0x1000), irix_entry: 0 }));
        assert_eq!(crate::platform::Platform::from_resource_list(&p).map(|p| p.board), Some(crate::platform::Board::Origin350));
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
}
