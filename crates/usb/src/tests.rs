use crate::sim::{Dev, Logical, Node, Topology};
use crate::*;
use std::vec::Vec;

fn powered_root(ports: usize) -> Topology {
    Topology::new(ports)
}

#[test]
fn a_keyboard_on_a_root_port_is_addressed_and_configured() {
    let mut topo = powered_root(2);
    topo.plug(0, Node::keyboard());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 1);
    let d = bus.devices().next().unwrap();
    assert_eq!((d.addr, d.parent, d.port, d.speed), (1, 0, 1, Speed::Low));
    assert_eq!(d.desc.max_packet0, 8);
    assert_eq!(d.config.value, 1);
    let itf = d.config.interfaces()[0];
    assert_eq!((itf.class, itf.subclass, itf.protocol), (3, 1, 1));
    assert_eq!(itf.endpoints()[0].address, 0x81);
    assert_eq!(hc.topo.root[0].node.as_ref().unwrap().config, 1, "SET_CONFIGURATION reached the device");
    assert_eq!(hc.topo.root[0].node.as_ref().unwrap().addr, 1);
}

#[test]
fn an_empty_port_is_skipped_and_both_ports_are_walked() {
    let mut topo = powered_root(2);
    topo.plug(1, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 1);
    assert_eq!(bus.devices().next().unwrap().port, 2);

    let mut topo = powered_root(2);
    topo.plug(0, Node::keyboard());
    topo.plug(1, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 2);
    let addrs: Vec<u8> = bus.devices().map(|d| d.addr).collect();
    assert_eq!(addrs, [1, 2]);
}

#[test]
fn the_ports_are_powered_and_given_the_power_good_time_before_the_walk() {
    let mut topo = powered_root(2);
    topo.plug(0, Node::keyboard());
    let mut hc = Logical::new(topo);
    Bus::new().scan_root(&mut hc);
    assert!(hc.topo.root.iter().all(|p| p.powered));
    assert!(hc.us >= 20_000 + 100_000, "power good, then the 100 ms debounce");
}

#[test]
fn devices_behind_an_external_hub_are_found() {
    let mut hub = Node::hub(4);
    let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
    ports[0].node = Some(Node::keyboard());
    ports[0].conn_change = true;
    ports[2].node = Some(Node::mouse());
    ports[2].conn_change = true;
    let mut topo = powered_root(2);
    topo.plug(0, hub);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 3);
    let v: Vec<(u8, u8, u8)> = bus.devices().map(|d| (d.addr, d.parent, d.port)).collect();
    assert_eq!(v, [(1, 0, 1), (2, 1, 1), (3, 1, 3)]);
    assert!(bus.devices().next().unwrap().is_hub());
    assert_eq!(bus.devices().next().unwrap().hub_ports, 4);
}

#[test]
fn a_hub_inside_a_hub_is_walked() {
    let mut inner = Node::hub(2);
    let Dev::Hub(ports) = &mut inner.dev else { unreachable!() };
    ports[1].node = Some(Node::keyboard());
    let mut outer = Node::hub(2);
    let Dev::Hub(ports) = &mut outer.dev else { unreachable!() };
    ports[0].node = Some(inner);
    let mut topo = powered_root(1);
    topo.plug(0, outer);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 3);
    assert_eq!(bus.devices().last().unwrap().parent, 2);
}

#[test]
fn an_unreadable_descriptor_leaves_that_port_alone_and_the_next_one_works() {
    struct Failing(Logical);
    impl HostController for Failing {
        fn stall_us(&mut self, us: u32) { self.0.stall_us(us) }
        fn frame_number(&mut self) -> u16 { self.0.frame_number() }
        fn root_ports(&mut self) -> u8 { self.0.root_ports() }
        fn root_port_status(&mut self, p: u8) -> PortStatus { self.0.root_port_status(p) }
        fn root_port_power(&mut self, p: u8, on: bool) { self.0.root_port_power(p, on) }
        fn root_port_clear_changes(&mut self, p: u8) { self.0.root_port_clear_changes(p) }
        fn root_port_reset(&mut self, p: u8) -> Result<Speed, Error> { self.0.root_port_reset(p) }
        fn root_power_good_ms(&mut self) -> u32 { 1 }
        fn control(&mut self, t: Target, s: &Setup, d: &mut [u8]) -> Result<usize, Error> {
            // the first device stalls its first descriptor request, whoever asks
            if t.addr == 0 && s.request == 6 && self.0.topo.root[0].enabled && self.0.topo.root[1].node.is_some() && !self.0.topo.root[1].enabled {
                return Err(Error::Stall);
            }
            self.0.control(t, s, d)
        }
        fn open_interrupt(&mut self, t: Target, i: u8) -> Result<PipeId, Error> { self.0.open_interrupt(t, i) }
        fn poll_interrupt(&mut self, p: PipeId, b: &mut [u8]) -> Poll { self.0.poll_interrupt(p, b) }
        fn close_pipe(&mut self, p: PipeId) { self.0.close_pipe(p) }
    }
    let mut topo = powered_root(2);
    topo.plug(0, Node::keyboard());
    topo.plug(1, Node::mouse());
    let mut hc = Failing(Logical::new(topo));
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 1);
    assert_eq!(bus.devices().next().unwrap().port, 2);
}

