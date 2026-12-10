//! An OpenHCI 1.0a host controller driven by polling; its interrupt only wakes the poll sooner
//! ([`Ohci::irq_claim`]). The controller is reached through [`mmio::Block`] and its descriptors live in one DMA [`Pool`] the driver allocates from the
//! HAL; the control list carries every control transfer one at a time and a few interrupt
//! pipes ride the periodic list. [`Ohci`] implements [`usb::HostController`], so the USB core
//! and the class crates run unchanged over it.
//!
//! Byte order: descriptors and the HCCA are little-endian words as the controller reads them.
//! A [`Pool`] on a little-endian CPU behind a bridge in natural-lane mode stores plain `u32`s.
#![no_std]

#[cfg(test)]
#[macro_use]
extern crate std;

mod regs;

#[cfg(test)]
mod sim;
#[cfg(test)]
mod tests;

use mmio::Block;
use regs::*;
use usb::{Error, HostController, PipeId, Poll, PortStatus, Setup, Speed, Target};

/// Descriptor and buffer memory the controller can reach, addressed by offset from its start.
pub trait Pool {
    fn read32(&self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
    fn read(&self, off: u32, out: &mut [u8]);
    fn write(&mut self, off: u32, data: &[u8]);
    /// The address the controller uses for offset 0 (a PCI bus address). 256-byte aligned.
    fn bus_base(&self) -> u32;
}

/// Interrupt sources the driver enables: the done queue write-back only. Root hub status change comes with hot-plug.
const IRQ_SOURCES: u32 = INT_WDH;

/// Bytes of pool memory the controller layout uses.
pub const POOL_BYTES: u32 = 0x600;

const HCCA_OFF: u32 = 0x000;
const ED_CONTROL: u32 = 0x100;
const ED_PERIODIC_HEAD: u32 = 0x110;
const ED_PIPE: u32 = 0x120;
const TD_CONTROL: u32 = 0x200;
const TD_PIPE: u32 = 0x240;
const BUF_SETUP: u32 = 0x300;
const BUF_DATA: u32 = 0x340;
const BUF_PIPE: u32 = 0x540;

/// The largest control data stage: one TD, inside one buffer.
pub const CONTROL_DATA_MAX: usize = 0x200;
pub const MAX_PIPES: usize = 4;
const RESET_PULSES: u32 = 5;
const PIPE_BUF: usize = 8;

// General TD dword 0
const TD_R: u32 = 1 << 18;
const TD_DP_SETUP: u32 = 0 << 19;
const TD_DP_OUT: u32 = 1 << 19;
const TD_DP_IN: u32 = 2 << 19;
const TD_DI_NONE: u32 = 7 << 21;
const TD_T_DATA0: u32 = 2 << 24;
const TD_T_DATA1: u32 = 3 << 24;
const TD_T_CARRY: u32 = 0;
const TD_CC_SHIFT: u32 = 28;
const CC_NOT_ACCESSED: u32 = 0xf;
const ED_SKIP: u32 = 1 << 14;
const ED_LOW_SPEED: u32 = 1 << 13;
const ED_HALTED: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitError {
    /// HcRevision is not 1.0.
    Revision(u32),
    /// The firmware's system management driver kept the controller after OwnershipChangeRequest.
    Ownership,
    /// HostControllerReset did not clear.
    Reset,
}

#[derive(Clone, Copy)]
struct Pipe {
    /// Which of the two TD slots is the one the controller will take next.
    next: u8,
    len: u8,
}

pub struct Ohci<B: Block, P: Pool> {
    regs: B,
    pool: P,
    ports: u8,
    power_good_ms: u32,
    /// The root hub still switches power for all ports at once.
    ganged: bool,
    pipes: [Option<Pipe>; MAX_PIPES],
}

/// An OpenHCI root port only ever holds a full or low speed device; a high speed target, or one behind a
/// high speed hub's translator, belongs to an EHCI.
fn full_or_low_speed(t: &Target) -> bool {
    t.speed != Speed::High && t.tt.is_none()
}

fn td_cc(dword0: u32) -> u32 {
    dword0 >> TD_CC_SHIFT
}

impl<B: Block, P: Pool> Ohci<B, P> {
    pub fn new(regs: B, pool: P) -> Self {
        Ohci { regs, pool, ports: 0, power_good_ms: 0, ganged: false, pipes: [None; MAX_PIPES] }
    }

