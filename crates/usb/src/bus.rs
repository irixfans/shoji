//! The bus walk: debounce and reset a port, address the device, read its descriptors, configure
//! it and, for a hub, power its ports and walk them in turn. Timings are USB 2.0 section 7.1.7
//! and 9.2.6 (reset recovery 10 ms, SET_ADDRESS recovery 2 ms, debounce 100 ms).

use crate::desc::{ep0_max_packet, Config, DeviceDescriptor};
use crate::hc::{Error, HostController, Speed, Target, Tt};
use crate::req::{Setup, C_PORT_CONNECTION, C_PORT_RESET, PORT_POWER, PORT_RESET};

/// Addresses 1 to `MAX_DEVICES` are handed out; the mask of a [`Rescan`] needs one bit each.
pub const MAX_DEVICES: usize = 16;
/// A hub may sit at most five tiers below the root (USB 2.0 section 4.1.1).
const MAX_DEPTH: u8 = 5;
const CONFIG_BUF: usize = 192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device {
    pub addr: u8,
    pub speed: Speed,
    /// The hub's address, or 0 for a device on the root hub.
    pub parent: u8,
    pub port: u8,
    pub desc: DeviceDescriptor,
    pub config: Config,
    pub hub_ports: u8,
    /// The transaction translator its transfers go through, when it is not high speed behind a high speed hub.
    pub tt: Option<Tt>,
}

impl Device {
    pub fn is_hub(&self) -> bool {
        self.desc.class == 9
    }

    /// The target of this device's endpoint 0, or of another endpoint with its packet size.
    pub fn target(&self, endpoint: u8, max_packet: u16) -> Target {
        Target { addr: self.addr, speed: self.speed, endpoint, max_packet, tt: self.tt }
    }
}

/// What a rescan changed, as masks with bit `addr - 1` for each device address. An address in both
/// masks was reused: the old device is gone and a new one has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rescan {
    pub removed: u32,
    pub added: u32,
}

impl Rescan {
    pub fn is_empty(&self) -> bool {
        self.removed | self.added == 0
    }
}

/// Whether `mask` holds device address `addr`.
pub fn mask_has(mask: u32, addr: u8) -> bool {
    addr >= 1 && addr as usize <= MAX_DEVICES && mask & 1 << (addr - 1) != 0
}

fn bit(addr: u8) -> u32 {
    1 << (addr - 1)
}

pub struct Bus {
    devs: [Option<Device>; MAX_DEVICES],
}

impl Default for Bus {
    fn default() -> Self {
        Self::new()
    }
}

impl Bus {
    pub const fn new() -> Bus {
        Bus { devs: [None; MAX_DEVICES] }
    }

    pub fn devices(&self) -> impl Iterator<Item = &Device> {
        self.devs.iter().flatten()
    }

    fn free_addr(&self) -> Option<u8> {
        (0..MAX_DEVICES).find(|&i| self.devs[i].is_none()).map(|i| i as u8 + 1)
    }

    /// Powers the root hub's ports and attaches whatever is connected. Returns the number of
    /// devices on the bus afterwards, hubs and the devices behind them included.
    pub fn scan_root<H: HostController>(&mut self, hc: &mut H) -> usize {
        let ports = hc.root_ports();
        // IRIX's order: every port off for 10 ms, then on one at a time. A device the firmware had
        // powered comes back unconfigured.
        for p in 1..=ports {
            hc.root_port_power(p, false);
        }
        hc.stall_us(10_000);
        for p in 1..=ports {
            hc.root_port_power(p, true);
        }
        let good = hc.root_power_good_ms();
        hc.stall_us(good * 1000);
        for p in 1..=ports {
            if !debounce(hc, p) {
                continue;
            }
            hc.root_port_clear_changes(p);
            // a device that fails to enumerate leaves its port idle; the others still get theirs
            if let Ok(speed) = hc.root_port_reset(p) {
                hc.stall_us(10_000);
                let _ = self.attach(hc, 0, p, 1, speed, None);
            }
        }
        self.devices().count()
    }