#[test]
fn the_setup_packet_is_little_endian_on_the_wire() {
    let s = Setup::get_descriptor(2, 0, 0x1234);
    assert_eq!(s.to_bytes(), [0x80, 6, 0, 2, 0, 0, 0x34, 0x12]);
    assert_eq!(Setup::from_bytes(&s.to_bytes()), s);
    assert_eq!(Setup::hid_set_idle(1, 0).to_bytes(), [0x21, 0x0a, 0, 0, 1, 0, 0, 0]);
    assert_eq!(Setup::hid_set_report(1, 2, 0, 1).to_bytes(), [0x21, 0x09, 0, 2, 1, 0, 1, 0], "output report, no report id");
    assert_eq!(Setup::set_port_feature(3, 8).to_bytes(), [0x23, 3, 8, 0, 3, 0, 0, 0]);
}

#[test]
fn a_configuration_walk_keeps_alternate_zero_and_stops_at_capacity() {
    let mut d = std::vec![9u8, 2, 0, 0, 2, 1, 0, 0x80, 50];
    d.extend_from_slice(&[9, 4, 0, 0, 1, 3, 1, 1, 0, 7, 5, 0x81, 3, 8, 0, 10]);
    d.extend_from_slice(&[9, 4, 0, 1, 1, 8, 6, 0x50, 0, 7, 5, 0x81, 2, 64, 0, 0]); // alternate 1: dropped
    d.extend_from_slice(&[9, 4, 1, 0, 1, 8, 6, 0x50, 0, 7, 5, 0x81, 2, 64, 0, 0, 7, 5, 2, 2, 64, 0, 0]);
    let n = d.len() as u16;
    d[2..4].copy_from_slice(&n.to_le_bytes());
    let c = Config::parse(&d).unwrap();
    assert_eq!(c.interfaces().len(), 2);
    assert_eq!(c.interfaces()[1].endpoints().len(), 2);
    assert_eq!(c.interfaces()[1].endpoints()[1].address, 2);
    assert!(!c.interfaces()[1].endpoints()[1].is_in());
    assert!(c.interfaces()[0].endpoints()[0].is_interrupt());
    assert!(Config::parse(&d[..20]).is_some(), "a buffer cut inside a descriptor yields the whole ones before it");
}

#[test]
fn a_truncated_or_wrong_descriptor_is_refused() {
    assert!(DeviceDescriptor::parse(&[18, 1, 0, 2]).is_none());
    assert!(DeviceDescriptor::parse(&[18, 2, 0, 2, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]).is_none());
    assert_eq!(desc::ep0_max_packet(&[18, 1, 0, 2, 0, 0, 0, 64]), Some(64));
    assert_eq!(desc::ep0_max_packet(&[18, 1, 0, 2, 0, 0, 0, 9]), None);
}

#[test]
fn only_the_low_eleven_bits_of_wmaxpacketsize_are_the_packet_size() {
    let mut d = std::vec![9u8, 2, 25, 0, 1, 1, 0, 0x80, 50, 9, 4, 0, 0, 1, 3, 1, 1, 0];
    d.extend_from_slice(&[7, 5, 0x81, 3, 0x08, 0x08, 4]);
    let c = Config::parse(&d).unwrap();
    assert_eq!(c.interfaces()[0].endpoints()[0].max_packet, 8);
}

#[test]
fn a_hub_port_whose_contact_bounces_is_debounced_again_before_it_is_reset() {
    let run = |bounce: u8| {
        let mut hub = Node::hub(2);
        let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
        ports[0].node = Some(Node::keyboard());
        ports[0].bounce = bounce;
        let mut topo = powered_root(1);
        topo.plug(0, hub);
        let mut hc = Logical::new(topo);
        let mut bus = Bus::new();
        assert_eq!(bus.scan_root(&mut hc), 2);
        hc.us
    };
    assert!(run(2) - run(0) >= 200_000, "each bounce costs another 100 ms interval");
}

