//! The adapter's resources from the list NDIS hands a miniport (an NT
//! `CM_PARTIAL_RESOURCE_LIST`); the driver asserts the offsets against the DDK's.

pub const HEADER: usize = 8;
pub const DESC: usize = 16;
pub const TYPE_INTERRUPT: u8 = 2;
pub const TYPE_MEMORY: u8 = 3;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;
/// What the Indy carries, used where its configuration tree has nothing: the HPC3 Ethernet channels
/// and the Seeq (HPC3 at 0x1fb80000), and local interrupt 0 bit 3 (HPC3 sheet, "Role").
pub const DEFAULT_CHANNELS: (u32, u32) = (0x1fb9_4000, 0x4000);
pub const DEFAULT_CHIP: (u32, u32) = (0x1fbd_4000, 0x100);
pub const DEFAULT_IRQ: (u32, u32) = (0, 3);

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

impl Resources {
    /// What NDIS gave, with each missing part taken from `node`.
    pub fn or(self, node: Resources) -> Resources {
        Resources {
            channels: self.channels.or(node.channels),
            chip: self.chip.or(node.chip),
            irq: self.irq.or(node.irq),
            mac: self.mac.or(node.mac),
        }
    }
}

/// A node's configuration data as `IoQueryDeviceDescription` gives it: a `CM_FULL_RESOURCE_DESCRIPTOR`, the
/// interface type and bus number (8 bytes) and then the partial list `parse` walks.
pub fn parse_full(data: &[u8]) -> Resources {
    parse(data.get(8..).unwrap_or(&[]))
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
            TYPE_DEVICE_SPECIFIC => extra = u32_at(d, 4).unwrap_or(0) as usize,
            _ => {}
        }
        at += DESC + extra;
    }
    // the station address block is the miniports' shared reading of the list
    r.mac = ndis_eth::addr::from_resource_list(list);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use hpc3::Layout;

    const HPC3: u32 = 0x1fb8_0000;

    #[test]
    fn the_defaults_are_where_the_register_layout_puts_the_windows() {
        assert_eq!(DEFAULT_CHANNELS.0, HPC3 + Layout::ENET.dma);
        assert_eq!(DEFAULT_CHIP.0, HPC3 + Layout::ENET.wd);
        // the transmit control register is the last one the channel window must reach
        assert!(DEFAULT_CHANNELS.1 >= 0x2000 + 0x1004 + 4);
        // register 7 at the lane, one register per word
        assert!(DEFAULT_CHIP.1 >= 7 * 4 + 1);
    }

    /// The node's `CM_FULL_RESOURCE_DESCRIPTOR`: interface and bus, then the list, 16-byte descriptors.
    fn node_data() -> [u8; 8 + 8 + 16 * 3 + 16 + 6] {
        let mut d = [0u8; 8 + 8 + 16 * 3 + 16 + 6];
        let mut put = |at: usize, words: &[u32]| {
            for (i, w) in words.iter().enumerate() {
                d[at + 4 * i..at + 4 * i + 4].copy_from_slice(&w.to_le_bytes());
            }
        };
        put(8, &[0x0002_0001, 4]);
        put(16, &[u32::from(TYPE_MEMORY), 0x1fbd_4000, 0, 0x100]);
        put(32, &[u32::from(TYPE_MEMORY), 0x1fb9_4000, 0, 0x4000]);
        put(48, &[u32::from(TYPE_INTERRUPT), 0, 3, 0]);
        put(64, &[u32::from(TYPE_DEVICE_SPECIFIC), 6, 0, 0]);
        d[80..].copy_from_slice(&[8, 0, 0x69, 1, 2, 3]);
        d
    }

    #[test]
    fn the_node_data_has_the_interface_and_bus_before_the_list_and_gives_the_station_address() {
        let r = parse_full(&node_data());
        assert_eq!(r.mac, Some([8, 0, 0x69, 1, 2, 3]));
        assert_eq!((r.channels, r.chip, r.irq), (Some((0x1fb9_4000, 0x4000)), Some((0x1fbd_4000, 0x100)), Some((0, 3))));
        assert_eq!(parse_full(&[0; 4]), Resources::default());
    }

    #[test]
    fn what_ndis_lacks_comes_from_the_node_and_what_it_has_wins() {
        let ndis = Resources { irq: Some((1, 9)), ..Resources::default() };
        let r = ndis.or(parse_full(&node_data()));
        assert_eq!(r.irq, Some((1, 9)));
        assert_eq!(r.mac, Some([8, 0, 0x69, 1, 2, 3]));
        assert_eq!(r.chip, Some((0x1fbd_4000, 0x100)));
    }

    #[test]
    fn the_default_interrupt_is_local_0_bit_3() {
        assert_eq!(DEFAULT_IRQ, (0, 3));
    }
}
