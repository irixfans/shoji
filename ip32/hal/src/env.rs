//! The boot flash "env" segment: a header and a body that each sum to zero, big-endian
//! (chips `platforms/ip32/prom-environment.md`). Edited in RAM, programmed one 256-byte sector at a time, changed sectors only.
use crate::clock::stall;
use crate::Backend;
use mace::flash::ENV as FLASH_ENV;
use mace::isa::{self, MISC_FLASH_WRITE};

pub const HEADER_LEN: usize = 0x40;
const MAGIC: u32 = 0x5348_4452; // "SHDR"
const PAGE: usize = 256;
const SEG_MAX: usize = 1024;
/// Polls of a sector's last byte before the write is called failed.
const POLLS: u32 = 2_000_000;
/// The stock PROM spins 2048 loops (inferred 10 to 68 us, chips `devices/at29c040a`) between a sector's last store and its first read-back.
const SPIN_US: u32 = 20;

#[derive(Debug, PartialEq, Eq)]
pub enum EnvError {
    BadHeader,
    BadChecksum,
    Full,
    /// A sector's last byte never read back as written.
    Timeout,
    /// A sector read back wrong after it finished.
    Verify,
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
    if get(seg, len, name).map_or(value.is_empty(), |v| v == value) {
        return Ok(());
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
        seg[i] = b.read8(FLASH_ENV + i as u64);
    }
    let len = segment_len(seg)?;
    for i in HEADER_LEN..len {
        seg[i] = b.read8(FLASH_ENV + i as u64);
    }
    validate(&seg[..len])
}

