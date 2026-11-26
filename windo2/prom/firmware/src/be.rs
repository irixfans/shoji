//! Words the PROM shares with the hardware and with SGI's own tables are big-endian. A little-endian CPU reaches the
//! same bytes at the same addresses, so it reverses each word it moves; on a big-endian CPU all of this is the identity.

/// True on the little-endian MIPS build, where memory the PROM shares in big-endian order needs reversing.
pub const LE_MIPS: bool = cfg!(all(target_arch = "mips", target_endian = "little"));

/// Reverse a word read from or written to big-endian bytes on a little-endian CPU; the identity on a
/// big-endian one. Out of line on the little-endian build: it is used at every access, and inline it
/// would not fit SGI's chunk layout.
pub trait Be: Sized {
    fn be(self) -> Self;
}

macro_rules! be_impl {
    ($($t:ty),*) => {$(
        impl Be for $t {
            #[cfg_attr(all(target_arch = "mips", target_endian = "little"), inline(never))]
            #[cfg_attr(not(all(target_arch = "mips", target_endian = "little")), inline(always))]
            fn be(self) -> Self {
                if cfg!(all(target_arch = "mips", target_endian = "little")) { self.swap_bytes() } else { self }
            }
        }
    )*};
}
be_impl!(u16, u32, u64);

/// Put a word a callee stored in the bus order into the CPU's own, in a cell on the stack.
#[inline(always)]
pub fn be_cell(x: &mut u32) {
    if cfg!(all(target_arch = "mips", target_endian = "little")) {
        *x = x.swap_bytes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_words_are_untouched() {
        assert_eq!(0x1234_5678u32.be(), 0x1234_5678);
        let mut cell = 7u32;
        be_cell(&mut cell);
        assert_eq!(cell, 7);
    }
}
