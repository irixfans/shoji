//! Which end of a pixel the red primary sits at, from a mode's colour masks.

/// The order GDI reads a pixel's primaries in; the `nt` glue maps it to `PRIMARY_ORDER_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryOrder {
    /// Red in the low bits (VPro's 0xff, 0xff00, 0xff0000).
    Abc,
    /// Red in the high bits, the DIB layout (0xff0000, 0xff00, 0xff).
    Cba,
}

/// ABC when red lies below blue; CBA otherwise, including the palettized modes whose masks are zero.
pub fn primary_order(red: u32, blue: u32) -> PrimaryOrder {
    if red != 0 && blue != 0 && red.trailing_zeros() < blue.trailing_zeros() {
        PrimaryOrder::Abc
    } else {
        PrimaryOrder::Cba
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_in_the_low_byte_is_abc() {
        assert_eq!(primary_order(0x0000ff, 0xff0000), PrimaryOrder::Abc);
    }

    #[test]
    fn red_in_the_high_byte_is_cba() {
        assert_eq!(primary_order(0xff0000, 0x0000ff), PrimaryOrder::Cba);
        assert_eq!(primary_order(0xf800, 0x001f), PrimaryOrder::Cba);
    }

    #[test]
    fn palettized_modes_keep_cba() {
        assert_eq!(primary_order(0, 0), PrimaryOrder::Cba);
    }
}
