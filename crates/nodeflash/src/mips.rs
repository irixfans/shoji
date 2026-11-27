//! A tiny MIPS interpreter for the instructions the boot block uses, for host tests. It decodes
//! only those, so a word that decodes as anything else (a load, a trap) is reported, not run.
use alloc::vec;
use alloc::vec::Vec;

use crate::bootblock::Lane;

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// A jump left the flash: the new pc and the registers.
    Left { pc: u32, a0: u32 },
    /// A branch to itself.
    Parked,
    /// A word this interpreter does not run; the pc it was fetched at.
    Bad { pc: u32, word: u32 },
}

pub struct Machine {
    pub flash: Vec<u8>,
    pub ram: Vec<u8>,
    pub little: bool,
    pub lane: Lane,
    pub config: u32,
    pub r: [u32; 32],
    /// Every flash word executed, in order.
    pub trace: Vec<u32>,
    /// Flash offset ranges that are run; a fetch outside them ends the run as `Left`.
    pub code: Vec<(u32, u32)>,
}

impl Machine {
    pub fn new(flash: Vec<u8>, little: bool, lane: Lane) -> Self {
        let mut me = Self::raw(flash, little, lane);
        // the boot block and the stub are what runs; the stock reset code is outside them
        me.code = vec![(0, 0x28), (0xd_de00, 0xd_df00)];
        me
    }

    /// Which flash offsets run (the boot block and the stub), for a layout other than the IP27's.
    pub fn with_code(mut self, code: Vec<(u32, u32)>) -> Self {
        self.code = code;
        self
    }

    fn raw(flash: Vec<u8>, little: bool, lane: Lane) -> Self {
        let config = if little { 0x0001_2000 } else { 0x0001_a000 };
        Self { flash, ram: vec![0; 0x10_0000], little, lane, config, r: [0; 32], trace: Vec::new(), code: Vec::new() }
    }

    fn fetch(&self, pc: u32) -> Option<u32> {
        let phys = pc & 0x1fff_ffff;
        let off = phys.checked_sub(0x1fc0_0000)? as usize;
        if off + 4 > self.flash.len() || !self.code.iter().any(|(a, b)| (*a as usize..*b as usize).contains(&off)) {
            return None;
        }
        Some(if self.little { self.lane.le_fetch(&self.flash, off) } else { u32::from_be_bytes(self.flash[off..off + 4].try_into().unwrap()) })
    }

    fn load(&self, addr: u32) -> u32 {
        let a = (addr & 0x1fff_ffff) as usize;
        let b: [u8; 4] = self.ram[a..a + 4].try_into().unwrap();
        if self.little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    }

    fn set(&mut self, n: u32, v: u32) {
        if n != 0 {
            self.r[n as usize] = v;
        }
    }

    /// Runs from the reset vector until the program leaves the flash, parks, or hits a word it cannot run.
    pub fn run(&mut self) -> Stop {
        let mut pc = 0xbfc0_0000u32;
        for _ in 0..10_000 {
            let Some(w) = self.fetch(pc) else {
                return Stop::Left { pc, a0: self.r[4] };
            };
            self.trace.push(w);
            let mut next = pc + 4;
            let mut delay: Option<u32> = None;
            match self.exec(w, pc, &mut delay) {
                Ok(()) => {}
                Err(()) => return Stop::Bad { pc, word: w },
            }
            if let Some(target) = delay {
                // run the delay slot, then transfer
                let Some(d) = self.fetch(pc + 4) else {
                    return Stop::Bad { pc: pc + 4, word: 0 };
                };
                self.trace.push(d);
                let mut again = None;
                if self.exec(d, pc + 4, &mut again).is_err() || again.is_some() {
                    return Stop::Bad { pc: pc + 4, word: d };
                }
                if target == pc {
                    return Stop::Parked;
                }
                next = target;
            }
            pc = next;
        }
        Stop::Parked
    }

    fn exec(&mut self, w: u32, pc: u32, branch: &mut Option<u32>) -> Result<(), ()> {
        let (op, rs, rt, rd, sa, funct, imm) = (w >> 26, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31, w & 63, w & 0xffff);
        let (vs, vt) = (self.r[rs as usize], self.r[rt as usize]);
        let rel = |imm: u32| pc.wrapping_add(4).wrapping_add(((imm as u16 as i16 as i32) << 2) as u32);
        match op {
            0 => match funct {
                0 => self.set(rd, vt << sa),
                2 => self.set(rd, vt >> sa),
                8 => *branch = Some(vs),
                0xa => {
                    if vt == 0 {
                        self.set(rd, vs)
                    }
                }
                0xb => {
                    if vt != 0 {
                        self.set(rd, vs)
                    }
                }
                0x24 => self.set(rd, vs & vt),
                0x25 => self.set(rd, vs | vt),
                _ => return Err(()),
            },
            1 => match rt {
                0 if vs >> 31 == 1 => *branch = Some(rel(imm)),
                1 if vs >> 31 == 0 => *branch = Some(rel(imm)),
                0 | 1 => {
                    *branch = Some(pc + 8);
                }
                _ => return Err(()),
            },
            2 => *branch = Some((pc.wrapping_add(4) & 0xf000_0000) | (w & 0x03ff_ffff) << 2),
            4 => *branch = Some(if vs == vt { rel(imm) } else { pc + 8 }),
            5 => *branch = Some(if vs != vt { rel(imm) } else { pc + 8 }),
            0xc => self.set(rt, vs & imm),
            0xd => self.set(rt, vs | imm),
            0xf => self.set(rt, imm << 16),
            0x23 => {
                let v = self.load(vs.wrapping_add(imm as u16 as i16 as i32 as u32));
                self.set(rt, v)
            }
            0x10 if rs == 0 => {
                let v = if rd == 16 { self.config } else { 0 };
                self.set(rt, v)
            }
            _ => return Err(()),
        }
        Ok(())
    }
}

