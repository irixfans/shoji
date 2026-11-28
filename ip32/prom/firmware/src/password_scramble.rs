//! How the PROM password is stored: the typed text (at most 8 characters) exclusive-or'ed with a
//! fixed 8-byte key, each result byte written as two letters, one per nibble.

// 0x8105b56c, 0x8105b580
const NIBBLE_LETTERS: &[u8; 16] = b"cafebabedeadbeef";
const KEY: &[u8; 8] = b"#!$%^&*@";

/// The characters of a typed password that count.
const TYPED_LENGTH: usize = 8;
/// The stored form: 16 letters and the terminating zero.
pub const STORED_SIZE: usize = 17;

/// Scramble the NUL-terminated `typed` text into `out`, which gets 16 letters and a zero. Each
/// nibble is added to the letter table's entry at its own position, as in the stock routine.
pub fn scramble(typed: *const u8, out: *mut u8) {
    let mut text = [0u8; TYPED_LENGTH + 1];
    let mut n = 0;
    loop {
        let c = unsafe { *typed.add(n) };
        n += 1;
        if c == 0 {
            break;
        }
        text[n - 1] = c;
        if n >= TYPED_LENGTH {
            break;
        }
    }
    let mut mixed = [0u8; TYPED_LENGTH];
    for i in 0..TYPED_LENGTH {
        mixed[i] = KEY[i] ^ text[i];
    }
    for i in 0..STORED_SIZE {
        unsafe { *out.add(i) = 0 };
    }
    for (i, byte) in mixed.into_iter().enumerate() {
        unsafe {
            *out.add(2 * i) = (byte >> 4).wrapping_add(NIBBLE_LETTERS[2 * i]);
            *out.add(2 * i + 1) = (byte & 0xf).wrapping_add(NIBBLE_LETTERS[2 * i + 1]);
        }
    }
}

/// Whether `stored` is NOT a stored password: 16 lower-case letters then the zero. Returns 1 when
/// it is not one, 0 when it is.
pub fn not_a_stored_password(stored: *const u8) -> u32 {
    for i in 0..STORED_SIZE - 1 {
        let c = unsafe { *stored.add(i) };
        if !(b'a'..=b'z').contains(&c) {
            return 1;
        }
    }
    u32::from(unsafe { *stored.add(STORED_SIZE - 1) } != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = include_str!("../tests/password_stock.txt");

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn scrambling_matches_the_stock_routine() {
        for line in STOCK.lines().filter(|l| l.starts_with("scramble ")) {
            let f: Vec<&str> = line.split(' ').collect();
            let typed = [unhex(f[1]), vec![0]].concat();
            let mut out = [0xaau8; 24];
            scramble(typed.as_ptr(), out.as_mut_ptr());
            assert_eq!(out[..STORED_SIZE], unhex(f[2])[..], "{line}");
            assert!(out[STORED_SIZE..].iter().all(|b| *b == 0xaa));
        }
    }

    #[test]
    fn the_format_check_matches_the_stock_routine() {
        for line in STOCK.lines().filter(|l| l.starts_with("format ")) {
            let f: Vec<&str> = line.split(' ').collect();
            assert_eq!(not_a_stored_password(unhex(f[1]).as_ptr()), f[2].parse::<u32>().unwrap(), "{line}");
        }
    }
}