    pub fn pool(&mut self) -> &mut P {
        &mut self.pool
    }

    fn bus(&self, off: u32) -> u32 {
        self.pool.bus_base().wrapping_add(off)
    }

    /// Takes the controller from whoever has it, resets it and starts it with the control and
    /// periodic lists enabled and its interrupts off (OpenHCI 5.1.1). Ports are left unpowered
    /// until `scan_root`.
    pub fn init(&mut self) -> Result<(), InitError> {
        let rev = self.regs.read32(REVISION);
        if rev & 0xff != 0x10 {
            return Err(InitError::Revision(rev));
        }
        if self.regs.read32(CONTROL) & CTRL_IR != 0 {
            // a system management driver owns it: ask it to let go, for up to a second
            self.regs.write32(COMMAND_STATUS, CMD_OCR);
            let mut released = false;
            for _ in 0..1000 {
                if self.regs.read32(CONTROL) & CTRL_IR == 0 {
                    released = true;
                    break;
                }
                self.regs.stall_us(1000);
            }
            if !released {
                return Err(InitError::Ownership);
            }
        }
        let old_fi = self.regs.read32(FM_INTERVAL);
        self.regs.write32(COMMAND_STATUS, CMD_HCR);
        let mut reset = false;
        for _ in 0..100 {
            if self.regs.read32(COMMAND_STATUS) & CMD_HCR == 0 {
                reset = true;
                break;
            }
            self.regs.stall_us(10);
        }
        if !reset {
            return Err(InitError::Reset);
        }

        self.regs.write32(INTERRUPT_DISABLE, INT_ALL);
        self.regs.write32(INTERRUPT_STATUS, INT_ALL);
        self.init_pool();
        // HcFmInterval: toggle the toggle bit so the controller loads the new interval
        let fit = (old_fi & FRAME_INTERVAL_TOGGLE) ^ FRAME_INTERVAL_TOGGLE;
        let largest = (FRAME_INTERVAL - 210) * 6 / 7;
        self.regs.write32(FM_INTERVAL, fit | largest << 16 | FRAME_INTERVAL);
        self.regs.write32(PERIODIC_START, FRAME_INTERVAL * 9 / 10);
        self.regs.write32(LS_THRESHOLD, LS_THRESHOLD_DEFAULT);
        self.regs.write32(HCCA, self.bus(HCCA_OFF));
        self.regs.write32(CONTROL_HEAD_ED, self.bus(ED_CONTROL));
        self.regs.write32(CONTROL_CURRENT_ED, 0);
        self.regs.write32(BULK_HEAD_ED, 0);
        self.regs.write32(BULK_CURRENT_ED, 0);
        self.regs.sync();
        // within 2 ms of the reset the controller must leave USBSUSPEND, or it is stuck there
        self.regs.write32(CONTROL, CTRL_HCFS_OPERATIONAL | CTRL_CLE | CTRL_PLE | CTRL_CBSR_4_1);
        // IRIX's root hub setup: per-port power and over-current, every port controllable. The part's own
        // power-good time is kept for our wait, because the write below zeroes it.
        self.power_good_ms = (self.regs.read32(RH_DESCRIPTOR_A) >> 24) * 2;
        self.regs.write32(RH_DESCRIPTOR_A, RHA_PSM | RHA_OCPM);
        self.regs.write32(RH_DESCRIPTOR_B, RHB_PER_PORT);
        let a = self.regs.read32(RH_DESCRIPTOR_A);
        self.ports = (a & RHA_NDP) as u8;
        self.ganged = a & (RHA_PSM | RHA_NPS) == 0;
        Ok(())
    }

