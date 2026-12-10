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
