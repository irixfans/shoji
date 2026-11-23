//! The boot flash "env" segment: a header and a body that each sum to zero, big-endian
//! (chips `platforms/ip32/prom-environment.md`). Edited in RAM, programmed in 256-byte pages.
use o2hw::map::{FLASH_ENV, MACE_ISA_MISC, MACE_ISA_MISC_FLASH_WRITE};
use o2hw::rule::{read64, read8, write64, write8};
use o2hw::Backend;

pub const HEADER_LEN: usize = 0x40;
const MAGIC: u32 = 0x5348_4452; // "SHDR"
const PAGE: usize = 256;
/// Polls of a page's last byte before the write is called failed.
const POLLS: u32 = 2_000_000;

#[derive(Debug, PartialEq, Eq)]
pub enum EnvError {
    BadHeader,
    BadChecksum,
    Full,
    Flash,
}

fn word(seg: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([seg[at], seg[at + 1], seg[at + 2], seg[at + 3]])
}

fn put_word(seg: &mut [u8], at: usize, v: u32) {
    seg[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn sum(seg: &[u8], from: usize, to: usize) -> u32 {
    (from..to).step_by(4).fold(0u32, |a, i| a.wrapping_add(word(seg, i)))
}

/// Segment length from the header, once the magic and shape check out.
pub fn segment_len(seg: &[u8]) -> Result<usize, EnvError> {
    if seg.len() < HEADER_LEN + 4 || word(seg, 8) != MAGIC {
        return Err(EnvError::BadHeader);
    }
    let len = word(seg, 12) as usize;
    if len % 4 != 0 || len < HEADER_LEN + 4 || len > seg.len() {
        return Err(EnvError::BadHeader);
    }
    Ok(len)
}

pub fn validate(seg: &[u8]) -> Result<usize, EnvError> {
    let len = segment_len(seg)?;
    if sum(seg, 0, HEADER_LEN) != 0 || sum(seg, HEADER_LEN, len) != 0 {
        return Err(EnvError::BadChecksum);
    }
    Ok(len)
}

/// Recomputes both checksum words.
pub fn seal(seg: &mut [u8], len: usize) {
    put_word(seg, HEADER_LEN - 4, 0);
    let h = sum(seg, 0, HEADER_LEN);
    put_word(seg, HEADER_LEN - 4, 0u32.wrapping_sub(h));
    put_word(seg, len - 4, 0);
    let b = sum(seg, HEADER_LEN, len);
    put_word(seg, len - 4, 0u32.wrapping_sub(b));
}

fn pool_end(len: usize) -> usize {
    len - 4
}

/// Iterates the `NAME=VALUE` strings as (start, end) of each, end exclusive of the zero.
fn entries(seg: &[u8], len: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = HEADER_LEN;
    core::iter::from_fn(move || {
        if at >= pool_end(len) || seg[at] == 0 {
            return None;
        }
        let start = at;
        while at < pool_end(len) && seg[at] != 0 {
            at += 1;
        }
        let e = (start, at);
        at += 1;
        Some(e)
    })
}

fn split(e: &[u8]) -> (&[u8], &[u8]) {
    match e.iter().position(|&c| c == b'=') {
        Some(i) => (&e[..i], &e[i + 1..]),
        None => (e, &[]),
    }
}

fn same_name(a: &[u8], b: &[u8]) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// NT spells its variables in capitals; the PROM's own names are mixed case. Reads ignore case.
pub fn get<'a>(seg: &'a [u8], len: usize, name: &[u8]) -> Option<&'a [u8]> {
    entries(seg, len).map(|(s, e)| split(&seg[s..e])).find(|(n, _)| same_name(n, name)).map(|(_, v)| v)
}

const POOL_MAX: usize = 1024;
const NAME_MAX: usize = 64;

fn push(pool: &mut [u8; POOL_MAX], n: &mut usize, parts: &[&[u8]]) -> Result<(), EnvError> {
    let total: usize = parts.iter().map(|p| p.len()).sum::<usize>() + 1;
    if *n + total > POOL_MAX {
        return Err(EnvError::Full);
    }
    for p in parts {
        pool[*n..*n + p.len()].copy_from_slice(p);
        *n += p.len();
    }
    pool[*n] = 0;
    *n += 1;
    Ok(())
}

