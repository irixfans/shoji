//! The modes newport.sys offers. Plain data over `port-core`, so the miniport's host test includes this file.
#![allow(dead_code)] // that test uses only `MODES`; the tests below run in it too
use newport::{Depth, HEIGHT, WIDTH};
use nt_bindings::videoport as vp;
use port_core::modes::{Channel, Mode, Source};

/// 1280x1024, 8 bits per pixel, colour index: the boot mode. The attached monitor's rate is the firmware's timing tables'
/// business, and the colour map takes 8 bits per channel, so GDI's palette goes in unshifted.
const CI8: Mode = Mode {
    index: 0,
    width: WIDTH,
    height: HEIGHT,
    stride: WIDTH,
    planes: 1,
    bits_per_pixel: Depth::Ci8.bits_per_pixel(),
    refresh_hz: 60,
    // a 5:4 tube of about 17 inches
    width_mm: 320,
    height_mm: 256,
    red: Channel { bits: 8, mask: 0 },
    green: Channel { bits: 8, mask: 0 },
    blue: Channel { bits: 8, mask: 0 },
    flags: vp::VIDEO_MODE_COLOR
        | vp::VIDEO_MODE_GRAPHICS
        | vp::VIDEO_MODE_PALETTE_DRIVEN
        | vp::VIDEO_MODE_MANAGED_PALETTE
        | vp::VIDEO_MODE_NO_OFF_SCREEN,
    source: Source::Prom,
};

/// The same screen in 24-bit RGB, a 32-bit word per pixel with red in the low byte as REX3's host pixel has it. Only a
/// board that reports 24 planes offers it; the timing is the same, the firmware's.
const RGB24: Mode = Mode {
    index: 1,
    stride: WIDTH * 4,
    bits_per_pixel: Depth::Rgb24.bits_per_pixel(),
    red: Channel { bits: 8, mask: Depth::Rgb24.masks()[0] },
    green: Channel { bits: 8, mask: Depth::Rgb24.masks()[1] },
    blue: Channel { bits: 8, mask: Depth::Rgb24.masks()[2] },
    flags: vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN,
    source: Source::Cited("newport repository platforms/newport: the XMAP9 24-bit RGB mode of a 24-plane board"),
    ..CI8
};

/// What every board offers.
pub static MODES: [Mode; 1] = [CI8];

/// What a board that reports 24 planes offers; the boot mode stays first.
pub static MODES_XL24: [Mode; 2] = [CI8, RGB24];

/// The table for a board.
pub fn table(xl24: bool) -> &'static [Mode] {
    if xl24 {
        &MODES_XL24
    } else {
        &MODES
    }
}

/// The table position of `depth`'s mode.
pub fn index_of(depth: Depth) -> u32 {
    match depth {
        Depth::Ci8 => 0,
        Depth::Rgb24 => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use port_core::modes::valid;

    #[test]
    fn a_board_without_24_planes_offers_the_boot_mode_alone_and_an_xl24_adds_rgb() {
        assert_eq!(table(false).len(), 1);
        assert_eq!(table(true).len(), 2);
        assert!(valid(&MODES) && valid(&MODES_XL24));
        assert_eq!(MODES_XL24[0], MODES[0], "the boot mode stays first and the same");
    }

    #[test]
    fn the_rgb_mode_is_a_32_bit_word_with_red_in_the_low_byte_and_no_palette() {
        let m = &MODES_XL24[1];
        assert_eq!((m.width, m.height, m.stride, m.bits_per_pixel, m.planes), (1280, 1024, 5120, 32, 1));
        assert_eq!((m.red.mask, m.green.mask, m.blue.mask), (0xff, 0xff00, 0xff_0000));
        assert_eq!((m.red.bits, m.green.bits, m.blue.bits), (8, 8, 8));
        assert_eq!(m.flags & (vp::VIDEO_MODE_PALETTE_DRIVEN | vp::VIDEO_MODE_MANAGED_PALETTE), 0);
        assert_ne!(m.flags & vp::VIDEO_MODE_COLOR, 0);
        assert_eq!(m.refresh_hz, MODES[0].refresh_hz);
    }

    #[test]
    fn each_depth_indexes_the_mode_that_has_its_bits_per_pixel() {
        for d in [Depth::Ci8, Depth::Rgb24] {
            assert_eq!(MODES_XL24[index_of(d) as usize].bits_per_pixel, d.bits_per_pixel());
        }
    }
}
