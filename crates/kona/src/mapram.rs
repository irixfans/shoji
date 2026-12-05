//! The map RAM test: every entry is written invalid with its index and must read back.
use crate::xg;
use kona_defs::hip::widget_config;
use mmio::{Io, Lane};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub index: u32,
    pub wrote: u32,
    pub read: u32,
}

/// Entry count from the widget classification word: the 3-bit size field shifted left by 15, 0 meaning 8.
pub const fn entries(config: u32) -> u32 {
    let n = widget_config::mapram_size::get(config);
    (if n == 0 { 8 } else { n }) << 15
}

/// The attach check: the first mismatch means the map RAM is not what we think, and the attach fails.
pub fn test<B: Io>(b: &mut B, base: u64, lane: Lane, entries: u32) -> Result<(), Mismatch> {
    for index in 0..entries {
        let pa = base + xg::MAP_RAM + 4 * index as u64;
        let wrote = xg::MAP_INVALID | index;
        lane.write32(b, pa, wrote);
        let read = lane.read32(b, pa);
        if read != wrote {
            return Err(Mismatch { index, wrote, read });
        }
    }
    Ok(())
}
