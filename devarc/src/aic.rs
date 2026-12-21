//! A polled initiator for the Adaptec AIC-7880: one command at a time, no disconnect, tags or
//! negotiation, for the stage's disk reads. It follows OpenBSD's `ahc` driver (BSD licence, aic7xxx.c
//! and ahc_pci.c): reset, scratch RAM, the on-chip SCB list, the host queues and the sequencer
//! program (`aic7880_seq.rs`, which the sequencer runs, as on the part). It never takes an interrupt.
use core::ptr::{read_volatile, write_volatile};

use arcfw::disk::Disk;
use arcfw::fw::Global;
use arcfw::o2scsi;
use arcfw::status::*;

use crate::aic7880_seq::SEQ;

// registers (aic7xxx.reg)
const SCSISEQ: u32 = 0x00;
const SXFRCTL0: u32 = 0x01;
const SXFRCTL1: u32 = 0x02;
const SCSISIGO: u32 = 0x03;
const SCSIID: u32 = 0x05;
const SSTAT1: u32 = 0x0c;
const CLRSINT1: u32 = 0x0c;
const SIMODE1: u32 = 0x11;
const SBLKCTL: u32 = 0x1f;
const SEQCTL: u32 = 0x60;
const SEQRAM: u32 = 0x61;
const SEQADDR0: u32 = 0x62;
const SEQADDR1: u32 = 0x63;
const DSCOMMAND0: u32 = 0x84;
const DSPCISTATUS: u32 = 0x86;
const HCNTRL: u32 = 0x87;
const SCBPTR: u32 = 0x90;
const INTSTAT: u32 = 0x91;
const CLRINT: u32 = 0x92;
const SCB_BASE: u32 = 0xa0;
const SCB_CONTROL: u32 = 0xb8;
const SCB_SCSIID: u32 = 0xb9;
const SCB_LUN: u32 = 0xba;
const SCB_TAG: u32 = 0xbb;
const SCB_NEXT: u32 = 0xbf;

// scratch RAM
const BUSY_TARGETS: u32 = 0x20;
const CMDSIZE_TABLE: u32 = 0x30;
const MWI_RESIDUAL: u32 = 0x38;
const NEXT_QUEUED_SCB: u32 = 0x39;
const MSG_OUT: u32 = 0x3a;
const SEQ_FLAGS: u32 = 0x3c;
const SAVED_SCSIID: u32 = 0x3d;
const SAVED_LUN: u32 = 0x3e;
const LASTPHASE: u32 = 0x3f;
const WAITING_SCBH: u32 = 0x40;
const DISCONNECTED_SCBH: u32 = 0x41;
const FREE_SCBH: u32 = 0x42;
const HSCB_ADDR: u32 = 0x44;
const SHARED_DATA_ADDR: u32 = 0x48;
const KERNEL_QINPOS: u32 = 0x4c;
const QINPOS: u32 = 0x4d;
const QOUTPOS: u32 = 0x4e;
const RETURN_1: u32 = 0x51;
const SCSISEQ_TEMPLATE: u32 = 0x54;
const SEQ_FLAGS2: u32 = 0x57;
const SCSICONF: u32 = 0x5a;

