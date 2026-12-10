//! The MACE UARTs as the kernel sees them: the ranges the HAL reports as its own (so stock `serial.sys` finds them claimed)
//! and the physical address `KdComPortInUse` carries when the HAL's debugger port is on. Design: oem-driver-install, 3.1.
use hal_common::resources::{Range, Space};
use mace::dev::{UART1, UART2};
use mace::uart::PORT_LEN;

/// INTERFACE_TYPE Internal, the bus of the tree's "IP32-Internal Bus" adapter that lists the UARTs. Which interface type, bus
/// number and space stock Serial's conflict test needs to see is unknown (design probe P).
const INTERNAL: u32 = 0;

/// Both UARTs: UART 1 is the HAL's own console and debugger port, UART 2 is `maceser`'s.
pub fn uart_ranges() -> [Range; 2] {
    [UART1, UART2].map(|start| Range { interface_type: INTERNAL, bus_number: 0, space: Space::PortMemory, start, length: PORT_LEN })
}

/// What `KdComPortInUse` holds once the kernel debugger initialises the HAL's port: the UART `kd` drives, as its node's Port start.
pub fn debugger_port() -> u32 {
    UART1 as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_common::resources::{build, list_words, MAX_RANGES};

    #[test]
    fn both_uarts_are_reported_as_eight_registers_256_bytes_apart() {
        let r = uart_ranges();
        assert_eq!((r[0].start, r[1].start), (0x1f39_0000, 0x1f39_8000));
        assert!(r.iter().all(|x| x.length == 0x800 && x.space == Space::PortMemory));
    }

    #[test]
    fn the_list_is_two_full_descriptors_in_the_nodes_terms() {
        let mut w = [0u32; list_words(MAX_RANGES)];
        assert_eq!(build(&uart_ranges(), &mut w), Some(17));
        // Count 2; per range: Internal, bus 0, version 1 revision 0, one descriptor, Port memory exclusive, start, length
        assert_eq!(&w[..9], &[2, 0, 0, 1, 1, 0x0000_0101, 0x1f39_0000, 0, 0x800]);
        assert_eq!(&w[9..17], &[0, 0, 1, 1, 0x0000_0101, 0x1f39_8000, 0, 0x800]);
    }

    #[test]
    fn the_debugger_port_is_the_uart_kd_drives_and_is_a_reported_range() {
        assert_eq!(u64::from(debugger_port()), crate::kd::PORT);
        assert!(uart_ranges().iter().any(|r| r.start == u64::from(debugger_port())));
    }
}
