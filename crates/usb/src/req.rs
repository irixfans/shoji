//! Setup packets (USB 2.0 section 9.3) for the standard, hub and HID requests the core uses.

pub const DIR_IN: u8 = 0x80;
pub const TYPE_CLASS: u8 = 0x20;
pub const RECIP_INTERFACE: u8 = 0x01;
pub const RECIP_OTHER: u8 = 0x03;

const GET_STATUS: u8 = 0;
const CLEAR_FEATURE: u8 = 1;
const SET_FEATURE: u8 = 3;
const SET_ADDRESS: u8 = 5;
const GET_DESCRIPTOR: u8 = 6;
const SET_CONFIGURATION: u8 = 9;
const HID_SET_REPORT: u8 = 0x09;
const HID_SET_IDLE: u8 = 0x0a;
const HID_SET_PROTOCOL: u8 = 0x0b;

pub const DESC_DEVICE: u8 = 1;
pub const DESC_CONFIG: u8 = 2;
pub const DESC_INTERFACE: u8 = 4;
pub const DESC_ENDPOINT: u8 = 5;
pub const DESC_HUB: u8 = 0x29;

pub const PORT_ENABLE: u16 = 1;
pub const PORT_RESET: u16 = 4;
pub const PORT_POWER: u16 = 8;
pub const C_PORT_CONNECTION: u16 = 16;
pub const C_PORT_ENABLE: u16 = 17;
pub const C_PORT_RESET: u16 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub request_type: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

impl Setup {
    /// The eight bytes on the wire: fields little-endian.
    pub fn to_bytes(&self) -> [u8; 8] {
        let (v, i, l) = (self.value.to_le_bytes(), self.index.to_le_bytes(), self.length.to_le_bytes());
        [self.request_type, self.request, v[0], v[1], i[0], i[1], l[0], l[1]]
    }

    pub fn from_bytes(b: &[u8; 8]) -> Setup {
        Setup {
            request_type: b[0],
            request: b[1],
            value: u16::from_le_bytes([b[2], b[3]]),
            index: u16::from_le_bytes([b[4], b[5]]),
            length: u16::from_le_bytes([b[6], b[7]]),
        }
    }

    pub fn is_in(&self) -> bool {
        self.request_type & DIR_IN != 0
    }

    pub fn get_descriptor(ty: u8, index: u8, len: u16) -> Setup {
        Setup { request_type: DIR_IN, request: GET_DESCRIPTOR, value: (ty as u16) << 8 | index as u16, index: 0, length: len }
    }

    pub fn set_address(addr: u8) -> Setup {
        Setup { request_type: 0, request: SET_ADDRESS, value: addr as u16, index: 0, length: 0 }
    }

    pub fn set_configuration(value: u8) -> Setup {
        Setup { request_type: 0, request: SET_CONFIGURATION, value: value as u16, index: 0, length: 0 }
    }

    /// Hub descriptor, a class request on the hub itself.
    pub fn get_hub_descriptor(len: u16) -> Setup {
        Setup { request_type: DIR_IN | TYPE_CLASS, request: GET_DESCRIPTOR, value: (DESC_HUB as u16) << 8, index: 0, length: len }
    }

    /// The four bytes of a hub port's status and change words.
    pub fn get_port_status(port: u8) -> Setup {
        Setup { request_type: DIR_IN | TYPE_CLASS | RECIP_OTHER, request: GET_STATUS, value: 0, index: port as u16, length: 4 }
    }

    pub fn set_port_feature(port: u8, feature: u16) -> Setup {
        Setup { request_type: TYPE_CLASS | RECIP_OTHER, request: SET_FEATURE, value: feature, index: port as u16, length: 0 }
    }

    pub fn clear_port_feature(port: u8, feature: u16) -> Setup {
        Setup { request_type: TYPE_CLASS | RECIP_OTHER, request: CLEAR_FEATURE, value: feature, index: port as u16, length: 0 }
    }

    /// HID SET_PROTOCOL: 0 is the boot protocol.
    pub fn hid_set_protocol(interface: u8, protocol: u8) -> Setup {
        Setup { request_type: TYPE_CLASS | RECIP_INTERFACE, request: HID_SET_PROTOCOL, value: protocol as u16, index: interface as u16, length: 0 }
    }

    /// HID SET_REPORT (HID 1.11 section 7.2.2) of `len` bytes; `report_type` is 1 input, 2 output or 3 feature.
    pub fn hid_set_report(interface: u8, report_type: u8, report_id: u8, len: u16) -> Setup {
        Setup {
            request_type: TYPE_CLASS | RECIP_INTERFACE,
            request: HID_SET_REPORT,
            value: (report_type as u16) << 8 | report_id as u16,
            index: interface as u16,
            length: len,
        }
    }

    /// HID SET_IDLE: a duration of 0 reports only on change.
    pub fn hid_set_idle(interface: u8, duration: u8) -> Setup {
        Setup { request_type: TYPE_CLASS | RECIP_INTERFACE, request: HID_SET_IDLE, value: (duration as u16) << 8, index: interface as u16, length: 0 }
    }
}
