//! A simulated USB topology for host tests: a root hub with devices behind it (boot keyboard,
//! boot mouse, external hub), answering at the level of transfers. Host controller crates put
//! their own packet level on top of it. Written from USB 2.0 chapters 9 and 11 and HID 1.11
//! appendix B; it is a test bench, not a specification.

extern crate std;

use crate::hc::{Error, HostController, PipeId, Poll, PortStatus, Speed, Target};
use crate::req::Setup;
use std::collections::VecDeque;
use std::vec::Vec;

pub struct Node {
    pub addr: u8,
    pub low_speed: bool,
    /// Answers at 480 Mb/s: reported by a high speed port, and the speed of a hub that carries a translator.
    pub high_speed: bool,
    pub config: u8,
    pub boot_protocol: Option<u8>,
    pub idle: Option<u8>,
    pub dev: Dev,
}

pub enum Dev {
    Keyboard(Reports),
    Mouse(Reports),
    Hub(Vec<HubPort>),
}

#[derive(Default)]
pub struct Reports {
    pub queue: VecDeque<Vec<u8>>,
    /// Data bytes of each SET_REPORT the device accepted: a keyboard's output report is its LEDs.
    pub set_reports: Vec<Vec<u8>>,
    /// The device answers SET_REPORT with STALL, as a keyboard without LEDs may.
    pub stalls_set_report: bool,
}

#[derive(Default)]
pub struct HubPort {
    pub node: Option<Node>,
    pub powered: bool,
    pub enabled: bool,
    pub conn_change: bool,
    pub reset_change: bool,
    /// Connection changes to raise, one after each clear of the change bit: a contact that bounces.
    pub bounce: u8,
    glitch: bool,
}

impl HubPort {
    /// A device appears on the port: it connects and raises the change, but is not enabled until reset.
    pub fn plug(&mut self, node: Node) {
        self.node = Some(node);
        self.enabled = false;
        self.conn_change = true;
    }

    /// The device is pulled out: the hub disables the port and raises the change.
    pub fn unplug(&mut self) -> Option<Node> {
        self.enabled = false;
        self.conn_change = true;
        self.node.take()
    }
}

impl Node {
    pub fn keyboard() -> Node {
        Node { addr: 0, low_speed: true, high_speed: false, config: 0, boot_protocol: None, idle: None, dev: Dev::Keyboard(Reports::default()) }
    }
    pub fn mouse() -> Node {
        Node { addr: 0, low_speed: true, high_speed: false, config: 0, boot_protocol: None, idle: None, dev: Dev::Mouse(Reports::default()) }
    }
    pub fn hub(ports: usize) -> Node {
        Node {
            addr: 0,
            low_speed: false,
            high_speed: false,
            config: 0,
            boot_protocol: None,
            idle: None,
            dev: Dev::Hub((0..ports).map(|_| HubPort::default()).collect()),
        }
    }

    /// A hub that runs at high speed, with a transaction translator for what hangs from it.
    pub fn high_speed_hub(ports: usize) -> Node {
        Node { high_speed: true, ..Node::hub(ports) }
    }

    /// A keyboard that is full speed, as a bus-powered one on a high speed hub's port may be.
    pub fn full_speed_keyboard() -> Node {
        Node { low_speed: false, ..Node::keyboard() }
    }

    pub fn push_report(&mut self, r: &[u8]) {
        match &mut self.dev {
            Dev::Keyboard(q) | Dev::Mouse(q) => q.queue.push_back(r.to_vec()),
            Dev::Hub(_) => panic!("a hub has no reports"),
        }
    }

    fn device_descriptor(&self) -> Vec<u8> {
        let (class, product) = match self.dev {
            Dev::Hub(_) => (9u8, 0x0002u16),
            Dev::Keyboard(_) => (0, 0x0100),
            Dev::Mouse(_) => (0, 0x0200),
        };
        let mut d = std::vec![18, 1, 0x00, 0x02, class, 0, 0, if self.high_speed { 64 } else { 8 }, 0x4d, 0x04];
        d.extend_from_slice(&product.to_le_bytes());
        d.extend_from_slice(&[0x00, 0x01, 0, 0, 0, 1]);
        d
    }

    fn config_descriptor(&self) -> Vec<u8> {
        let (class, sub, proto, mps) = match self.dev {
            Dev::Hub(_) => (9u8, 0u8, 0u8, 1u8),
            Dev::Keyboard(_) => (3, 1, 1, 8),
            Dev::Mouse(_) => (3, 1, 2, 4),
        };
        let mut d = std::vec![9, 2, 0, 0, 1, 1, 0, 0xa0, 50];
        d.extend_from_slice(&[9, 4, 0, 0, 1, class, sub, proto, 0]);
        if class == 3 {
            d.extend_from_slice(&[9, 0x21, 0x11, 0x01, 0, 1, 0x22, 63, 0]);
        }
        d.extend_from_slice(&[7, 5, 0x81, 3, mps, 0, 10]);
        let n = d.len() as u16;
        d[2..4].copy_from_slice(&n.to_le_bytes());
        d
    }

