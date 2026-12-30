//! The EHCI controller as a [`usb::HostController`]: it is polled (its interrupts stay off), keeps its
//! schedules in one DMA [`Pool`], runs only high speed devices itself and hands every other device to
//! a companion controller with the port-owner bit. Written from Linux's `ehci-hcd.c`, `ehci-hub.c`,
//! `ehci-q.c` and `pci-quirks.c` (software expectation, see the crate documentation).
//!
//! Byte order: descriptors are little-endian words as the controller reads them. A [`Pool`] on a
//! little-endian CPU behind a bridge in natural-lane mode stores plain `u32`s.

use crate::regs::*;
use mmio::Block;
use usb::{Error, HostController, PipeId, Poll, PortStatus, Setup, Speed, Target};

/// Descriptor and buffer memory the controller can reach, addressed by offset from its start.
pub trait Pool {
    fn read32(&self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
    fn read(&self, off: u32, out: &mut [u8]);
    fn write(&mut self, off: u32, data: &[u8]);
    /// The address the controller uses for offset 0 (a PCI bus address), 4096-byte aligned: the periodic
    /// frame list sits at offset 0.
    fn bus_base(&self) -> u32;
}

/// The device's PCI configuration space, for the legacy support capability. NT 4.0's `HalSetBusData` writes
/// from offset 0, so the driver implements `write32` as a read-modify-write of the space up to that dword.
pub trait Cfg {
    fn read32(&mut self, off: u32) -> u32;
    fn write32(&mut self, off: u32, v: u32);
}

/// Bytes of pool memory the controller layout uses.
pub const POOL_BYTES: u32 = 0x2000;
pub const MAX_PIPES: usize = 4;

const FRAME_LIST: u32 = 0x0000;
const FRAME_LIST_ENTRIES: u32 = 1024;
/// The periodic schedule's first element: a halted queue head every frame list entry points at, so pipes can
/// be linked and unlinked behind it without touching the frame list.
const SENTINEL_QH: u32 = 0x1000;
/// The async schedule's head (H bit set, halted): the one queue head that is always linked.
const ASYNC_HEAD_QH: u32 = 0x1060;

/// Memory a queue head and a queue element transfer descriptor take, rounded to the 32-byte alignment the
/// controller requires. The extended buffer words (EHCI's 64-bit addressing) stay zero: the pool is below 4 GiB.
const QH_BYTES: u32 = 0x60;
const QTD_BYTES: u32 = 0x40;
const QH_NEXT: u32 = 0x00;
const QH_INFO1: u32 = 0x04;
const QH_INFO2: u32 = 0x08;
const QH_OV_NEXT: u32 = 0x10;
const QH_OV_ALT: u32 = 0x14;
const QH_OV_TOKEN: u32 = 0x18;
const QTD_NEXT: u32 = 0x00;
const QTD_ALT: u32 = 0x04;
const QTD_TOKEN: u32 = 0x08;
const QTD_BUF: u32 = 0x0c;

/// Linux waits up to 250 ms for a controller reset to finish.
const RESET_WAIT_US: u32 = 250_000;
/// A root port signals reset for at least 50 ms (USB 2.0 table 7-14, TDRSTR) and the controller ends it within 2 ms.
const PORT_RESET_MS: u32 = 50;
const PORT_RESET_END_US: u32 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitError {
    /// The window does not read as an EHCI: no device, HCIVERSION 0 or a capability length that cannot reach CONFIGFLAG.
    NotEhci,
    /// HCSPARAMS says there are no ports.
    NoPorts,
    /// A running controller did not halt when told to stop.
    Halt,
    /// HCRESET did not clear.
    Reset,
    /// The controller did not come out of halt, or its schedules did not start.
    Run,
}

/// How [`take_from_bios`] found the legacy support capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handoff {
    /// HCCPARAMS names no extended capability, or none is legacy support: nothing to ask for.
    NoCapability,
    /// The firmware did not hold the controller.
    NotHeld,
    /// The firmware held it and let go after the OS semaphore was set.
    Released,
    /// The firmware kept it past a second, so its semaphore was cleared by force.
    Forced,
}

