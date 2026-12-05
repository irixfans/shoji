//! The one mode kona.sys offers. Plain data over `port-core`.
use nt_bindings::videoport as vp;
use port_core::modes::{Channel, Mode, Source};

/// 1280x1024 at 32 bits, 60 Hz: the pipe's built-in fallback format (the stored combination's absence on the model). The
/// pixel word is NT's `0x00RRGGBB`, which the head sends as it is.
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
    red: Channel { bits: 8, mask: 0x00ff_0000 },
    green: Channel { bits: 8, mask: 0x0000_ff00 },
    blue: Channel { bits: 8, mask: 0x0000_00ff },
    flags: vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN,
    source: Source::Prom,
}];
