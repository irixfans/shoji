//! The text-mode frame the IMPACT, VPro and InfiniteReality miniports draw Setup's console into: a region at the top of RAM,
//! kept out of NT's free memory and named in the board's display node.
use arcfw::memdesc::FIRMWARE_PERMANENT;
use arcfw::stage::Layout;
use shadow_refresh::{Geometry, Reserve};
#[cfg(any(feature = "ip27", feature = "impact-gio", feature = "kona-display"))]
use shadow_refresh::Shadow;

/// The mode these boards come up in; each miniport refuses a frame that does not hold its own mode.
pub const GEOMETRY: Geometry = Geometry { width: 1280, height: 1024, bytes_per_pixel: 4 };

fn say(lo: u32, hi: u32) {
    arcfw::p!("text-mode frame at {:#x}, {} MiB kept\n", lo << 12, (hi - lo) >> 8);
}

/// The next frame, kept in `layout`; [`Shadow::NONE`] (the board gets no text-mode frame) when it does not fit or cannot be kept.
#[cfg(any(feature = "ip27", feature = "impact-gio", feature = "kona-display"))]
pub fn place(layout: &mut Layout, frames: &mut Reserve) -> Shadow {
    let before = frames.regions().len();
    let shadow = frames.take(GEOMETRY);
    match frames.regions().get(before) {
        Some(&(lo, hi)) if layout.keep((lo, hi, FIRMWARE_PERMANENT)) => {
            say(lo, hi);
            shadow
        }
        _ => Shadow::NONE,
    }
}

/// Keeps every frame `frames` handed out in `layout`; false when one cannot be kept.
#[cfg(any(feature = "ip30", all(feature = "ip35", feature = "vpro")))]
pub fn keep_all(layout: &mut Layout, frames: &Reserve) -> bool {
    frames.regions().iter().all(|&(lo, hi)| {
        say(lo, hi);
        layout.keep((lo, hi, FIRMWARE_PERMANENT))
    })
}