/// Takes the controller from firmware that uses it through the legacy support capability (EHCI extended
/// capability 1, in PCI configuration space at the offset HCCPARAMS names): sets the OS-owned semaphore, waits up
/// to a second for the BIOS-owned one to clear, clears it by force if it does not, and turns off the capability's
/// system management interrupts. When the firmware had held the controller its CONFIGFLAG is cleared too,
/// as no power session survives that. Whether the stock SGI PROM ever holds a controller this way is unknown.
pub fn take_from_bios<B: Block, C: Cfg>(regs: &mut B, cfg: &mut C) -> Handoff {
    let cap = regs.read32(CAP_LENGTH_VERSION);
    if cap == 0xffff_ffff || cap >> 16 == 0 {
        return Handoff::NoCapability;
    }
    let op = cap & 0xff;
    let mut offset = regs.read32(HCCPARAMS) >> 8 & 0xff;
    // a capability list lives above the standard header, and a loop in it must not hang the driver
    for _ in 0..64 {
        if offset < 0x40 {
            break;
        }
        let dword = cfg.read32(offset);
        if dword & 0xff == 1 {
            return legacy_handoff(regs, cfg, op, offset, dword);
        }
        offset = dword >> 8 & 0xff;
    }
    Handoff::NoCapability
}

fn legacy_handoff<B: Block, C: Cfg>(regs: &mut B, cfg: &mut C, op: u32, offset: u32, mut dword: u32) -> Handoff {
    let held = dword & USBLEGSUP_BIOS != 0;
    if held {
        cfg.write32(offset, dword | USBLEGSUP_OS);
        for _ in 0..100 {
            if dword & USBLEGSUP_BIOS == 0 {
                break;
            }
            regs.stall_us(10_000);
            dword = cfg.read32(offset);
        }
    }
    let forced = dword & USBLEGSUP_BIOS != 0;
    if forced {
        cfg.write32(offset, dword & !USBLEGSUP_BIOS);
    }
    cfg.write32(offset + USBLEGCTLSTS, 0);
    if held {
        regs.write32(op + CONFIGFLAG, 0);
    }
    match (held, forced) {
        (false, _) => Handoff::NotHeld,
        (true, false) => Handoff::Released,
        (true, true) => Handoff::Forced,
    }
}

// Pool layout past the frame list (4096 bytes at 0): the heads, the control transfer's queue head and three
// qTDs, the interrupt pipes' queue heads each followed by its ring of qTDs, then the buffers.
const CTL_QH: u32 = 0x10c0;
const CTL_QTD: u32 = 0x1120;
const PIPE_BASE: u32 = 0x1200;
const PIPE_RING: u32 = 4;
const PIPE_BYTES: u32 = QH_BYTES + PIPE_RING * QTD_BYTES;
const BUF_SETUP: u32 = 0x1800;
const BUF_DATA: u32 = 0x1a00;
const BUF_PIPE: u32 = 0x1c00;
const PIPE_BUF: usize = 8;

/// The largest control data stage: one qTD, inside one page.
pub const CONTROL_DATA_MAX: usize = 0x200;

#[derive(Clone, Copy)]
struct Pipe {
    len: u8,
    /// The qTD slot holding the oldest transfer the controller may have finished.
    head: u8,
    /// The slot with no transfer, the end of the chain the controller follows.
    dummy: u8,
}

pub struct Ehci<B: Block, P: Pool> {
    regs: B,
    pool: P,
    /// Offset of the operational registers (CAPLENGTH).
    op: u32,
    ports: u8,
    ppc: bool,
    pipes: [Option<Pipe>; MAX_PIPES],
    /// Frame counter state: the controller's 11-bit frame number extended to 16 bits.
    frame_last: u16,
    frame_count: u16,
}

impl<B: Block, P: Pool> Ehci<B, P> {
    pub fn new(regs: B, pool: P) -> Self {
        Ehci { regs, pool, op: 0, ports: 0, ppc: false, pipes: [None; MAX_PIPES], frame_last: 0, frame_count: 0 }
    }