    /// A control transfer at the device's current address. `None` is a STALL.
    pub fn control(&mut self, s: &Setup, out: &[u8]) -> Option<Vec<u8>> {
        let cut = |mut v: Vec<u8>| {
            v.truncate(s.length as usize);
            Some(v)
        };
        match (s.request_type, s.request) {
            (0x80, 6) => match (s.value >> 8) as u8 {
                1 => cut(self.device_descriptor()),
                2 => cut(self.config_descriptor()),
                _ => None,
            },
            (0x00, 9) => {
                self.config = s.value as u8;
                Some(Vec::new())
            }
            (0x21, 0x0b) => {
                self.boot_protocol = Some(s.value as u8);
                Some(Vec::new())
            }
            (0x21, 0x09) => match &mut self.dev {
                Dev::Keyboard(r) if !r.stalls_set_report && s.value == 0x200 && out.len() == s.length as usize => {
                    r.set_reports.push(out.to_vec());
                    Some(Vec::new())
                }
                _ => None,
            },
            (0x21, 0x0a) => {
                self.idle = Some((s.value >> 8) as u8);
                Some(Vec::new())
            }
            _ => self.hub_control(s),
        }
    }

    fn hub_control(&mut self, s: &Setup) -> Option<Vec<u8>> {
        let Dev::Hub(ports) = &mut self.dev else { return None };
        let port = (s.index as usize).checked_sub(1);
        match (s.request_type, s.request) {
            (0xa0, 6) => {
                let mut d = std::vec![9, 0x29, ports.len() as u8, 0x09, 0, 25, 50, 0, 0xff];
                d.truncate(s.length as usize);
                Some(d)
            }
            (0xa3, 0) => {
                let p = ports.get_mut(port?)?;
                let mut st = 0u16;
                if p.node.is_some() {
                    st |= 1;
                }
                if p.enabled {
                    st |= 2;
                }
                if p.powered {
                    st |= 0x100;
                }
                if p.node.as_ref().is_some_and(|n| n.low_speed) {
                    st |= 0x200;
                }
                if p.node.as_ref().is_some_and(|n| n.high_speed) {
                    st |= 0x400;
                }
                if p.glitch {
                    p.conn_change = true;
                    p.glitch = false;
                }
                let ch = (p.conn_change as u16) | (p.reset_change as u16) << 4;
                let mut d = st.to_le_bytes().to_vec();
                d.extend_from_slice(&ch.to_le_bytes());
                Some(d)
            }
            (0x23, 3) => {
                let p = ports.get_mut(port?)?;
                match s.value {
                    8 => p.powered = true,
                    4 => {
                        if p.powered && p.node.is_some() {
                            p.enabled = true;
                            p.reset_change = true;
                            if let Some(n) = &mut p.node {
                                n.addr = 0;
                            }
                        }
                    }
                    _ => return None,
                }
                Some(Vec::new())
            }
            (0x23, 1) => {
                let p = ports.get_mut(port?)?;
                match s.value {
                    16 => {
                        p.conn_change = false;
                        if p.bounce > 0 {
                            p.bounce -= 1;
                            p.glitch = true;
                        }
                    }
                    20 => p.reset_change = false,
                    _ => return None,
                }
                Some(Vec::new())
            }
            _ => None,
        }
    }

