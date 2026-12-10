//! The CM_RESOURCE_LIST a HAL reports with `IoReportHalResourceUsage`, built as words so the
//! layout is testable on the host. The caller picks the interface type, bus number and space for
//! each range: which values stock `Serial`'s conflict test sees is unknown (design probe P).

/// Where a range lives, as the descriptor says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// CmResourceTypeMemory.
    Memory,
    /// CmResourceTypePort, I/O space (CM_RESOURCE_PORT_IO).
    PortIo,
    /// CmResourceTypePort, memory-mapped (CM_RESOURCE_PORT_MEMORY).
    PortMemory,
}

/// One range the HAL owns, such as a UART's register block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    /// INTERFACE_TYPE value for the full descriptor.
    pub interface_type: u32,
    pub bus_number: u32,
    pub space: Space,
    pub start: u64,
    pub length: u32,
}

/// Most ranges a HAL reports; the lists are built on the stack.
pub const MAX_RANGES: usize = 8;

/// Words for the list's Count and, per range, a full descriptor holding one partial descriptor.
pub const fn list_words(ranges: usize) -> usize {
    1 + 8 * ranges
}

const TYPE_PORT: u32 = 1;
const TYPE_MEMORY: u32 = 3;
const SHARE_DEVICE_EXCLUSIVE: u32 = 1;
const PORT_MEMORY: u32 = 0;
const PORT_IO: u32 = 1;
const MEMORY_READ_WRITE: u32 = 0;

/// Writes the list into `out` and returns the words used, or `None` when `out` is too small.
/// Each range is its own full descriptor (InterfaceType, BusNumber, Version 1 Revision 0, Count 1,
/// then the 16-byte partial descriptor: type, share and flags, 64-bit start, length).
pub fn build(ranges: &[Range], out: &mut [u32]) -> Option<usize> {
    let n = list_words(ranges.len());
    let out = out.get_mut(..n)?;
    out[0] = ranges.len() as u32;
    for (r, w) in ranges.iter().zip(out[1..].chunks_exact_mut(8)) {
        let (ty, flags) = match r.space {
            Space::Memory => (TYPE_MEMORY, MEMORY_READ_WRITE),
            Space::PortIo => (TYPE_PORT, PORT_IO),
            Space::PortMemory => (TYPE_PORT, PORT_MEMORY),
        };
        w.copy_from_slice(&[
            r.interface_type,
            r.bus_number,
            0x0001,
            1,
            ty | SHARE_DEVICE_EXCLUSIVE << 8 | flags << 16,
            r.start as u32,
            (r.start >> 32) as u32,
            r.length,
        ]);
    }
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_ranges_is_the_empty_list() {
        let mut w = [0xffff_ffffu32; 4];
        assert_eq!(build(&[], &mut w), Some(1));
        assert_eq!(w[0], 0);
    }

    #[test]
    fn each_range_is_a_full_descriptor_with_one_partial() {
        let ranges = [
            Range { interface_type: 5, bus_number: 2, space: Space::PortMemory, start: 0x1_9f40_0178, length: 8 },
            Range { interface_type: 1, bus_number: 0, space: Space::PortIo, start: 0x3f8, length: 8 },
            Range { interface_type: 0, bus_number: 0, space: Space::Memory, start: 0x1fb9_0000, length: 0x100 },
        ];
        let mut w = [0u32; list_words(MAX_RANGES)];
        let n = build(&ranges, &mut w).unwrap();
        assert_eq!(n, 25);
        assert_eq!(w[0], 3);
        // Interface, bus, Version/Revision, Count, type|share|flags, start low, start high, length.
        assert_eq!(&w[1..9], &[5, 2, 1, 1, 0x0000_0101, 0x9f40_0178, 1, 8]);
        assert_eq!(&w[9..17], &[1, 0, 1, 1, 0x0001_0101, 0x3f8, 0, 8]);
        assert_eq!(&w[17..25], &[0, 0, 1, 1, 0x0000_0103, 0x1fb9_0000, 0, 0x100]);
    }

    #[test]
    fn a_buffer_too_small_for_the_list_is_refused() {
        let r = Range { interface_type: 5, bus_number: 0, space: Space::Memory, start: 0, length: 1 };
        assert_eq!(build(&[r, r], &mut [0u32; 16]), None);
        assert_eq!(build(&[r, r], &mut [0u32; 17]), Some(17));
    }
}