/// Sets (empty value: removes) a variable and re-seals. An existing variable keeps its
/// spelling, which the PROM matches exactly.
pub fn set(seg: &mut [u8], len: usize, name: &[u8], value: &[u8]) -> Result<(), EnvError> {
    if name.len() > NAME_MAX {
        return Err(EnvError::Full);
    }
    let mut pool = [0u8; POOL_MAX];
    let mut n = 0;
    let mut spelled = [0u8; NAME_MAX];
    let mut spelled_len = name.len();
    spelled[..name.len()].copy_from_slice(name);
    for (s, e) in entries(seg, len) {
        let (existing, _) = split(&seg[s..e]);
        if same_name(existing, name) {
            spelled_len = existing.len().min(NAME_MAX);
            spelled[..spelled_len].copy_from_slice(&existing[..spelled_len]);
        } else {
            push(&mut pool, &mut n, &[&seg[s..e]])?;
        }
    }
    if !value.is_empty() {
        push(&mut pool, &mut n, &[&spelled[..spelled_len], b"=", value])?;
    }
    // room for the pool and the empty string that ends it
    if HEADER_LEN + n + 1 > pool_end(len) {
        return Err(EnvError::Full);
    }
    seg[HEADER_LEN..pool_end(len)].fill(0);
    seg[HEADER_LEN..HEADER_LEN + n].copy_from_slice(&pool[..n]);
    seal(seg, len);
    Ok(())
}

/// Reads the segment from flash into `seg` and validates it.
pub fn load<B: Backend>(b: &mut B, seg: &mut [u8]) -> Result<usize, EnvError> {
    for i in 0..HEADER_LEN.min(seg.len()) {
        seg[i] = read8(b, FLASH_ENV + i as u32);
    }
    let len = segment_len(seg)?;
    for i in HEADER_LEN..len {
        seg[i] = read8(b, FLASH_ENV + i as u32);
    }
    validate(&seg[..len])
}

