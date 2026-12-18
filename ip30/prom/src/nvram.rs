//! The Octane PROM's environment store in the DS1687's 242 battery-backed bytes, layout revision 7: the check the PROM makes and the
//! store it writes over one it rejects (chips `platforms/ip30/prom-environment.md`, "Integrity rule", "On a mismatch", "Worked example").

pub const LEN: usize = 242;

// The PROM build cannot place the compiler's panic helpers, `memcpy` or `memset`: nothing below indexes by a variable, copies a slice or
// fills one at once, and an image is never built by value.
const SUM: usize = 1;
const REV: usize = 2;
const REVISION: u8 = 7;
/// The first byte after the variables, flash counters and uptime: the first-stage PROM's flags and the free area start here.
const KEPT_FROM: usize = 121;

fn at(img: &[u8; LEN], i: usize) -> u8 {
    img.get(i).copied().unwrap_or(0)
}

/// Volatile, so the loops that call it stay loops.
fn set(img: &mut [u8; LEN], i: usize, v: u8) {
    if let Some(x) = img.get_mut(i) {
        // SAFETY: `x` is a live reference.
        unsafe { core::ptr::write_volatile(x, v) };
    }
}

/// The PROM's rule: seed 0xa5, then xor each byte from the revision to the end and rotate left one bit.
pub fn checksum(img: &[u8; LEN]) -> u8 {
    let mut s = 0xa5u8;
    for i in REV..LEN {
        s = (s ^ at(img, i)).rotate_left(1);
    }
    s
}

/// Revision 7 and a matching checksum. The PROM's tolerance for a crash in the middle of a CPU-mask update is not applied (unknown here
/// whether our flows can reach it); layouts 2 to 6 are not converted, so they count as invalid.
pub fn valid(img: &[u8; LEN]) -> bool {
    at(img, REV) == REVISION && at(img, SUM) == checksum(img)
}

/// The defaults the PROM writes, as (store offset, text). Every other variable is empty. Unknown: what follows each text's NUL in the real
/// store (it copies the field length from the default string's neighbourhood), so the fields here are NUL-filled; harmless to validity.
static DEFAULTS: [(usize, &[u8]); 9] = [
    (3, b"g"),
    (11, b"9600"),
    (19, b"0"),
    (20, b"Y"),
    (29, b"192.0.2.1"),
    (72, b"80"),
    (75, b"y"),
    (94, b"1"),
    (103, b"y"),
];
/// The CPU-disable word: magic 0xb21 in the top 12 bits, no processor masked.
const CPU_WORD: (usize, u8, u8) = (101, 0xb2, 0x10);

/// What the PROM does to a store it rejects: every variable back to its default, `passwd_key` too, the CPU-disable word reset, the flash
/// counters and uptime zero (the flash holds no header to count from), revision 7, and the checksum last. The diagnostics byte, the
/// first-stage flags and the free area are left as found.
pub fn reinitialise(img: &mut [u8; LEN]) {
    for i in REV..KEPT_FROM {
        set(img, i, 0);
    }
    for (off, text) in DEFAULTS.iter() {
        for (i, b) in text.iter().enumerate() {
            set(img, *off + i, *b);
        }
    }
    set(img, CPU_WORD.0, CPU_WORD.1);
    set(img, CPU_WORD.0 + 1, CPU_WORD.2);
    set(img, REV, REVISION);
    let sum = checksum(img);
    set(img, SUM, sum);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_store_is_reinitialised_to_the_pages_worked_example() {
        let mut img = [0u8; LEN];
        assert!(!valid(&img));
        reinitialise(&mut img);
        assert!(valid(&img));
        // the chips page: the blank store's checksum is 0x9e, and console set to d (g, NUL becomes d, NUL) makes it 0x1f
        assert_eq!(img[SUM], 0x9e);
        let nonzero: Vec<(usize, u8)> = img.iter().copied().enumerate().filter(|&(_, b)| b != 0).collect();
        assert_eq!(nonzero.iter().map(|&(o, _)| o).collect::<Vec<_>>(), [1, 2, 3, 11, 12, 13, 14, 19, 20, 29, 30, 31, 32, 33, 34, 35, 36, 37, 72, 73, 75, 94, 101, 102, 103]);
        img[3] = b'd';
        img[SUM] = checksum(&img);
        assert_eq!(img[SUM], 0x1f);
    }

    #[test]
    fn a_rejected_store_loses_every_variable_and_keeps_the_bytes_the_page_says_are_untouched() {
        let mut img = [0xeeu8; LEN];
        img[SUM] = 0;
        reinitialise(&mut img);
        assert!(valid(&img));
        assert_eq!(img[0], 0xee, "the diagnostics byte");
        assert!(img[KEPT_FROM..].iter().all(|&b| b == 0xee), "first-stage flags and the free area");
        assert!(img[55..72].iter().all(|&b| b == 0), "passwd_key is lost too");
        assert!(img[104..KEPT_FROM].iter().all(|&b| b == 0), "flash counters and uptime");
    }

    #[test]
    fn a_wrong_checksum_or_revision_is_invalid_and_an_old_layout_is_not_converted() {
        let mut img = [0u8; LEN];
        reinitialise(&mut img);
        let mut bad = img;
        bad[SUM] ^= 1;
        let mut old = img;
        old[REV] = 6;
        old[SUM] = checksum(&old);
        assert!(valid(&img) && !valid(&bad) && !valid(&old));
        assert!(!valid(&[0u8; LEN]) && !valid(&[0xffu8; LEN]));
    }
}
