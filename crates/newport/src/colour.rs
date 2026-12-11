//! REX3's colour and slope register formats (REX3 specification rev 1.0, pp. 20-22; newport `devices/rex3`).
//! The fields are fixed point with an overflow bit on top: COLORRED is o12.11, the other channels o8.11. Where each
//! field sits inside the 32-bit word is inferred (right-justified); the specification's "RGB red is o8.15" does not
//! line up with o8.11 in the text, so a red level in RGB mode is refused.

/// A colour register word for an integer level, fraction zero. `bits` is the integer width, 12 for COLORRED or 8 for
/// the others; None where the level does not fit.
pub const fn level(v: u16, bits: u32) -> Option<u32> {
    if v as u32 >> bits != 0 {
        return None;
    }
    Some((v as u32) << 11)
}

/// COLORRED holding a colour index (o12.11).
pub const fn red_index(v: u16) -> Option<u32> {
    level(v, 12)
}

/// COLORALPHA, COLORGRN or COLORBLUE (o8.11).
pub const fn channel(v: u8) -> u32 {
    (v as u32) << 11
}

/// COLORRED holding a red level in RGB mode. Unknown: the integer field's position there (o8.15 in the text), so none.
pub const fn red_rgb(_v: u8) -> Option<u32> {
    None
}

/// A slope as written: sign-magnitude, the sign at the top bit of the register's width (24 bits for SLOPERED, 20 for the
/// others). `value` is in 1/2048 steps; None where the magnitude does not fit.
pub const fn slope_write(value: i32, width: u32) -> Option<u32> {
    let mag = value.unsigned_abs();
    if mag >> (width - 1) != 0 {
        return None;
    }
    Some(mag | if value < 0 { 1 << (width - 1) } else { 0 })
}

/// A slope as read back: two's complement over the register's width (13.11 for SLOPERED, 9.11 for the others).
pub const fn slope_read(word: u32, width: u32) -> i32 {
    let shift = 32 - width;
    ((word << shift) as i32) >> shift
}

/// The factor a blend gives a level: (v + top bit) over 256, so full scale is exactly one.
pub const fn blend_factor(v: u8) -> u16 {
    v as u16 + (v >> 7) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_lands_above_the_eleven_fraction_bits_and_too_wide_a_one_is_refused() {
        assert_eq!(red_index(0xfff), Some(0xfff << 11));
        assert_eq!(red_index(0x1000), None);
        assert_eq!(channel(0xff), 0x7_f800);
        assert_eq!(level(0x100, 8), None);
    }

    #[test]
    fn red_in_rgb_mode_is_refused_until_its_integer_position_is_known() {
        assert_eq!(red_rgb(0x80), None);
    }

    #[test]
    fn a_slope_goes_out_as_sign_and_magnitude_and_comes_back_as_twos_complement() {
        assert_eq!(slope_write(5, 24), Some(5));
        assert_eq!(slope_write(-5, 24), Some(0x80_0005));
        assert_eq!(slope_write(1 << 23, 24), None);
        assert_eq!(slope_read(0x00_0005, 24), 5);
        assert_eq!(slope_read(0xff_fffb, 24), -5);
        assert_eq!(slope_read(0x0f_fffb, 20), -5);
    }

    #[test]
    fn a_blend_factor_reaches_one_at_full_scale() {
        assert_eq!(blend_factor(0), 0);
        assert_eq!(blend_factor(0x7f), 0x7f);
        assert_eq!(blend_factor(0x80), 0x81);
        assert_eq!(blend_factor(0xff), 256);
    }
}