/// Programs the segment under the flash write enable, polling the last byte of each full page.
/// A short last page is not polled: the chip programs it once loads stop.
pub fn program<B: Backend>(b: &mut B, seg: &[u8], len: usize) -> Result<(), EnvError> {
    let misc = read64(b, MACE_ISA_MISC);
    write64(b, MACE_ISA_MISC, misc | MACE_ISA_MISC_FLASH_WRITE);
    let mut result = Ok(());
    for (i, &byte) in seg[..len].iter().enumerate() {
        let a = FLASH_ENV + i as u32;
        write8(b, a, byte);
        if (i + 1) % PAGE == 0 {
            let mut polls = 0;
            while read8(b, a) != byte {
                polls += 1;
                if polls > POLLS {
                    result = Err(EnvError::Flash);
                    break;
                }
            }
            if result.is_err() {
                break;
            }
        }
    }
    write64(b, MACE_ISA_MISC, misc);
    b.sync();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use o2hw::rec::{Op, Recorder};
    use o2hw::rule;
    use std::vec::Vec;

    const LEN: usize = 0x3f0;

    /// A blank store as the PROM writes it: header, the default strings, checksums.
    fn blank() -> Vec<u8> {
        let mut s = std::vec![0u8; LEN];
        put_word(&mut s, 8, MAGIC);
        put_word(&mut s, 12, LEN as u32);
        s[0x10] = 3;
        s[0x11] = 4;
        s[0x14..0x17].copy_from_slice(b"env");
        s[0x34..0x38].copy_from_slice(b"v1.0");
        let pool = b"AutoLoad=Yes\0console=g\0diskless=0\0dbaud=9600\0volume=80\0sgilogo=y\0monitor=h\0TimeZone=PST8PDT\0netaddr=192.0.2.1\0crt_option=1\0";
        s[HEADER_LEN..HEADER_LEN + pool.len()].copy_from_slice(pool);
        seal(&mut s, LEN);
        s
    }

    #[test]
    fn checksums_match_the_prom_worked_example() {
        let s = blank();
        assert_eq!(word(&s, 0x3c), 0xce14_138e);
        assert_eq!(word(&s, LEN - 4), 0xc11f_b2ba);
        assert_eq!(validate(&s), Ok(LEN));
    }

    #[test]
    fn a_changed_byte_fails_the_body_checksum() {
        let mut s = blank();
        s[0x50] ^= 1;
        assert_eq!(validate(&s), Err(EnvError::BadChecksum));
        let mut s = blank();
        s[0x14] ^= 1;
        assert_eq!(validate(&s), Err(EnvError::BadChecksum));
        let mut s = blank();
        s[8] = 0;
        assert_eq!(validate(&s), Err(EnvError::BadHeader));
    }

    #[test]
    fn reads_ignore_case() {
        let s = blank();
        assert_eq!(get(&s, LEN, b"CONSOLE"), Some(&b"g"[..]));
        assert_eq!(get(&s, LEN, b"netaddr"), Some(&b"192.0.2.1"[..]));
        assert_eq!(get(&s, LEN, b"nope"), None);
    }

    #[test]
    fn setting_replaces_in_place_of_spelling_and_moves_to_the_end() {
        let mut s = blank();
        set(&mut s, LEN, b"CONSOLE", b"d").unwrap();
        assert_eq!(validate(&s), Ok(LEN));
        assert_eq!(get(&s, LEN, b"console"), Some(&b"d"[..]));
        let tail = &s[HEADER_LEN..HEADER_LEN + 0x80];
        assert!(tail.windows(10).any(|w| w == b"console=d\0"), "kept the PROM's spelling");
        let names: Vec<_> = entries(&s, LEN).map(|(a, e)| split(&s[a..e]).0.to_vec()).collect();
        assert_eq!(names.last().unwrap(), b"console");
        assert_eq!(names.len(), 10);
    }

    #[test]
    fn a_new_variable_keeps_nts_capitals() {
        let mut s = blank();
        set(&mut s, LEN, b"OSLOADPARTITION", b"scsi(0)disk(0)rdisk(0)partition(1)").unwrap();
        assert_eq!(validate(&s), Ok(LEN));
        assert_eq!(get(&s, LEN, b"OSLoadPartition"), Some(&b"scsi(0)disk(0)rdisk(0)partition(1)"[..]));
    }

    #[test]
    fn an_empty_value_removes_the_variable() {
        let mut s = blank();
        set(&mut s, LEN, b"dbaud", b"").unwrap();
        assert_eq!(get(&s, LEN, b"dbaud"), None);
        assert_eq!(get(&s, LEN, b"volume"), Some(&b"80"[..]));
        assert_eq!(validate(&s), Ok(LEN));
    }

    #[test]
    fn a_full_pool_is_refused_and_leaves_the_segment_alone() {
        let mut s = blank();
        let big = [b'x'; 400];
        for k in 0..2 {
            let name = std::format!("V{k}");
            let _ = set(&mut s, LEN, name.as_bytes(), &big);
        }
        let before = s.clone();
        assert_eq!(set(&mut s, LEN, b"V9", &big), Err(EnvError::Full));
        assert_eq!(s, before);
    }

    #[test]
    fn loads_and_validates_what_the_flash_holds() {
        let s = blank();
        let mut r = Recorder::new();
        for (i, &v) in s.iter().enumerate() {
            r.set_reg8(FLASH_ENV + i as u32, v);
        }
        let mut buf = [0u8; 1024];
        assert_eq!(load(&mut r, &mut buf), Ok(LEN));
        assert_eq!(&buf[..LEN], &s[..]);
        r.set_reg8(FLASH_ENV + 0x50, 0);
        assert_eq!(load(&mut r, &mut buf), Err(EnvError::BadChecksum));
        let mut blank_flash = Recorder::new();
        for i in 0..64 {
            blank_flash.set_reg8(FLASH_ENV + i, 0xff);
        }
        assert_eq!(load(&mut blank_flash, &mut buf), Err(EnvError::BadHeader));
    }

    #[test]
    fn programming_writes_every_byte_with_flash_write_enabled() {
        let s = blank();
        let mut r = Recorder::new();
        r.set_reg64(MACE_ISA_MISC, 0x10);
        // the last byte of each full page reads back as written after one busy read
        for page in 0..(LEN / PAGE) {
            let a = FLASH_ENV + (page * PAGE + PAGE - 1) as u32;
            r.queue_raw(8, a, !s[page * PAGE + PAGE - 1] as u64);
            r.set_raw(8, a, s[page * PAGE + PAGE - 1] as u64);
        }
        program(&mut r, &s, LEN).unwrap();
        let w = r.stores8();
        assert_eq!(w.len(), LEN);
        assert_eq!(w[0], (FLASH_ENV, s[0]));
        assert_eq!(w[LEN - 1], (FLASH_ENV + LEN as u32 - 1, s[LEN - 1]));
        let wide = r.stores64();
        assert_eq!(wide, [(MACE_ISA_MISC, rule::wire64(0x11)), (MACE_ISA_MISC, rule::wire64(0x10))]);
        // the write enable is on before the first byte and off after the last
        let first_byte = r.ops.iter().position(|o| matches!(o, Op::Store8(..))).unwrap();
        let on = r.ops.iter().position(|o| matches!(o, Op::Store64(..))).unwrap();
        assert!(on < first_byte);
    }

    #[test]
    fn each_full_page_is_polled_and_the_short_page_is_not() {
        let s = blank();
        let mut r = Recorder::new();
        for page in 0..(LEN / PAGE) {
            let last = FLASH_ENV + (page * PAGE + PAGE - 1) as u32;
            r.set_raw(8, last, s[page * PAGE + PAGE - 1] as u64);
        }
        program(&mut r, &s, LEN).unwrap();
        let polls: Vec<u32> = r.ops.iter().filter_map(|o| if let Op::Load8(a, _) = o { Some(*a) } else { None }).collect();
        let expect: Vec<u32> = (0..LEN / PAGE).map(|p| FLASH_ENV + (p * PAGE + PAGE - 1) as u32).collect();
        assert_eq!(polls, expect);
    }

    #[test]
    fn a_page_that_never_completes_fails_the_write_and_restores_the_enable() {
        let s = blank();
        let mut r = Recorder::new();
        r.set_raw(8, FLASH_ENV + 255, !s[255] as u64);
        assert_eq!(program(&mut r, &s, LEN), Err(EnvError::Flash));
        assert_eq!(r.stores64().last().unwrap().1, 0);
    }
}
