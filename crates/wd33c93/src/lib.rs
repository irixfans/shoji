//! WD33C93A register numbers, command codes and status decoding (WD33C93A
//! data sheet, November 1990), and the controller state machine ([`controller`]) that runs it
//! behind the HPC3.
#![no_std]

pub mod commonbuf;
pub mod controller;

use hpc3::Regs;
use mmio::Block;

pub mod reg {
    pub const OWN_ID: u8 = 0x00;
    pub const CONTROL: u8 = 0x01;
    pub const TIMEOUT: u8 = 0x02;
    /// CDB bytes 1..12 live at 0x03..0x0e.
    pub const CDB1: u8 = 0x03;
    pub const TARGET_LUN: u8 = 0x0f;
    pub const COMMAND_PHASE: u8 = 0x10;
    pub const SYNC: u8 = 0x11;
    pub const COUNT_HI: u8 = 0x12;
    pub const DEST_ID: u8 = 0x15;
    pub const SOURCE_ID: u8 = 0x16;
    pub const SCSI_STATUS: u8 = 0x17;
    pub const COMMAND: u8 = 0x18;
    pub const DATA: u8 = 0x19;
}

pub mod cmd {
    pub const RESET: u8 = 0x00;
    pub const ABORT: u8 = 0x01;
    pub const NEGATE_ACK: u8 = 0x03;
    pub const SEL_ATN_XFER: u8 = 0x08;
    pub const TRANSFER_INFO: u8 = 0x20;
    /// Single-byte transfer flag for Transfer Info.
    pub const SBT: u8 = 0x80;
}

pub mod aux {
    pub const DBR: u8 = 0x01;
    pub const CIP: u8 = 0x10;
    pub const BSY: u8 = 0x20;
    pub const LCI: u8 = 0x40;
    pub const INT: u8 = 0x80;
}

pub mod own_id {
    pub const EAF: u8 = 0x08;
    /// Input clock 16 to 20 MHz.
    pub const FS_16_20: u8 = 0x80;
}

/// Control register: demand-mode DMA, no disconnect interrupts.
pub const CONTROL_BURST: u8 = 0x20;
/// Destination ID bit: the data phase is expected to be Data In.
pub const DEST_DPD_IN: u8 = 0x40;

pub mod phase {
    pub const SELECTED: u8 = 0x10;
    pub const COMPLETE_MSG: u8 = 0x60;
}

/// SCSI Status register values the driver acts on.
pub mod st {
    pub const RESET: u8 = 0x00;
    pub const RESET_EAF: u8 = 0x01;
    pub const SEL_XFER_DONE: u8 = 0x16;
    /// 0x18..0x1f: Transfer Info done, low three bits are the next phase.
    pub const XFER_DONE_BASE: u8 = 0x18;
    pub const PAUSED_MSG_IN: u8 = 0x20;
    pub const UNEXPECTED_DISC: u8 = 0x41;
    pub const SEL_TIMEOUT: u8 = 0x42;
    /// 0x48..0x4f: unexpected information phase, low three bits are the phase.
    pub const UNEXPECTED_BASE: u8 = 0x48;
    pub const DISCONNECT: u8 = 0x85;
}

/// Bus phase codes (MSG, C/D, I/O) in the low bits of the 0x1x/0x4x/0x8x statuses.
pub mod mci {
    pub const STATUS: u8 = 0b011;
    pub const MSG_IN: u8 = 0b111;
}

/// Timeout register for `ms` at the given input clock: ms * MHz / 80, rounded up.
#[inline]
pub fn timeout_value(ms: u32, mhz: u32) -> u8 {
    ((ms * mhz + 79) / 80).min(255) as u8
}

/// CDB length by command group (SCSI-2), 0 for vendor groups.
#[inline]
pub fn cdb_len(opcode: u8) -> usize {
    match opcode >> 5 {
        0 => 6,
        1 | 2 => 10,
        5 => 12,
        _ => 0,
    }
}

/// The chip's registers through the HPC3's PIO window.
pub trait WdRegs {
    fn wd_aux(&mut self) -> u8;
    fn wd_read(&mut self, reg: u8) -> u8;
    fn wd_write(&mut self, reg: u8, v: u8);
}

impl<B: Block> WdRegs for Regs<B> {
    /// Auxiliary status (the address register's read side).
    #[inline]
    fn wd_aux(&mut self) -> u8 {
        let o = self.layout.wd;
        self.dev8_read(o)
    }

    fn wd_read(&mut self, reg: u8) -> u8 {
        let o = self.layout.wd;
        self.dev8_write(o, reg);
        self.dev8_read(o + 4)
    }

    fn wd_write(&mut self, reg: u8, v: u8) {
        let o = self.layout.wd;
        self.dev8_write(o, reg);
        self.dev8_write(o + 4, v);
    }
}
