//! A polled initiator for the QLogic ISP1040: one request at a time through the request and
//! response rings, for the stage's disk reads. It issues the mailbox commands a driver needs to
//! start the rings and never downloads microcode: QEMU's model answers the mailbox and rings at
//! the register level and runs none (an approximation of the part, which cannot work that way).
use core::ptr::{read_volatile, write_volatile};
use arcfw::disk::Disk;
use arcfw::status::*;

const BUS_CTRL: u32 = 0x08;
const SEMAPHORE: u32 = 0x0c;
const MBOX: u32 = 0x70;
const REQUEST_IN: u32 = 0x78;
const RESPONSE_IN: u32 = 0x7a;
const HOST_CMD: u32 = 0xc0;

const RING: usize = 8;
const ENTRY: usize = 64;

/// A ring pair and a bounce buffer, in firmware RAM the card reaches through the Bridge's direct map.
#[repr(C, align(64))]
pub struct Rings {
    req: [[u8; ENTRY]; RING],
    resp: [[u8; ENTRY]; RING],
    scratch: [u8; 256],
    /// A write's data, copied here so the card reads it from firmware RAM and not from the caller's buffer.
    out: [u8; 16 << 10],
}

impl Rings {
    pub const fn new() -> Rings {
        Rings { req: [[0; ENTRY]; RING], resp: [[0; ENTRY]; RING], scratch: [0; 256], out: [0; 16 << 10] }
    }
}

/// PCI address the card uses for physical RAM address `pa` (the Bridge's direct map, offset 0).
const fn dma(pa: u32) -> u32 {
    0x8000_0000 | pa
}

pub fn phys(p: u32) -> u32 {
    p & 0x1fff_ffff
}

pub struct Isp {
    /// Address of register 0 in the CPU's I/O window.
    regs: u32,
    rings: &'static mut Rings,
    req_in: usize,
    resp_out: usize,
    handle: u32,
    ticks: fn() -> u32,
}

fn le16(b: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([b[0], b[1]]))
}

impl Isp {
    /// Reset the card at `regs` and start its rings. `None` if it does not answer like an ISP.
    pub fn start(regs: u32, rings: &'static mut Rings, ticks: fn() -> u32) -> Option<Isp> {
        let mut s = Isp { regs, rings, req_in: 0, resp_out: 0, handle: 1, ticks };
        s.w(BUS_CTRL, 1);
        s.wait(|s| s.r(MBOX + 2) == 0x4953)?; // "IS"
        s.w(HOST_CMD, 0x3000); // release the RISC
        let (rq, rs) = (dma(phys(s.rings.req.as_ptr() as u32)), dma(phys(s.rings.resp.as_ptr() as u32)));
        // initialise request queue, then response queue: count, address high, address low
        s.mailbox(&[0x0010, RING as u16, (rq >> 16) as u16, rq as u16])?;
        s.mailbox(&[0x0011, RING as u16, (rs >> 16) as u16, rs as u16])?;
        Some(s)
    }

