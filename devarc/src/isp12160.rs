//! The stage's reads through the onboard ISP12160: `qlogic-isp` polled, one command at a time, for the Fuel's
//! disk. The chip's microcode is loaded here as a driver does; the stock PROM's own load is not relied on.
use core::ptr::{read_volatile, write_volatile};
use arcfw::disk::Disk;
use arcfw::status::*;
use qlogic_isp::{Cmd, Hw, Isp, Queues, FIRMWARE};

/// One ring pair of 16 entries, and a bounce buffer for INQUIRY and READ CAPACITY.
#[repr(C, align(64))]
pub struct Mem {
    req: [u8; 16 * 64],
    resp: [u8; 16 * 64],
    scratch: [u8; 64],
    /// A write's data, copied here so the chip reads it from firmware RAM and not from the caller's buffer.
    out: [u8; 16 << 10],
}

impl Mem {
    pub const fn new() -> Mem {
        Mem { req: [0; 16 * 64], resp: [0; 16 * 64], scratch: [0; 64], out: [0; 16 << 10] }
    }
}

pub struct Win {
    pub regs: u32,
    /// Count ticks per microsecond.
    pub ticks_us: u32,
    pub count: fn() -> u32,
}

impl Hw for Win {
    fn read(&mut self, off: u32) -> u16 {
        unsafe { read_volatile((self.regs + off) as *const u16) }
    }
    fn write(&mut self, off: u32, v: u16) {
        unsafe { write_volatile((self.regs + off) as *mut u16, v) }
    }
    fn stall_us(&mut self, us: u32) {
        let t0 = (self.count)();
        while (self.count)().wrapping_sub(t0) < us * self.ticks_us {}
    }
}

/// PCI address the chip uses for physical RAM address `pa` (the Bridge's direct map, offset 0).
const fn dma(pa: u32) -> u32 {
    0x8000_0000 | (pa & 0x1fff_ffff)
}

/// Longer than the chip's 250 ms selection timeout.
const WAIT_US: u32 = 2_000_000;

pub struct Chip {
    isp: Isp<Win>,
    scratch: *mut u8,
    out: *mut u8,
}

impl Chip {
    /// Resets the chip at `win` and starts it with the public firmware; `None` if it does not come up.
    pub fn start(win: Win, mem: &'static mut Mem) -> Option<Chip> {
        let (req, resp) = (mem.req.as_mut_ptr(), mem.resp.as_mut_ptr());
        let q = Queues { req, resp, req_bus: dma(req as u32), resp_bus: dma(resp as u32), req_n: 16, resp_n: 16 };
        let mut isp = Isp::new(win, q);
        isp.start(FIRMWARE).ok()?;
        Some(Chip { isp, scratch: mem.scratch.as_mut_ptr(), out: mem.out.as_mut_ptr() })
    }

    fn command(&mut self, bus: u8, target: u8, cdb: &[u8], len: u32, pa: u32) -> Option<(u16, u8)> {
        self.command_dir(bus, target, cdb, len, pa, false)
    }

    fn command_dir(&mut self, bus: u8, target: u8, cdb: &[u8], len: u32, pa: u32, out: bool) -> Option<(u16, u8)> {
        let segs = [(dma(pa), len)];
        let c = Cmd {
            bus,
            target,
            lun: 0,
            cdb,
            read: len != 0 && !out,
            write: len != 0 && out,
            timeout_s: 10,
            handle: 1,
            segs: if len != 0 { &segs } else { &[] },
        };
        let d = self.isp.run(&c, WAIT_US)?;
        Some((d.completion, d.status()))
    }

    /// INQUIRY: the peripheral type and the vendor and product text, or `None` for no device.
    pub fn inquiry(&mut self, bus: u8, target: u8) -> Option<(u8, [u8; 28])> {
        let buf = self.scratch;
        unsafe { core::slice::from_raw_parts_mut(buf, 36).fill(0xee) };
        for _ in 0..3 {
            let (c, st) = self.command(bus, target, &[0x12, 0, 0, 0, 36, 0], 36, buf as u32)?;
            if c == 0 && st == 0 {
                let s = unsafe { core::slice::from_raw_parts(buf, 36) };
                let mut id = [0u8; 28];
                id.copy_from_slice(&s[8..36]);
                return Some((s[0] & 0x1f, id));
            }
            if c != 0 {
                return None;
            }
        }
        None
    }

    /// READ CAPACITY(10): the last block and the block size.
    pub fn capacity(&mut self, bus: u8, target: u8) -> Option<(u32, u32)> {
        let buf = self.scratch;
        for _ in 0..4 {
            let (c, st) = self.command(bus, target, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, buf as u32)?;
            if c == 0 && st == 0 {
                let s = unsafe { core::slice::from_raw_parts(buf, 8) };
                return Some((u32::from_be_bytes([s[0], s[1], s[2], s[3]]), u32::from_be_bytes([s[4], s[5], s[6], s[7]])));
            }
            if c != 0 {
                return None;
            }
            let _ = self.command(bus, target, &[0; 6], 0, 0); // a unit attention after reset
        }
        None
    }
}

/// One target on one bus, as the stage's `Disk`.
pub struct QDisk {
    pub chip: *mut Chip,
    pub bus: u8,
    pub target: u8,
    pub ss: u32,
    pub sectors: u64,
}

const CHUNK: usize = 128 << 10;

impl Disk for QDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let chip = unsafe { &mut *self.chip };
        let mut lba = lba as u32;
        let mut done = 0usize;
        while done < buf.len() {
            let n = (buf.len() - done).min(CHUNK);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x28, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            match chip.command(self.bus, self.target, &cdb, n as u32, buf[done..].as_ptr() as u32) {
                Some((0, 0)) => {}
                _ => return Err(EIO),
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let chip = unsafe { &mut *self.chip };
        let mut lba = lba as u32;
        let mut done = 0usize;
        while done < buf.len() {
            let n = (buf.len() - done).min(16 << 10);
            unsafe { core::slice::from_raw_parts_mut(chip.out, n) }.copy_from_slice(&buf[done..done + n]);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x2a, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            match chip.command_dir(self.bus, self.target, &cdb, n as u32, chip.out as u32, true) {
                Some((0, 0)) => {}
                _ => return Err(EIO),
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
}
