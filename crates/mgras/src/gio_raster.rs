//! The raster back end from cold on a GIO board: PP1 link sync, RDRAM sync and drive current, raster registers
//! (gr4 `indigo2-raster-cold-start.md`). Waits have no deadline, as SGI's have none.

use crate::gio::{BringUpError, Bus, Regs};
use crate::fifo::Fifo;
use crate::packet::packet;
use crate::variant::Variant;
use cmd_core::Accounting;

const STATUS: u32 = 0x7_0000;
const FIFO_STATUS: u32 = 0x7_0004;
const BUS_STATUS: u32 = 0x7_0100;
const DEVICE_READ: u32 = 0x7_c574;
const PP1_SELECT: u32 = 0x6_1c08;
const XMAP_INDEX: u32 = 0x6_1c88;
const XMAP_CONFIG: u32 = 0x6_1d00;
const XMAP_CONFIG_HIGH: u32 = 0x6_1d08;
const PP1_CONTROL: u32 = 0x6_1f00;
const PP1_LINK: u32 = 0x6_1f80;
const LINK_CONTROL: u32 = 0x6_801c;

const CONFIG: u32 = 0x112;
const DEVICE_ADDR: u32 = 0x15c;
const DEVICE_DATA: u32 = 0x15d;

/// The RDRAM drive-current code used when calibration fails.
const FALLBACK_CODE: i32 = 25;
const TRIALS: usize = 51;

pub(crate) struct Raster<'r, 'b, B: Bus> {
    pub(crate) r: &'r mut Regs<'b, B>,
    pub(crate) fifo: &'r Fifo,
    pub(crate) acct: &'r mut Accounting,
}

impl<B: Bus> Raster<'_, '_, B> {
    fn send(&mut self, reg: u32, v: u32) -> Result<(), BringUpError> {
        self.fifo.send(self.r.b, self.acct, &[packet(reg.into(), v, false)]).map_err(BringUpError::Fifo)
    }

    fn device(&mut self, addr: u32, v: u32) -> Result<(), BringUpError> {
        self.send(DEVICE_ADDR, addr)?;
        self.send(DEVICE_DATA, v)
    }

    fn device_read(&mut self, addr: u32) -> Result<u32, BringUpError> {
        self.send(DEVICE_ADDR, addr)?;
        self.fifo_empty();
        Ok(self.r.r32(DEVICE_READ))
    }

    fn wait(&mut self, off: u32, ready: impl Fn(u32) -> bool) {
        while !ready(self.r.r32(off)) {
            self.r.b.stall_us(1);
        }
    }

    fn fifo_empty(&mut self) {
        self.wait(FIFO_STATUS, |w| w & 0x7f == 0);
    }

    fn room(&mut self, below: u32) {
        self.wait(BUS_STATUS, |w| w & 0x1f < below);
    }

    fn pp1_link(&mut self, index: u8, v: u32) {
        self.r.w8(XMAP_INDEX, index);
        self.r.w32(PP1_LINK, v);
    }

    fn display_config(&mut self, re_count: u32) {
        self.room(3);
        self.r.w8(XMAP_INDEX, 1);
        self.r.w8(XMAP_CONFIG_HIGH, 8);
        self.r.w8(XMAP_INDEX, 0);
        self.r.w32(XMAP_CONFIG, 0x0008_073f | ((re_count - 1) & 3) << 20);
    }

    /// Lines up the link between each raster engine and each pixel processor.
    pub(crate) fn sync_repps(&mut self, re_count: u32) -> Result<(), BringUpError> {
        for e in 0..re_count {
            for j in 0..2 {
                self.room(6);
                self.r.w8(PP1_SELECT, (((e << 1) | j) << 1) as u8);
                self.display_config(re_count);
                self.room(3);
                self.pp1_link(0, 0x5_0214);
                self.pp1_link(0x1c, 0x653);
                let rac = 0x4000_0000 + (j << 28);
                self.fifo_empty();
                self.send(CONFIG, 4)?;
                self.device(rac, 0x7_4140)?;
                loop {
                    self.room(5);
                    self.r.w8(XMAP_INDEX, 1);
                    self.r.w8(XMAP_CONFIG_HIGH, 0);
                    self.room(6);
                    self.r.w8(XMAP_INDEX, 7);
                    self.r.w32(LINK_CONTROL, 0x1010);
                    self.room(6);
                    let v = self.r.r32(PP1_LINK);
                    self.r.w32(LINK_CONTROL, 0x318c);
                    self.display_config(re_count);
                    let (a, b, c) = (v & 0xf, v >> 8 & 0xf, v >> 16 & 0xf);
                    if (a == b && a == 1) || (a != b && c == 1) {
                        break;
                    }
                    self.room(5);
                    self.pp1_link(0, 0x7_0214);
                    self.r.b.stall_us(5000);
                    self.room(5);
                    self.pp1_link(0, 0x5_0214);
                }
                self.room(5);
                self.device(rac, 0x5_4140)?;
                self.pp1_link(0, 0x1_0214);
                self.room(6);
                self.r.w8(PP1_SELECT, 1);
            }
        }
        Ok(())
    }