    /// Turns the controller's interrupt on (OpenHCI 7.1.5).
    pub fn irq_enable(&mut self) {
        self.regs.write32(INTERRUPT_ENABLE, INT_MIE | IRQ_SOURCES);
    }

    /// At device IRQL: true when an enabled source is pending. Clears the master enable and leaves
    /// HcInterruptStatus alone, so the done queue stays unacknowledged until the poll has read it.
    pub fn irq_claim(&mut self) -> bool {
        let enabled = self.regs.read32(INTERRUPT_ENABLE);
        if enabled & INT_MIE == 0 || self.regs.read32(INTERRUPT_STATUS) & enabled & IRQ_SOURCES == 0 {
            return false;
        }
        self.regs.write32(INTERRUPT_DISABLE, INT_MIE);
        true
    }

    /// Acknowledges a pending done-queue write-back. The poll does it before reading the TDs; a
    /// caller with nothing to poll does it so a level interrupt cannot stay asserted.
    pub fn irq_ack(&mut self) {
        self.ack_done();
    }

    /// Stops the controller: no list is walked and no DMA happens after this returns.
    pub fn stop(&mut self) {
        self.regs.write32(INTERRUPT_DISABLE, INT_ALL);
        self.regs.write32(CONTROL, 0);
        self.regs.write32(COMMAND_STATUS, CMD_HCR);
        self.regs.stall_us(10);
    }

    fn init_pool(&mut self) {
        for off in (0..POOL_BYTES).step_by(4) {
            self.pool.write32(off, 0);
        }
        // the control ED is skipped until a transfer fills it
        self.pool.write32(ED_CONTROL, ED_SKIP);
        // the periodic chain starts at a skipped ED so pipes can come and go after it; every slot
        // points at it, so each pipe is visited every frame and meets any bInterval (USB 2.0 9.6.6)
        self.pool.write32(ED_PERIODIC_HEAD, ED_SKIP);
        let head = self.bus(ED_PERIODIC_HEAD);
        for slot in 0..32u32 {
            self.pool.write32(HCCA_OFF + slot * 4, head);
        }
        for i in 0..MAX_PIPES as u32 {
            self.pool.write32(ED_PIPE + 16 * i, ED_SKIP);
        }
    }

    /// Waits until the controller starts a new frame, so a skipped ED is surely not in use.
    fn wait_frame(&mut self) {
        let start = self.regs.read32(FM_NUMBER);
        for _ in 0..40 {
            if self.regs.read32(FM_NUMBER) != start {
                return;
            }
            self.regs.stall_us(100);
        }
    }

    /// Acknowledges a done-queue write so the controller may make another.
    fn ack_done(&mut self) {
        if self.regs.read32(INTERRUPT_STATUS) & INT_WDH != 0 {
            self.regs.write32(INTERRUPT_STATUS, INT_WDH);
        }
    }

    fn write_td(&mut self, off: u32, dword0: u32, cbp: u32, next: u32, be: u32) {
        self.pool.write32(off, dword0 | CC_NOT_ACCESSED << TD_CC_SHIFT);
        self.pool.write32(off + 4, cbp);
        self.pool.write32(off + 8, next);
        self.pool.write32(off + 12, be);
    }

    fn cc_error(cc: u32) -> Error {
        match cc {
            4 => Error::Stall,
            5 => Error::Timeout,
            _ => Error::Transfer,
        }
    }