    pub fn pool(&mut self) -> &mut P {
        &mut self.pool
    }

    fn bus(&self, off: u32) -> u32 {
        self.pool.bus_base().wrapping_add(off)
    }

    fn rd(&mut self, reg: u32) -> u32 {
        self.regs.read32(self.op + reg)
    }

    fn wr(&mut self, reg: u32, v: u32) {
        self.regs.write32(self.op + reg, v)
    }

    /// Polls an operational register until `v & mask == want`, for up to `us` microseconds in 100 us steps.
    fn wait(&mut self, reg: u32, mask: u32, want: u32, us: u32) -> bool {
        for _ in 0..us.div_ceil(100) {
            if self.rd(reg) & mask == want {
                return true;
            }
            self.regs.stall_us(100);
        }
        self.rd(reg) & mask == want
    }

    /// Resets the controller, points it at the schedules in the pool, runs it and sets CONFIGFLAG so it owns the
    /// root ports (EHCI 0.95 4.1 and Linux's `ehci_reset` and `ehci_run`). Interrupts stay off. Ports are left
    /// unpowered until `scan_root` when HCSPARAMS says they can be.
    pub fn init(&mut self) -> Result<(), InitError> {
        let cap = self.regs.read32(CAP_LENGTH_VERSION);
        let (len, version) = (cap & 0xff, cap >> 16);
        if cap == 0xffff_ffff || version == 0 || len < 0x0c {
            return Err(InitError::NotEhci);
        }
        self.op = len;
        let hcs = self.regs.read32(HCSPARAMS);
        let hcc = self.regs.read32(HCCPARAMS);
        self.ports = (hcs & HCS_N_PORTS) as u8;
        self.ppc = hcs & HCS_PPC != 0;
        if self.ports == 0 {
            return Err(InitError::NoPorts);
        }

        // a controller must be halted before it is reset
        let cmd = self.rd(USBCMD);
        if cmd & CMD_RUN != 0 {
            self.wr(USBCMD, cmd & !(CMD_RUN | CMD_ASE | CMD_PSE));
        }
        if !self.wait(USBSTS, STS_HALT, STS_HALT, 16_000) {
            return Err(InitError::Halt);
        }
        self.wr(USBCMD, CMD_RESET);
        if !self.wait(USBCMD, CMD_RESET, 0, RESET_WAIT_US) {
            return Err(InitError::Reset);
        }

        self.wr(USBINTR, 0);
        self.wr(USBSTS, STS_CLEAR);
        if hcc & HCC_64BIT != 0 {
            // every descriptor and buffer is below 4 GiB
            self.wr(CTRLDSSEGMENT, 0);
        }
        self.init_pool();
        self.wr(PERIODICLISTBASE, self.bus(FRAME_LIST));
        self.wr(ASYNCLISTADDR, self.bus(ASYNC_HEAD_QH));
        self.regs.sync();
        self.wr(USBCMD, CMD_RUN | CMD_ASE | CMD_PSE | CMD_ITC_8);
        if !self.wait(USBSTS, STS_HALT | STS_ASS | STS_PSS, STS_ASS | STS_PSS, 20_000) {
            return Err(InitError::Run);
        }
        // after RUN: Linux sets it last, and the root ports then belong to this controller
        self.wr(CONFIGFLAG, FLAG_CF);
        Ok(())
    }