// bits and values
const PAUSE: u32 = 0x04;
const CHIPRST: u32 = 0x01;
const CHIPRSTACK: u32 = 0x01;
const SEQINT: u32 = 0x01;
const CMDCMPLT: u32 = 0x02;
const SCSIINT: u32 = 0x04;
const BRKADRINT: u32 = 0x08;
const SEQINT_MASK: u32 = 0xf1;
const BAD_STATUS: u32 = 0x71;
const CLRSEQINT: u32 = 0x01;
const CLRCMDINT: u32 = 0x02;
const CLRSCSIINT: u32 = 0x04;
const SELTO: u32 = 0x80;
const CLRSELTIMEO: u32 = 0x80;
const PERRORDIS: u32 = 0x80;
const FAILDIS: u32 = 0x20;
const FASTMODE: u32 = 0x10;
const LOADRAM: u32 = 0x01;
const MPARCKEN: u32 = 0x20;
const DFTHRSH_100: u32 = 0xc0;
const DIAGLEDS: u32 = 0xc0;
const SELWIDE: u32 = 0x02;
const SELBUSB: u32 = 0x08;
const ENSPCHK: u32 = 0x20;
const STPWEN: u32 = 0x01;
const ENSTIMER: u32 = 0x04;
const ACTNEGEN: u32 = 0x02;
/// 32 ms; the part's 256 ms default makes a probe of an empty target slow.
const STIMESEL_32MS: u32 = 0x18;
const ENSELTIMO: u32 = 0x80;
const ENSCSIRST: u32 = 0x20;
const ENSCSIPERR: u32 = 0x04;
const DFON: u32 = 0x80;
const SPIOEN: u32 = 0x08;
const ENSELO: u32 = 0x40;
const ENSELI: u32 = 0x20;
const ENRSELI: u32 = 0x10;
const ENAUTOATNO: u32 = 0x08;
const ENAUTOATNP: u32 = 0x02;
const BITBUCKET: u32 = 0x80;
const MSG_NOOP: u32 = 0x08;
const P_BUSFREE: u32 = 0x01;
const LIST_NULL: u8 = 0xff;
const SG_LIST_NULL: u32 = 0x01;
const SG_FULL_RESID: u32 = 0x02;
const LAST_SEG: u32 = 0x8000_0000;
const XFERLEN_ODD: u8 = 0x80;

/// The part's own SCSI ID, as the PROM-less defaults give it.
const OUR_ID: u32 = 7;

/// Everything the sequencer reads from host memory: the two queues of tag bytes, the hardware SCBs
/// it fetches (64 bytes apart) and one scatter list. The queues are contiguous, in-queue second.
#[repr(C, align(256))]
pub struct Shared {
    qout: [u8; 256],
    qin: [u8; 256],
    hscb: [[u8; 64]; 2],
    sg: [[u32; 2]; 2],
}

impl Shared {
    /// All zero, so it stays out of the initialised data; `init` fills the queues.
    pub const fn new() -> Shared {
        Shared { qout: [0; 256], qin: [0; 256], hscb: [[0; 64]; 2], sg: [[0; 2]; 2] }
    }
}

// hardware SCB fields, in bytes from the start of one
const H_CDB: usize = 0;
const H_STATUS: usize = 8;
const H_DATAPTR: usize = 12;
const H_DATACNT: usize = 16;
const H_SGPTR: usize = 20;
const H_SCSIID: usize = 25;
const H_LUN: usize = 26;
const H_TAG: usize = 27;
const H_CDB_LEN: usize = 28;
const H_NEXT: usize = 31;

fn phys(a: u32) -> u32 {
    a & 0x1fff_ffff
}

/// What went wrong with a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Nothing answered the selection.
    NoTarget,
    /// The part, the target or the bus did something the stage does not handle.
    Failed,
}

pub struct Aic {
    /// CPU address of the part's memory base (uncached; one byte at a time, in the lane `o2scsi::register_address` gives).
    io: u32,
    mem: &'static mut Shared,
    ticks: fn() -> u32,
    /// The tag of the SCB the sequencer will fetch next; the other is spare.
    next_tag: u8,
    qin_next: u8,
    qout_next: u8,
    /// A u8, not a bool: a bool's spare values would make `None` nonzero and put the static in .data.
    live: u8,
}

impl Aic {
    pub fn new(io: u32, mem: &'static mut Shared, ticks: fn() -> u32) -> Aic {
        Aic { io, mem, ticks, next_tag: 0, qin_next: 0, qout_next: 0, live: 0 }
    }

    fn r(&mut self, reg: u32) -> u32 {
        u32::from(unsafe { read_volatile(o2scsi::register_address(self.io, reg) as *const u8) })
    }
    fn w(&mut self, reg: u32, v: u32) {
        unsafe { write_volatile(o2scsi::register_address(self.io, reg) as *mut u8, v as u8) };
    }
    fn w4(&mut self, reg: u32, v: u32) {
        for i in 0..4 {
            self.w(reg + i, v >> (8 * i));
        }
    }

    /// About `ms` milliseconds of CP0 Count, which runs at 97.5 MHz in the model.
    fn deadline(&self, ms: u32) -> u32 {
        (self.ticks)().wrapping_add(ms * 97_500)
    }
    fn expired(&self, at: u32) -> bool {
        ((self.ticks)().wrapping_sub(at) as i32) >= 0
    }