    fn control_xfer(&mut self, t: Target, s: &Setup, data: &mut [u8]) -> Result<usize, Error> {
        let n = data.len();
        if n > CONTROL_DATA_MAX || !full_or_low_speed(&t) {
            return Err(Error::Unsupported);
        }
        let inbound = s.is_in();
        self.pool.write(BUF_SETUP, &s.to_bytes());
        if n > 0 && !inbound {
            self.pool.write(BUF_DATA, data);
        }
        let setup_td = TD_CONTROL;
        let data_td = TD_CONTROL + 16;
        let status_td = TD_CONTROL + 32;
        let tail_td = TD_CONTROL + 48;
        let has_data = n > 0;
        let after_setup = if has_data { data_td } else { status_td };
        self.write_td(setup_td, TD_DP_SETUP | TD_DI_NONE | TD_T_DATA0, self.bus(BUF_SETUP), self.bus(after_setup), self.bus(BUF_SETUP) + 7);
        if has_data {
            let dir = if inbound { TD_DP_IN | TD_R } else { TD_DP_OUT };
            let (cbp, be) = (self.bus(BUF_DATA), self.bus(BUF_DATA) + n as u32 - 1);
            self.write_td(data_td, dir | TD_DI_NONE | TD_T_DATA1, cbp, self.bus(status_td), be);
        }
        // the status stage runs the other way, zero length, DATA1
        let status_dir = if has_data && inbound { TD_DP_OUT } else { TD_DP_IN };
        self.write_td(status_td, status_dir | TD_DI_NONE | TD_T_DATA1, 0, self.bus(tail_td), 0);
        self.write_td(tail_td, 0, 0, 0, 0);

        let ed0 = (t.addr as u32 & 0x7f) | (t.endpoint as u32 & 0xf) << 7 | (t.max_packet as u32 & 0x7ff) << 16
            | if t.speed == Speed::Low { ED_LOW_SPEED } else { 0 };
        self.pool.write32(ED_CONTROL, ed0 | ED_SKIP);
        self.pool.write32(ED_CONTROL + 4, self.bus(tail_td));
        self.pool.write32(ED_CONTROL + 8, self.bus(setup_td));
        self.pool.write32(ED_CONTROL + 12, 0);
        self.regs.sync();
        self.pool.write32(ED_CONTROL, ed0);
        self.regs.sync();
        self.regs.write32(COMMAND_STATUS, CMD_CLF);

        let mut result = Err(Error::Timeout);
        for _ in 0..5000 {
            self.regs.stall_us(200);
            let last = td_cc(self.pool.read32(status_td));
            let halted = self.pool.read32(ED_CONTROL + 8) & ED_HALTED != 0;
            if last != CC_NOT_ACCESSED || halted {
                result = self.control_result(has_data, n, data, inbound);
                break;
            }
        }
        self.pool.write32(ED_CONTROL, ed0 | ED_SKIP);
        self.regs.sync();
        self.ack_done();
        self.wait_frame();
        result
    }

    fn control_result(&mut self, has_data: bool, n: usize, data: &mut [u8], inbound: bool) -> Result<usize, Error> {
        let stages = [(TD_CONTROL, true), (TD_CONTROL + 16, has_data), (TD_CONTROL + 32, true)];
        for (td, present) in stages {
            let cc = td_cc(self.pool.read32(td));
            if present && cc != 0 && cc != CC_NOT_ACCESSED {
                return Err(Self::cc_error(cc));
            }
            if present && cc == CC_NOT_ACCESSED {
                // an earlier stage is waiting: the ED halted on something not yet written back
                return Err(Error::Transfer);
            }
        }
        if !has_data {
            return Ok(0);
        }
        // CBP is 0 when the whole buffer moved, else the next byte it would have used
        let cbp = self.pool.read32(TD_CONTROL + 16 + 4);
        let moved = if cbp == 0 { n } else { (cbp - self.bus(BUF_DATA)) as usize };
        if inbound {
            self.pool.read(BUF_DATA, &mut data[..moved.min(n)]);
        }
        Ok(moved.min(n))
    }

    fn port_off(port: u8) -> u32 {
        RH_PORT_STATUS + 4 * (port as u32 - 1)
    }

    fn pipe_ed(i: usize) -> u32 {
        ED_PIPE + 16 * i as u32
    }

    fn pipe_td(i: usize, slot: u8) -> u32 {
        TD_PIPE + 32 * i as u32 + 16 * slot as u32
    }

    fn pipe_buf(i: usize) -> u32 {
        BUF_PIPE + (PIPE_BUF * i) as u32
    }

