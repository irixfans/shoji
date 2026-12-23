//! The QLogic ISP12160 (dual-channel Ultra3 SCSI, PCI 1077:1216) from the host side: the mailbox
//! protocol, the firmware download, the request and response queues and the SCSI command entries.
//! Adapted from OpenBSD's `qlw(4)` (ISC licence, see README.md); the register map and the facts it
//! rests on are `devices/isp12160` in the chips repository. Registers are 16 bits wide, little-endian.
#![no_std]

#[cfg(test)]
extern crate std;
#[cfg(test)]
mod tests;

use core::ptr::{copy_nonoverlapping, read_volatile};
use core::sync::atomic::{fence, Ordering};

/// QLogic's public firmware 10.04.41 for this part, as little-endian 16-bit words; the notice is in `firmware/LICENSE`.
pub static FIRMWARE: &[u8] = include_bytes!("../firmware/isp12160.bin");

/// The chip's register window: 16-bit accesses by byte offset, and a busy wait.
pub trait Hw {
    fn read(&mut self, off: u32) -> u16;
    fn write(&mut self, off: u32, v: u16);
    fn stall_us(&mut self, us: u32);
}

pub const PCI_VENDOR: u16 = 0x1077;
pub const PCI_DEVICE: u16 = 0x1216;

/// What a PCI miniport tells ScsiPort so it finds the chip itself: the ids as ASCII hex, the form `HW_INITIALIZATION_DATA` takes.
pub const VENDOR_ID: &[u8] = b"1077";
pub const DEVICE_ID: &[u8] = b"1216";
/// The chip's I/O BAR and memory BAR, which `HalAssignSlotResources` lists in that order.
pub const ACCESS_RANGES: u32 = 2;
/// The register file, as far as the driver maps it.
pub const REGS_LEN: u32 = 0x100;

/// One access range as ScsiPort hands it to `HwFindAdapter`: a bus address.
#[derive(Clone, Copy)]
pub struct Range {
    pub start: u64,
    pub len: u32,
    pub memory: bool,
}

/// The register file's bus address, from the ranges ScsiPort took from the HAL. A crash dump keeps those ranges but cannot read
/// configuration space (its `ScsiPortGetBusData` always returns 0), so nothing here may depend on the chip's PCI header.
pub fn register_window(ranges: &[Range]) -> Option<u64> {
    ranges.iter().find(|r| r.memory && r.len >= REGS_LEN).map(|r| r.start)
}

pub const BUSES: usize = 2;
pub const TARGETS: usize = 16;
pub const LUNS: usize = 8;
pub const ENTRY: usize = 64;
pub const SEGS_PER_CMD: usize = 4;
pub const SEGS_PER_CONT: usize = 7;
/// Commands the host keeps in flight; each posts one status entry.
pub const MAX_OUT: usize = 16;
/// Entries of the request and the response ring. The response ring is bounded by the commands in flight, so it is the smaller:
/// both together must fit what a crash dump's ScsiPort has to give.
pub const REQ_RING: u16 = 64;
pub const RESP_RING: u16 = 32;
/// The one uncached allocation: both rings and the slack to start the first on an entry boundary.
pub const QUEUE_BYTES: usize = (REQ_RING as usize + RESP_RING as usize) * ENTRY + ENTRY;

const fn align8(n: usize) -> usize {
    (n + 7) & !7
}

/// Bytes the crash dump's ScsiPort (`diskdump.sys`) leaves for `ScsiPortGetUncachedExtension`: its fixed 8 KiB buffer
/// less the aligned SRB extension and 0x12 bytes of its own, rounded to 8. It returns NULL for a larger ask.
pub const fn dump_uncached_room(srb_extension: usize) -> usize {
    0x2000 - align8(align8(srb_extension) + 0x12)
}

pub mod reg {
    pub const CFG1: u32 = 0x06;
    pub const CTRL: u32 = 0x08;
    pub const STATUS: u32 = 0x0a;
    pub const SEMA: u32 = 0x0c;
    pub const MBOX: u32 = 0x70;
    /// Mailbox 4 and 5 are also the queue pointers: the host writes the request in-pointer and reads
    /// the out-pointer here; the response pair is one register further.
    pub const REQ: u32 = 0x78;
    pub const RESP: u32 = 0x7a;
    pub const HCCR: u32 = 0xc0;
    /// With CFG1 bits 9:8 set: the command and data DMA channel configuration.
    pub const CDMA_CFG: u32 = 0x80;
    pub const DDMA_CFG: u32 = 0xa0;
}

