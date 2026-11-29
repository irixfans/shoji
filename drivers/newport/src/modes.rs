//! The one mode newport.sys offers. Plain data over `port-core`, so the miniport's host test includes this file.
use newport::{HEIGHT, WIDTH};
use nt_bindings::videoport as vp;
use port_core::modes::{Channel, Mode, Source};

/// The only mode: 1280x1024, 8 bits per pixel, colour index. The attached monitor's rate is the firmware's timing tables'
/// business, and the colour map takes 8 bits per channel, so GDI's palette goes in unshifted.
pub static MODES: [Mode; 1] = [Mode {
    index: 0,
    width: WIDTH,
    height: HEIGHT,
    stride: WIDTH,
    planes: 1,
    bits_per_pixel: 8,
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
}];
