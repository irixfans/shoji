//! The one mode mgras.sys offers. Plain data over `port-core`.
use nt_bindings::videoport as vp;
use port_core::modes::{Channel, Mode, Source};

/// 1280x1024 at 32 bits, 60 Hz: the board's boot timing with window 0 switched to the RGB visual (design: the first mode).
/// The pixel word is the board's: red in bits 7:0, green 15:8, blue 23:16, so a push copies words and swaps no channel.
pub static MODES: [Mode; 1] = [Mode {
    index: 0,
    width: 1280,
    height: 1024,
    stride: 1280 * 4,
    planes: 1,
    bits_per_pixel: 32,
    refresh_hz: 60,
    // a 5:4 tube of about 17 inches
    width_mm: 320,
    height_mm: 256,
    red: Channel { bits: 8, mask: 0x0000_00ff },
    green: Channel { bits: 8, mask: 0x0000_ff00 },
    blue: Channel { bits: 8, mask: 0x00ff_0000 },
    flags: vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN,
    source: Source::Prom,
}];
