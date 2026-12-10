//! What the core asks of a host controller. A controller implements this once; the bus walk,
//! the hub class and the class drivers sit on top of it and know no registers.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Low,
    Full,
    /// 480 Mb/s: only an EHCI root port or a high speed hub's port reports it.
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The device answered STALL.
    Stall,
    /// Nothing answered in time, or the device kept NAKing.
    Timeout,
    /// CRC, bit stuffing, toggle or PID failure, or an overrun.
    Transfer,
    /// The port lost its device.
    Disconnected,
    /// The controller does not do this transfer type, or has no room for the pipe.
    Unsupported,
    /// A descriptor was malformed, or a hub reported nonsense.
    Descriptor,
    /// All the bus's device slots or addresses are in use.
    NoSlot,
}

/// The transaction translator a full or low speed device sits behind when the bus runs at high speed:
/// the address of the high speed hub that holds it and the number of that hub's port the device (or the
/// full speed hub leading to it) hangs from (USB 2.0 section 11.14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tt {
    pub hub: u8,
    pub port: u8,
}

/// Where a transfer goes: a device address, its speed and one endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub addr: u8,
    pub speed: Speed,
    /// Endpoint number without the direction bit.
    pub endpoint: u8,
    pub max_packet: u16,
    /// Set for a full or low speed device behind a high speed hub; `None` on a root port and for a device
    /// that is itself high speed. A controller that cannot split transactions refuses a target that has it.
    pub tt: Option<Tt>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortStatus {
    pub connected: bool,
    pub enabled: bool,
    pub powered: bool,
    pub low_speed: bool,
    pub over_current: bool,
    /// The connection changed since the changes were last cleared.
    pub connect_change: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipeId(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poll {
    /// No new data since the last poll.
    Idle,
    /// A report of this many bytes is in the buffer.
    Data(usize),
    Failed(Error),
}

pub trait HostController {
    fn stall_us(&mut self, us: u32);
    /// A free-running count of 1 ms frames that wraps at 65536: the clock a class driver times key
    /// repeat by. The controller's own frame counter, so it needs no kernel clock.
    fn frame_number(&mut self) -> u16;

    /// The root hub: its port count and a port's status, power and reset. Ports count from 1.
    fn root_ports(&mut self) -> u8;
    fn root_port_status(&mut self, port: u8) -> PortStatus;
    fn root_port_power(&mut self, port: u8, on: bool);
    fn root_port_clear_changes(&mut self, port: u8);
    /// Resets and enables the port and returns the speed of what answered.
    fn root_port_reset(&mut self, port: u8) -> Result<Speed, Error>;
    /// Milliseconds the root hub wants between power on and power good.
    fn root_power_good_ms(&mut self) -> u32;

    /// A control transfer: SETUP, then data in the direction the setup names (for `data.len()`
    /// bytes at most), then the status stage. Returns the bytes moved in the data stage.
    fn control(&mut self, target: Target, setup: &crate::Setup, data: &mut [u8]) -> Result<usize, Error>;

    /// Opens an interrupt IN pipe on `target.endpoint`; `interval_ms` is the endpoint's.
    fn open_interrupt(&mut self, target: Target, interval_ms: u8) -> Result<PipeId, Error>;
    /// Takes a finished transfer from the pipe, if one is done, and queues the next.
    fn poll_interrupt(&mut self, pipe: PipeId, buf: &mut [u8]) -> Poll;
    fn close_pipe(&mut self, pipe: PipeId);

    /// Bulk transfers, for mass storage later. A controller that has none says so.
    fn bulk(&mut self, _target: Target, _in_dir: bool, _data: &mut [u8]) -> Result<usize, Error> {
        Err(Error::Unsupported)
    }
}
