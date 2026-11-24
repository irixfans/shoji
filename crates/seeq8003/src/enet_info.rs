//! What an NDIS miniport answers: query and set requests keyed by our own `Oid`
//! names. The driver maps the DDK's numbers and enums in, so none live here.

use crate::enet::{filter, Stats, HEADER, MAX_FRAME, RING, SLOT};

pub const MAX_MCAST: usize = 32;
const MAX_LOOKAHEAD: u32 = (MAX_FRAME - HEADER) as u32;
const VENDOR: &[u8] = b"SGI HPC3 Seeq 8003 Ethernet\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oid {
    SupportedList,
    HardwareStatus,
    MediaSupported,
    MediaInUse,
    MaximumLookahead,
    MaximumFrameSize,
    LinkSpeed,
    TransmitBufferSpace,
    ReceiveBufferSpace,
    TransmitBlockSize,
    ReceiveBlockSize,
    VendorId,
    VendorDescription,
    CurrentPacketFilter,
    CurrentLookahead,
    DriverVersion,
    MaximumTotalSize,
    ProtocolOptions,
    MacOptions,
    MediaConnectStatus,
    XmitOk,
    RcvOk,
    XmitError,
    RcvError,
    RcvNoBuffer,
    PermanentAddress,
    CurrentAddress,
    MulticastList,
    MaximumListSize,
    RcvErrorAlignment,
    XmitOneCollision,
    XmitMoreCollisions,
}

/// Values that are DDK enums or option masks, filled in by the driver.
#[derive(Clone, Copy)]
pub struct Consts {
    pub medium_802_3: u32,
    pub hardware_ready: u32,
    pub media_connected: u32,
    pub mac_options: u32,
    /// NDIS version of the miniport, major in the high byte.
    pub driver_version: u16,
}

