//! The IOC3's two UARTs as the HAL reports and names them, so stock `Serial` leaves them alone and `ioc3ser` finds its port.
//! Addresses are bus addresses (BAR0 plus the port's offset): the values the stage's serial nodes carry.
use hal_common::resources::{Range, Space};
use ioc3::{uart::PORT_LEN, UART_A, UART_B};

/// INTERFACE_TYPE PCIBus, which is how a driver reaches the IOC3.
const PCI_BUS: u32 = 5;
/// The onboard Bridge is PCI bus 0.
const BUS: u32 = 0;

/// Both ports' register blocks, or none when BAR0 was never programmed. Raw and translated lists carry the same bus
/// addresses (hal-common's report), so which addresses stock `Serial`'s conflict test compares is unknown (design probe P).
pub fn ranges(bar0: u32) -> Option<[Range; 2]> {
    let port = |off: u64| Range { interface_type: PCI_BUS, bus_number: BUS, space: Space::PortMemory, start: u64::from(bar0) + off, length: PORT_LEN };
    (bar0 != 0).then(|| [port(UART_A), port(UART_B)])
}

/// The value for `KdComPortInUse`: port A, which the HAL drives as the debugger's port, once the debugger asks for it. It is
/// the node's own Port start, which `Serial` compares. Unknown whether the kernel reads it with no debugger attached.
pub fn debugger_port(bar0: u32, initialize: bool) -> Option<u32> {
    (initialize && bar0 != 0).then(|| bar0 + UART_A as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_common::resources::{build, list_words, MAX_RANGES};

    const BAR: u32 = 0x1000_0000;

    #[test]
    fn both_ports_are_reported_where_ioc3ser_claims_them() {
        let r = ranges(BAR).unwrap();
        // drivers/ioc3ser: PCI bus, bus 0, memory window at BAR0 + port, eight bytes
        assert_eq!((r[0].start, r[1].start), (0x1002_0178, 0x1002_0170));
        for p in r {
            assert_eq!((p.interface_type, p.bus_number, p.space, p.length), (5, 0, Space::PortMemory, 8));
        }
    }

    #[test]
    fn the_reported_list_is_two_memory_port_descriptors() {
        let mut w = [0u32; list_words(MAX_RANGES)];
        let n = build(&ranges(BAR).unwrap(), &mut w).unwrap();
        assert_eq!(n, 17);
        assert_eq!(w[0], 2);
        // Port descriptor, memory flag clear (CM_RESOURCE_PORT_MEMORY), start, length
        assert_eq!(&w[1..9], &[5, 0, 1, 1, 0x0000_0101, 0x1002_0178, 0, 8]);
        assert_eq!(&w[9..17], &[5, 0, 1, 1, 0x0000_0101, 0x1002_0170, 0, 8]);
    }

    #[test]
    fn an_unprogrammed_bar_reports_nothing() {
        assert!(ranges(0).is_none());
        assert_eq!(debugger_port(0, true), None);
    }

    #[test]
    fn the_debugger_port_is_a_and_only_once_the_debugger_initialises() {
        assert_eq!(debugger_port(BAR, true), Some(0x1002_0178));
        assert_eq!(debugger_port(BAR, false), None);
    }
}
