//! A software OpenHCI controller for the host tests, written from OpenHCI 1.0a chapters 4 to 7
//! (not from QEMU's model): registers, the HCCA, the control and periodic lists, general TDs
//! with their retirement and done queue, and a two-port root hub over `usb::sim`'s topology.
//! It is strict where a driver can be sloppy: it panics on a DMA address outside the pool,
//! refuses misaligned descriptors, rewrites a retired TD's NextTD the way the done queue does,
//! and only walks the control list after CommandStatus.ControlListFilled.

use crate::{regs::*, Pool};
use mmio::Block;
use std::cell::RefCell;
use std::rc::Rc;
use std::string::String;
use std::vec;
use std::vec::Vec;
use usb::sim::Topology;
use usb::Setup;

pub const BUS_BASE: u32 = 0x8000_1000;

/// The pool the driver sees and the controller reads and writes.
#[derive(Clone)]
pub struct Mem {
    pub bytes: Rc<RefCell<Vec<u8>>>,
}

impl Mem {
    pub fn new() -> Mem {
        Mem { bytes: Rc::new(RefCell::new(vec![0; 0x1000])) }
    }
}

impl Pool for Mem {
    fn read32(&self, off: u32) -> u32 {
        let b = self.bytes.borrow();
        u32::from_le_bytes(b[off as usize..off as usize + 4].try_into().unwrap())
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.bytes.borrow_mut()[off as usize..off as usize + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn read(&self, off: u32, out: &mut [u8]) {
        out.copy_from_slice(&self.bytes.borrow()[off as usize..off as usize + out.len()]);
    }
    fn write(&mut self, off: u32, data: &[u8]) {
        self.bytes.borrow_mut()[off as usize..off as usize + data.len()].copy_from_slice(data);
    }
    fn bus_base(&self) -> u32 {
        BUS_BASE
    }
}

#[derive(Default)]
struct Ctl {
    setup: Option<Setup>,
    reply: Vec<u8>,
    out: Vec<u8>,
    sent: usize,
}

pub struct State {
    mem: Mem,
    pub topo: Topology,
    pub control: u32,
    pub cmd_clf: bool,
    pub int_status: u32,
    pub int_enable: u32,
    pub hcca: u32,
    pub control_head: u32,
    pub fm_interval: u32,
    pub periodic_start: u32,
    pub ls_threshold: u32,
    frame: u32,
    acc_us: u32,
    pub time_us: u64,
    prsc: [bool; 8],
    done: Vec<u32>,
    ctl: Ctl,
    /// A firmware driver owns the controller (HcControl.IR) and gives it up on OwnershipChangeRequest.
    pub smm_owned: bool,
    pub smm_releases: bool,
    pub reset_count: u32,
    pub problems: Vec<String>,
    pub frames: u64,
    /// HcRhDescriptorA and B as written: reset values from the USS-312 data sheet, and only the
    /// fields its table gives the driver (PSM, NPS, OCPM, NOCP and the power-good time) take writes.
    pub rha: u32,
    pub rhb: u32,
    /// Every port power write in order: port, on, time in microseconds.
    pub power_writes: Vec<(usize, bool, u64)>,
    /// Reset pulses a port has signalled: port, start and end in microseconds. A pulse lasts 10 ms.
    pub pulses: Vec<(usize, u64, u64)>,
    pulse_start: [Option<u64>; 8],
}

#[derive(Clone)]
pub struct Sim(pub Rc<RefCell<State>>);

impl Sim {
    pub fn new(mem: Mem, topo: Topology) -> Sim {
        Sim(Rc::new(RefCell::new(State {
            mem,
            topo,
            control: 0,
            cmd_clf: false,
            int_status: 0,
            int_enable: 0,
            hcca: 0,
            control_head: 0,
            fm_interval: FRAME_INTERVAL,
            periodic_start: 0,
            ls_threshold: LS_THRESHOLD_DEFAULT,
            frame: 0,
            acc_us: 0,
            time_us: 0,
            prsc: [false; 8],
            done: Vec::new(),
            ctl: Ctl::default(),
            smm_owned: false,
            smm_releases: true,
            reset_count: 0,
            problems: Vec::new(),
            frames: 0,
            rha: RHA_RESET | PORTS_RESET,
            rhb: PPCM_RESET,
            power_writes: Vec::new(),
            pulses: Vec::new(),
            pulse_start: [None; 8],
        })))
    }
}

/// The USS-312's reset words (data sheet tables 45 and 46): per-port power and over-current, a
/// power-good time of 32 ms, ports 1 and 2 under their own power control.
const RHA_RESET: u32 = 0x1000_0900;
const RHA_WRITABLE: u32 = 0xff00_1b00;
const PORTS_RESET: u32 = 2;
const PPCM_RESET: u32 = 0x0006_0000;
/// One OpenHCI reset pulse (7.4.4, PortResetStatusChange: "the end of the 10-ms port reset signal").
pub const RESET_PULSE_US: u64 = 10_000;

impl State {
    fn dma(&self, bus: u32, len: usize) -> usize {
        let off = bus.wrapping_sub(BUS_BASE) as usize;
        assert!(off + len <= 0x1000, "DMA to {bus:#x} (+{len}) is outside the pool");
        off
    }
    fn rd(&self, bus: u32) -> u32 {
        let o = self.dma(bus, 4);
        self.mem.read32(o as u32)
    }
    fn wr(&mut self, bus: u32, v: u32) {
        let o = self.dma(bus, 4);
        self.mem.write32(o as u32, v);
    }
    fn rd_bytes(&self, bus: u32, n: usize) -> Vec<u8> {
        let o = self.dma(bus, n);
        let mut v = vec![0; n];
        self.mem.read(o as u32, &mut v);
        v
    }
    fn wr_bytes(&mut self, bus: u32, d: &[u8]) {
        let o = self.dma(bus, d.len());
        self.mem.write(o as u32, d);
    }

    fn operational(&self) -> bool {
        self.control & CTRL_HCFS_MASK == CTRL_HCFS_OPERATIONAL
    }

    fn port_status(&self, p: usize) -> u32 {
        let r = &self.topo.root[p];
        let mut v = 0;
        if r.node.is_some() {
            v |= PORT_CCS;
        }
        if r.enabled {
            v |= PORT_PES;
        }
        if r.powered {
            v |= PORT_PPS;
        }
        if r.node.as_ref().is_some_and(|n| n.low_speed) {
            v |= PORT_LSDA;
        }
        if r.conn_change {
            v |= PORT_CSC;
        }
        if self.pulse_start[p].is_some() {
            v |= PORT_PRS;
        }
        if self.prsc[p] {
            v |= PORT_PRSC;
        }
        v
    }

    fn read(&mut self, off: u32) -> u32 {
        match off {
            REVISION => 0x10,
            CONTROL => self.control | if self.smm_owned { CTRL_IR } else { 0 },
            COMMAND_STATUS => self.cmd_clf as u32 * CMD_CLF,
            INTERRUPT_STATUS => self.int_status,
            INTERRUPT_ENABLE | INTERRUPT_DISABLE => self.int_enable,
            HCCA => self.hcca,
            CONTROL_HEAD_ED => self.control_head,
            FM_INTERVAL => self.fm_interval,
            FM_NUMBER => self.frame,
            PERIODIC_START => self.periodic_start,
            LS_THRESHOLD => self.ls_threshold,
            RH_DESCRIPTOR_A => self.rha & !RHA_NDP | self.topo.root.len() as u32,
            RH_DESCRIPTOR_B => self.rhb,
            RH_STATUS => 0,
            o if (RH_PORT_STATUS..RH_PORT_STATUS + 4 * self.topo.root.len() as u32).contains(&o) => {
                self.port_status(((o - RH_PORT_STATUS) / 4) as usize)
            }
            _ => 0,
        }
    }

    fn write(&mut self, off: u32, v: u32) {
        match off {
            CONTROL => self.control = v & !CTRL_IR,
            COMMAND_STATUS => {
                if v & CMD_HCR != 0 {
                    self.reset_count += 1;
                    self.control = 3 << 6;
                    self.hcca = 0;
                    self.control_head = 0;
                    self.cmd_clf = false;
                    self.fm_interval = FRAME_INTERVAL;
                    self.done.clear();
                }
                if v & CMD_CLF != 0 {
                    self.cmd_clf = true;
                }
                if v & CMD_OCR != 0 && self.smm_releases {
                    self.smm_owned = false;
                }
            }
            INTERRUPT_STATUS => self.int_status &= !v,
            INTERRUPT_ENABLE => self.int_enable |= v & INT_ALL,
            INTERRUPT_DISABLE => self.int_enable &= !v,
            HCCA => {
                assert_eq!(v & 0xff, 0, "HCCA must be 256-byte aligned");
                self.hcca = v;
            }
            CONTROL_HEAD_ED => {
                assert_eq!(v & 0xf, 0, "ED must be 16-byte aligned");
                self.control_head = v;
            }
            FM_INTERVAL => self.fm_interval = v,
            PERIODIC_START => self.periodic_start = v,
            LS_THRESHOLD => self.ls_threshold = v,
            RH_DESCRIPTOR_A => self.rha = self.rha & !RHA_WRITABLE | v & RHA_WRITABLE,
            RH_DESCRIPTOR_B => self.rhb = v,
            RH_STATUS => {
                if v & RHS_LPSC != 0 {
                    for r in &mut self.topo.root {
                        r.powered = true;
                    }
                }
            }
            o if (RH_PORT_STATUS..RH_PORT_STATUS + 4 * self.topo.root.len() as u32).contains(&o) => {
                let p = ((o - RH_PORT_STATUS) / 4) as usize;
                if v & PORT_PPS != 0 {
                    self.topo.root[p].powered = true;
                    self.power_writes.push((p, true, self.time_us));
                }
                if v & PORT_LSDA != 0 {
                    self.topo.root[p].powered = false;
                    self.topo.root[p].enabled = false;
                    self.power_writes.push((p, false, self.time_us));
                }
                if v & PORT_PES != 0 && self.topo.root[p].node.is_some() && self.topo.root[p].powered {
                    self.topo.root[p].enabled = true;
                }
                if v & PORT_PRS != 0 && self.pulse_start[p].is_none() {
                    self.topo.reset_root(p);
                    self.pulse_start[p] = Some(self.time_us);
                }
                if v & PORT_CSC != 0 {
                    self.topo.root[p].conn_change = false;
                }
                if v & PORT_PRSC != 0 {
                    self.prsc[p] = false;
                }
            }
            _ => {}
        }
    }

    /// The level on the controller's interrupt pin (OpenHCI 7.1.5): master enable set and an enabled source pending.
    pub fn irq_line(&self) -> bool {
        self.int_enable & INT_MIE != 0 && self.int_status & self.int_enable & !INT_MIE != 0
    }

    fn advance(&mut self, us: u32) {
        self.time_us += us as u64;
        for p in 0..self.pulse_start.len() {
            if let Some(start) = self.pulse_start[p].filter(|s| self.time_us - s >= RESET_PULSE_US) {
                self.pulse_start[p] = None;
                self.prsc[p] = true;
                self.pulses.push((p, start, start + RESET_PULSE_US));
            }
        }
        self.acc_us += us;
        while self.acc_us >= 1000 {
            self.acc_us -= 1000;
            self.frame_tick();
        }
    }

    fn frame_tick(&mut self) {
        if !self.operational() {
            return;
        }
        self.frames += 1;
        self.frame = (self.frame + 1) & 0xffff;
        self.int_status |= INT_SF;
        if self.hcca != 0 {
            let h = self.hcca;
            self.wr_bytes(h + 0x80, &(self.frame as u16).to_le_bytes());
            if self.control & CTRL_PLE != 0 {
                let ed = self.rd(h + (self.frame & 31) * 4);
                self.walk(ed, true);
            }
        }
        if self.control & CTRL_CLE != 0 && self.cmd_clf {
            let busy = self.walk(self.control_head, false);
            if !busy {
                self.cmd_clf = false;
            }
        }
        self.write_done();
    }

    /// Walks a list of EDs; true when any ED had work.
    fn walk(&mut self, mut ed: u32, periodic: bool) -> bool {
        let mut busy = false;
        for _ in 0..64 {
            if ed == 0 {
                break;
            }
            assert_eq!(ed & 0xf, 0, "ED at {ed:#x} is misaligned");
            busy |= self.process_ed(ed, periodic);
            ed = self.rd(ed + 12);
        }
        busy
    }

    fn write_done(&mut self) {
        if self.done.is_empty() || self.int_status & INT_WDH != 0 || self.hcca == 0 {
            return;
        }
        let mut head = 0u32;
        for &td in &self.done.clone() {
            self.wr(td + 8, head);
            head = td;
        }
        self.done.clear();
        let h = self.hcca;
        self.wr(h + 0x84, head);
        self.int_status |= INT_WDH;
    }

    fn retire(&mut self, ed: u32, td: u32, cc: u32, cbp: u32, carry: bool) {
        let d0 = self.rd(td);
        self.wr(td, (d0 & 0x0fff_ffff & !(3 << 26)) | cc << 28);
        self.wr(td + 4, cbp);
        let next = self.rd(td + 8) & !0xf;
        let halted = (cc != 0) as u32;
        self.wr(ed + 8, next | (carry as u32) << 1 | halted);
        self.done.push(td);
    }

    /// One TD of one ED; true when the ED had work (a NAK counts).
    fn process_ed(&mut self, ed: u32, periodic: bool) -> bool {
        let mut worked = false;
        for _ in 0..8 {
            let ed0 = self.rd(ed);
            let tail = self.rd(ed + 4) & !0xf;
            let h = self.rd(ed + 8);
            let (head, halted, carry) = (h & !0xf, h & 1 != 0, h & 2 != 0);
            if ed0 & (1 << 14) != 0 || halted || head == tail {
                return worked;
            }
            worked = true;
            let d0 = self.rd(head);
            let (cbp, be) = (self.rd(head + 4), self.rd(head + 12));
            assert_eq!(head & 0xf, 0, "TD at {head:#x} is misaligned");
            assert_eq!(d0 >> 28, 0xf, "TD at {head:#x} was queued without CC = NotAccessed");
            let len = if cbp == 0 { 0 } else { (be - cbp + 1) as usize };
            let rounding = d0 & TD_ROUND != 0;
            let dp = match (ed0 >> 11) & 3 {
                1 => 1,
                2 => 2,
                _ => (d0 >> 19) & 3,
            };
            let t = (d0 >> 24) & 3;
            let toggle = if t & 2 != 0 { t & 1 != 0 } else { carry };
            let (fa, en) = ((ed0 & 0x7f) as u8, ((ed0 >> 7) & 0xf) as u8);
            let low = ed0 & (1 << 13) != 0;
            // the device
            let reachable = self.topo.find(fa).is_some_and(|n| n.low_speed == low);
            if !reachable {
                self.retire(ed, head, 5, cbp, carry);
                return true;
            }
            let next_carry = !toggle;
            match dp {
                0 => {
                    if toggle {
                        self.problems.push("SETUP with DATA1".into());
                    }
                    if len != 8 {
                        self.problems.push(std::format!("SETUP of {len} bytes"));
                    }
                    let b: [u8; 8] = self.rd_bytes(cbp, 8).try_into().unwrap();
                    let s = Setup::from_bytes(&b);
                    self.ctl = Ctl { setup: Some(s), ..Ctl::default() };
                    if s.is_in() {
                        match self.topo.control(fa, &s, &[]) {
                            Some(r) => self.ctl.reply = r,
                            None => {
                                self.retire(ed, head, 4, cbp, carry);
                                return true;
                            }
                        }
                    }
                    self.retire(ed, head, 0, 0, next_carry);
                }
                2 if en == 0 && self.ctl.setup.is_some() => {
                    let s = self.ctl.setup.unwrap();
                    if len > 0 && s.is_in() {
                        if !toggle && self.ctl.sent == 0 {
                            self.problems.push("control data stage began with DATA0".into());
                        }
                        let avail = self.ctl.reply.len() - self.ctl.sent;
                        if avail > len {
                            self.retire(ed, head, 8, cbp, carry);
                            return true;
                        }
                        let chunk = self.ctl.reply[self.ctl.sent..].to_vec();
                        self.wr_bytes(cbp, &chunk);
                        self.ctl.sent += avail;
                        if avail < len && !rounding {
                            self.retire(ed, head, 9, cbp + avail as u32, carry);
                        } else {
                            self.retire(ed, head, 0, if avail == len { 0 } else { cbp + avail as u32 }, next_carry);
                        }
                    } else {
                        // status stage of an OUT or no-data request: the device acts now
                        if !toggle {
                            self.problems.push("status stage with DATA0".into());
                        }
                        let out = core::mem::take(&mut self.ctl.out);
                        match self.topo.control(fa, &s, &out) {
                            Some(_) => self.retire(ed, head, 0, 0, next_carry),
                            None => self.retire(ed, head, 4, 0, carry),
                        }
                        self.ctl = Ctl::default();
                    }
                }
                1 if en == 0 && self.ctl.setup.is_some() => {
                    if len > 0 {
                        self.ctl.out = self.rd_bytes(cbp, len);
                        self.retire(ed, head, 0, 0, next_carry);
                    } else {
                        // status stage of an IN request
                        if !toggle {
                            self.problems.push("status stage with DATA0".into());
                        }
                        self.retire(ed, head, 0, 0, next_carry);
                        self.ctl = Ctl::default();
                    }
                }
                2 if periodic => match self.topo.interrupt_in(fa, en) {
                    None => return true, // NAK
                    Some(r) => {
                        if r.len() > len {
                            self.retire(ed, head, 8, cbp, carry);
                            return true;
                        }
                        self.wr_bytes(cbp, &r);
                        if r.len() < len && !rounding {
                            self.retire(ed, head, 9, cbp + r.len() as u32, carry);
                        } else {
                            self.retire(ed, head, 0, if r.len() == len { 0 } else { cbp + r.len() as u32 }, next_carry);
                        }
                        // one TD per periodic ED per frame
                        return true;
                    }
                },
                _ => {
                    self.problems.push(std::format!("TD with DP {dp} and EN {en} that the simulation does not model"));
                    self.retire(ed, head, 6, cbp, carry);
                    return true;
                }
            }
        }
        let _ = periodic;
        worked
    }
}

const TD_ROUND: u32 = 1 << 18;

impl Block for Sim {
    fn read8(&mut self, _off: u32) -> u8 {
        0
    }
    fn write8(&mut self, _off: u32, _v: u8) {}
    fn read32(&mut self, off: u32) -> u32 {
        self.0.borrow_mut().read(off)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.0.borrow_mut().write(off, v)
    }
    fn sync(&mut self) {}
    fn stall_us(&mut self, us: u32) {
        self.0.borrow_mut().advance(us)
    }
}