fn hub_of(topo: &mut Topology, port: usize) -> &mut Vec<crate::sim::HubPort> {
    let Some(Node { dev: Dev::Hub(ports), .. }) = topo.root[port].node.as_mut() else { panic!("no hub on root port {port}") };
    ports
}

fn kinds(bus: &Bus) -> Vec<(u8, u8, u8, u16)> {
    bus.devices().map(|d| (d.addr, d.parent, d.port, d.desc.product)).collect()
}

#[test]
fn a_rescan_with_no_change_touches_nothing() {
    let mut topo = powered_root(2);
    topo.plug(0, Node::keyboard());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    let (us, controls) = (hc.us, hc.controls);
    assert!(bus.rescan_root(&mut hc).is_empty());
    assert_eq!((hc.us, hc.controls), (us, controls), "no port changed, so nothing is waited for or asked");
    assert_eq!(bus.devices().count(), 1);
}

#[test]
fn a_keyboard_pulled_from_a_root_port_is_detached_and_its_address_reported() {
    let mut topo = powered_root(2);
    topo.plug(0, Node::keyboard());
    topo.plug(1, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    hc.topo.unplug(0);
    let us = hc.us;
    let r = bus.rescan_root(&mut hc);
    assert_eq!(r, Rescan { removed: 1, added: 0 });
    assert_eq!(bus.devices().map(|d| d.addr).collect::<Vec<_>>(), [2], "the mouse is untouched");
    assert!(hc.us - us < 100_000, "a port with nothing on it is not debounced");
    assert!(!hc.topo.root[0].conn_change, "the change is acknowledged");
    assert!(bus.rescan_root(&mut hc).is_empty(), "and seen once");
}

#[test]
fn a_device_plugged_in_later_is_enumerated_by_the_next_rescan() {
    let mut topo = powered_root(2);
    topo.plug(1, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    hc.topo.plug(0, Node::keyboard());
    let r = bus.rescan_root(&mut hc);
    assert_eq!(r, Rescan { removed: 0, added: 1 << 1 });
    let d = bus.devices().find(|d| d.port == 1).unwrap();
    assert_eq!((d.addr, d.desc.product, d.speed), (2, 0x0100, Speed::Low));
    assert_eq!(hc.topo.root[0].node.as_ref().unwrap().config, 1, "configured");
    assert_eq!(hc.topo.root[0].node.as_ref().unwrap().addr, 2);
    assert!(hc.us >= 100_000, "the new connection is debounced");
}

#[test]
fn a_device_swapped_between_rescans_reuses_the_address_and_is_reported_both_ways() {
    let mut topo = powered_root(1);
    topo.plug(0, Node::keyboard());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    hc.topo.unplug(0);
    hc.topo.plug(0, Node::mouse());
    let r = bus.rescan_root(&mut hc);
    assert_eq!(r, Rescan { removed: 1, added: 1 }, "the mouse took the keyboard's address");
    assert_eq!(kinds(&bus), [(1, 0, 1, 0x0200)]);
}

#[test]
fn pulling_a_hub_detaches_every_device_behind_it() {
    let mut inner = Node::hub(2);
    let Dev::Hub(ports) = &mut inner.dev else { unreachable!() };
    ports[0].node = Some(Node::keyboard());
    ports[1].node = Some(Node::mouse());
    let mut outer = Node::hub(2);
    let Dev::Hub(ports) = &mut outer.dev else { unreachable!() };
    ports[1].node = Some(inner);
    let mut topo = powered_root(2);
    topo.plug(0, outer);
    topo.plug(1, Node::keyboard());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 5);
    hc.topo.unplug(0);
    let r = bus.rescan_root(&mut hc);
    assert_eq!(r.removed, 0b1111, "outer hub, inner hub, keyboard and mouse");
    assert_eq!(kinds(&bus), [(5, 0, 2, 0x0100)]);
}

#[test]
fn a_freed_address_is_the_next_one_given() {
    let mut topo = powered_root(3);
    topo.plug(0, Node::keyboard());
    topo.plug(1, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    hc.topo.unplug(0);
    bus.rescan_root(&mut hc);
    hc.topo.plug(2, Node::keyboard());
    let r = bus.rescan_root(&mut hc);
    assert_eq!(r.added, 1, "address 1 again, not 3");
    assert_eq!(kinds(&bus), [(1, 0, 3, 0x0100), (2, 0, 2, 0x0200)]);
}

#[test]
fn a_detach_of_a_port_with_nothing_frees_nothing() {
    let mut bus = Bus::new();
    assert_eq!(bus.detach(0, 1), 0);
    assert_eq!(bus.detach(3, 2), 0);
}

#[test]
fn a_device_hot_plugged_into_an_external_hub_is_found_by_a_hub_rescan() {
    let mut topo = powered_root(1);
    topo.plug(0, Node::hub(3));
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 1);
    assert!(bus.rescan_hubs(&mut hc).is_empty());
    hub_of(&mut hc.topo, 0)[1].plug(Node::keyboard());
    let r = bus.rescan_hubs(&mut hc);
    assert_eq!(r, Rescan { removed: 0, added: 1 << 1 });
    assert_eq!(kinds(&bus)[1], (2, 1, 2, 0x0100));
    assert!(bus.rescan_hubs(&mut hc).is_empty(), "the change was cleared at the hub");
}

#[test]
fn a_device_pulled_from_an_external_hub_is_detached_and_a_swap_reuses_its_address() {
    let mut hub = Node::hub(2);
    let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
    ports[0].node = Some(Node::keyboard());
    let mut topo = powered_root(1);
    topo.plug(0, hub);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 2);
    hub_of(&mut hc.topo, 0)[0].unplug();
    assert_eq!(bus.rescan_hubs(&mut hc), Rescan { removed: 1 << 1, added: 0 });
    assert_eq!(bus.devices().count(), 1);
    hub_of(&mut hc.topo, 0)[0].plug(Node::keyboard());
    hub_of(&mut hc.topo, 0)[0].unplug();
    hub_of(&mut hc.topo, 0)[0].plug(Node::mouse());
    assert_eq!(bus.rescan_hubs(&mut hc), Rescan { removed: 0, added: 1 << 1 });
    assert_eq!(kinds(&bus)[1], (2, 1, 1, 0x0200));
}