    fn init_pool(&mut self) {
        for off in (0..POOL_BYTES).step_by(4) {
            self.pool.write32(off, 0);
        }
        let sentinel = self.bus(SENTINEL_QH) | LINK_QH;
        for i in 0..FRAME_LIST_ENTRIES {
            self.pool.write32(FRAME_LIST + 4 * i, sentinel);
        }
        // both heads are halted queues, so neither runs a transaction; the H bit marks the async one as the head of
        // the reclamation list. A periodic queue head needs an S-mask and a multiplier all the same (EHCI 1.0 4.10.7, 3.6.2)
        self.pool.write32(SENTINEL_QH + QH_NEXT, LINK_T);
        self.pool.write32(SENTINEL_QH + QH_INFO1, QH_HIGH_SPEED);
        self.pool.write32(SENTINEL_QH + QH_INFO2, 1 << 30 | 0x01);
        self.pool.write32(SENTINEL_QH + QH_OV_NEXT, LINK_T);
        self.pool.write32(SENTINEL_QH + QH_OV_ALT, LINK_T);
        self.pool.write32(SENTINEL_QH + QH_OV_TOKEN, QTD_HALT);
        self.pool.write32(ASYNC_HEAD_QH + QH_NEXT, self.bus(ASYNC_HEAD_QH) | LINK_QH);
        self.pool.write32(ASYNC_HEAD_QH + QH_INFO1, QH_HEAD);
        self.pool.write32(ASYNC_HEAD_QH + QH_OV_NEXT, LINK_T);
        self.pool.write32(ASYNC_HEAD_QH + QH_OV_ALT, LINK_T);
        self.pool.write32(ASYNC_HEAD_QH + QH_OV_TOKEN, QTD_HALT);
    }

    /// Stops the controller and gives the root ports to the companions: no schedule is walked and no DMA
    /// happens after this returns (Linux's `ehci_silence_controller`).
    pub fn stop(&mut self) {
        self.wr(USBINTR, 0);
        let cmd = self.rd(USBCMD);
        self.wr(USBCMD, cmd & !(CMD_RUN | CMD_ASE | CMD_PSE));
        self.wait(USBSTS, STS_HALT, STS_HALT, 16_000);
        self.wr(CONFIGFLAG, 0);
        self.wr(USBSTS, STS_CLEAR);
    }

    fn write_qtd(&mut self, off: u32, next: u32, alt: u32, buf: u32, token: u32) {
        self.pool.write32(off + QTD_NEXT, next);
        self.pool.write32(off + QTD_ALT, alt);
        // five page pointers: the first is the buffer, the rest the pages after it, used only by a transfer that crosses
        let page = self.bus(buf) & !0xfff;
        self.pool.write32(off + QTD_BUF, self.bus(buf));
        for i in 1..5 {
            self.pool.write32(off + QTD_BUF + 4 * i, page.wrapping_add(0x1000 * i));
        }
        self.regs.sync();
        // the token activates it, so it goes last
        self.pool.write32(off + QTD_TOKEN, token);
    }

    /// A queue head not yet linked anywhere, its overlay pointing at `first`.
    fn write_qh(&mut self, off: u32, info1: u32, info2: u32, first: u32) {
        self.pool.write32(off + QH_NEXT, LINK_T);
        self.pool.write32(off + QH_INFO1, info1);
        self.pool.write32(off + QH_INFO2, info2);
        // current qTD, then the overlay: next, alternate, an inactive token and no buffers
        for w in (0x0c..0x48).step_by(4) {
            self.pool.write32(off + w, 0);
        }
        self.pool.write32(off + QH_OV_NEXT, self.bus(first));
        self.pool.write32(off + QH_OV_ALT, LINK_T);
    }

    /// The queue head words for a target. A full or low speed device is reached through its high speed
    /// hub's translator, so the target must name one; a high speed device must not.
    fn endpoint_words(t: &Target, control: bool) -> Result<(u32, u32), Error> {
        let split = t.speed != Speed::High;
        if split != t.tt.is_some() {
            // a full or low speed device on an EHCI root port is the companion's, never ours
            return Err(Error::Unsupported);
        }
        let eps = match t.speed {
            Speed::Low => QH_LOW_SPEED,
            Speed::Full => QH_FULL_SPEED,
            Speed::High => QH_HIGH_SPEED,
        };
        let mut info1 = (t.addr as u32 & 0x7f) | (t.endpoint as u32 & 0xf) << 8 | eps;
        // multiplier 1: one transaction per microframe
        let mut info2 = 1 << 30;
        let mut maxp = t.max_packet as u32 & 0x7ff;
        if control {
            // the data toggle comes from each qTD; Linux reloads a NAK counter of 4 for high speed only
            info1 |= QH_TOGGLE_CTL;
            if split {
                info1 |= QH_CONTROL_EP;
            } else {
                info1 |= 4 << 28;
                maxp = 64;
            }
        }
        info1 |= maxp << 16;
        if let Some(tt) = t.tt {
            info2 |= (tt.hub as u32 & 0x7f) << 16 | (tt.port as u32 & 0x7f) << 23;
        }
        Ok((info1, info2))
    }