    fn occupied(&self) -> u32 {
        (0..MAX_DEVICES).filter(|&i| self.devs[i].is_some()).fold(0, |m, i| m | 1 << i)
    }

    /// Forgets the device on `parent`'s `port` and everything behind it if it is a hub. Returns the
    /// addresses freed; the caller closes whatever it bound to them. A hub's address is only freed
    /// once its children's are.
    pub fn detach(&mut self, parent: u8, port: u8) -> u32 {
        let Some(i) = (0..MAX_DEVICES).find(|&i| self.devs[i].is_some_and(|d| d.parent == parent && d.port == port)) else {
            return 0;
        };
        let addr = i as u8 + 1;
        let mut freed = 0;
        if let Some(d) = self.devs[i] {
            for p in 1..=d.hub_ports {
                freed |= self.detach(addr, p);
            }
        }
        self.devs[i] = None;
        freed | bit(addr)
    }

    /// How many hubs deep the device at `addr` sits: 1 on a root port.
    fn depth(&self, addr: u8) -> u8 {
        let mut depth = 1;
        let mut a = addr;
        while let Some(d) = self.devs.get(a as usize - 1).copied().flatten() {
            if d.parent == 0 {
                break;
            }
            depth += 1;
            a = d.parent;
        }
        depth
    }

    /// Looks at the root hub's ports for a connection change (a device plugged in, pulled out or
    /// swapped since the last look) and brings the bus in line: what left is detached, what is
    /// there now is debounced, reset and attached. Ports without a change are left alone. Blocking,
    /// like [`Bus::scan_root`]: a driver runs it from a thread, not a deferred routine.
    pub fn rescan_root<H: HostController>(&mut self, hc: &mut H) -> Rescan {
        let mut r = Rescan::default();
        let mut changed = 0u32;
        let ports = hc.root_ports().min(32);
        for p in 1..=ports {
            if hc.root_port_status(p).connect_change {
                r.removed |= self.detach(0, p);
                changed |= 1 << (p - 1);
            }
        }
        for p in (1..=ports).filter(|p| changed & 1 << (p - 1) != 0) {
            // clear the change first: one that arrives during the debounce is seen next time
            hc.root_port_clear_changes(p);
            if !hc.root_port_status(p).connected || !debounce(hc, p) {
                continue;
            }
            hc.root_port_clear_changes(p);
            if let Ok(speed) = hc.root_port_reset(p) {
                hc.stall_us(10_000);
                let before = self.occupied();
                let _ = self.attach(hc, 0, p, 1, speed, None);
                r.added |= self.occupied() & !before;
            }
        }
        r
    }

    /// The same for the ports of every hub already on the bus, read through the hub's own status
    /// requests (a hub also reports changes on an interrupt pipe; reading the ports needs no pipe).
    pub fn rescan_hubs<H: HostController>(&mut self, hc: &mut H) -> Rescan {
        let mut r = Rescan::default();
        let hubs = self.occupied();
        for i in (0..MAX_DEVICES).filter(|&i| hubs & 1 << i != 0) {
            // an earlier hub's rescan may have removed this one
            let Some(hub) = self.devs[i].filter(|d| d.is_hub()) else { continue };
            let t = hub.target(0, hub.desc.max_packet0 as u16);
            for p in 1..=hub.hub_ports {
                let mut st = [0u8; 4];
                if hc.control(t, &Setup::get_port_status(p), &mut st).is_err() || st[2] & 1 == 0 {
                    continue;
                }
                r.removed |= self.detach(hub.addr, p);
                let _ = hc.control(t, &Setup::clear_port_feature(p, C_PORT_CONNECTION), &mut []);
                let before = self.occupied();
                let _ = self.hub_port(hc, hub.addr, t, p, self.depth(hub.addr) + 1);
                r.added |= self.occupied() & !before;
            }
        }
        r
    }