#[test]
fn a_hub_two_tiers_down_is_rescanned_and_its_new_device_gets_a_free_address() {
    let mut inner = Node::hub(2);
    let Dev::Hub(_) = &mut inner.dev else { unreachable!() };
    let mut outer = Node::hub(1);
    let Dev::Hub(ports) = &mut outer.dev else { unreachable!() };
    ports[0].node = Some(inner);
    let mut topo = powered_root(1);
    topo.plug(0, outer);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 2);
    let Some(Node { dev: Dev::Hub(op), .. }) = hc.topo.root[0].node.as_mut() else { unreachable!() };
    let Some(Node { dev: Dev::Hub(ip), .. }) = op[0].node.as_mut() else { unreachable!() };
    ip[1].plug(Node::mouse());
    let r = bus.rescan_hubs(&mut hc);
    assert_eq!(r.added, 1 << 2);
    assert_eq!(kinds(&bus)[2], (3, 2, 2, 0x0200));
}

#[test]
fn sixteen_devices_fit_and_a_seventeenth_is_left_off_the_bus() {
    let mut topo = powered_root(2);
    for (root, n) in [(0, 7), (1, 8)] {
        let mut hub = Node::hub(n);
        let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
        for p in ports.iter_mut() {
            p.node = Some(Node::keyboard());
        }
        topo.plug(root, hub);
    }
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), MAX_DEVICES, "2 hubs and 14 keyboards, the last of 15 refused");
    assert_eq!(MAX_DEVICES, 16);
    let addrs: Vec<u8> = bus.devices().map(|d| d.addr).collect();
    assert_eq!(addrs, (1..=16).collect::<Vec<u8>>());
}

#[test]
fn the_masks_name_addresses_from_one() {
    assert!(mask_has(1, 1));
    assert!(mask_has(1 << 15, 16));
    assert!(!mask_has(1, 2));
    assert!(!mask_has(u32::MAX, 0), "address 0 is the default address, never a device");
    assert!(!mask_has(u32::MAX, 17));
}

#[test]
fn a_connection_change_on_any_root_port_is_visible_until_the_rescan_clears_it() {
    let mut topo = powered_root(2);
    topo.plug(1, Node::mouse());
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut hc);
    assert!(!root_changed(&mut hc));
    hc.topo.unplug(1);
    assert!(root_changed(&mut hc));
    bus.rescan_root(&mut hc);
    assert!(!root_changed(&mut hc));
}

fn plug_behind(hub: &mut Node, port: usize, n: Node) {
    let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
    ports[port].node = Some(n);
    ports[port].conn_change = true;
}

fn target_of(hc: &Logical, addr: u8) -> Target {
    *hc.targets.iter().find(|t| t.addr == addr).unwrap()
}

