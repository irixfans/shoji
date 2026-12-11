use super::*;

#[test]
fn the_ports_are_the_two_channels_each_claiming_its_own_range() {
    let nodes: std::vec::Vec<_> = (0..Scc::PORTS).map(|p| unsafe { Scc::locate(p).unwrap() }).collect();
    assert_eq!((nodes[0].start, nodes[1].start), (0x1fbd_9830, 0x1fbd_9838));
    assert!(nodes.iter().all(|n| n.len == 8 && n.memory && n.interface == INTERNAL));
    assert!(nodes[0].start + nodes[0].len as u64 <= nodes[1].start, "ranges do not overlap");
}

#[test]
fn the_transmit_buffer_is_one_character_deep() {
    assert_eq!(Scc::TX_DEPTH, 1);
}

#[test]
fn the_install_file_makes_a_system_start_service_in_group_base_for_this_file() {
    let inf = include_str!("../oemsetup.inf");
    for line in [
        "Signature = \"$Windows NT$\"",
        "AddService = sccser, 0x00000002, Scc.Service",
        "ServiceType    = 1",
        "StartType      = 1",
        "ErrorControl   = 1",
        "ServiceBinary  = %12%\\sccser.sys",
        "LoadOrderGroup = Base",
        "sccser.sys = 1",
    ] {
        assert!(inf.lines().any(|l| l.trim() == line), "missing {line:?}");
    }
    // the stock service is left alone unless the optional section is asked for
    let default = inf.split("[DisableStockSerial]").next().unwrap();
    assert!(!default.contains("Services\\Serial"));
}

#[test]
fn the_baud_clock_is_the_3_672_mhz_the_prom_and_irix_use_whatever_the_ioc2_selects() {
    scc::init(BAUD_CLOCK_HZ);
    assert_eq!(BAUD_CLOCK_HZ, 3_672_000);
    assert_eq!(Scc::divisor(9600), Some(10));
    assert_eq!(Scc::divisor(38_400), Some(1));
    assert_eq!(Scc::divisor(115_200), None, "3.672 MHz cannot make it");
}

#[test]
fn the_receiver_interrupts_and_the_tree_gives_the_vector() {
    assert!(Scc::INTERRUPTS);
    assert!(unsafe { Scc::locate(0).unwrap() }.irq.is_none(), "an interrupt comes from the firmware node, never from here");
}
