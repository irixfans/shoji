//! The two modes gr2.sys offers, one per timing set: 1280x1024 at 8 bits, palette driven, 60 Hz or 72 Hz. Plain data over `port-core`.
use nt_bindings::videoport as vp;
use port_core::modes::{Channel, Mode, Source};

const fn mode(refresh_hz: u32) -> Mode {
    Mode {
        index: 0,
        width: 1280,
        height: 1024,
        stride: 1280,
        planes: 1,
        bits_per_pixel: 8,
        refresh_hz,
        // a 5:4 tube of about 17 inches
        width_mm: 320,
        height_mm: 256,
        red: Channel { bits: 8, mask: 0 },
        green: Channel { bits: 8, mask: 0 },
        blue: Channel { bits: 8, mask: 0 },
        flags: vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_PALETTE_DRIVEN | vp::VIDEO_MODE_MANAGED_PALETTE | vp::VIDEO_MODE_NO_OFF_SCREEN,
        source: Source::Prom,
    }
}

/// The 60 Hz set the kernel loads for every monitor code but 1 and 9.
pub static MODE_60: Mode = mode(60);
/// The 72 Hz set for monitor codes 1 and 9.
pub static MODE_72: Mode = mode(72);
