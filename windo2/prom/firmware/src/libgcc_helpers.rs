//! The compiler's 64-bit shift, multiply and divide helpers as SGI's compiler
//! left them; the stock code passes a value as a pair of words, high first.
//! Several stock names are wrong (a divide named for a remainder): the doc
//! lines say what each does. Quotient and remainder equal the true ones for
//! every nonzero divisor (checked against the stock routines), so the paths
//! use plain division; `divmod_64_shift_subtract` is the literal loop.

/// Leading zero bits of `v`; 0 for 0 (not 64).
pub fn count_leading_zeros_64(v: u64) -> u32 {
    if v == 0 { 0 } else { v.leading_zeros() }
}

/// The shift count is its low six bits.
pub fn shift_left_64(v: u64, count: u32) -> u64 {
    v << (count & 63)
}

pub fn shift_right_64(v: u64, count: u32) -> u64 {
    v >> (count & 63)
}

/// Arithmetic shift right (the stock name says divide).
pub fn divide_64(v: i64, count: u32) -> i64 {
    v >> (count & 63)
}

/// `a * b` modulo 2^64.
pub fn mul_64(a: u64, b: u64) -> u64 {
    a.wrapping_mul(b)
}

/// Restoring division by shifting the divisor up to the dividend's width:
/// (quotient, remainder). The general path of every divide below.
pub fn divmod_64_shift_subtract(num: u64, den: u64) -> (u64, u64) {
    let shift = count_leading_zeros_64(den) as i32 - count_leading_zeros_64(num) as i32;
    let (mut num, mut den, mut quot) = (num, den, 0u64);
    if shift > 0 {
        den = shift_left_64(den, shift as u32);
    }
    let mut left = shift;
    while left >= 0 {
        quot = shift_left_64(quot, 1);
        if num >= den {
            num = num.wrapping_sub(den);
            quot |= 1;
        }
        den = shift_right_64(den, 1);
        left -= 1;
    }
    (quot, num)
}

/// (quotient, remainder) for a divisor under 65536, or both operands under
/// 2^32. A larger divisor above the dividend gives (0, dividend); anything
/// else traps in the stock code and stops here.
pub fn divmod_64_unsigned_core(num: u64, den: u64) -> (u64, u64) {
    let fits = den >> 32 == 0 && (num >> 32 == 0 || den >> 16 == 0);
    if !fits {
        if den > num {
            return (0, num);
        }
        trap();
    }
    if den == 0 {
        trap();
    }
    (num / den, num % den)
}

/// Division for operands up to 2^53 through double-precision steps in the
/// stock code. Returns (quotient, remainder).
pub fn divmod_64_fp_helper(num: u64, den: u64) -> (u64, u64) {
    if den > num {
        return (0, num);
    }
    if den == 0 {
        trap();
    }
    (num / den, num % den)
}

fn trap() -> ! {
    #[cfg(target_arch = "mips")]
    crate::unreached("64-bit divide by zero");
    #[cfg(not(target_arch = "mips"))]
    panic!("64-bit divide by zero");
}

fn unsigned_divmod(num: u64, den: u64) -> (u64, u64) {
    if den >> 16 == 0 {
        divmod_64_unsigned_core(num, den)
    } else if num <= 1 << 53 && den <= 1 << 53 {
        divmod_64_fp_helper(num, den)
    } else {
        divmod_64_shift_subtract(num, den)
    }
}

/// Signed quotient (rounds toward zero).
pub fn divide_64_signed(num: i64, den: i64) -> i64 {
    let negate = (num < 0) != (den < 0);
    let (q, _) = unsigned_divmod(num.unsigned_abs(), den.unsigned_abs());
    if negate { (q as i64).wrapping_neg() } else { q as i64 }
}

/// Unsigned quotient (the stock name says signed remainder).
pub fn remainder_64_signed(num: u64, den: u64) -> u64 {
    unsigned_divmod(num, den).0
}

/// Signed remainder, with the dividend's sign (the stock name says unsigned divide).
pub fn divide_64_unsigned(num: i64, den: i64) -> i64 {
    let (_, r) = unsigned_divmod(num.unsigned_abs(), den.unsigned_abs());
    if num < 0 { (r as i64).wrapping_neg() } else { r as i64 }
}

/// Unsigned remainder.
pub fn remainder_64_unsigned(num: u64, den: u64) -> u64 {
    unsigned_divmod(num, den).1
}

/// Signed remainder moved to the divisor's sign, which also turns a zero
/// remainder into the divisor when that is negative (the stock quirk).
pub fn divide_64_unsigned_wrapper(num: i64, den: i64) -> i64 {
    let r = divide_64_unsigned(num, den);
    if (r < 0) != (den < 0) { r.wrapping_add(den) } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libc_string_mem::ram::imp::{poke, run_vectors};

    const VECTORS: &str = include_str!("../tests/vectors/libgcc_helpers.vec");

    fn pair(a: &[u32]) -> u64 {
        (a[0] as u64) << 32 | a[1] as u64
    }

    fn out(v: u64) -> (u32, u32) {
        ((v >> 32) as u32, v as u32)
    }

    fn dispatch(name: &str, a: &[u32]) -> (u32, u32) {
        let store_pair = |(q, r): (u64, u64)| {
            poke(a[0], &q.to_be_bytes());
            poke(a[1], &r.to_be_bytes());
            (0, 0)
        };
        match name {
            "count_leading_zeros_64" => (count_leading_zeros_64(pair(a)), 0),
            "shift_left_64" => out(shift_left_64(pair(a), a[3])),
            "shift_right_64" => out(shift_right_64(pair(a), a[3])),
            "divide_64" => out(divide_64(pair(a) as i64, a[3]) as u64),
            "mul_64" => out(mul_64(pair(a), pair(&a[2..]))),
            "divide_64_signed" => out(divide_64_signed(pair(a) as i64, pair(&a[2..]) as i64) as u64),
            "remainder_64_signed" => out(remainder_64_signed(pair(a), pair(&a[2..]))),
            "divide_64_unsigned" => out(divide_64_unsigned(pair(a) as i64, pair(&a[2..]) as i64) as u64),
            "remainder_64_unsigned" => out(remainder_64_unsigned(pair(a), pair(&a[2..]))),
            "divide_64_unsigned_wrapper" => out(divide_64_unsigned_wrapper(pair(a) as i64, pair(&a[2..]) as i64) as u64),
            "divmod_64_shift_subtract" => store_pair(divmod_64_shift_subtract(pair(&a[2..]), pair(&a[4..]))),
            "divmod_64_unsigned_core" => store_pair(divmod_64_unsigned_core(pair(&a[2..]), pair(&a[4..]))),
            other => panic!("{other}"),
        }
    }

    #[test]
    fn matches_the_stock_routines() {
        assert!(run_vectors(VECTORS, &mut dispatch) > 50);
    }
}