    fn halt_error(token: u32) -> Error {
        // the order of Linux's qtd_copy_status
        if token & QTD_BABBLE != 0 || (token & QTD_MMF != 0 && token >> 8 & 3 == PID_IN) {
            Error::Transfer
        } else if token >> 10 & 3 != 0 {
            // halted with error credit left: the device answered STALL
            Error::Stall
        } else if token & (QTD_MMF | QTD_DBE) != 0 {
            Error::Transfer
        } else if token & QTD_XACT != 0 {
            Error::Timeout
        } else {
            Error::Transfer
        }
    }

    fn token(toggle: bool, bytes: u32, pid: u32) -> u32 {
        (toggle as u32) << 31 | bytes << 16 | 3 << 10 | pid << 8 | QTD_ACTIVE
    }

    fn control_xfer(&mut self, t: Target, s: &Setup, data: &mut [u8]) -> Result<usize, Error> {
        let n = data.len();
        if n > CONTROL_DATA_MAX {
            return Err(Error::Unsupported);
        }
        let (info1, info2) = Self::endpoint_words(&t, true)?;
        let inbound = s.is_in();
        self.pool.write(BUF_SETUP, &s.to_bytes());
        if n > 0 && !inbound {
            self.pool.write(BUF_DATA, data);
        }
        let (setup_q, data_q, status_q) = (CTL_QTD, CTL_QTD + QTD_BYTES, CTL_QTD + 2 * QTD_BYTES);
        let has_data = n > 0;
        let after_setup = if has_data { data_q } else { status_q };
        self.write_qtd(setup_q, self.bus(after_setup), LINK_T, BUF_SETUP, Self::token(false, 8, PID_SETUP));
        if has_data {
            // a short IN data stage skips to the status stage through the alternate pointer
            let (pid, alt) = if inbound { (PID_IN, self.bus(status_q)) } else { (PID_OUT, LINK_T) };
            self.write_qtd(data_q, self.bus(status_q), alt, BUF_DATA, Self::token(true, n as u32, pid));
        }
        // the status stage runs the other way, zero length, DATA1
        let status_pid = if has_data && inbound { PID_OUT } else { PID_IN };
        self.write_qtd(status_q, LINK_T, LINK_T, BUF_DATA, Self::token(true, 0, status_pid) | QTD_IOC);
        self.write_qh(CTL_QH, info1, info2, setup_q);

        // link behind the head: the controller sees the queue head with its overlay complete
        let head_next = self.pool.read32(ASYNC_HEAD_QH + QH_NEXT);
        self.pool.write32(CTL_QH + QH_NEXT, head_next);
        self.regs.sync();
        self.pool.write32(ASYNC_HEAD_QH + QH_NEXT, self.bus(CTL_QH) | LINK_QH);
        self.regs.sync();

        let mut timed_out = true;
        for _ in 0..5000 {
            self.regs.stall_us(200);
            let toks = [setup_q, data_q, status_q].map(|q| self.pool.read32(q + QTD_TOKEN));
            let halted = toks.iter().enumerate().any(|(i, tok)| (i != 1 || has_data) && tok & QTD_HALT != 0);
            if toks[2] & QTD_ACTIVE == 0 || halted {
                timed_out = false;
                break;
            }
        }
        self.unlink_async(CTL_QH);
        if timed_out {
            return Err(Error::Timeout);
        }

        for (q, present) in [(setup_q, true), (data_q, has_data), (status_q, true)] {
            let tok = self.pool.read32(q + QTD_TOKEN);
            if present && tok & QTD_HALT != 0 {
                return Err(Self::halt_error(tok));
            }
            if present && tok & QTD_ACTIVE != 0 {
                // an earlier stage is still waiting: nothing halted it, so the controller never got here
                return Err(Error::Transfer);
            }
        }
        if !has_data {
            return Ok(0);
        }
        let moved = n - qtd_length(self.pool.read32(data_q + QTD_TOKEN)) as usize;
        if inbound {
            self.pool.read(BUF_DATA, &mut data[..moved]);
        }
        Ok(moved)
    }