    /// Reset the part and set it up as `ahc_pci_attach`, `ahc_init` and `ahc_chip_init` do, ending with
    /// the sequencer running its idle loop. False if the part does not answer like an AIC-7880.
    pub fn init(&mut self) -> bool {
        self.live = 0;
        self.w(HCNTRL, PAUSE);
        if self.r(HCNTRL) == 0xff {
            return false;
        }
        // the register file keeps what is written to it
        self.w(SEQCTL, PERRORDIS);
        self.w(SCBPTR, 0);
        self.w4(SCB_BASE, 0x5aa5_55aa);
        let back = (0..4).fold(0u32, |a, i| a | self.r(SCB_BASE + i) << (8 * i));
        if back != 0x5aa5_55aa {
            return false;
        }
        self.w(HCNTRL, CHIPRST | PAUSE);
        let t = self.deadline(1000);
        while self.r(HCNTRL) & CHIPRSTACK == 0 {
            if self.expired(t) {
                break;
            }
        }
        self.w(HCNTRL, PAUSE);
        if self.r(SBLKCTL) & (SELBUSB | SELWIDE) == SELBUSB {
            return false;
        }
        // the part's cache line streaming is off on revision 0 (its CACHETHEN bug)
        let d = self.r(DSCOMMAND0);
        self.w(DSCOMMAND0, d | MPARCKEN);
        self.w(DSPCISTATUS, DFTHRSH_100);
        let b = self.r(SBLKCTL);
        self.w(SBLKCTL, b & !DIAGLEDS);
        self.w(SCSICONF, OUR_ID | ENSPCHK);

        // the on-chip SCBs
        let mut n = 0;
        while n < 255 {
            self.w(SCBPTR, n);
            self.w(SCB_BASE, n);
            if self.r(SCB_BASE) != n {
                break;
            }
            self.w(SCBPTR, 0);
            if self.r(SCB_BASE) != 0 {
                break;
            }
            n += 1;
        }
        if n == 0 {
            return false;
        }

        self.w(SEQ_FLAGS, 0);
        self.w(SEQ_FLAGS2, 0);
        self.w(SCSIID, OUR_ID);
        self.w(SXFRCTL1, ENSPCHK | STPWEN | STIMESEL_32MS | ENSTIMER | ACTNEGEN);
        self.w(SIMODE1, ENSELTIMO | ENSCSIRST | ENSCSIPERR);
        self.w(SXFRCTL0, DFON | SPIOEN);
        for i in 0..16 {
            self.w(BUSY_TARGETS + i, 0xff);
        }
        self.mem.qout = [LIST_NULL; 256];
        self.mem.qin = [LIST_NULL; 256];
        for (t, h) in self.mem.hscb.iter_mut().enumerate() {
            *h = [0; 64];
            h[H_TAG] = t as u8;
        }
        let hscb = phys(self.mem.hscb.as_ptr() as u32);
        let shared = phys(self.mem as *const Shared as u32);
        self.w4(HSCB_ADDR, hscb);
        self.w4(SHARED_DATA_ADDR, shared);
        for (i, v) in [5u32, 9, 9, 0, 15, 11, 0, 0].into_iter().enumerate() {
            self.w(CMDSIZE_TABLE + i as u32, v);
        }
        self.next_tag = 0;
        self.qin_next = 0;
        self.qout_next = 0;
        self.w(KERNEL_QINPOS, 0);
        self.w(QINPOS, 0);
        self.w(QOUTPOS, 0);
        self.w(WAITING_SCBH, 0xff);
        self.w(DISCONNECTED_SCBH, 0xff);
        self.w(MSG_OUT, MSG_NOOP);
        self.w(SCSISEQ_TEMPLATE, ENSELO | ENAUTOATNO | ENAUTOATNP | ENRSELI);
        // the SCBs form the free list the sequencer takes from (AHC_PAGESCBS)
        for i in 0..n {
            self.w(SCBPTR, i);
            for j in 0..32 {
                self.w(SCB_BASE + j, 0xff);
            }
            self.w(SCB_CONTROL, 0);
            self.w(SCB_NEXT, i + 1);
            self.w(SCB_TAG, 0xff);
            self.w(SCB_SCSIID, 0xff);
            self.w(SCB_LUN, 0xff);
        }
        self.w(FREE_SCBH, 0);
        self.w(SCBPTR, n - 1);
        self.w(SCB_NEXT, 0xff);
        self.w(NEXT_QUEUED_SCB, 0);

        // the sequencer program
        self.w(SEQCTL, PERRORDIS | FAILDIS | FASTMODE | LOADRAM);
        self.w(SEQADDR0, 0);
        self.w(SEQADDR1, 0);
        for ins in &SEQ {
            for b in ins.to_le_bytes() {
                self.w(SEQRAM, u32::from(b));
            }
        }
        self.w(SEQCTL, PERRORDIS | FAILDIS | FASTMODE);

        // `ahc_restart`, then run
        self.w(SCSISIGO, 0);
        self.w(MSG_OUT, MSG_NOOP);
        let x = self.r(SXFRCTL1);
        self.w(SXFRCTL1, x & !BITBUCKET);
        self.w(LASTPHASE, P_BUSFREE);
        self.w(SAVED_SCSIID, 0xff);
        self.w(SAVED_LUN, 0xff);
        let t = self.r(SCSISEQ_TEMPLATE);
        self.w(SCSISEQ, t & (ENSELI | ENRSELI | ENAUTOATNP));
        self.w(CLRINT, CLRSEQINT);
        self.w(MWI_RESIDUAL, 0);
        self.w(SEQCTL, FASTMODE);
        self.w(SEQADDR0, 0);
        self.w(SEQADDR1, 0);
        self.live = 1;
        true
    }