    /// Resets the RDRAM channels and gives every RDRAM its delays, device ID and first drive current.
    pub(crate) fn sync_rdrams(&mut self, re_count: u32) -> Result<(), BringUpError> {
        const RAC: u32 = 0x2800_0000;
        self.fifo_empty();
        self.wait(STATUS, |w| w & 2 != 0);
        self.send(CONFIG, 4)?;
        self.device(RAC, 0x244)?;
        for (reg, v) in [(0x160, 0), (0x161, 0x6300), (0x17b, 0), (0x16f, 0), (0x16d, 0), (0x16e, 0x31e)] {
            self.send(reg, v)?;
        }
        self.room(4);
        self.r.w8(PP1_SELECT, 1);
        self.r.w8(XMAP_INDEX, 0x1c);
        self.r.w32(PP1_CONTROL, 0x653);
        self.fifo_empty();
        self.r.b.stall_us(200);
        self.r.b.stall_us(3);
        for v in [0x344, 0x244, 0x8_0244] {
            self.device(RAC, v)?;
        }
        self.fifo_empty();
        self.r.b.stall_us(288);
        for v in [0x244, 0x4_0244] {
            self.device(RAC, v)?;
        }
        self.fifo_empty();
        self.r.b.stall_us(66);
        self.r.b.stall_us(3);
        for (addr, v) in [
            (RAC, 0x4_0344),
            (RAC, 0x4_0244),
            (0x2300_0008, 0x800),
            (RAC, 0x344),
            (RAC, 0x244),
            (0x2300_0008, 0x0818_3828),
            (RAC, 0x344),
            (RAC, 0x244),
            (0x2300_0004, 0),
            (RAC, 0x344),
            (RAC, 0x244),
        ] {
            self.device(addr, v)?;
        }
        self.fifo_empty();
        for _ in 0..64 {
            self.device(0x2300_000c, 0x4000_c0c2)?;
            self.r.b.stall_us(1000);
        }
        self.fifo_empty();
        let (mut revision, mut kind) = (None, None);
        for e in 0..re_count {
            self.send(CONFIG, e)?;
            for j in 0..2u32 {
                self.room(5);
                self.r.w8(XMAP_INDEX, 4);
                let rev = self.r.r8(XMAP_CONFIG) & 7;
                if *revision.get_or_insert(rev) != rev {
                    return Err(BringUpError::PixelProcessors);
                }
                for k in 0..3u32 {
                    let t = k << 24 | j << 28;
                    self.device(0x0800_0000 | j << 28, 0x344)?;
                    self.device(0x0800_0000 | j << 28, 0x244)?;
                    let maker = self.device_read(t | 0x24)? >> 16;
                    let bit = self.device_read(t)? & 1;
                    if *kind.get_or_insert(bit) != bit {
                        return Err(BringUpError::Rdram);
                    }
                    let interval = if bit == 1 && rev != 0 {
                        0x1808
                    } else if maker == 5 {
                        0x040a_1c10
                    } else {
                        0x0412_0c08
                    };
                    self.device(t | 0x18, interval)?;
                }
            }
        }
        self.send(CONFIG, 4)?;
        if kind == Some(0) || revision == Some(0) {
            self.device(RAC, 0x3_0244)?;
        } else {
            self.device(RAC, 0x1_0244)?;
            self.room(4);
            self.r.w8(PP1_SELECT, 1);
            self.r.w8(XMAP_INDEX, 0x1c);
            self.r.w32(PP1_CONTROL, 0x422);
        }
        for i in 0..8 {
            self.device_read(0x2700_0000 + 0x800 * i)?;
        }
        Ok(())
    }

    fn write_current(&mut self, mode: u32, code: i32, manual: bool) -> Result<(), BringUpError> {
        self.device(mode, current_word(code, manual))
    }

    /// Counts the set bits read back under each code until 80 are seen; the weighted code, scaled.
    fn phase_one(&mut self, mem: u32, mode: u32) -> Result<i32, BringUpError> {
        let (mut total, mut sum) = (0, 0);
        for code in 0..64 {
            self.write_current(mode, code, false)?;
            let before = total;
            for _ in 0..10 {
                self.device(mem, !0)?;
                total += (self.device_read(mem)? & 0xff).count_ones() as i32;
            }
            sum += code * (total - before);
            if total >= 80 {
                return Ok(43 * sum - 1720);
            }
        }
        Ok(-1)
    }

    /// The code whose current matches `want`, read back through the RDRAM; -2 if none reaches it.
    fn phase_two(&mut self, mode: u32, want: i32) -> Result<i32, BringUpError> {
        let mut nearest = (i32::MAX, 0);
        for code in 0..64 {
            self.write_current(mode, code, true)?;
            let got = 1600 * current_code(self.device_read(mode)?);
            if (got - want).abs() < nearest.0 {
                nearest = ((got - want).abs(), code);
            }
            if got >= want {
                return Ok((nearest.1 + code) / 2);
            }
        }
        Ok(-2)
    }