    /// The last ED of the periodic chain, as a pool offset.
    fn chain_end(&self) -> u32 {
        let mut last = ED_PERIODIC_HEAD;
        while let n @ 1.. = self.pool.read32(last + 12) {
            last = n - self.bus(0);
        }
        last
    }

    /// Fills the pipe's next TD and hands it to the controller by moving the ED's tail.
    fn arm(&mut self, i: usize) {
        let Some(p) = self.pipes[i] else { return };
        let (cur, other) = (Self::pipe_td(i, p.next), Self::pipe_td(i, 1 - p.next));
        let buf = self.bus(Self::pipe_buf(i));
        self.write_td(cur, TD_DP_IN | TD_R | TD_DI_NONE | TD_T_CARRY, buf, self.bus(other), buf + p.len as u32 - 1);
        self.regs.sync();
        self.pool.write32(Self::pipe_ed(i) + 4, self.bus(other));
        self.regs.sync();
        self.pipes[i] = Some(Pipe { next: 1 - p.next, ..p });
    }
}

impl<B: Block, P: Pool> HostController for Ohci<B, P> {
    fn stall_us(&mut self, us: u32) {
        self.regs.stall_us(us);
    }

    fn frame_number(&mut self) -> u16 {
        self.regs.read32(FM_NUMBER) as u16
    }

    fn root_ports(&mut self) -> u8 {
        self.ports
    }

    fn root_port_status(&mut self, port: u8) -> PortStatus {
        let v = self.regs.read32(Self::port_off(port));
        PortStatus {
            connected: v & PORT_CCS != 0,
            enabled: v & PORT_PES != 0,
            powered: v & PORT_PPS != 0,
            low_speed: v & PORT_LSDA != 0,
            over_current: v & (1 << 3) != 0,
            connect_change: v & PORT_CSC != 0,
        }
    }

    fn root_port_power(&mut self, port: u8, on: bool) {
        if on {
            if self.ganged {
                self.regs.write32(RH_STATUS, RHS_LPSC);
            }
            self.regs.write32(Self::port_off(port), PORT_PPS);
            // IRIX waits up to a second for the power bit to read back
            for _ in 0..100 {
                if self.regs.read32(Self::port_off(port)) & PORT_PPS != 0 {
                    break;
                }
                self.regs.stall_us(10_000);
            }
        } else if self.ganged {
            self.regs.write32(RH_STATUS, RHS_LPS);
        } else {
            self.regs.write32(Self::port_off(port), PORT_CLEAR_POWER);
        }
    }

    fn root_port_clear_changes(&mut self, port: u8) {
        self.regs.write32(Self::port_off(port), PORT_CHANGES);
    }

    fn root_port_reset(&mut self, port: u8) -> Result<Speed, Error> {
        let off = Self::port_off(port);
        // Each OpenHCI pulse is 10 ms; a root port must signal reset for 50 ms in all, in pulses at
        // least 10 ms long and less than 3 ms apart (USB 2.0 7.1.7.5, table 7-13)
        for _ in 0..RESET_PULSES {
            self.regs.write32(off, PORT_PRS);
            let mut done = false;
            for _ in 0..200 {
                self.regs.stall_us(1000);
                if self.regs.read32(off) & PORT_PRSC != 0 {
                    self.regs.write32(off, PORT_PRSC);
                    done = true;
                    break;
                }
            }
            if !done {
                return Err(Error::Timeout);
            }
            if self.regs.read32(off) & PORT_CCS == 0 {
                return Err(Error::Disconnected);
            }
        }
        let mut v = self.regs.read32(off);
        if v & PORT_PES == 0 {
            // the controller leaves a reset port disabled when the device went away
            self.regs.write32(off, PORT_PES);
            v = self.regs.read32(off);
            if v & PORT_PES == 0 {
                return Err(Error::Disconnected);
            }
        }
        Ok(if v & PORT_LSDA != 0 { Speed::Low } else { Speed::Full })
    }

    fn root_power_good_ms(&mut self) -> u32 {
        self.power_good_ms.max(2)
    }