    /// A device sits at the default address behind a port that was just reset: address it,
    /// read its descriptors, configure it, and walk it if it is a hub.
    fn attach<H: HostController>(&mut self, hc: &mut H, parent: u8, port: u8, depth: u8, speed: Speed, tt: Option<Tt>) -> Result<(), Error> {
        let addr = self.free_addr().ok_or(Error::NoSlot)?;
        // a high speed device's endpoint 0 is always 64 bytes (USB 2.0 section 5.5.3); the others may be 8
        let mut t0 = Target { addr: 0, speed, endpoint: 0, max_packet: if speed == Speed::High { 64 } else { 8 }, tt };
        let mut buf = [0u8; 18];
        hc.control(t0, &Setup::get_descriptor(1, 0, 8), &mut buf[..8])?;
        let mps = ep0_max_packet(&buf[..8]).ok_or(Error::Descriptor)?;
        t0.max_packet = mps as u16;
        hc.control(t0, &Setup::set_address(addr), &mut [])?;
        hc.stall_us(2_000);
        let t = Target { addr, speed, endpoint: 0, max_packet: mps as u16, tt };
        hc.control(t, &Setup::get_descriptor(1, 0, 18), &mut buf)?;
        let desc = DeviceDescriptor::parse(&buf).ok_or(Error::Descriptor)?;

        let mut cb = [0u8; CONFIG_BUF];
        hc.control(t, &Setup::get_descriptor(2, 0, 9), &mut cb[..9])?;
        let total = Config::total_length(&cb[..9]).ok_or(Error::Descriptor)? as usize;
        let n = hc.control(t, &Setup::get_descriptor(2, 0, total.min(CONFIG_BUF) as u16), &mut cb[..total.min(CONFIG_BUF)])?;
        let config = Config::parse(&cb[..n]).ok_or(Error::Descriptor)?;
        hc.control(t, &Setup::set_configuration(config.value), &mut [])?;

        let mut dev = Device { addr, speed, parent, port, desc, config, hub_ports: 0, tt };
        self.devs[addr as usize - 1] = Some(dev);
        if dev.is_hub() && depth <= MAX_DEPTH {
            let mut hb = [0u8; 9];
            hc.control(t, &Setup::get_hub_descriptor(9), &mut hb)?;
            // bNbrPorts, bPwrOn2PwrGood in 2 ms units
            dev.hub_ports = hb[2];
            self.devs[addr as usize - 1] = Some(dev);
            let good = hb[5] as u32 * 2;
            self.walk_hub(hc, addr, hb[2], good, depth)?;
        }
        Ok(())
    }

    fn walk_hub<H: HostController>(&mut self, hc: &mut H, hub: u8, ports: u8, good_ms: u32, depth: u8) -> Result<(), Error> {
        let d = self.devs[hub as usize - 1].as_ref().ok_or(Error::Disconnected)?;
        let t = d.target(0, d.desc.max_packet0 as u16);
        for p in 1..=ports {
            hc.control(t, &Setup::set_port_feature(p, PORT_POWER), &mut [])?;
        }
        hc.stall_us(good_ms.max(100) * 1000);
        for p in 1..=ports {
            let _ = self.hub_port(hc, hub, t, p, depth + 1);
        }
        Ok(())
    }