#[test]
fn a_full_speed_device_behind_a_high_speed_hub_is_reached_through_the_hubs_translator() {
    let mut hub = Node::high_speed_hub(2);
    plug_behind(&mut hub, 1, Node::full_speed_keyboard());
    let mut topo = powered_root(1);
    topo.plug(0, hub);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 2);
    let kbd = bus.devices().find(|d| d.parent == 1).unwrap();
    assert_eq!((kbd.speed, kbd.tt), (Speed::Full, Some(Tt { hub: 1, port: 2 })));
    // every transfer to it, the ones at the default address too, names the translator
    for t in hc.targets.iter().filter(|t| t.speed == Speed::Full) {
        assert_eq!(t.tt, Some(Tt { hub: 1, port: 2 }), "{t:?}");
    }
    assert!(hc.targets.iter().any(|t| t.addr == 0 && t.speed == Speed::Full));
    assert_eq!(kbd.target(1, 8).tt, kbd.tt, "so do the pipes a class driver opens");
    let hub_dev = bus.devices().find(|d| d.addr == 1).unwrap();
    assert_eq!((hub_dev.speed, hub_dev.tt), (Speed::High, None));
}

#[test]
fn a_high_speed_endpoint_zero_starts_at_64_bytes_and_a_slower_one_at_8() {
    let mut topo = powered_root(1);
    topo.plug(0, Node::high_speed_hub(1));
    let mut hc = Logical::new(topo);
    Bus::new().scan_root(&mut hc);
    assert_eq!((hc.targets[0].speed, hc.targets[0].addr, hc.targets[0].max_packet), (Speed::High, 0, 64));

    let mut topo = powered_root(1);
    topo.plug(0, Node::keyboard());
    let mut hc = Logical::new(topo);
    Bus::new().scan_root(&mut hc);
    assert_eq!((hc.targets[0].speed, hc.targets[0].max_packet), (Speed::Low, 8));
}

#[test]
fn a_device_behind_a_full_speed_hub_shares_the_translator_of_the_high_speed_hub_above_it() {
    let mut inner = Node::hub(1);
    plug_behind(&mut inner, 0, Node::full_speed_keyboard());
    let mut outer = Node::high_speed_hub(3);
    plug_behind(&mut outer, 2, inner);
    let mut topo = powered_root(1);
    topo.plug(0, outer);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 3);
    let want = Some(Tt { hub: 1, port: 3 });
    let kbd = bus.devices().find(|d| d.parent == 2).unwrap();
    assert_eq!(kbd.tt, want);
    assert_eq!(bus.devices().find(|d| d.addr == 2).unwrap().tt, want, "the full speed hub itself");
    assert_eq!(target_of(&hc, 3).tt, want);
}

#[test]
fn a_high_speed_device_behind_a_high_speed_hub_needs_no_translator() {
    let mut hub = Node::high_speed_hub(1);
    plug_behind(&mut hub, 0, Node::high_speed_hub(1));
    let mut topo = powered_root(1);
    topo.plug(0, hub);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 2);
    assert!(bus.devices().all(|d| d.speed == Speed::High && d.tt.is_none()));
    assert!(hc.targets.iter().all(|t| t.tt.is_none()));
}

#[test]
fn nothing_on_a_full_speed_hub_off_a_root_port_gets_a_translator() {
    let mut hub = Node::hub(1);
    plug_behind(&mut hub, 0, Node::keyboard());
    let mut topo = powered_root(1);
    topo.plug(0, hub);
    let mut hc = Logical::new(topo);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut hc), 2);
    assert!(bus.devices().all(|d| d.tt.is_none()));
}

#[test]
fn a_stopwatch_counts_frames_however_often_it_is_read() {
    let mut s = Stopwatch::new();
    assert_eq!(s.advance(500), 0, "the first reading only sets the start");
    // two hundred reads within 200 ms are 200 ms, not two hundred of anything
    let ms = (1..=200).map(|i| s.advance(500 + i)).last();
    assert_eq!(ms, Some(200));
    assert_eq!(s.advance(500 + 200), 200, "a read in the same frame adds nothing");
    assert_eq!(s.advance(500 + 1000), 1000);
}

#[test]
fn a_stopwatch_runs_through_the_wrap_of_the_frame_counter() {
    let mut s = Stopwatch::new();
    s.advance(0xfff0);
    assert_eq!(s.advance(0x0010), 32);
}

#[test]
fn a_restarted_stopwatch_does_not_count_the_time_before_its_next_reading() {
    let mut s = Stopwatch::new();
    s.advance(10);
    s.advance(900);
    s.restart();
    assert_eq!(s.advance(5000), 0);
    assert_eq!(s.advance(5100), 100);
}