    /// Calibrates every RDRAM's drive current: the median of 51 trials, left in its mode register.
    pub(crate) fn calibrate(&mut self, re_count: u32) -> Result<(), BringUpError> {
        self.send(0x161, 0x4300)?;
        for e in 0..re_count {
            self.send(CONFIG, e)?;
            for j in 0..2u32 {
                for k in 0..3u32 {
                    self.wait(BUS_STATUS, |w| w & 0x1f == 0);
                    self.fifo_empty();
                    let mem = (4 + k) << 24 | j << 28 | 2;
                    let mode = k << 24 | j << 28 | 0xc;
                    let saved = self.device_read(mem)?;
                    let mut codes = [0; TRIALS];
                    for code in &mut codes {
                        let want = self.phase_one(mem, mode)?;
                        *code = self.phase_two(mode, want)?;
                    }
                    codes.sort_unstable();
                    let median = codes[TRIALS / 2];
                    self.write_current(mode, if median < 0 { FALLBACK_CODE } else { median }, true)?;
                    self.device(mem, saved)?;
                }
            }
        }
        self.send(CONFIG, 4)
    }

    /// Every raster register the kernel sets, around its full-screen block fill.
    pub(crate) fn init_registers(&mut self, v: &Variant, width: u32, height: u32) -> Result<(), BringUpError> {
        let drawing: [(u32, u32); 24] = [
            (CONFIG, 4),
            (0x160, 0),
            (0x162, 0),
            (0x163, !0),
            (0x164, !0),
            (0x165, 0x5884_0000),
            (0x166, 7),
            (0x167, 0xffff),
            (0x168, 0x0fff_fff1),
            (0x169, 7),
            (0x16a, 0),
            (0x16f, 0),
            (0x170, 0x0008_1a19),
            (0x171, 0x0008_807f),
            (0x172, 0x0008_807f),
            (0x173, 0xff),
            (0x174, 0),
            (0x176, 0x01a0_8190),
            (0x177, 0x0008_07f8),
            (0x178, 0x0008_07f8),
            (0x179, 0xfff0_0ff0),
            (0x17b, 0),
            (0x068, 0),
            (0x069, 0),
        ];
        let texture_mode = if v.trams[0] == 4 { 0x0004_0440 } else { 0x0004_0400 };
        let (x, y) = (width - 1, height - 1);
        let clipping: [(u32, u32); 23] = [
            (0x111, texture_mode),
            (0x113, !0),
            (0x114, !0),
            (0x115, 0),
            (0x142, 0),
            (0x143, 0),
            (0x144, 0),
            (0x145, 0),
            (0x147, x),
            (0x148, y),
            (0x149, x),
            (0x14a, y),
            (0x14b, x),
            (0x14c, y),
            (0x14d, x),
            (0x14e, y),
            (0x14f, 0),
            (0x156, !0),
            (0x157, !0),
            (0x159, 0x0004_0000),
            (0x15a, !0),
            (0x15b, 0x000f_0000),
            (0x268, 0),
        ];
        const CLEAR: [(u32, u32); 12] = [
            (0x176, 0x0010_0000),
            (0x177, 0x0010_0000),
            (0x178, 0x0010_0000),
            (0x179, 0xfff0_0ff0),
            (0x170, 0x100),
            (0x171, 0xff),
            (0x172, 0xff),
            (0x173, 0xff),
            (0x110, 0x0010_0000),
            (0x161, 0x4203),
            (0x046, 0),
            (0x047, 0x04ff_03ff),
        ];
        self.fifo_empty();
        self.send_all(&drawing)?;
        self.fifo_empty();
        self.send_all(&clipping)?;
        self.fifo_empty();
        self.send_all(&CLEAR)?;
        self.fifo.send(self.r.b, self.acct, &[packet(0x045, 0x18, true)]).map_err(BringUpError::Fifo)?;
        self.send_all(&[(0x110, 0x5000), (0x161, 0x0c00_4203)])?;
        self.fifo_empty();
        self.send_all(&drawing[1..])?;
        self.fifo_empty();
        self.send(CONFIG, 4)?;
        self.send_all(&clipping)
    }

    fn send_all(&mut self, writes: &[(u32, u32)]) -> Result<(), BringUpError> {
        writes.iter().try_for_each(|&(reg, v)| self.send(reg, v))
    }
}

/// The RDRAM mode word for a drive current: the inverted code, its bits spread over the word.
const BITS: [u32; 6] = [30, 22, 14, 31, 23, 15];

pub(crate) fn current_word(code: i32, manual: bool) -> u32 {
    let inverted = code as u32 ^ 0x3f;
    let spread = BITS.iter().enumerate().fold(0, |w, (i, &to)| w | (inverted >> i & 1) << to);
    spread | if manual { 0xc2 } else { 0x42 }
}

pub(crate) fn current_code(word: u32) -> i32 {
    let inverted = BITS.iter().enumerate().fold(0, |c, (i, &from)| c | (word >> from & 1) << i);
    (inverted ^ 0x3f) as i32
}