    /// Takes a queue head out of the async list and rings the doorbell, so the controller is known to hold no
    /// reference to it when this returns (EHCI 0.95 4.8.2, Linux's `start_iaa_cycle`).
    fn unlink_async(&mut self, qh: u32) {
        let next = self.pool.read32(qh + QH_NEXT);
        let mut prev = ASYNC_HEAD_QH;
        // the list holds the head and at most the control queue head: walk it anyway
        for _ in 0..4 {
            let n = self.pool.read32(prev + QH_NEXT);
            if n == self.bus(qh) | LINK_QH {
                self.pool.write32(prev + QH_NEXT, next);
                break;
            }
            prev = (n & !0x1f).wrapping_sub(self.bus(0));
        }
        self.regs.sync();
        let cmd = self.rd(USBCMD);
        self.wr(USBCMD, cmd | CMD_IAAD);
        // a controller that is not running never answers: the list is then not being walked either
        self.wait(USBSTS, STS_IAA, STS_IAA, 20_000);
        self.wr(USBSTS, STS_IAA);
        let cmd = self.rd(USBCMD);
        self.wr(USBCMD, cmd & !CMD_IAAD);
    }

    fn pipe_qh(i: usize) -> u32 {
        PIPE_BASE + PIPE_BYTES * i as u32
    }

    fn pipe_qtd(i: usize, slot: u8) -> u32 {
        Self::pipe_qh(i) + QH_BYTES + QTD_BYTES * slot as u32
    }

    fn pipe_buf(i: usize, slot: u8) -> u32 {
        BUF_PIPE + (PIPE_BUF as u32) * (PIPE_RING * i as u32 + slot as u32)
    }

    /// An interrupt IN pipe: a queue head in the periodic list, polled in the first microframe of every frame, with
    /// a ring of qTDs the poll keeps full. The last slot is a dummy the controller follows to and finds idle, as in
    /// Linux's `qh_append_tds`.
    fn open_pipe(&mut self, t: Target) -> Result<PipeId, Error> {
        let (info1, mut info2) = Self::endpoint_words(&t, false)?;
        // start the transaction in microframe 0; a split one is completed in microframes 2 to 4 (USB 2.0 11.18.4,
        // Linux's check_intr_schedule)
        info2 |= 0x01;
        if t.speed != Speed::High {
            info2 |= 0x1c << 8;
        }
        let i = self.pipes.iter().position(Option::is_none).ok_or(Error::Unsupported)?;
        let len = (t.max_packet as usize).clamp(1, PIPE_BUF) as u32;
        let last = PIPE_RING as u8 - 1;
        for slot in 0..last {
            let tok = Self::token(false, len, PID_IN);
            let next = self.bus(Self::pipe_qtd(i, slot + 1));
            self.write_qtd(Self::pipe_qtd(i, slot), next, next, Self::pipe_buf(i, slot), tok);
        }
        self.write_qtd(Self::pipe_qtd(i, last), LINK_T, LINK_T, Self::pipe_buf(i, last), 0);
        let qh = Self::pipe_qh(i);
        self.write_qh(qh, info1, info2, Self::pipe_qtd(i, 0));
        // link behind the sentinel with the queue head complete
        let next = self.pool.read32(SENTINEL_QH + QH_NEXT);
        self.pool.write32(qh + QH_NEXT, next);
        self.regs.sync();
        self.pool.write32(SENTINEL_QH + QH_NEXT, self.bus(qh) | LINK_QH);
        self.regs.sync();
        self.pipes[i] = Some(Pipe { len: len as u8, head: 0, dummy: last });
        Ok(PipeId(i as u8))
    }

