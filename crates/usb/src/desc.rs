//! Descriptor parsing (USB 2.0 section 9.6). The wire is little-endian whatever the CPU is.

use crate::req::{DESC_CONFIG, DESC_DEVICE, DESC_ENDPOINT, DESC_INTERFACE};

pub const MAX_INTERFACES: usize = 4;
pub const MAX_ENDPOINTS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceDescriptor {
    pub usb_bcd: u16,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub max_packet0: u8,
    pub vendor: u16,
    pub product: u16,
    pub device_bcd: u16,
    pub num_configs: u8,
}

fn le16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

impl DeviceDescriptor {
    pub fn parse(b: &[u8]) -> Option<DeviceDescriptor> {
        if b.len() < 18 || b[0] < 18 || b[1] != DESC_DEVICE {
            return None;
        }
        Some(DeviceDescriptor {
            usb_bcd: le16(b, 2),
            class: b[4],
            subclass: b[5],
            protocol: b[6],
            max_packet0: b[7],
            vendor: le16(b, 8),
            product: le16(b, 10),
            device_bcd: le16(b, 12),
            num_configs: b[17],
        })
    }
}

/// The endpoint 0 packet size from the first eight bytes of a device descriptor, which is all a
/// device at the default address is asked for before it has its own address.
pub fn ep0_max_packet(prefix: &[u8]) -> Option<u8> {
    (prefix.len() >= 8 && prefix[1] == DESC_DEVICE && matches!(prefix[7], 8 | 16 | 32 | 64)).then(|| prefix[7])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Endpoint {
    /// Number and direction (bit 7 set for IN).
    pub address: u8,
    pub attributes: u8,
    /// Bits 10..0 of wMaxPacketSize; bits 12..11 only count transactions in a high-speed microframe.
    pub max_packet: u16,
    pub interval: u8,
}

impl Endpoint {
    pub fn number(&self) -> u8 {
        self.address & 0x0f
    }
    pub fn is_in(&self) -> bool {
        self.address & 0x80 != 0
    }
    pub fn is_interrupt(&self) -> bool {
        self.attributes & 3 == 3
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interface {
    pub number: u8,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub endpoints: [Endpoint; MAX_ENDPOINTS],
    pub n_endpoints: u8,
}

impl Interface {
    pub fn endpoints(&self) -> &[Endpoint] {
        &self.endpoints[..self.n_endpoints as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub value: u8,
    pub interfaces: [Interface; MAX_INTERFACES],
    pub n_interfaces: u8,
}

impl Config {
    pub fn interfaces(&self) -> &[Interface] {
        &self.interfaces[..self.n_interfaces as usize]
    }

    /// Walks a configuration descriptor and what follows it. Only alternate setting 0 of each
    /// interface is kept, and interfaces and endpoints past the fixed capacity are dropped.
    pub fn parse(b: &[u8]) -> Option<Config> {
        if b.len() < 9 || b[0] < 9 || b[1] != DESC_CONFIG {
            return None;
        }
        let total = (le16(b, 2) as usize).min(b.len());
        let mut cfg = Config { value: b[5], ..Config::default() };
        let mut keep = false;
        let mut i = b[0] as usize;
        while i + 2 <= total {
            let len = b[i] as usize;
            if len < 2 {
                return None;
            }
            if i + len > total {
                // a buffer shorter than the configuration: use what is whole
                break;
            }
            match b[i + 1] {
                DESC_INTERFACE if len >= 9 => {
                    keep = b[i + 3] == 0 && (cfg.n_interfaces as usize) < MAX_INTERFACES;
                    if keep {
                        cfg.interfaces[cfg.n_interfaces as usize] =
                            Interface { number: b[i + 2], class: b[i + 5], subclass: b[i + 6], protocol: b[i + 7], ..Interface::default() };
                        cfg.n_interfaces += 1;
                    }
                }
                DESC_ENDPOINT if len >= 7 && keep => {
                    let itf = &mut cfg.interfaces[cfg.n_interfaces as usize - 1];
                    if (itf.n_endpoints as usize) < MAX_ENDPOINTS {
                        itf.endpoints[itf.n_endpoints as usize] =
                            Endpoint { address: b[i + 2], attributes: b[i + 3], max_packet: le16(b, i + 4) & 0x7ff, interval: b[i + 6] };
                        itf.n_endpoints += 1;
                    }
                }
                _ => {}
            }
            i += len;
        }
        Some(cfg)
    }

    /// The total length a configuration descriptor claims, from its first nine bytes.
    pub fn total_length(b: &[u8]) -> Option<u16> {
        (b.len() >= 9 && b[1] == DESC_CONFIG).then(|| le16(b, 2))
    }
}