mod bit {
    pub const RESET: u16 = 1;
    pub const INT_ENABLES: u16 = 0x6;
    pub const IRQ: u16 = 0x2 | 0x4;
    pub const SEMA_LOCK: u16 = 1;
    pub const BURST: u16 = 0x0004;
    pub const FIFO_128: u16 = 0x0040;
    pub const DMA_BANK: u16 = 0x0300;
    pub const DMA_BURST: u16 = 0x0002;
    pub const MBOX_STATUS: u16 = 0x4000;
}

/// HCCR commands, in bits 15:12.
mod hccr {
    pub const RESET: u16 = 1;
    pub const PAUSE: u16 = 2;
    pub const RELEASE: u16 = 3;
    pub const SET_HOST_INT: u16 = 5;
    pub const CLR_RISC_INT: u16 = 7;
    pub const BIOS: u16 = 9;
}

mod op {
    pub const NOP: u16 = 0x00;
    pub const EXEC_FIRMWARE: u16 = 0x02;
    pub const WRITE_RAM_WORD: u16 = 0x04;
    pub const VERIFY_CSUM: u16 = 0x07;
    pub const ABOUT_FIRMWARE: u16 = 0x08;
    pub const INIT_REQ_QUEUE: u16 = 0x10;
    pub const INIT_RSP_QUEUE: u16 = 0x11;
    pub const ABORT_COMMAND: u16 = 0x15;
    pub const BUS_RESET: u16 = 0x18;
    pub const GET_FIRMWARE_STATUS: u16 = 0x1f;
    pub const SET_INITIATOR_ID: u16 = 0x30;
    pub const SET_SELECTION_TIMEOUT: u16 = 0x31;
    pub const SET_RETRY_COUNT: u16 = 0x32;
    pub const SET_TAG_AGE_LIMIT: u16 = 0x33;
    pub const SET_CLOCK_RATE: u16 = 0x34;
    pub const SET_ACTIVE_NEGATION: u16 = 0x35;
    pub const SET_ASYNC_DATA_SETUP: u16 = 0x36;
    pub const SET_TARGET_PARAMETERS: u16 = 0x38;
    pub const SET_DEVICE_QUEUE: u16 = 0x39;
    pub const SET_FIRMWARE_FEATURES: u16 = 0x4a;
}

/// Where the firmware is loaded and started, in RISC words.
const CODE_ORG: u16 = 0x1000;
/// Request and response entry types.
const TYPE_CMD: u8 = 1;
const TYPE_CONT: u8 = 2;
const TYPE_STATUS: u8 = 3;
const TYPE_MARKER: u8 = 4;
const MARKER_ALL: u16 = 2;
const DIR_READ: u16 = 0x20;
const DIR_WRITE: u16 = 0x40;
/// Async event codes (mailbox 0 with bit 14 clear).
const ASYNC_BUS_RESET: u16 = 0x8001;
/// Target parameter bits: disconnect, parity, wide, sync, tags, auto request sense, renegotiate.
const TARGET_DEFAULT: u16 = 0x8000 | 0x4000 | 0x2000 | 0x1000 | 0x0800 | 0x0400 | 0x0100;
const SYNC_PERIOD: u16 = 10;
const SYNC_OFFSET: u16 = 12;
/// Polls of 10 microseconds before a mailbox command is given up on (about 400 ms).
const MBOX_POLLS: u32 = 40_000;
const SCSI_STATUS_SENSE_VALID: u16 = 0x0200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The chip did not leave soft reset.
    Reset,
    /// A mailbox command ended with this status (0 if it never answered).
    Mailbox(u16),
    /// The firmware image failed its checksum or is malformed.
    Firmware,
}

/// Request and response queue memory: `*_n` entries of 64 bytes each at `*` (a host pointer),
/// which the chip reaches at `*_bus`. Both must stay valid, aligned to 64 bytes and DMA-coherent.
#[derive(Clone, Copy)]
pub struct Queues {
    pub req: *mut u8,
    pub resp: *mut u8,
    pub req_bus: u32,
    pub resp_bus: u32,
    pub req_n: u16,
    pub resp_n: u16,
}