    fn poll_pipe(&mut self, i: usize, buf: &mut [u8]) -> Poll {
        let Some(p) = self.pipes.get(i).copied().flatten() else { return Poll::Failed(Error::Disconnected) };
        let qh = Self::pipe_qh(i);
        let head = Self::pipe_qtd(i, p.head);
        let tok = self.pool.read32(head + QTD_TOKEN);
        if tok & QTD_ACTIVE != 0 {
            // A controller that ran out of transfers may have taken the idle dummy into the queue head's overlay
            // (Linux's QH_UNLINK_DUMMY_OVERLAY) and now has nothing to follow: point it at the live transfer.
            // Only an inactive overlay with no next pointer is touched, which the controller cannot be running.
            let ov = self.pool.read32(qh + QH_OV_TOKEN);
            if ov & (QTD_ACTIVE | QTD_HALT) == 0 && self.pool.read32(qh + QH_OV_NEXT) & LINK_T != 0 {
                self.pool.write32(qh + QH_OV_NEXT, self.bus(head));
            }
            return Poll::Idle;
        }
        let failed = tok & QTD_HALT != 0;
        let got = (p.len as u32).saturating_sub(qtd_length(tok)) as usize;
        let n = got.min(buf.len()).min(PIPE_BUF);
        if !failed {
            self.pool.read(Self::pipe_buf(i, p.head), &mut buf[..n]);
        }
        // the retired slot becomes the new dummy and the old dummy the newest transfer
        self.write_qtd(head, LINK_T, LINK_T, Self::pipe_buf(i, p.head), 0);
        let d = p.dummy;
        // a short report must not stop the queue, so the alternate pointer follows the same chain
        self.write_qtd(Self::pipe_qtd(i, d), self.bus(head), self.bus(head), Self::pipe_buf(i, d), Self::token(false, p.len as u32, PID_IN));
        self.pipes[i] = Some(Pipe { head: (p.head + 1) % PIPE_RING as u8, dummy: p.head, ..p });
        if failed {
            // a halted queue is not touched by the controller: clear the halt, keep the toggle, and it goes on
            // with the next transfer the overlay already names
            let ov = self.pool.read32(qh + QH_OV_TOKEN);
            if ov & QTD_HALT != 0 {
                self.pool.write32(qh + QH_OV_TOKEN, ov & QTD_TOGGLE);
            }
            return Poll::Failed(Self::halt_error(tok));
        }
        Poll::Data(n)
    }

    fn close(&mut self, i: usize) {
        if self.pipes.get(i).copied().flatten().is_none() {
            return;
        }
        let qh = Self::pipe_qh(i);
        let me = self.bus(qh) | LINK_QH;
        let next = self.pool.read32(qh + QH_NEXT);
        let mut prev = SENTINEL_QH;
        for _ in 0..MAX_PIPES + 1 {
            let n = self.pool.read32(prev + QH_NEXT);
            if n == me {
                self.pool.write32(prev + QH_NEXT, next);
                break;
            }
            if n & LINK_T != 0 {
                break;
            }
            prev = (n & !0x1f).wrapping_sub(self.bus(0));
        }
        self.regs.sync();
        // the controller may be partway through this queue head: a frame and a little more is enough to leave it
        self.regs.stall_us(3_000);
        self.pipes[i] = None;
    }

    fn port_off(port: u8) -> u32 {
        PORTSC + 4 * (port as u32 - 1)
    }

    fn port_reg(&mut self, port: u8) -> u32 {
        self.rd(Self::port_off(port))
    }

    /// Writes a port register without clearing a change bit or flipping a bit the read cannot be trusted to
    /// restore: the change bits are write-one-to-clear, so only `set` may name them.
    fn port_write(&mut self, port: u8, keep: u32, set: u32) {
        self.wr(Self::port_off(port), keep & !PORT_RWC_BITS | set);
    }

