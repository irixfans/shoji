//! Interrupt tables and `HalGetInterruptVector` (design 4.2). The kernel dispatches on Cause
//! bits, so an IRQL is a property of the CPU line; INT3 collects its sources onto IP2 and IP3.
//! The sources, vectors and demultiplexers are `ip22hw::int3`.
use ip22hw::int3;

/// IRQL of Cause line IP0..IP7: software, INT3 local 0 and mappable, local 1, the two 8254
/// timers, bus error, Count/Compare. It must not decrease with the line number.
pub const LINE_IRQL: [u8; 8] = [1, 2, 3, 4, 5, 5, 6, 7];

pub fn irql_mask() -> [u8; 32] {
    hal_common::irql_mask(&LINE_IRQL)
}

pub fn irql_table() -> [u8; 9] {
    hal_common::irql_table(&LINE_IRQL)
}

/// `INTERFACE_TYPE::Internal`: every on-board chip and the Newport slot.
pub const INTERNAL: u32 = 0;

/// `HalGetInterruptVector`: the ARC (level, vector) pair of a node selects the INT3 source.
pub fn get_vector(interface: u32, level: u32, vector: u32) -> Option<(u32, u8)> {
    if interface != INTERNAL {
        return None;
    }
    int3::from_arc(level, vector).map(|(v, irql)| (v as u32, irql))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_irql_table_is_the_design_table() {
        assert_eq!(irql_table(), [0xff, 0xfe, 0xfc, 0xf8, 0xf0, 0xc0, 0x80, 0x00, 0x00]);
    }

    #[test]
    fn the_highest_pending_line_wins() {
        let m = irql_mask();
        // Cause IP7 -> 7, IP6 -> 6, IP3 -> 4, IP2 -> 3 (bits 15:12 are IP7..IP4, 11:8 are IP3..IP0)
        assert_eq!((m[0b1000], m[0b0100], m[16 + 0b0100], m[16 + 0b0010]), (7, 6, 3, 2));
        assert_eq!((m[16 + 0b1000], m[16 + 0b1100]), (4, 4));
        assert_eq!((m[0], m[16]), (0, 0));
    }

    #[test]
    fn a_device_node_selects_its_vector_and_irql() {
        assert_eq!(get_vector(INTERNAL, 0, 1), Some((0x21, 3)));
        assert_eq!(get_vector(INTERNAL, 2, 4), Some((0x34, 3)));
        assert_eq!(get_vector(INTERNAL, 1, 5), Some((0x2d, 4)));
        assert_eq!(get_vector(5, 0, 1), None, "no PCI");
        assert_eq!(get_vector(INTERNAL, 0, 7), None);
    }
}