    /// Brings up whatever is connected to port `p` of the hub at `t`: debounce, reset until the hub
    /// says it is done, then address and configure it as a device `depth` tiers down. A port with
    /// nothing, or nothing that resets, is left idle.
    fn hub_port<H: HostController>(&mut self, hc: &mut H, hub: u8, t: Target, p: u8, depth: u8) -> Result<(), Error> {
        let mut st = [0u8; 4];
        hc.control(t, &Setup::get_port_status(p), &mut st)?;
        if st[0] & 1 == 0 || !hub_debounce(hc, t, p) {
            return Ok(());
        }
        hc.control(t, &Setup::set_port_feature(p, PORT_RESET), &mut [])?;
        // The hub finishes the reset by itself: C_PORT_RESET says when it has.
        let mut done = false;
        for _ in 0..50 {
            hc.stall_us(10_000);
            if hc.control(t, &Setup::get_port_status(p), &mut st).is_ok() && st[2] & (1 << 4) != 0 {
                done = true;
                break;
            }
        }
        if !done {
            return Ok(());
        }
        let _ = hc.control(t, &Setup::clear_port_feature(p, C_PORT_RESET), &mut []);
        // wPortStatus bit 1 is enabled, bit 9 low speed and bit 10 high speed (USB 2.0 table 11-21)
        if st[0] & 2 == 0 {
            return Ok(());
        }
        let speed = if st[1] & 4 != 0 {
            Speed::High
        } else if st[1] & 2 != 0 {
            Speed::Low
        } else {
            Speed::Full
        };
        // a slower device goes through its hub's translator when that hub is high speed, else through the one
        // the hub itself goes through
        let tt = match (speed, self.devs[hub as usize - 1]) {
            (Speed::High, _) | (_, None) => None,
            (_, Some(h)) if h.speed == Speed::High => Some(Tt { hub, port: p }),
            (_, Some(h)) => h.tt,
        };
        hc.stall_us(10_000);
        let _ = self.attach(hc, hub, p, depth, speed, tt);
        Ok(())
    }
}

/// A hub port's connection counts once it has held for 100 ms with no further change (USB 2.0
/// section 7.1.7.3: the interval restarts on a disconnect). A few restarts are allowed.
fn hub_debounce<H: HostController>(hc: &mut H, t: Target, p: u8) -> bool {
    for _ in 0..5 {
        let _ = hc.control(t, &Setup::clear_port_feature(p, C_PORT_CONNECTION), &mut []);
        hc.stall_us(100_000);
        let mut st = [0u8; 4];
        if hc.control(t, &Setup::get_port_status(p), &mut st).is_err() || st[0] & 1 == 0 {
            return false;
        }
        if st[2] & 1 == 0 {
            return true;
        }
    }
    false
}

/// Whether any root port reports a connection change since it was last cleared: a cheap look, for
/// a poll that decides whether to run [`Bus::rescan_root`].
pub fn root_changed<H: HostController>(hc: &mut H) -> bool {
    (1..=hc.root_ports()).any(|p| hc.root_port_status(p).connect_change)
}

/// Milliseconds counted from a controller's frame counter (one frame per millisecond, wrapping at 65536),
/// so a poll that also runs on interrupts still measures time, not how often it ran.
#[derive(Clone, Copy, Debug)]
pub struct Stopwatch {
    last: Option<u16>,
    ms: u32,
}

impl Stopwatch {
    pub const fn new() -> Stopwatch {
        Stopwatch { last: None, ms: 0 }
    }

    /// Adds the frames since the previous call and returns the milliseconds counted since the last restart.
    pub fn advance(&mut self, frame: u16) -> u32 {
        self.ms = self.ms.saturating_add(frame.wrapping_sub(self.last.unwrap_or(frame)) as u32);
        self.last = Some(frame);
        self.ms
    }

    /// Starts again from zero at the next call, so time spent in between (a blocking rescan) is not counted.
    pub fn restart(&mut self) {
        *self = Stopwatch::new();
    }
}

impl Default for Stopwatch {
    fn default() -> Self {
        Self::new()
    }
}

/// A connection counts once it has held for 100 ms (USB 2.0 section 7.1.7.3).
fn debounce<H: HostController>(hc: &mut H, port: u8) -> bool {
    let mut stable = 0;
    for _ in 0..30 {
        if hc.root_port_status(port).connected {
            stable += 10;
            if stable >= 100 {
                return true;
            }
        } else {
            stable = 0;
        }
        hc.stall_us(10_000);
    }
    false
}

