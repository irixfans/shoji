//! The byte swaps and the Internet checksum of SGI's C library.

/// Ones-complement sum of `len` bytes at `buf`, added to `seed` and folded to 16 bits. A byte at
/// an odd address is the low half of its halfword, as in the big-endian loads the stock code makes.
pub fn libc_endian_cksum_fn_040edc(buf: *const u8, len: i32, seed: u32) -> u32 {
    if len == 0 {
        return seed;
    }
    let (mut p, mut left, mut sum) = (buf, len, seed);
    if p as usize & 1 != 0 {
        sum = sum.wrapping_add(u32::from(unsafe { *p }));
        p = unsafe { p.add(1) };
        left -= 1;
    }
    while left >= 2 {
        sum = sum.wrapping_add(u32::from(u16::from_be_bytes(unsafe { [*p, *p.add(1)] })));
        p = unsafe { p.add(2) };
        left -= 2;
    }
    if left != 0 {
        sum = sum.wrapping_add(u32::from(unsafe { *p }) << 8);
    }
    let sum = (sum & 0xffff).wrapping_add(sum >> 16);
    sum.wrapping_add(sum >> 16) & 0xffff
}

/// Swaps the two low bytes of `v`; the upper half of the result is zero.
pub fn libc_endian_cksum_fn_040f54(v: u32) -> u32 {
    (((v >> 8) & 0xff) | (v << 8)) & 0xffff
}

/// Reverses the four bytes of `v`.
pub fn libc_endian_cksum_fn_040f6c(v: u32) -> u32 {
    v.swap_bytes()
}

/// Reverses the bytes of each of `count` words at `words`, in place.
pub fn libc_endian_cksum_fn_040f94(words: *mut u32, count: u32) {
    for i in 0..count as usize {
        unsafe { words.add(i).write(words.add(i).read().swap_bytes()) };
    }
}

/// Swaps the bytes of each of `count` halfwords at `halves`, in place.
pub fn libc_endian_cksum_fn_040fdc(halves: *mut u16, count: u32) {
    for i in 0..count as usize {
        unsafe { halves.add(i).write(halves.add(i).read().swap_bytes()) };
    }
}

/// The address the caller returns to, handed back by a call that has no frame of its own.
#[cfg(target_arch = "mips")]
#[unsafe(naked)]
pub extern "C" fn caller_return_address() -> u32 {
    core::arch::naked_asm!(".set push", ".set noreorder", "jr $31", "move $2, $31", ".set pop");
}

/// The caller's stack pointer, handed back the same way.
#[cfg(target_arch = "mips")]
#[unsafe(naked)]
pub extern "C" fn caller_stack_pointer() -> u32 {
    core::arch::naked_asm!(".set push", ".set noreorder", "jr $31", "move $2, $29", ".set pop");
}

/// Raises a break exception with code 1 and the address of the text "quiet" in the first argument register.
#[cfg(target_arch = "mips")]
pub extern "C" fn break_quiet() {
    unsafe { core::arch::asm!("break 0, 1", in("$4") QUIET.as_ptr(), options(nostack)) }
}

#[cfg(target_arch = "mips")]
static QUIET: [u8; 6] = *b"quiet\0";

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers recorded from the stock routines under Unicorn (tests/record/monitor_stock.py).
    const STOCK: &str = include_str!("../tests/monitor_stock.txt");

    fn unhex(t: &str) -> Vec<u8> {
        if t == "-" {
            return Vec::new();
        }
        (0..t.len() / 2).map(|i| u8::from_str_radix(&t[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    fn records(kind: &str) -> impl Iterator<Item = Vec<&str>> + '_ {
        STOCK.lines().filter(move |l| l.split(' ').next() == Some(kind)).map(|l| l.split(' ').skip(1).collect())
    }

    #[test]
    fn checksum_matches_the_stock_routine() {
        #[repr(align(4))]
        struct Buf([u8; 64]);
        for r in records("cksum") {
            let (odd, data, seed) = (r[0] == "1", unhex(r[1]), u32::from_str_radix(r[2], 16).unwrap());
            let mut buf = Buf([0; 64]);
            buf.0[usize::from(odd)..usize::from(odd) + data.len()].copy_from_slice(&data);
            let got = libc_endian_cksum_fn_040edc(buf.0[usize::from(odd)..].as_ptr(), data.len() as i32, seed);
            assert_eq!(format!("{got:08x}"), r[4], "{r:?}");
        }
    }

    #[test]
    fn swaps_match_the_stock_routines() {
        for r in records("swap16") {
            assert_eq!(format!("{:08x}", libc_endian_cksum_fn_040f54(u32::from_str_radix(r[0], 16).unwrap())), r[2]);
        }
        for r in records("swap32") {
            assert_eq!(format!("{:08x}", libc_endian_cksum_fn_040f6c(u32::from_str_radix(r[0], 16).unwrap())), r[2]);
        }
        #[repr(align(4))]
        struct Buf([u8; 24]);
        for r in records("swap32array") {
            let mut buf = Buf(core::array::from_fn(|i| 0x11 + i as u8));
            libc_endian_cksum_fn_040f94(buf.0.as_mut_ptr().cast(), r[0].parse().unwrap());
            assert_eq!(buf.0.iter().map(|b| format!("{b:02x}")).collect::<String>(), r[2], "{r:?}");
        }
        for r in records("swap16array") {
            let mut buf = Buf(core::array::from_fn(|i| 0x11 + i as u8));
            libc_endian_cksum_fn_040fdc(buf.0.as_mut_ptr().cast(), r[0].parse().unwrap());
            assert_eq!(buf.0.iter().map(|b| format!("{b:02x}")).collect::<String>(), r[2], "{r:?}");
        }
    }
}