pub struct Cmd<'a> {
    pub bus: u8,
    pub target: u8,
    pub lun: u8,
    pub cdb: &'a [u8],
    pub read: bool,
    pub write: bool,
    pub timeout_s: u16,
    /// Returned unchanged in the completion.
    pub handle: u32,
    /// Bus-address runs of the data, as the chip sees them.
    pub segs: &'a [(u32, u32)],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitError {
    /// Not enough free request entries now; try again after a completion.
    Full,
    /// More segments or CDB bytes than one command can carry.
    TooBig,
}

#[derive(Clone, Copy)]
pub struct Done {
    pub handle: u32,
    pub scsi_status: u16,
    pub completion: u16,
    pub state_flags: u16,
    pub resid: u32,
    pub sense_len: u16,
    pub sense: [u8; 32],
}

impl Done {
    pub fn sense_valid(&self) -> bool {
        self.scsi_status & SCSI_STATUS_SENSE_VALID != 0
    }
    /// The SCSI status byte.
    pub fn status(&self) -> u8 {
        self.scsi_status as u8
    }
}

/// Completion codes of a status entry.
pub mod completion {
    pub const COMPLETE: u16 = 0x00;
    pub const INCOMPLETE: u16 = 0x01;
    pub const DMA_ERROR: u16 = 0x02;
    pub const RESET: u16 = 0x04;
    pub const ABORTED: u16 = 0x05;
    pub const TIMEOUT: u16 = 0x06;
    pub const OVERRUN: u16 = 0x07;
    pub const UNDERRUN: u16 = 0x15;
    pub const QUEUE_FULL: u16 = 0x1c;
    /// Set in `state_flags` when the target was selected, so an incomplete command is not a selection timeout.
    pub const STATE_GOT_TARGET: u16 = 0x0200;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Irq {
    pub handled: bool,
    /// Bit n: an asynchronous bus reset on bus n; the next command on it is preceded by a marker.
    pub bus_reset: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub version: [u16; 3],
    pub max_requests: u16,
}

pub struct Isp<H: Hw> {
    hw: H,
    q: Queues,
    req_in: u16,
    resp_out: u16,
    marker: [bool; BUSES],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    Mailbox(u16),
    Async(u16),
    Io,
}

impl<H: Hw> Isp<H> {
    pub fn new(hw: H, q: Queues) -> Isp<H> {
        Isp { hw, q, req_in: 0, resp_out: 0, marker: [true; BUSES] }
    }

    pub fn hw(&mut self) -> &mut H {
        &mut self.hw
    }

    fn host_cmd(&mut self, c: u16) {
        self.hw.write(reg::HCCR, c << 12);
    }

    fn pending(&mut self) -> Option<Pending> {
        if self.hw.read(reg::SEMA) & bit::SEMA_LOCK != 0 {
            let m0 = self.hw.read(reg::MBOX);
            return Some(if m0 & bit::MBOX_STATUS != 0 { Pending::Mailbox(m0) } else { Pending::Async(m0) });
        }
        (self.hw.read(reg::STATUS) & bit::IRQ != 0).then_some(Pending::Io)
    }

    fn clear_risc_int(&mut self, release_mailboxes: bool) {
        self.host_cmd(hccr::CLR_RISC_INT);
        if release_mailboxes {
            self.hw.write(reg::SEMA, 0);
        }
    }

    /// Runs one mailbox command, polled: `inm` and `outm` are the masks of mailboxes written before
    /// and read back after. An asynchronous event that arrives meanwhile is handled and waited through.
    fn mbox(&mut self, inm: u8, outm: u8, mb: &mut [u16; 8]) -> Result<(), Error> {
        for (i, v) in mb.iter().enumerate() {
            if inm >> i & 1 != 0 {
                self.hw.write(reg::MBOX + 2 * i as u32, *v);
            }
        }
        self.host_cmd(hccr::SET_HOST_INT);
        let mut status = 0;
        for _ in 0..MBOX_POLLS {
            match self.pending() {
                Some(Pending::Mailbox(s)) => {
                    status = s;
                    break;
                }
                Some(Pending::Async(a)) => {
                    self.async_event(a);
                    self.clear_risc_int(true);
                }
                _ => self.hw.stall_us(10),
            }
        }
        let r = if status == 0x4000 {
            for i in 1..8 {
                mb[i] = if outm >> i & 1 != 0 { self.hw.read(reg::MBOX + 2 * i as u32) } else { 0 };
            }
            Ok(())
        } else {
            mb[0] = status;
            Err(Error::Mailbox(status))
        };
        if status != 0 {
            self.clear_risc_int(true);
        }
        r
    }