    pub fn interrupt_in(&mut self, ep: u8) -> Option<Vec<u8>> {
        match &mut self.dev {
            Dev::Keyboard(q) | Dev::Mouse(q) if ep == 1 => q.queue.pop_front(),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct RootPort {
    pub node: Option<Node>,
    pub powered: bool,
    pub enabled: bool,
    pub conn_change: bool,
}

pub struct Topology {
    pub root: Vec<RootPort>,
}

impl Topology {
    pub fn new(ports: usize) -> Topology {
        Topology { root: (0..ports).map(|_| RootPort::default()).collect() }
    }

    /// Plugs a device into a root port.
    pub fn plug(&mut self, port: usize, node: Node) {
        self.root[port].node = Some(node);
        self.root[port].enabled = false;
        self.root[port].conn_change = true;
    }

    /// Pulls the device out of a root port: the port disables itself and raises the change.
    pub fn unplug(&mut self, port: usize) -> Option<Node> {
        let p = &mut self.root[port];
        p.enabled = false;
        p.conn_change = true;
        p.node.take()
    }

    /// Resets a root port: the device comes back at the default address.
    pub fn reset_root(&mut self, port: usize) {
        let p = &mut self.root[port];
        if p.node.is_some() && p.powered {
            p.enabled = true;
            if let Some(n) = &mut p.node {
                n.addr = 0;
            }
        }
    }

    fn path_in(node: &Node, addr: u8, path: &mut Vec<usize>) -> bool {
        if node.addr == addr {
            return true;
        }
        if let Dev::Hub(ports) = &node.dev {
            for (i, p) in ports.iter().enumerate() {
                if let (true, Some(n)) = (p.enabled, &p.node) {
                    path.push(i);
                    if Self::path_in(n, addr, path) {
                        return true;
                    }
                    path.pop();
                }
            }
        }
        false
    }

    /// The device that answers at `addr`: a node on an enabled chain of ports.
    pub fn find(&mut self, addr: u8) -> Option<&mut Node> {
        let mut path = Vec::new();
        let mut root = None;
        for (i, p) in self.root.iter().enumerate() {
            if let (true, Some(n)) = (p.enabled, &p.node) {
                path.clear();
                if Self::path_in(n, addr, &mut path) {
                    root = Some(i);
                    break;
                }
            }
        }
        let mut node = self.root[root?].node.as_mut()?;
        for &i in &path {
            let Dev::Hub(ports) = &mut node.dev else { return None };
            node = ports[i].node.as_mut()?;
        }
        Some(node)
    }

    /// A control transfer to `addr`, with SET_ADDRESS applied the way a device applies it.
    pub fn control(&mut self, addr: u8, s: &Setup, out: &[u8]) -> Option<Vec<u8>> {
        let n = self.find(addr)?;
        if s.request_type == 0 && s.request == 5 {
            n.addr = s.value as u8;
            return Some(Vec::new());
        }
        n.control(s, out)
    }

    pub fn interrupt_in(&mut self, addr: u8, ep: u8) -> Option<Vec<u8>> {
        self.find(addr)?.interrupt_in(ep)
    }
}

/// A host controller at the level of whole transfers over the simulated topology.
pub struct Logical {
    pub topo: Topology,
    /// Each pipe's device address and endpoint, by pipe number; `None` once closed.
    pub pipes: Vec<Option<(u8, u8)>>,
    /// Microseconds stalled.
    pub us: u64,
    /// Control transfers made.
    pub controls: u32,
    /// The target of each control transfer, in order.
    pub targets: Vec<Target>,
    /// Control transfers still to fail with a timeout before one is carried out: a keyboard that does not answer.
    pub control_timeouts: u32,
}

impl Logical {
    pub fn new(topo: Topology) -> Logical {
        Logical { topo, pipes: Vec::new(), us: 0, controls: 0, targets: Vec::new(), control_timeouts: 0 }
    }
}

impl HostController for Logical {
    fn stall_us(&mut self, us: u32) {
        self.us += us as u64;
    }
    fn frame_number(&mut self) -> u16 {
        (self.us / 1000) as u16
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
            (Some(n), true) => Ok(match (n.high_speed, n.low_speed) {
                (true, _) => Speed::High,
                (_, true) => Speed::Low,
                _ => Speed::Full,
            }),
            _ => Err(Error::Disconnected),
        }
    }
    fn root_power_good_ms(&mut self) -> u32 {
        20
    }
    fn control(&mut self, t: Target, s: &Setup, data: &mut [u8]) -> Result<usize, Error> {
        self.controls += 1;
        self.targets.push(t);
        if self.control_timeouts > 0 {
            self.control_timeouts -= 1;
            return Err(Error::Timeout);
        }
        let out: &[u8] = if s.is_in() { &[] } else { &data[..] };
        let reply = self.topo.control(t.addr, s, out).ok_or(Error::Stall)?;
        let n = reply.len().min(data.len());
        if s.is_in() {
            data[..n].copy_from_slice(&reply[..n]);
        }
        Ok(n)
    }
    fn open_interrupt(&mut self, t: Target, _interval_ms: u8) -> Result<PipeId, Error> {
        self.pipes.push(Some((t.addr, t.endpoint)));
        Ok(PipeId(self.pipes.len() as u8 - 1))
    }
    fn poll_interrupt(&mut self, pipe: PipeId, buf: &mut [u8]) -> Poll {
        let Some((a, e)) = self.pipes[pipe.0 as usize] else { return Poll::Failed(Error::Disconnected) };
        match self.topo.interrupt_in(a, e) {
            Some(r) => {
                let n = r.len().min(buf.len());
                buf[..n].copy_from_slice(&r[..n]);
                Poll::Data(n)
            }
            None => Poll::Idle,
        }
    }
    fn close_pipe(&mut self, pipe: PipeId) {
        self.pipes[pipe.0 as usize] = None;
    }
}
