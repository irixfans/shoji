//! The display node's configuration data, as the video port hands it to the
//! miniport: a full resource descriptor (interface type, bus number, then a
//! `CM_PARTIAL_RESOURCE_LIST`) whose device-specific block is the firmware's.

/// The layout of an NT `CM_PARTIAL_RESOURCE_LIST` and its descriptors; the driver asserts these
/// against the DDK's.
pub const HEADER: usize = 8;
pub const DESC: usize = 16;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;

/// Interface type and bus number precede the resource list.
pub const FULL_PREFIX: usize = 8;
/// Version of the device-specific block this parser reads.
pub const VERSION: u32 = 1;
/// Words in a version 1 block; a tenth, the board kind, is optional.
const WORDS: usize = 9;

#[derive(Debug, PartialEq, Eq)]
pub struct DisplayConfig {
    pub rex3_base: u32,
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
    pub bitplanes: u32,
    /// The XMAP9 mode-register word the firmware left in use.
    pub xmap_mode: u32,
    /// Physical base and length of the firmware's reserved shadow memory; 0 if none.
    pub shadow_base: u32,
    pub shadow_size: u32,
    /// The firmware says this is an Indigo2 (an optional tenth word of 1); its absence means an Indy.
    pub indigo2: bool,
}

fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())
}

/// Find the first device-specific block that is a version 1 display block.
/// Anything malformed stops the walk.
pub fn parse(full: &[u8]) -> Option<DisplayConfig> {
    parse_list(full.get(FULL_PREFIX..)?)
}

/// The same from the bare resource list, as the loader block holds it.
pub fn parse_list(list: &[u8]) -> Option<DisplayConfig> {
    let count = u32::from_le_bytes(list.get(4..8)?.try_into().ok()?) as usize;
    let mut at = HEADER;
    for _ in 0..count {
        let d = list.get(at..at + DESC)?;
        let mut extra = 0usize;
        if d[0] == TYPE_DEVICE_SPECIFIC {
            extra = u32::from_le_bytes(d[4..8].try_into().ok()?) as usize;
            let data = list.get(at + DESC..at + DESC + extra)?;
            if data.len() >= WORDS * 4 && word(data, 0) == VERSION {
                return Some(DisplayConfig {
                    rex3_base: word(data, 1),
                    width: word(data, 2),
                    height: word(data, 3),
                    bits_per_pixel: word(data, 4),
                    bitplanes: word(data, 5),
                    xmap_mode: word(data, 6),
                    shadow_base: word(data, 7),
                    shadow_size: word(data, 8),
                    indigo2: data.len() >= (WORDS + 1) * 4 && word(data, 9) == 1,
                });
            }
        }
        at += DESC + extra;
    }
    None
}