    fn control(&mut self, target: Target, setup: &Setup, data: &mut [u8]) -> Result<usize, Error> {
        self.control_xfer(target, setup, data)
    }

    fn open_interrupt(&mut self, t: Target, _interval_ms: u8) -> Result<PipeId, Error> {
        if !full_or_low_speed(&t) {
            return Err(Error::Unsupported);
        }
        let i = self.pipes.iter().position(Option::is_none).ok_or(Error::Unsupported)?;
        let len = (t.max_packet as usize).min(PIPE_BUF) as u8;
        self.pipes[i] = Some(Pipe { next: 0, len });
        let ed = Self::pipe_ed(i);
        let ed0 = (t.addr as u32 & 0x7f) | (t.endpoint as u32 & 0xf) << 7 | 2 << 11 | (t.max_packet as u32 & 0x7ff) << 16
            | if t.speed == Speed::Low { ED_LOW_SPEED } else { 0 };
        // an empty queue (head and tail on slot 0), then `arm` hands the controller its first TD
        let a = Self::pipe_td(i, 0);
        self.write_td(a, 0, 0, 0, 0);
        self.write_td(Self::pipe_td(i, 1), 0, 0, 0, 0);
        self.pool.write32(ed, ed0 | ED_SKIP);
        self.pool.write32(ed + 4, self.bus(a));
        self.pool.write32(ed + 8, self.bus(a));
        self.pool.write32(ed + 12, 0);
        self.arm(i);
        // link at the end of the periodic chain, then let the controller see it
        let last = self.chain_end();
        self.pool.write32(last + 12, self.bus(ed));
        self.regs.sync();
        self.pool.write32(ed, ed0);
        Ok(PipeId(i as u8))
    }

    fn poll_interrupt(&mut self, pipe: PipeId, buf: &mut [u8]) -> Poll {
        self.ack_done();
        let i = pipe.0 as usize;
        let Some(p) = self.pipes.get(i).copied().flatten() else { return Poll::Failed(Error::Disconnected) };
        // the TD the controller took last is the one `arm` did not just fill
        let done = Self::pipe_td(i, 1 - p.next);
        let d0 = self.pool.read32(done);
        let cc = td_cc(d0);
        if cc == CC_NOT_ACCESSED {
            return Poll::Idle;
        }
        if cc != 0 {
            // the ED halted: clear the halt and start over from the TD that was refused
            let head = self.pool.read32(Self::pipe_ed(i) + 8);
            self.pool.write32(Self::pipe_ed(i) + 8, head & !ED_HALTED);
            self.arm(i);
            return Poll::Failed(Self::cc_error(cc));
        }
        let cbp = self.pool.read32(done + 4);
        let start = self.bus(Self::pipe_buf(i));
        let moved = if cbp == 0 { p.len as usize } else { (cbp - start) as usize };
        let n = moved.min(buf.len()).min(PIPE_BUF);
        self.pool.read(Self::pipe_buf(i), &mut buf[..n]);
        self.arm(i);
        Poll::Data(n)
    }

    fn close_pipe(&mut self, pipe: PipeId) {
        let i = pipe.0 as usize;
        if self.pipes.get(i).copied().flatten().is_none() {
            return;
        }
        let ed = Self::pipe_ed(i);
        let e0 = self.pool.read32(ed);
        self.pool.write32(ed, e0 | ED_SKIP);
        self.regs.sync();
        self.wait_frame();
        // unlink: whatever pointed at this ED now points at its successor
        let next = self.pool.read32(ed + 12);
        let mut prev = ED_PERIODIC_HEAD;
        while self.pool.read32(prev + 12) != self.bus(ed) {
            match self.pool.read32(prev + 12) {
                0 => break,
                n => prev = n - self.bus(0),
            }
        }
        if self.pool.read32(prev + 12) == self.bus(ed) {
            self.pool.write32(prev + 12, next);
        }
        self.pool.write32(ed + 12, 0);
        self.pipes[i] = None;
    }
}