/// Programs only the sectors of `seg` that differ from the flash, as the stock PROM does: stored back to back, then the last byte
/// polled. A short last sector keeps what the flash holds beyond the segment. `scale` is Count ticks per microsecond.
pub fn program<B: Backend>(b: &mut B, seg: &[u8], len: usize, scale: u32) -> Result<(), EnvError> {
    let end = len.next_multiple_of(PAGE);
    if end > SEG_MAX || seg.len() < len {
        return Err(EnvError::BadHeader);
    }
    // Keeps only the last sector's tail, not the segment: this runs at high IRQL on the 12 KiB kernel stack.
    let mut tail = [0u8; PAGE];
    for i in len..end {
        tail[i + PAGE - end] = b.read8(FLASH_ENV + i as u64);
    }
    let want = |i: usize| if i < len { seg[i] } else { tail[i + PAGE - end] };
    let mut dirty = 0u8;
    for base in (0..end).step_by(PAGE) {
        if (base..(base + PAGE).min(len)).any(|i| seg[i] != b.read8(FLASH_ENV + i as u64)) {
            dirty |= 1 << (base / PAGE);
        }
    }
    let changed = |base: usize| dirty & (1 << (base / PAGE)) != 0;
    if dirty == 0 {
        return Ok(());
    }
    let misc = isa::misc(b);
    isa::set_misc(b, misc | MISC_FLASH_WRITE);
    let mut result = Ok(());
    'sectors: for base in (0..end).step_by(PAGE).filter(|&base| changed(base)) {
        for i in base..base + PAGE {
            b.write8(FLASH_ENV + i as u64, want(i));
        }
        stall(b, scale, SPIN_US);
        let last = FLASH_ENV + (base + PAGE - 1) as u64;
        let mut polls = 0;
        while b.read8(last) != want(base + PAGE - 1) {
            polls += 1;
            if polls > POLLS {
                result = Err(EnvError::Timeout);
                break 'sectors;
            }
        }
    }
    isa::set_misc(b, misc);
    b.sync();
    result?;
    for base in (0..end).step_by(PAGE).filter(|&base| changed(base)) {
        if (base..base + PAGE).any(|i| b.read8(FLASH_ENV + i as u64) != want(i)) {
            return Err(EnvError::Verify);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use crime::rule::wire64;
    use mace::isa::MISC;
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
            set8(&mut r, FLASH_ENV + i as u64, v);
        }
        let mut buf = [0u8; 1024];
        assert_eq!(load(&mut r, &mut buf), Ok(LEN));
        assert_eq!(&buf[..LEN], &s[..]);
        set8(&mut r, FLASH_ENV + 0x50, 0);
        assert_eq!(load(&mut r, &mut buf), Err(EnvError::BadChecksum));
        let mut blank_flash = Recorder::new();
        for i in 0..64 {
            set8(&mut blank_flash, FLASH_ENV + i, 0xff);
        }
        assert_eq!(load(&mut blank_flash, &mut buf), Err(EnvError::BadHeader));
    }

    /// A recorder whose flash holds `s`, and 0xee past its end.
    fn holding(s: &[u8]) -> Recorder {
        let mut r = Recorder::new();
        for i in 0..SEG_MAX {
            set8(&mut r, FLASH_ENV + i as u64, s.get(i).copied().unwrap_or(0xee));
        }
        r
    }

    fn stored_sectors(r: &Recorder) -> Vec<u64> {
        let mut v: Vec<u64> = writes(r, 1).iter().map(|w| (w.0 - FLASH_ENV) / PAGE as u64).collect();
        v.dedup();
        v
    }

    #[test]
    fn only_the_sectors_that_changed_are_stored() {
        let old = blank();
        let mut new = old.clone();
        set(&mut new, LEN, b"OSLOADER", b"scsi(0)disk(0)rdisk(0)partition(1)\\ntldr").unwrap();
        let mut r = holding(&old);
        program(&mut r, &new, LEN, 0).unwrap();
        // the new string lands at the end of the pool in sector 0 and the body checksum in sector 3
        assert_eq!(stored_sectors(&r), [0, 3]);
        assert_eq!(writes(&r, 1).len(), 2 * PAGE);
        // the short last sector goes out whole, with what the flash held past the segment
        assert_eq!(writes(&r, 1).last().unwrap(), &(FLASH_ENV + 0x3ff, 0xee));
    }

    #[test]
    fn a_segment_the_flash_already_holds_is_not_stored_at_all() {
        let s = blank();
        let mut r = holding(&s);
        program(&mut r, &s, LEN, 0).unwrap();
        assert!(writes(&r, 1).is_empty());
        assert!(writes(&r, 8).is_empty(), "write enable is left alone");
    }

    #[test]
    fn setting_the_value_a_variable_has_changes_nothing() {
        let mut s = blank();
        let before = s.clone();
        set(&mut s, LEN, b"console", b"g").unwrap();
        set(&mut s, LEN, b"CONSOLE", b"g").unwrap();
        set(&mut s, LEN, b"nothere", b"").unwrap();
        assert_eq!(s, before);
    }

    #[test]
    fn a_sector_goes_out_back_to_back_and_its_last_byte_is_polled_inside_the_load_window() {
        // as the stock PROM does: the stores, a short spin, then the read-back, long before the part's 150 us byte-load gap is over
        let old = blank();
        let mut new = old.clone();
        new[0x150] ^= 1;
        let mut r = holding(&old);
        r.count_hz = 100_000_000;
        r.step_ns = 1;
        let last = FLASH_ENV + 0x1ff;
        r.queue(last, !(new[0x1ff] as u64));
        let from = r.ops.len();
        program(&mut r, &new, LEN, 100).unwrap();
        let ops = &r.ops[from..];
        let first = ops.iter().position(|o| matches!(o, Op::IoWrite { bytes: 1, .. })).unwrap();
        assert!(ops[first..first + PAGE].iter().all(|o| matches!(o, Op::IoWrite { bytes: 1, .. })), "nothing between a sector's stores");
        assert_eq!(ops[first + PAGE], Op::IoRead { pa: last, bytes: 1 });
        assert!(r.now_ns < 150_000, "{} ns", r.now_ns);
        assert_eq!(stored_sectors(&r), [1]);
        assert_eq!(writes(&r, 8).len(), 2, "write enable on before the first store and restored after the last");
    }

    #[test]
    fn a_lost_byte_is_an_error_and_the_sector_is_not_written_again() {
        let old = blank();
        let mut new = old.clone();
        new[0x150] ^= 1;
        let mut r = holding(&old);
        r.masked.insert(FLASH_ENV + 0x150, (0, 0xaa));
        assert_eq!(program(&mut r, &new, LEN, 0), Err(EnvError::Verify));
        assert_eq!(writes(&r, 1).len(), PAGE);
    }

    #[test]
    fn a_sector_that_never_completes_fails_within_the_poll_bound_and_restores_the_enable() {
        let old = blank();
        let mut new = old.clone();
        new[0x150] ^= 1;
        let mut r = holding(&old);
        r.masked.insert(FLASH_ENV + 0x1ff, (0, !old[0x1ff] as u64));
        assert_eq!(program(&mut r, &new, LEN, 0), Err(EnvError::Timeout));
        assert_eq!(writes(&r, 8).last().unwrap().1, 0);
    }
}