    /// Leave the part in reset, as it comes up at power on (HCNTRL 0x05, which NT's driver waits for).
    pub fn quiesce(&mut self) {
        self.w(HCNTRL, CHIPRST | PAUSE);
        let t = self.deadline(100);
        while self.r(HCNTRL) & CHIPRSTACK == 0 && !self.expired(t) {}
        self.live = 0;
    }

    /// One SCSI command to `target` (LUN 0): `cdb` out, `len` bytes read into physical memory at
    /// `pa` when `len` is not zero. Returns the target's status byte.
    pub fn command(&mut self, target: u32, cdb: &[u8], pa: u32, len: u32) -> Result<u8, Fault> {
        if self.live == 0 && !self.init() {
            return Err(Fault::Failed);
        }
        let t = usize::from(self.next_tag);
        let spare = (t ^ 1) as u8;
        let sg = phys(self.mem.sg[t].as_ptr() as u32);
        let h = &mut self.mem.hscb[t];
        *h = [0; 64];
        h[H_CDB..H_CDB + cdb.len()].copy_from_slice(cdb);
        h[H_CDB_LEN] = cdb.len() as u8;
        h[H_SCSIID] = (target << 4 | OUR_ID) as u8;
        h[H_LUN] = if len & 1 != 0 { XFERLEN_ODD } else { 0 };
        h[H_TAG] = t as u8;
        h[H_NEXT] = spare;
        let (sgptr, dataptr, datacnt) = if len != 0 {
            (sg | SG_FULL_RESID, pa, len | LAST_SEG)
        } else {
            (SG_LIST_NULL, 0, 0)
        };
        h[H_SGPTR..H_SGPTR + 4].copy_from_slice(&sgptr.to_le_bytes());
        h[H_DATAPTR..H_DATAPTR + 4].copy_from_slice(&dataptr.to_le_bytes());
        h[H_DATACNT..H_DATACNT + 4].copy_from_slice(&datacnt.to_le_bytes());
        self.mem.sg[t] = [pa, len | LAST_SEG];
        self.next_tag = spare;
        self.mem.qin[usize::from(self.qin_next)] = t as u8;
        self.qin_next = self.qin_next.wrapping_add(1);
        let qin = u32::from(self.qin_next);
        self.w(KERNEL_QINPOS, qin);
        self.w(HCNTRL, 0);
        let r = self.complete(t);
        self.w(HCNTRL, PAUSE);
        if r.is_err() {
            self.live = 0;
        }
        r
    }

