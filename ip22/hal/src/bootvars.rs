//! `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the NT block the ARC stage keeps in a
//! firmware-permanent page: the kernel has reused firmware memory by now, and a restart keeps RAM.
use arcfw::env::{Env, NvBlock};

pub const ESUCCESS: u32 = 0;
pub const EIO: u32 = 8;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;

/// The stage's platform words on the system node: version, board, Config, EEPROM word 17,
/// scsihostid, the block's physical address and size, the restart marker.
const PLATFORM_VERSION: u32 = 1;
const RAM_LIMIT: u32 = 0x1000_0000;

/// The block's physical address and size from the system node's data, or `None` for a node
/// without one (a loader that is not the ARC stage) or one outside the first 256 MiB.
pub fn page_of(data: &[u8]) -> Option<(u32, u32)> {
    let w = |i: usize| data.get(4 * i..4 * i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if w(0)? != PLATFORM_VERSION {
        return None;
    }
    let (phys, size) = (w(5)?, w(6)?);
    (phys % 4 == 0 && size >= 16 && phys.checked_add(size)? <= RAM_LIMIT).then_some((phys, size))
}

/// Copy `name`'s value and a NUL into `out`. A value that does not fit is truncated and gets `ENOMEM`.
pub fn get(page: &mut [u8], env: &mut Env, name: &[u8], out: &mut [u8]) -> u32 {
    env.clear();
    let block = NvBlock { page };
    if !block.restore(env) {
        return ENOENT;
    }
    let Some(v) = env.get(name) else { return ENOENT };
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

/// Set `name` to `value` in the block. A block that is not intact (never written, or voided) is
/// started empty.
pub fn set(page: &mut [u8], env: &mut Env, name: &[u8], value: &[u8]) -> u32 {
    env.clear();
    let mut b = NvBlock { page };
    b.restore(env);
    if name.is_empty() || name.contains(&b'=') || !env.set(name, value) {
        return ENOMEM;
    }
    if b.write(env) { ESUCCESS } else { ENOMEM }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn platform(phys: u32, size: u32) -> Vec<u8> {
        [1, 0, 0, 0, 0, phys, size, 0x60000].iter().flat_map(|w: &u32| w.to_le_bytes()).collect()
    }

    #[test]
    fn the_page_comes_from_the_platform_words() {
        assert_eq!(page_of(&platform(0x61000, 0x1000)), Some((0x61000, 0x1000)));
    }

    #[test]
    fn a_platform_block_that_names_no_usable_page_gives_none() {
        let mut v2 = platform(0x61000, 0x1000);
        v2[0] = 2;
        assert_eq!(page_of(&v2), None);
        assert_eq!(page_of(&platform(0x61000, 0)), None);
        assert_eq!(page_of(&platform(0x0fff_f000, 0x2000)), None);
        assert_eq!(page_of(&platform(u32::MAX - 3, 0x1000)), None);
        assert_eq!(page_of(&platform(0x61002, 0x1000)), None);
        assert_eq!(page_of(&platform(0x61000, 0x1000)[..20]), None);
    }

    #[test]
    fn a_variable_set_is_read_back_in_any_case_and_replaced_by_a_later_set() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        assert_eq!(set(&mut page, &mut env, b"COUNTDOWN", b"9"), ESUCCESS);
        let mut out = [0xaau8; 8];
        assert_eq!(get(&mut page, &mut env, b"countdown", &mut out), ESUCCESS);
        assert_eq!(&out[..2], b"9\0");
        assert_eq!(set(&mut page, &mut env, b"CountDown", b"30"), ESUCCESS);
        assert_eq!(get(&mut page, &mut env, b"COUNTDOWN", &mut out), ESUCCESS);
        assert_eq!(&out[..3], b"30\0");
    }

    #[test]
    fn a_set_keeps_what_the_stage_wrote_and_the_stage_reads_what_the_hal_wrote() {
        let mut page = vec![0u8; 0x1000];
        let mut stage = Env::new();
        stage.set(b"OSLOADER", b"scsi(0)disk(2)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe");
        assert!(NvBlock { page: &mut page }.write(&stage));
        let mut env = Env::new();
        assert_eq!(set(&mut page, &mut env, b"COUNTDOWN", b"9"), ESUCCESS);
        let mut after = Env::new();
        assert!(NvBlock { page: &mut page }.restore(&mut after));
        assert_eq!(after.get(b"countdown"), Some(&b"9"[..]));
        assert!(after.get(b"osloader").is_some());
    }

    #[test]
    fn an_unknown_name_or_an_unwritten_block_is_enoent() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        let mut out = [0u8; 8];
        assert_eq!(get(&mut page, &mut env, b"X", &mut out), ENOENT);
        set(&mut page, &mut env, b"A", b"1");
        assert_eq!(get(&mut page, &mut env, b"X", &mut out), ENOENT);
    }

    #[test]
    fn a_value_longer_than_the_buffer_is_cut_and_reported() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        set(&mut page, &mut env, b"A", b"123456");
        let mut out = [0xffu8; 4];
        assert_eq!(get(&mut page, &mut env, b"A", &mut out), ENOMEM);
        assert_eq!(out, *b"123\0");
        assert_eq!(get(&mut page, &mut env, b"A", &mut []), ENOMEM);
    }

    #[test]
    fn a_value_the_pool_or_the_page_cannot_hold_leaves_the_block_as_it_was() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        set(&mut page, &mut env, b"A", b"1");
        let before = page.clone();
        assert_eq!(set(&mut page, &mut env, b"B", &[b'x'; 3000]), ENOMEM);
        assert_eq!(page, before);
        let mut small = vec![0u8; 20];
        assert_eq!(set(&mut small, &mut env, b"B", &[b'x'; 40]), ENOMEM);
        assert_eq!(small, vec![0u8; 20]);
    }

    #[test]
    fn a_name_with_an_equals_sign_is_refused() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        assert_eq!(set(&mut page, &mut env, b"A=B", b"1"), ENOMEM);
        assert_eq!(set(&mut page, &mut env, b"", b"1"), ENOMEM);
    }
}