    /// A mailbox command with the mailboxes in `args` set (mailbox 0 is `op`) and those in `outm` read back.
    fn cmd(&mut self, op: u16, outm: u8, args: &[(usize, u16)]) -> Result<[u16; 8], Error> {
        let mut mb = [0u16; 8];
        mb[0] = op;
        let mut inm = 1u8;
        for &(i, v) in args {
            mb[i] = v;
            inm |= 1 << i;
        }
        self.mbox(inm, outm, &mut mb)?;
        Ok(mb)
    }

    fn async_event(&mut self, code: u16) -> u8 {
        if code == ASYNC_BUS_RESET {
            let bus = self.hw.read(reg::MBOX + 12) as usize;
            if bus < BUSES {
                self.marker[bus] = true;
                return 1 << bus;
            }
        }
        0
    }

    /// Soft reset, then the RISC reset and release that start its boot code.
    fn reset(&mut self) -> Result<(), Error> {
        self.hw.write(reg::CTRL, 0);
        self.hw.write(reg::CTRL, bit::RESET);
        self.hw.stall_us(100);
        let mut left = 1000;
        while self.hw.read(reg::CTRL) & bit::RESET != 0 {
            left -= 1;
            if left == 0 {
                return Err(Error::Reset);
            }
            self.hw.stall_us(100);
        }
        self.hw.write(reg::CFG1, 0);
        self.host_cmd(hccr::RESET);
        self.hw.stall_us(100);
        self.hw.write(reg::SEMA, 0);
        self.host_cmd(hccr::RELEASE);
        self.hw.write(reg::REQ, 0);
        self.hw.write(reg::RESP, 0);
        self.hw.write(reg::CTRL, bit::INT_ENABLES);
        self.host_cmd(hccr::BIOS);
        self.cmd(op::NOP, 0, &[]).map(drop)
    }

    /// Writes the image into RISC RAM one word at a time and has the chip check its sum.
    fn load(&mut self, fw: &[u8]) -> Result<(), Error> {
        let word = |i: usize| u16::from_le_bytes([fw[2 * i], fw[2 * i + 1]]);
        if fw.len() < 8 || fw.len() % 2 != 0 || usize::from(word(3)) * 2 > fw.len() {
            return Err(Error::Firmware);
        }
        for i in 0..usize::from(word(3)) {
            self.cmd(op::WRITE_RAM_WORD, 0, &[(1, CODE_ORG.wrapping_add(i as u16)), (2, word(i))])?;
        }
        let mb = self.cmd(op::VERIFY_CSUM, 0x06, &[(1, CODE_ORG)]).map_err(|_| Error::Firmware)?;
        (mb[1] == 0 && mb[2] == 0).then_some(()).ok_or(Error::Firmware)
    }

    fn enable_dma_bursts(&mut self) {
        self.host_cmd(hccr::PAUSE);
        let cfg = self.hw.read(reg::CFG1);
        self.hw.write(reg::CFG1, cfg | bit::DMA_BANK);
        for r in [reg::CDMA_CFG, reg::DDMA_CFG] {
            let v = self.hw.read(r);
            self.hw.write(r, v | bit::DMA_BURST);
        }
        self.hw.write(reg::CFG1, cfg);
        self.host_cmd(hccr::RELEASE);
    }

