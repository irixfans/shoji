//! The bus walk: debounce and reset a port, address the device, read its descriptors, configure
//! it and, for a hub, power its ports and walk them in turn. Timings are USB 2.0 section 7.1.7
//! and 9.2.6 (reset recovery 10 ms, SET_ADDRESS recovery 2 ms, debounce 100 ms).

use crate::desc::{ep0_max_packet, Config, DeviceDescriptor};
use crate::hc::{Error, HostController, Speed, Target};
use crate::req::{Setup, C_PORT_CONNECTION, C_PORT_RESET, PORT_POWER, PORT_RESET};

pub const MAX_DEVICES: usize = 8;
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
}

impl Device {
    pub fn is_hub(&self) -> bool {
        self.desc.class == 9
    }

    /// The target of this device's endpoint 0, or of another endpoint with its packet size.
    pub fn target(&self, endpoint: u8, max_packet: u16) -> Target {
        Target { addr: self.addr, speed: self.speed, endpoint, max_packet }
    }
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
                let _ = self.attach(hc, 0, p, 1, speed);
            }
        }
        self.devices().count()
    }

    /// A device sits at the default address behind a port that was just reset: address it,
    /// read its descriptors, configure it, and walk it if it is a hub.
    fn attach<H: HostController>(&mut self, hc: &mut H, parent: u8, port: u8, depth: u8, speed: Speed) -> Result<(), Error> {
        let addr = self.free_addr().ok_or(Error::NoSlot)?;
        let mut t0 = Target { addr: 0, speed, endpoint: 0, max_packet: 8 };
        let mut buf = [0u8; 18];
        hc.control(t0, &Setup::get_descriptor(1, 0, 8), &mut buf[..8])?;
        let mps = ep0_max_packet(&buf[..8]).ok_or(Error::Descriptor)?;
        t0.max_packet = mps as u16;
        hc.control(t0, &Setup::set_address(addr), &mut [])?;
        hc.stall_us(2_000);
        let t = Target { addr, speed, endpoint: 0, max_packet: mps as u16 };
        hc.control(t, &Setup::get_descriptor(1, 0, 18), &mut buf)?;
        let desc = DeviceDescriptor::parse(&buf).ok_or(Error::Descriptor)?;

        let mut cb = [0u8; CONFIG_BUF];
        hc.control(t, &Setup::get_descriptor(2, 0, 9), &mut cb[..9])?;
        let total = Config::total_length(&cb[..9]).ok_or(Error::Descriptor)? as usize;
        let n = hc.control(t, &Setup::get_descriptor(2, 0, total.min(CONFIG_BUF) as u16), &mut cb[..total.min(CONFIG_BUF)])?;
        let config = Config::parse(&cb[..n]).ok_or(Error::Descriptor)?;
        hc.control(t, &Setup::set_configuration(config.value), &mut [])?;

        let mut dev = Device { addr, speed, parent, port, desc, config, hub_ports: 0 };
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
            let mut st = [0u8; 4];
            if hc.control(t, &Setup::get_port_status(p), &mut st).is_err() {
                continue;
            }
            if st[0] & 1 == 0 {
                continue;
            }
            if !hub_debounce(hc, t, p) {
                continue;
            }
            if hc.control(t, &Setup::set_port_feature(p, PORT_RESET), &mut []).is_err() {
                continue;
            }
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
                continue;
            }
            let _ = hc.control(t, &Setup::clear_port_feature(p, C_PORT_RESET), &mut []);
            // wPortStatus bit 9 is low speed, bit 1 enabled
            if st[0] & 2 == 0 {
                continue;
            }
            let speed = if st[1] & 2 != 0 { Speed::Low } else { Speed::Full };
            hc.stall_us(10_000);
            let _ = self.attach(hc, hub, p, depth + 1, speed);
        }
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

