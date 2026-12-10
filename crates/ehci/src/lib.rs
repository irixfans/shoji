//! An EHCI USB 2.0 host controller, and the port hand-off for one that is not used. A USB 2.0 card such as the NEC
//! uPD720101 has one EHCI and two OpenHCI companion functions: while the EHCI's CONFIGFLAG is set it owns every
//! root port and the companions see nothing. [`Ehci`] runs the controller for high speed devices and hands every
//! other device to a companion with the port-owner bit; [`release_ports`] only clears the flag, for a driver that
//! has no EHCI driver of its own.
//!
//! Registers and descriptors: EHCI 0.95 as Linux's `ehci_def.h` and `ehci.h` have them (a software expectation;
//! the specification is not in the Library). CAPLENGTH is byte 0 of the capability block and gives the
//! operational block's offset.
#![no_std]

#[cfg(test)]
#[macro_use]
extern crate std;

use mmio::Block;

mod hc;
mod regs;

#[cfg(test)]
mod sim;
#[cfg(test)]
mod hc_tests;

pub use hc::{take_from_bios, Cfg, Ehci, Handoff, InitError, Pool, MAX_PIPES, POOL_BYTES};
use regs::*;

/// PCI class 0c (serial bus), subclass 03 (USB), programming interface 20 (EHCI).
pub const CLASS_EHCI: u32 = 0x000c_0320;
/// Bytes of the register window the hand-off touches: the capability block, then the operational block
/// up to CONFIGFLAG.
pub const WINDOW_BYTES: u32 = 0x100;

/// Linux waits 16 ms for the halt; the poll here is in 125 us steps for twice that.
const HALT_POLLS: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// The flag was already clear: the companions have the ports.
    AlreadyClear,
    /// The flag was set and is now clear.
    Cleared,
    /// The registers do not look like an EHCI (no device, or a capability length too short for CONFIGFLAG).
    NotEhci,
    /// CONFIGFLAG reads set after the write.
    Stuck,
}

/// Clears CONFIGFLAG, after stopping a controller that is running, so the companion controllers own the ports.
pub fn release_ports<B: Block>(regs: &mut B) -> Release {
    let cap = regs.read32(CAP_LENGTH_VERSION);
    let (len, version) = (cap & 0xff, cap >> 16);
    // an unassigned or absent function reads all ones; HCIVERSION 0 is no EHCI either
    if cap == 0xffff_ffff || version == 0 || len < 0x0c {
        return Release::NotEhci;
    }
    if regs.read32(len + CONFIGFLAG) & FLAG_CF == 0 {
        return Release::AlreadyClear;
    }
    let cmd = regs.read32(len + USBCMD);
    if cmd & CMD_RUN != 0 {
        regs.write32(len + USBCMD, cmd & !CMD_RUN);
        for _ in 0..HALT_POLLS {
            if regs.read32(len + USBSTS) & STS_HALT != 0 {
                break;
            }
            regs.stall_us(125);
        }
        // a controller that never halts still gives up the ports: CONFIGFLAG may be written while it runs
    }
    regs.write32(len + CONFIGFLAG, 0);
    if regs.read32(len + CONFIGFLAG) & FLAG_CF != 0 {
        Release::Stuck
    } else {
        Release::Cleared
    }
}

#[cfg(test)]
mod tests;