    /// Resets the chip, loads and starts `fw`, sets both buses up (initiator 7, asynchronous until each
    /// target is negotiated) and starts the queues. No bus reset is issued: the devices stay as the caller found them.
    pub fn start(&mut self, fw: &[u8]) -> Result<Info, Error> {
        self.reset()?;
        self.load(fw)?;
        self.cmd(op::EXEC_FIRMWARE, 0, &[(1, CODE_ORG)])?;
        self.hw.stall_us(250_000);
        let about = self.cmd(op::ABOUT_FIRMWARE, 0x4e, &[])?;
        let status = self.cmd(op::GET_FIRMWARE_STATUS, 0x06, &[])?;
        self.hw.write(reg::CFG1, bit::BURST | bit::FIFO_128);
        self.enable_dma_bursts();
        self.cmd(op::SET_FIRMWARE_FEATURES, 0, &[(1, 0x0002)])?; // LVD notification
        self.cmd(op::SET_CLOCK_RATE, 0, &[(1, 100)])?;
        self.cmd(op::SET_RETRY_COUNT, 0, &[(1, 0), (2, 0), (6, 0), (7, 0)])?;
        self.cmd(op::SET_ASYNC_DATA_SETUP, 0, &[(1, 9), (2, 9)])?;
        self.cmd(op::SET_ACTIVE_NEGATION, 0, &[(1, 0x30), (2, 0x30)])?;
        self.cmd(op::SET_TAG_AGE_LIMIT, 0, &[(1, 8), (2, 8)])?;
        self.cmd(op::SET_SELECTION_TIMEOUT, 0, &[(1, 250), (2, 250)])?;
        for bus in 0..BUSES as u16 {
            self.cmd(op::SET_INITIATOR_ID, 0, &[(1, bus << 7 | 7)])?;
            for target in 0..TARGETS as u16 {
                let dev = (bus << 7 | target) << 8;
                self.cmd(op::SET_TARGET_PARAMETERS, 0, &[(1, dev), (2, TARGET_DEFAULT), (3, SYNC_PERIOD | SYNC_OFFSET << 8)])?;
                for lun in 0..LUNS as u16 {
                    self.cmd(op::SET_DEVICE_QUEUE, 0, &[(1, dev | lun), (2, 32), (3, 16)])?;
                }
            }
        }
        let (rq, rs) = (self.q.req_bus, self.q.resp_bus);
        self.cmd(op::INIT_REQ_QUEUE, 0, &[(1, self.q.req_n), (2, (rq >> 16) as u16), (3, rq as u16), (4, 0), (6, 0), (7, 0)])?;
        self.cmd(op::INIT_RSP_QUEUE, 0, &[(1, self.q.resp_n), (2, (rs >> 16) as u16), (3, rs as u16), (5, 0), (6, 0), (7, 0)])?;
        self.req_in = 0;
        self.resp_out = 0;
        self.marker = [true; BUSES];
        Ok(Info { version: [about[1], about[2], about[3]], max_requests: status[2] })
    }

    /// Resets one bus; the chip starts no SCSI activity on it for `delay_s` seconds afterwards.
    pub fn reset_bus(&mut self, bus: u8, delay_s: u16) -> Result<(), Error> {
        self.marker[usize::from(bus) & 1] = true;
        self.cmd(op::BUS_RESET, 0, &[(1, delay_s), (2, u16::from(bus))]).map(drop)
    }

    /// Asks the chip to abort the command with `handle`; it then completes with `completion::ABORTED`.
    pub fn abort(&mut self, bus: u8, target: u8, lun: u8, handle: u32) -> Result<(), Error> {
        let dev = (u16::from(bus) << 7 | u16::from(target)) << 8 | u16::from(lun);
        self.cmd(op::ABORT_COMMAND, 0, &[(1, dev), (2, (handle >> 16) as u16), (3, handle as u16)]).map(drop)
    }

    fn entries_for(segs: usize) -> usize {
        1 + segs.saturating_sub(SEGS_PER_CMD).div_ceil(SEGS_PER_CONT)
    }

    fn free_entries(&mut self) -> usize {
        let n = usize::from(self.q.req_n);
        let out = usize::from(self.hw.read(reg::REQ)) % n;
        (out + n - usize::from(self.req_in) - 1) % n
    }

    fn slot(&self, i: usize) -> *mut u8 {
        unsafe { self.q.req.add(i * ENTRY) }
    }

    fn put(&mut self, e: &[u8; ENTRY]) {
        unsafe { copy_nonoverlapping(e.as_ptr(), self.slot(usize::from(self.req_in)), ENTRY) };
        self.req_in = (self.req_in + 1) % self.q.req_n;
    }