    fn r(&mut self, off: u32) -> u32 {
        u32::from(unsafe { read_volatile((self.regs + off) as *const u16) })
    }
    fn w(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((self.regs + off) as *mut u16, v as u16) };
    }

    fn wait(&mut self, mut done: impl FnMut(&mut Isp) -> bool) -> Option<()> {
        let t0 = (self.ticks)();
        // about 2 s at 90 MHz; the model answers within a few reads
        while (self.ticks)().wrapping_sub(t0) < 180_000_000 {
            if done(self) {
                return Some(());
            }
        }
        None
    }

    /// A mailbox command: arguments to mailboxes 0.., the host-interrupt command, then wait for the
    /// result lock. Succeeds on `0x4000`.
    fn mailbox(&mut self, args: &[u16]) -> Option<()> {
        for (i, a) in args.iter().enumerate() {
            self.w(MBOX + 2 * i as u32, u32::from(*a));
        }
        self.w(HOST_CMD, 0x5000);
        self.wait(|s| s.r(SEMAPHORE) & 1 != 0)?;
        let status = self.r(MBOX);
        self.w(HOST_CMD, 0x7000);
        self.w(SEMAPHORE, 0);
        (status == 0x4000).then_some(())
    }

    /// One SCSI command: `cdb` out, `len` bytes of data at physical address `pa` (read into memory
    /// when `len` is not zero). Returns `(completion, target status)`; a completion of zero with a
    /// status of zero is success.
    fn command(&mut self, target: u32, cdb: &[u8], pa: u32, len: u32) -> (u32, u32) {
        self.command_dir(target, cdb, pa, len, false)
    }

    /// `command` with the data going to the target when `out`.
    fn command_dir(&mut self, target: u32, cdb: &[u8], pa: u32, len: u32, out: bool) -> (u32, u32) {
        let slot = self.req_in;
        let e = &mut self.rings.req[slot];
        *e = [0; ENTRY];
        e[0] = 1; // command, 32-bit segments
        e[1] = 1;
        e[4..8].copy_from_slice(&self.handle.to_le_bytes());
        e[8..10].copy_from_slice(&((target << 8) as u16).to_le_bytes()); // LUN 0, channel 0
        e[10..12].copy_from_slice(&(cdb.len() as u16).to_le_bytes());
        let flags = if len == 0 { 0 } else if out { 0x0040u16 } else { 0x0002 };
        e[12..14].copy_from_slice(&flags.to_le_bytes()); // data in or out
        e[16..18].copy_from_slice(&10u16.to_le_bytes()); // timeout, seconds
        e[18..20].copy_from_slice(&(u16::from(len != 0)).to_le_bytes());
        e[20..20 + cdb.len()].copy_from_slice(cdb);
        if len != 0 {
            e[32..36].copy_from_slice(&dma(pa).to_le_bytes());
            e[36..40].copy_from_slice(&len.to_le_bytes());
        }
        self.handle += 1;
        self.req_in = (slot + 1) % RING;
        let produced = self.req_in as u32;
        self.w(REQUEST_IN, produced);
        let want = self.resp_out;
        // no deadline of our own: the chip owns the command's timeout, and QEMU's answers when the host's read does
        while self.r(RESPONSE_IN) as usize % RING == want {}
        let r = &self.rings.resp[want];
        let out = (le16(&r[10..]), le16(&r[8..]) & 0xff);
        self.resp_out = (want + 1) % RING;
        let consumed = self.resp_out as u32;
        self.w(RESPONSE_IN, consumed);
        self.w(HOST_CMD, 0x7000);
        out
    }

    /// INQUIRY: the peripheral type and the vendor and product text, or `None` for no device.
    pub fn inquiry(&mut self, target: u32) -> Option<(u8, [u8; 28])> {
        let buf = phys(self.rings.scratch.as_ptr() as u32);
        self.rings.scratch[..36].fill(0xee);
        for _ in 0..3 {
            let (c, st) = self.command(target, &[0x12, 0, 0, 0, 36, 0], buf, 36);
            if c == 0 && st == 0 {
                let s = &self.rings.scratch;
                let mut id = [0u8; 28];
                id.copy_from_slice(&s[8..36]);
                return Some((s[0] & 0x1f, id));
            }
            if c != 0 {
                return None; // nothing answers at this target
            }
        }
        None
    }

    /// READ CAPACITY(10): the last block and the block size.
    pub fn capacity(&mut self, target: u32) -> Option<(u32, u32)> {
        let buf = phys(self.rings.scratch.as_ptr() as u32);
        for _ in 0..4 {
            let (c, st) = self.command(target, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], buf, 8);
            if c == 0 && st == 0 {
                let s = &self.rings.scratch;
                return Some((u32::from_be_bytes([s[0], s[1], s[2], s[3]]), u32::from_be_bytes([s[4], s[5], s[6], s[7]])));
            }
            if c != 0 {
                return None;
            }
            // a CD reports a unit attention or "becoming ready" once after reset
            let _ = self.command(target, &[0, 0, 0, 0, 0, 0], 0, 0);
        }
        None
    }
}

/// One target on one card, as the stage's `Disk`.
pub struct IspDisk {
    pub isp: *mut Isp,
    pub target: u32,
    pub ss: u32,
    pub sectors: u64,
}

const CHUNK: u32 = 128 << 10;

impl Disk for IspDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let isp = unsafe { &mut *self.isp };
        let mut lba = lba as u32;
        let mut done = 0usize;
        while done < buf.len() {
            let n = (buf.len() - done).min(CHUNK as usize);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x28, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            let pa = phys(buf[done..].as_ptr() as u32);
            match isp.command(self.target, &cdb, pa, n as u32) {
                (0, 0) => {}
                _ => return Err(EIO),
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let isp = unsafe { &mut *self.isp };
        let mut lba = lba as u32;
        let mut done = 0usize;
        while done < buf.len() {
            let n = (buf.len() - done).min(isp.rings.out.len());
            isp.rings.out[..n].copy_from_slice(&buf[done..done + n]);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x2a, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            let pa = phys(isp.rings.out.as_ptr() as u32);
            match isp.command_dir(self.target, &cdb, pa, n as u32, true) {
                (0, 0) => {}
                _ => return Err(EIO),
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
}