    /// Releases a port to its companion controller. The port then reads as empty here.
    fn hand_off(&mut self, port: u8) {
        let v = self.port_reg(port);
        self.port_write(port, v, PORT_OWNER);
    }
}

impl<B: Block, P: Pool> HostController for Ehci<B, P> {
    fn stall_us(&mut self, us: u32) {
        self.regs.stall_us(us);
    }

    fn frame_number(&mut self) -> u16 {
        // FRINDEX bits 13:3 count frames and wrap at 2048; the class driver wants 16 bits
        let now = (self.rd(FRINDEX) >> 3 & 0x7ff) as u16;
        self.frame_count = self.frame_count.wrapping_add(now.wrapping_sub(self.frame_last) & 0x7ff);
        self.frame_last = now;
        self.frame_count
    }

    fn root_ports(&mut self) -> u8 {
        self.ports
    }

    fn root_port_status(&mut self, port: u8) -> PortStatus {
        let v = self.port_reg(port);
        PortStatus {
            connected: v & PORT_CONNECT != 0,
            enabled: v & PORT_PE != 0,
            powered: !self.ppc || v & PORT_POWER != 0,
            low_speed: v & PORT_PE == 0 && port_low_speed(v),
            over_current: v & PORT_OC != 0,
            connect_change: v & PORT_CSC != 0,
        }
    }

    fn root_port_power(&mut self, port: u8, on: bool) {
        // without port power control the ports are always powered and PORT_POWER reads 1 and ignores writes
        if self.ppc {
            let v = self.port_reg(port);
            let v = if on { v | PORT_POWER } else { v & !PORT_POWER };
            self.port_write(port, v, 0);
        }
    }

    fn root_port_clear_changes(&mut self, port: u8) {
        let v = self.port_reg(port);
        self.port_write(port, v, v & PORT_RWC_BITS);
    }

    fn root_port_reset(&mut self, port: u8) -> Result<Speed, Error> {
        let v = self.port_reg(port);
        if v & PORT_CONNECT == 0 {
            return Err(Error::Disconnected);
        }
        // a device that pulls the line to K is low speed and cannot chirp: it is the companion's without a reset
        if v & PORT_PE == 0 && port_low_speed(v) {
            self.hand_off(port);
            return Err(Error::Unsupported);
        }
        // the reset bit and a disabled port in one write (EHCI 0.95 2.3.9, as Linux's ehci_hub_control)
        self.port_write(port, v & !PORT_PE, PORT_RESET);
        self.regs.stall_us(PORT_RESET_MS * 1000);
        let v = self.port_reg(port);
        self.port_write(port, v & !PORT_RESET, 0);
        let off = Self::port_off(port);
        let mut ended = false;
        for _ in 0..PORT_RESET_END_US / 100 {
            if self.regs.read32(self.op + off) & PORT_RESET == 0 {
                ended = true;
                break;
            }
            self.regs.stall_us(100);
        }
        if !ended {
            return Err(Error::Timeout);
        }
        let v = self.port_reg(port);
        if v & PORT_CONNECT == 0 {
            return Err(Error::Disconnected);
        }
        // a device that did not chirp to high speed leaves the port disabled: it is full speed and the companion's
        if v & PORT_PE == 0 {
            self.hand_off(port);
            return Err(Error::Unsupported);
        }
        Ok(Speed::High)
    }

    fn root_power_good_ms(&mut self) -> u32 {
        // an EHCI states no power-good time; Linux's root hub descriptor says 20 ms
        20
    }

    fn control(&mut self, target: Target, setup: &Setup, data: &mut [u8]) -> Result<usize, Error> {
        self.control_xfer(target, setup, data)
    }

    fn open_interrupt(&mut self, target: Target, _interval_ms: u8) -> Result<PipeId, Error> {
        self.open_pipe(target)
    }

    fn poll_interrupt(&mut self, pipe: PipeId, buf: &mut [u8]) -> Poll {
        self.poll_pipe(pipe.0 as usize, buf)
    }

    fn close_pipe(&mut self, pipe: PipeId) {
        self.close(pipe.0 as usize);
    }
}
