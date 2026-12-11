//! The IOC3 UART ports as the firmware tree lists them. This file is also compiled into the stage (`devarc/src/ip27.rs`,
//! `#[path]`), so the tree's nodes and the HAL's resource report are tested against one definition. It uses only `core` and `arcfw`.
use arcfw::tree::resource_list;

/// The UART registers from the IOC3's BAR0: port A is the console and debugger port, port B is `ioc3ser`'s.
pub const PORT_A: u32 = 0x2_0178;
pub const PORT_B: u32 = 0x2_0170;
/// The span of one port's byte registers.
pub const PORT_LEN: u32 = 8;
/// Bytes a node's resource list takes: the header, the port and the interrupt.
pub const NODE_BYTES: usize = 40;

/// The resource list of the SerialController node for the port at `offset` of a card whose BAR0 is at PCI address `bar0`: a
/// Port descriptor in memory space, then the Interrupt descriptor with the bus level `level` that `HalGetInterruptVector`
/// takes (the Bridge pin plus one). Unknown: the UART's clock, so none is listed. Returns the bytes used.
pub fn node_list(bar0: u32, offset: u32, level: u32, out: &mut [u8; NODE_BYTES]) -> usize {
    resource_list(out, &[(1, [bar0 + offset, 0, PORT_LEN]), (2, [level, level, 0])], &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_node_holds_a_memory_port_at_bar0_plus_the_offset_and_the_interrupt_level() {
        let mut b = [0u8; NODE_BYTES];
        assert_eq!(node_list(0x1000_0000, PORT_B, 4, &mut b), NODE_BYTES);
        let w: std::vec::Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        // version 1 revision 2, two descriptors; Port (1) device-exclusive (1), flags 0 (memory); start low and high, length;
        // then Interrupt (2) with level, vector and affinity
        assert_eq!(w[..6], [0x0002_0001, 2, 0x0000_0101, 0x1002_0170, 0, 8]);
        assert_eq!(w[6..], [0x0000_0102, 4, 4, 0]);
    }
}