    fn complete(&mut self, t: usize) -> Result<u8, Fault> {
        let end = self.deadline(10_000);
        let mut status = 0u8;
        loop {
            if self.expired(end) {
                arcfw::p!("aic: command timed out, INTSTAT {:#x}\n", self.r(INTSTAT));
                return Err(Fault::Failed);
            }
            let st = self.r(INTSTAT);
            if st & CMDCMPLT != 0 {
                self.w(CLRINT, CLRCMDINT);
                let i = usize::from(self.qout_next);
                let tag = self.mem.qout[i];
                if usize::from(tag) != t {
                    arcfw::p!("aic: completion for tag {:#x}, expected {}\n", tag, t);
                    return Err(Fault::Failed);
                }
                self.mem.qout[i] = LIST_NULL;
                self.qout_next = self.qout_next.wrapping_add(1);
                return Ok(status);
            }
            if st & SEQINT != 0 {
                let code = st & SEQINT_MASK;
                if code != BAD_STATUS {
                    arcfw::p!("aic: sequencer interrupt {:#x}\n", code);
                    return Err(Fault::Failed);
                }
                // the sequencer uploaded the SCB: the status is in it; let it finish the command
                status = self.mem.hscb[t][H_STATUS];
                self.w(RETURN_1, 0);
                self.w(CLRINT, CLRSEQINT);
                self.w(HCNTRL, 0);
                continue;
            }
            if st & SCSIINT != 0 {
                let s1 = self.r(SSTAT1);
                self.w(CLRSINT1, CLRSELTIMEO);
                self.w(CLRINT, CLRSCSIINT);
                return Err(if s1 & SELTO != 0 { Fault::NoTarget } else { Fault::Failed });
            }
            if st & BRKADRINT != 0 {
                arcfw::p!("aic: sequencer break, INTSTAT {:#x}\n", st);
                return Err(Fault::Failed);
            }
        }
    }

    /// INQUIRY: the peripheral type and the vendor and product text, or `None` for no device.
    pub fn inquiry(&mut self, target: u32, buf: &mut [u8; 36]) -> Option<(u8, [u8; 28])> {
        for _ in 0..3 {
            buf.fill(0xee);
            match self.command(target, &[0x12, 0, 0, 0, 36, 0], phys(buf.as_ptr() as u32), 36) {
                Ok(0) => {
                    let mut id = [0u8; 28];
                    id.copy_from_slice(&buf[8..36]);
                    return Some((buf[0] & 0x1f, id));
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// READ CAPACITY(10): the last block and the block size.
    pub fn capacity(&mut self, target: u32, buf: &mut [u8; 36]) -> Option<(u32, u32)> {
        for _ in 0..4 {
            match self.command(target, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], phys(buf.as_ptr() as u32), 8) {
                Ok(0) => {
                    return Some((u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]), u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]])));
                }
                Ok(_) => {
                    // a CD reports a unit attention or "becoming ready" once after reset
                    let _ = self.command(target, &[0, 0, 0, 0, 0, 0], 0, 0);
                }
                Err(_) => return None,
            }
        }
        None
    }
}

/// One target on one controller, as the stage's `Disk`.
pub struct AicDisk {
    pub aic: *mut Aic,
    pub target: u32,
    pub ss: u32,
    pub sectors: u64,
}

const CHUNK: u32 = 128 << 10;

/// Where a write's data waits for the part: the stage's data is in KSEG1, so no dirty cache line holds it back.
#[repr(C, align(4096))]
struct Bounce([u8; 64 << 10]);
static BOUNCE: Global<Bounce> = Global::new(Bounce([0; 64 << 10]));

impl Disk for AicDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let aic = unsafe { &mut *self.aic };
        let mut lba = lba as u32;
        let mut done = 0usize;
        while done < buf.len() {
            let n = (buf.len() - done).min(CHUNK as usize);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x28, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            let pa = phys(buf[done..].as_ptr() as u32);
            match aic.command(self.target, &cdb, pa, n as u32) {
                Ok(0) => {}
                _ => return Err(EIO),
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let aic = unsafe { &mut *self.aic };
        let bounce = BOUNCE.m();
        let mut lba = lba as u32;
        let mut done = 0usize;
        while done < buf.len() {
            let n = (buf.len() - done).min(bounce.0.len());
            bounce.0[..n].copy_from_slice(&buf[done..done + n]);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x2a, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            match aic.command(self.target, &cdb, phys(bounce.0.as_ptr() as u32), n as u32) {
                Ok(0) => {}
                _ => return Err(EIO),
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
}
