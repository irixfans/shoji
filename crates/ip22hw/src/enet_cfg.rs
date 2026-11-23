//! The adapter's resources from the list NDIS hands a miniport (an NT
//! `CM_PARTIAL_RESOURCE_LIST`); the driver asserts the offsets against the DDK's.

pub const HEADER: usize = 8;
pub const DESC: usize = 16;
pub const TYPE_INTERRUPT: u8 = 2;
pub const TYPE_MEMORY: u8 = 3;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;
/// The HPC3 channel window is 0x4000 long, the Seeq's 0x100.
const CHANNEL_WINDOW_MIN: u32 = 0x3000;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resources {
    /// HPC3 Ethernet channels: physical start, length.
    pub channels: Option<(u32, u32)>,
    /// Seeq registers.
    pub chip: Option<(u32, u32)>,
    /// Interrupt level and vector.
    pub irq: Option<(u32, u32)>,
    /// A 6-byte device-specific block: the station address.
    pub mac: Option<[u8; 6]>,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Walk the list. Anything malformed stops the walk and leaves what was found.
pub fn parse(list: &[u8]) -> Resources {
    let mut r = Resources::default();
    let count = u32_at(list, 4).unwrap_or(0) as usize;
    let mut at = HEADER;
    for _ in 0..count {
        let Some(d) = list.get(at..at + DESC) else { break };
        let mut extra = 0usize;
        match d[0] {
            TYPE_MEMORY => {
                // a 64-bit start; the HPC3 and Seeq sit below 4 GiB
                if let (Some(lo), Some(hi), Some(len)) = (u32_at(d, 4), u32_at(d, 8), u32_at(d, 12)) {
                    if hi == 0 {
                        let slot = if len >= CHANNEL_WINDOW_MIN { &mut r.channels } else { &mut r.chip };
                        slot.get_or_insert((lo, len));
                    }
                }
            }
            TYPE_INTERRUPT => {
                if let (Some(level), Some(vector)) = (u32_at(d, 4), u32_at(d, 8)) {
                    r.irq.get_or_insert((level, vector));
                }
            }
            TYPE_DEVICE_SPECIFIC => {
                extra = u32_at(d, 4).unwrap_or(0) as usize;
                if extra == 6 {
                    if let Some(m) = list.get(at + DESC..at + DESC + 6) {
                        r.mac.get_or_insert(m.try_into().unwrap());
                    }
                }
            }
            _ => {}
        }
        at += DESC + extra;
    }
    r
}
