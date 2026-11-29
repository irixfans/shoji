//! A miniport's mode table. Each entry says why it is there, as the owner's mode ruling requires, and the boot mode is
//! always first, since `HwResetHw` returns to it on heads that change timing.

/// Where a mode comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// What the firmware left the board in.
    Prom,
    /// A published figure, named.
    Cited(&'static str),
    /// A video format file the user supplied, named.
    UserFile(&'static str),
}

/// One colour channel of a direct-colour mode: its width and its mask in the pixel. Palette modes use 8 bits and no mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub bits: u32,
    pub mask: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// The index `SET_CURRENT_MODE` takes; the table position.
    pub index: u32,
    pub width: u32,
    pub height: u32,
    /// Bytes a row.
    pub stride: u32,
    pub planes: u32,
    pub bits_per_pixel: u32,
    pub refresh_hz: u32,
    /// The tube's size, which GDI scales fonts by.
    pub width_mm: u32,
    pub height_mm: u32,
    pub red: Channel,
    pub green: Channel,
    pub blue: Channel,
    /// `VIDEO_MODE_*` attribute flags.
    pub flags: u32,
    pub source: Source,
}

/// What `QUERY_AVAIL_MODES` reports for one mode, field for field as `VIDEO_MODE_INFORMATION` after its `Length`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub mode_index: u32,
    pub vis_width: u32,
    pub vis_height: u32,
    pub stride: u32,
    pub planes: u32,
    pub bits_per_plane: u32,
    pub frequency: u32,
    pub x_mm: u32,
    pub y_mm: u32,
    pub red_bits: u32,
    pub green_bits: u32,
    pub blue_bits: u32,
    pub red_mask: u32,
    pub green_mask: u32,
    pub blue_mask: u32,
    pub attribute_flags: u32,
    pub bitmap_width: u32,
    pub bitmap_height: u32,
    pub driver_flags: u32,
}

impl Mode {
    /// The answer for this mode. The frame buffer bitmap is the visible screen; no driver-specific flags are set.
    pub const fn info(&self) -> Info {
        Info {
            mode_index: self.index,
            vis_width: self.width,
            vis_height: self.height,
            stride: self.stride,
            planes: self.planes,
            bits_per_plane: self.bits_per_pixel,
            frequency: self.refresh_hz,
            x_mm: self.width_mm,
            y_mm: self.height_mm,
            red_bits: self.red.bits,
            green_bits: self.green.bits,
            blue_bits: self.blue.bits,
            red_mask: self.red.mask,
            green_mask: self.green.mask,
            blue_mask: self.blue.mask,
            attribute_flags: self.flags,
            bitmap_width: self.width,
            bitmap_height: self.height,
            driver_flags: 0,
        }
    }
}

/// A table is usable when it is not empty and each entry's index is its position, so index 0 is the boot mode.
pub fn valid(modes: &[Mode]) -> bool {
    !modes.is_empty() && modes.iter().enumerate().all(|(i, m)| m.index as usize == i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(index: u32) -> Mode {
        let c = Channel { bits: 8, mask: 0 };
        Mode {
            index,
            width: 640,
            height: 480,
            stride: 640,
            planes: 1,
            bits_per_pixel: 8,
            refresh_hz: 60,
            width_mm: 320,
            height_mm: 240,
            red: c,
            green: c,
            blue: c,
            flags: 0,
            source: Source::Cited("a manual"),
        }
    }

    #[test]
    fn valid_wants_positions() {
        assert!(!valid(&[]));
        assert!(valid(&[mode(0), mode(1)]));
        assert!(!valid(&[mode(1), mode(0)]));
    }
}