/// A 64-bit run of the IP35 stub: the instructions it uses, the boot space it reads the record
/// from, the Bedrock memory configuration it stores to, and RAM it copies into.
pub struct Cpu64 {
    pub flash: Vec<u8>,
    /// Bytes of the flash the processor's reset view reaches; a fetch past it ends the run.
    pub view: u32,
    pub ram: Vec<u8>,
    pub r: [u64; 32],
    pub status: u32,
    /// The doubleword stored at the Bedrock's memory configuration register, if any.
    pub md: Option<u64>,
    pub md_pa: u32,
}

impl Cpu64 {
    pub fn new(flash: Vec<u8>, view: u32, md_pa: u32) -> Self {
        Self { flash, view, ram: vec![0; 0x50_0000], r: [0; 32], status: 0x0040_0004, md: None, md_pa }
    }

    fn set(&mut self, n: u32, v: u64) {
        if n != 0 {
            self.r[n as usize] = v;
        }
    }

    /// The word a little-endian load reads at a virtual address: the node-local boot space (uncached
    /// xkphys `0x9000_0000_1800_0000`), reading the flash as the byte reading does, or RAM.
    fn load32(&self, va: u64) -> u32 {
        if va >> 32 == 0x9000_0000 && (0x1800_0000..0x1800_0000 + self.flash.len() as u64).contains(&(va & 0xffff_ffff)) {
            let o = (va - 0x9000_0000_1800_0000) as usize;
            return u32::from_le_bytes(self.flash[o..o + 4].try_into().unwrap());
        }
        let a = (va & 0x1fff_ffff) as usize;
        u32::from_le_bytes(self.ram[a..a + 4].try_into().unwrap())
    }

    /// Runs from the reset vector for at most `limit` instructions; returns the pc where it left the
    /// reset view, or `None` if it parked or ran out.
    pub fn run(&mut self, limit: usize) -> Option<(u64, u64)> {
        let mut pc = 0xffff_ffff_bfc0_0000u64;
        let (mut steps, mut pending): (usize, Option<u64>) = (0, None);
        while steps < limit {
            steps += 1;
            let off = (pc & 0x1fff_ffff).wrapping_sub(0x1fc0_0000);
            if off >= u64::from(self.view) {
                return Some((pc, self.r[4]));
            }
            let w = u32::from_le_bytes(self.flash[off as usize..off as usize + 4].try_into().unwrap());
            let (op, rs, rt, rd, sa, f, imm) = (w >> 26, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31, w & 63, w & 0xffff);
            let (vs, vt) = (self.r[rs as usize], self.r[rt as usize]);
            let simm = imm as u16 as i16 as i64 as u64;
            let mut jump = None;
            let sext = |v: u32| v as i32 as i64 as u64;
            match op {
                0 => match f {
                    0 => self.set(rd, sext((vt as u32) << sa)),
                    8 => jump = Some(vs),
                    0xb => {
                        if vt != 0 {
                            self.set(rd, vs)
                        }
                    }
                    0xf => {}
                    0x25 => self.set(rd, vs | vt),
                    0x3c => self.set(rd, vt << (sa + 32)),
                    0x3e => self.set(rd, vt >> (sa + 32)),
                    _ => panic!("unmodelled special {f:#x} at {pc:#x}"),
                },
                4 | 5 => {
                    if (vs == vt) == (op == 4) {
                        jump = Some(pc.wrapping_add(4).wrapping_add(simm << 2));
                    } else {
                        jump = Some(pc.wrapping_add(8));
                    }
                }
                2 => jump = Some((pc.wrapping_add(4) & !0x0fff_ffff) | u64::from(w & 0x03ff_ffff) << 2),
                9 => self.set(rt, sext((vs as u32).wrapping_add(imm))),
                0x19 => self.set(rt, vs.wrapping_add(simm)),
                0xd => self.set(rt, vs | u64::from(imm)),
                0xf => self.set(rt, sext(imm << 16)),
                0x10 if rs == 0 && rd == 12 => self.set(rt, u64::from(self.status)),
                0x10 if rs == 4 && rd == 12 => self.status = vt as u32,
                0x23 => {
                    let v = self.load32(vs.wrapping_add(simm));
                    self.set(rt, sext(v));
                }
                0x2b => {
                    let a = (vs.wrapping_add(simm) & 0x1fff_ffff) as usize;
                    self.ram[a..a + 4].copy_from_slice(&(vt as u32).to_le_bytes());
                }
                0x3f => {
                    let a = vs.wrapping_add(simm);
                    assert!(self.status & 0x80 != 0, "xkphys store with KX clear");
                    assert_eq!(a, 0x9200_0000_0000_0000 | u64::from(self.md_pa), "a store outside the memory configuration register");
                    self.md = Some(vt);
                }
                0x37 => {
                    assert!(self.status & 0x80 != 0, "xkphys load with KX clear");
                    let v = self.md.unwrap_or(0);
                    self.set(rt, v);
                }
                _ => panic!("unmodelled opcode {op:#x} at {pc:#x}"),
            }
            if let Some(t) = pending.take() {
                if t == pc.wrapping_sub(4) && jump.is_none() {
                    return None;
                }
                pc = t;
                continue;
            }
            match jump {
                Some(t) if t == pc => return None,
                Some(t) => {
                    pending = Some(t);
                    pc = pc.wrapping_add(4);
                }
                None => pc = pc.wrapping_add(4),
            }
        }
        None
    }
}
