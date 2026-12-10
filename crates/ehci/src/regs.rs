//! EHCI 0.95 register and descriptor fields as Linux's `include/linux/usb/ehci_def.h` and
//! `drivers/usb/host/ehci.h` have them (a software expectation: the EHCI specification is not in the Library).
//! Operational registers are offsets from CAPLENGTH.
#![allow(dead_code)] // a register map lists what the part has, not only what the driver uses

// Capability registers, from the BAR
pub const CAP_LENGTH_VERSION: u32 = 0x00;
pub const HCSPARAMS: u32 = 0x04;
pub const HCCPARAMS: u32 = 0x08;

pub const HCS_N_PORTS: u32 = 0xf;
pub const HCS_PPC: u32 = 1 << 4;
pub const HCC_64BIT: u32 = 1;

// Operational registers
pub const USBCMD: u32 = 0x00;
pub const USBSTS: u32 = 0x04;
pub const USBINTR: u32 = 0x08;
pub const FRINDEX: u32 = 0x0c;
pub const CTRLDSSEGMENT: u32 = 0x10;
pub const PERIODICLISTBASE: u32 = 0x14;
pub const ASYNCLISTADDR: u32 = 0x18;
pub const CONFIGFLAG: u32 = 0x40;
pub const PORTSC: u32 = 0x44;

pub const CMD_RUN: u32 = 1 << 0;
pub const CMD_RESET: u32 = 1 << 1;
pub const CMD_PSE: u32 = 1 << 4;
pub const CMD_ASE: u32 = 1 << 5;
pub const CMD_IAAD: u32 = 1 << 6;
/// Interrupt threshold of 8 microframes, the reset default.
pub const CMD_ITC_8: u32 = 8 << 16;

pub const STS_IAA: u32 = 1 << 5;
pub const STS_HALT: u32 = 1 << 12;
pub const STS_PSS: u32 = 1 << 14;
pub const STS_ASS: u32 = 1 << 15;
/// Every status bit that is write-one-to-clear (the interrupt sources).
pub const STS_CLEAR: u32 = 0x3f;

pub const FLAG_CF: u32 = 1;

pub const PORT_CONNECT: u32 = 1 << 0;
pub const PORT_CSC: u32 = 1 << 1;
pub const PORT_PE: u32 = 1 << 2;
pub const PORT_PEC: u32 = 1 << 3;
pub const PORT_OC: u32 = 1 << 4;
pub const PORT_OCC: u32 = 1 << 5;
pub const PORT_RESUME: u32 = 1 << 6;
pub const PORT_SUSPEND: u32 = 1 << 7;
pub const PORT_RESET: u32 = 1 << 8;
pub const PORT_LS_MASK: u32 = 3 << 10;
pub const PORT_POWER: u32 = 1 << 12;
pub const PORT_OWNER: u32 = 1 << 13;
pub const PORT_RWC_BITS: u32 = PORT_CSC | PORT_PEC | PORT_OCC;

/// Line status K (01b) on a port that is not enabled: a low speed device.
pub fn port_low_speed(v: u32) -> bool {
    v & PORT_LS_MASK == 1 << 10
}

// Legacy support capability, in PCI configuration space (EHCI extended capability 1)
pub const USBLEGSUP_BIOS: u32 = 1 << 16;
pub const USBLEGSUP_OS: u32 = 1 << 24;
pub const USBLEGCTLSTS: u32 = 4;

// Link pointers
pub const LINK_T: u32 = 1;
pub const LINK_QH: u32 = 1 << 1;

// qTD token
pub const QTD_TOGGLE: u32 = 1 << 31;
pub const QTD_IOC: u32 = 1 << 15;
pub const QTD_ACTIVE: u32 = 1 << 7;
pub const QTD_HALT: u32 = 1 << 6;
pub const QTD_DBE: u32 = 1 << 5;
pub const QTD_BABBLE: u32 = 1 << 4;
pub const QTD_XACT: u32 = 1 << 3;
pub const QTD_MMF: u32 = 1 << 2;
pub const PID_OUT: u32 = 0;
pub const PID_IN: u32 = 1;
pub const PID_SETUP: u32 = 2;

pub fn qtd_length(token: u32) -> u32 {
    token >> 16 & 0x7fff
}

// qH endpoint characteristics (info1) and capabilities (info2)
pub const QH_CONTROL_EP: u32 = 1 << 27;
pub const QH_HEAD: u32 = 1 << 15;
pub const QH_TOGGLE_CTL: u32 = 1 << 14;
pub const QH_FULL_SPEED: u32 = 0 << 12;
pub const QH_LOW_SPEED: u32 = 1 << 12;
pub const QH_HIGH_SPEED: u32 = 2 << 12;
