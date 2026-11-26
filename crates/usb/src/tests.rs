use crate::sim::{Dev, Node, Topology};
use crate::*;
use std::vec::Vec;

/// A host controller at the level of whole transfers over the simulated topology.
struct Logical {
    topo: Topology,
    pipes: Vec<(u8, u8)>,
    us: u64,
}

impl Logical {
    fn new(topo: Topology) -> Logical {
        Logical { topo, pipes: Vec::new(), us: 0 }
    }
}

impl HostController for Logical {
    fn stall_us(&mut self, us: u32) {
        self.us += us as u64;
    }
    fn root_ports(&mut self) -> u8 {
        self.topo.root.len() as u8
    }
    fn root_port_status(&mut self, port: u8) -> PortStatus {
        let p = &self.topo.root[port as usize - 1];
        PortStatus {
            connected: p.node.is_some(),
            enabled: p.enabled,
            powered: p.powered,
            low_speed: p.node.as_ref().is_some_and(|n| n.low_speed),
            over_current: false,
            connect_change: p.conn_change,
        }
    }
    fn root_port_power(&mut self, port: u8, on: bool) {
        self.topo.root[port as usize - 1].powered = on;
    }
    fn root_port_clear_changes(&mut self, port: u8) {
        self.topo.root[port as usize - 1].conn_change = false;
    }
    fn root_port_reset(&mut self, port: u8) -> Result<Speed, Error> {
        self.topo.reset_root(port as usize - 1);
        let p = &self.topo.root[port as usize - 1];
        match (&p.node, p.enabled) {
            (Some(n), true) => Ok(if n.low_speed { Speed::Low } else { Speed::Full }),
            _ => Err(Error::Disconnected),
        }
    }
    fn root_power_good_ms(&mut self) -> u32 {
        20
    }
    fn control(&mut self, t: Target, s: &Setup, data: &mut [u8]) -> Result<usize, Error> {
        let reply = self.topo.control(t.addr, s, &[]).ok_or(Error::Stall)?;
        let n = reply.len().min(data.len());
        if s.is_in() {
            data[..n].copy_from_slice(&reply[..n]);
        }
        Ok(n)
    }
    fn open_interrupt(&mut self, t: Target, _interval_ms: u8) -> Result<PipeId, Error> {
        self.pipes.push((t.addr, t.endpoint));
        Ok(PipeId(self.pipes.len() as u8 - 1))
    }
    fn poll_interrupt(&mut self, pipe: PipeId, buf: &mut [u8]) -> Poll {
        let (a, e) = self.pipes[pipe.0 as usize];
        match self.topo.interrupt_in(a, e) {
            Some(r) => {
                let n = r.len().min(buf.len());
                buf[..n].copy_from_slice(&r[..n]);
                Poll::Data(n)
            }
            None => Poll::Idle,
        }
    }
    fn close_pipe(&mut self, _pipe: PipeId) {}
}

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