    /// Queues one command (behind a marker if its bus needs one) and rings the doorbell.
    pub fn submit(&mut self, c: &Cmd) -> Result<(), SubmitError> {
        let bus = usize::from(c.bus & 1);
        let need = Self::entries_for(c.segs.len()) + usize::from(self.marker[bus]);
        if c.cdb.len() > 12 || need >= usize::from(self.q.req_n) {
            return Err(SubmitError::TooBig);
        }
        if self.free_entries() < need {
            return Err(SubmitError::Full);
        }
        if self.marker[bus] {
            let mut e = [0u8; ENTRY];
            e[0] = TYPE_MARKER;
            e[1] = 1;
            e[8..10].copy_from_slice(&((u16::from(c.bus) << 7) << 8).to_le_bytes());
            e[10..12].copy_from_slice(&MARKER_ALL.to_le_bytes());
            self.put(&e);
            self.marker[bus] = false;
        }
        let mut e = [0u8; ENTRY];
        e[0] = TYPE_CMD;
        e[1] = Self::entries_for(c.segs.len()) as u8;
        e[4..8].copy_from_slice(&c.handle.to_le_bytes());
        let dev = (u16::from(c.bus) << 7 | u16::from(c.target)) << 8 | u16::from(c.lun);
        e[8..10].copy_from_slice(&dev.to_le_bytes());
        e[10..12].copy_from_slice(&(c.cdb.len() as u16).to_le_bytes());
        let dir = if c.read { DIR_READ } else if c.write { DIR_WRITE } else { 0 };
        e[12..14].copy_from_slice(&dir.to_le_bytes());
        e[16..18].copy_from_slice(&c.timeout_s.to_le_bytes());
        e[18..20].copy_from_slice(&(c.segs.len().max(1) as u16).to_le_bytes());
        e[20..20 + c.cdb.len()].copy_from_slice(c.cdb);
        let mut segs = c.segs.iter();
        fill(&mut e[32..], &mut segs, SEGS_PER_CMD);
        self.put(&e);
        while segs.len() > 0 {
            let mut e = [0u8; ENTRY];
            e[0] = TYPE_CONT;
            e[1] = 1;
            fill(&mut e[8..], &mut segs, SEGS_PER_CONT);
            self.put(&e);
        }
        fence(Ordering::SeqCst);
        self.hw.write(reg::REQ, self.req_in);
        Ok(())
    }

    /// Services the chip's interrupt line: calls `done` for each completed command and reports which
    /// buses saw a reset. Not handled (`Irq::default()`) when the chip is not interrupting.
    pub fn interrupt(&mut self, done: &mut dyn FnMut(&Done)) -> Irq {
        let mut irq = Irq::default();
        match self.pending() {
            None => return irq,
            Some(Pending::Async(a)) => {
                irq.bus_reset = self.async_event(a);
                self.clear_risc_int(true);
            }
            Some(Pending::Mailbox(_)) => self.clear_risc_int(true),
            Some(Pending::Io) => {
                self.clear_risc_int(false);
                let end = self.hw.read(reg::RESP) % self.q.resp_n;
                while self.resp_out != end {
                    let mut e = [0u8; ENTRY];
                    for (i, b) in e.iter_mut().enumerate() {
                        *b = unsafe { read_volatile(self.q.resp.add(usize::from(self.resp_out) * ENTRY + i)) };
                    }
                    if e[0] == TYPE_STATUS {
                        done(&Self::decode(&e));
                    }
                    self.resp_out = (self.resp_out + 1) % self.q.resp_n;
                }
                self.hw.write(reg::RESP, end);
            }
        }
        irq.handled = true;
        irq
    }

    fn decode(e: &[u8; ENTRY]) -> Done {
        let le16 = |o: usize| u16::from_le_bytes([e[o], e[o + 1]]);
        let mut sense = [0u8; 32];
        sense.copy_from_slice(&e[32..64]);
        Done {
            handle: u32::from_le_bytes([e[4], e[5], e[6], e[7]]),
            scsi_status: le16(8),
            completion: le16(10),
            state_flags: le16(12),
            sense_len: le16(18),
            resid: u32::from_le_bytes([e[20], e[21], e[22], e[23]]),
            sense,
        }
    }

    /// Submits `c` and polls until the chip completes it, for callers with no interrupts; `None` if it was not queued.
    /// No deadline of the host's own: the command's timeout is the chip's to enforce, and a slow disk is not an error.
    pub fn run(&mut self, c: &Cmd) -> Option<Done> {
        self.submit(c).ok()?;
        let mut got = None;
        while got.is_none() {
            self.interrupt(&mut |d| {
                if d.handle == c.handle {
                    got = Some(*d);
                }
            });
            self.hw.stall_us(10);
        }
        got
    }
}

/// Writes up to `n` (address, length) pairs from `segs` as 32-bit address and length words.
fn fill(out: &mut [u8], segs: &mut core::slice::Iter<(u32, u32)>, n: usize) {
    for i in 0..n {
        let Some(&(a, l)) = segs.next() else { break };
        out[8 * i..8 * i + 4].copy_from_slice(&a.to_le_bytes());
        out[8 * i + 4..8 * i + 8].copy_from_slice(&l.to_le_bytes());
    }
}