/// What a protocol has set.
pub struct Settings {
    pub filter: u32,
    pub lookahead: u32,
    mcast: [[u8; 6]; MAX_MCAST],
    mcast_n: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Set {
    Done,
    /// The packet filter changed; the receiver must follow.
    FilterChanged,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SetError {
    InvalidLength,
    InvalidData,
    NotSupported,
    MulticastFull,
}

impl Settings {
    pub const fn new() -> Self {
        Settings { filter: 0, lookahead: MAX_LOOKAHEAD, mcast: [[0; 6]; MAX_MCAST], mcast_n: 0 }
    }

    pub fn multicast(&self) -> &[[u8; 6]] {
        &self.mcast[..self.mcast_n]
    }

    pub fn set(&mut self, oid: Oid, data: &[u8]) -> Result<Set, SetError> {
        match oid {
            Oid::CurrentPacketFilter => {
                let f = word(data)?;
                if f & !filter::SUPPORTED != 0 {
                    return Err(SetError::NotSupported);
                }
                let changed = f != self.filter;
                self.filter = f;
                Ok(if changed { Set::FilterChanged } else { Set::Done })
            }
            Oid::CurrentLookahead => {
                let l = word(data)?;
                if l > MAX_LOOKAHEAD {
                    return Err(SetError::InvalidData);
                }
                self.lookahead = l;
                Ok(Set::Done)
            }
            Oid::MulticastList => {
                if data.len() % 6 != 0 {
                    return Err(SetError::InvalidLength);
                }
                let n = data.len() / 6;
                if n > MAX_MCAST {
                    return Err(SetError::MulticastFull);
                }
                if data.chunks_exact(6).any(|a| a[0] & 1 == 0) {
                    return Err(SetError::InvalidData);
                }
                for (slot, a) in self.mcast.iter_mut().zip(data.chunks_exact(6)) {
                    slot.copy_from_slice(a);
                }
                self.mcast_n = n;
                Ok(Set::Done)
            }
            Oid::ProtocolOptions => word(data).map(|_| Set::Done),
            _ => Err(SetError::NotSupported),
        }
    }
}

fn word(d: &[u8]) -> Result<u32, SetError> {
    match d {
        [a, b, c, e] => Ok(u32::from_le_bytes([*a, *b, *c, *e])),
        _ => Err(SetError::InvalidLength),
    }
}

pub struct Adapter<'a> {
    pub mac: [u8; 6],
    pub settings: &'a Settings,
    pub stats: Stats,
    /// The DDK's numbers for every `Oid` this adapter lists.
    pub supported: &'a [u32],
    pub k: Consts,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Written(usize),
    /// The buffer was too small; this many bytes are needed.
    TooShort(usize),
    NotSupported,
}

fn put(out: &mut [u8], d: &[u8]) -> Reply {
    if out.len() < d.len() {
        return Reply::TooShort(d.len());
    }
    out[..d.len()].copy_from_slice(d);
    Reply::Written(d.len())
}

fn put32(out: &mut [u8], v: u32) -> Reply {
    put(out, &v.to_le_bytes())
}

pub fn query(oid: Oid, a: &Adapter, out: &mut [u8]) -> Reply {
    let s = &a.stats;
    match oid {
        Oid::SupportedList => {
            let need = a.supported.len() * 4;
            if out.len() < need {
                return Reply::TooShort(need);
            }
            for (c, v) in out.chunks_exact_mut(4).zip(a.supported) {
                c.copy_from_slice(&v.to_le_bytes());
            }
            Reply::Written(need)
        }
        Oid::HardwareStatus => put32(out, a.k.hardware_ready),
        Oid::MediaSupported | Oid::MediaInUse => put32(out, a.k.medium_802_3),
        Oid::MaximumLookahead => put32(out, MAX_LOOKAHEAD),
        Oid::MaximumFrameSize => put32(out, MAX_LOOKAHEAD),
        // in units of 100 bit/s
        Oid::LinkSpeed => put32(out, 100_000),
        Oid::TransmitBufferSpace | Oid::ReceiveBufferSpace => put32(out, (RING * SLOT) as u32),
        Oid::TransmitBlockSize | Oid::ReceiveBlockSize => put32(out, SLOT as u32),
        // the vendor code, then one byte of our own (0)
        Oid::VendorId => put32(out, u32::from_le_bytes([a.mac[0], a.mac[1], a.mac[2], 0])),
        Oid::VendorDescription => put(out, VENDOR),
        Oid::CurrentPacketFilter => put32(out, a.settings.filter),
        Oid::CurrentLookahead => put32(out, a.settings.lookahead),
        Oid::DriverVersion => put(out, &a.k.driver_version.to_le_bytes()),
        Oid::MaximumTotalSize => put32(out, MAX_FRAME as u32),
        Oid::MacOptions => put32(out, a.k.mac_options),
        Oid::MediaConnectStatus => put32(out, a.k.media_connected),
        Oid::XmitOk => put32(out, s.tx_ok),
        Oid::RcvOk => put32(out, s.rx_ok),
        Oid::XmitError => put32(out, s.tx_err),
        Oid::RcvError => put32(out, s.rx_err),
        Oid::RcvNoBuffer => put32(out, s.rx_no_buffer),
        Oid::PermanentAddress | Oid::CurrentAddress => put(out, &a.mac),
        Oid::MulticastList => {
            let l = a.settings.multicast();
            let need = l.len() * 6;
            if out.len() < need {
                return Reply::TooShort(need);
            }
            for (c, m) in out.chunks_exact_mut(6).zip(l) {
                c.copy_from_slice(m);
            }
            Reply::Written(need)
        }
        Oid::MaximumListSize => put32(out, MAX_MCAST as u32),
        Oid::RcvErrorAlignment => put32(out, s.rx_align),
        // approximations: the Seeq reports collisions per interrupt, not per frame
        Oid::XmitOneCollision => put32(out, s.collisions),
        Oid::XmitMoreCollisions => put32(out, s.max_collisions + s.late_collisions),
        Oid::ProtocolOptions => Reply::NotSupported,
    }
}
