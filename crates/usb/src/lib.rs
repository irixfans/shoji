//! The USB core: wire structures, the requests enumeration needs, and the bus walk that gives
//! each attached device an address and a configuration. A host controller crate implements
//! [`HostController`]; class crates (`usbhid`, later mass storage) read [`Bus::devices`].
//! Everything is blocking and polled, so it runs at PASSIVE_LEVEL in a driver's start-up.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod bus;
pub mod desc;
pub mod hc;
pub mod req;
#[cfg(any(test, feature = "sim"))]
pub mod sim;

pub use bus::{mask_has, root_changed, Bus, Device, Rescan, Stopwatch, MAX_DEVICES};
pub use desc::{Config, DeviceDescriptor, Endpoint, Interface};
pub use hc::{Error, HostController, PipeId, Poll, PortStatus, Speed, Target, Tt};
pub use req::Setup;

#[cfg(test)]
mod tests;
