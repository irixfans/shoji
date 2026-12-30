//! A software EHCI controller for the host tests, written from the register and descriptor layout Linux's
//! `ehci_def.h` and `ehci.h` give and the queue head state machine as `ehci-q.c` relies on it (not from QEMU's
//! model): capability and operational registers, the root ports with their companion hand-off, the async and
//! periodic schedules, qTD execution with the overlay and its write-back, and the async advance doorbell. The
//! devices are `usb::sim`'s topology. It is strict where a driver can be sloppy: it panics on a DMA address
//! outside the pool and on misaligned descriptors, and records a problem for a split queue head that names no
//! translator, a SETUP with DATA1 and a reset shorter than 50 ms. With `dummy_overlay` set it takes an idle qTD
//! into the queue head's overlay as some silicon does, instead of leaving the overlay pointing at it.

use crate::hc::{Cfg, Pool};
use crate::regs::*;
use mmio::Block;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::string::String;
use std::vec;
use std::vec::Vec;
use usb::sim::Topology;
use usb::Setup;

pub const BUS_BASE: u32 = 0x4000_0000;
pub const POOL: usize = 0x2000;

/// The pool the driver sees and the controller reads and writes. Every driver write is logged (offset, value).
#[derive(Clone)]
pub struct Mem {
    pub bytes: Rc<RefCell<Vec<u8>>>,
    pub writes: Rc<RefCell<Vec<(u32, u32)>>>,
}

impl Mem {
    pub fn new() -> Mem {
        Mem { bytes: Rc::new(RefCell::new(vec![0; POOL])), writes: Rc::new(RefCell::new(Vec::new())) }
    }
}

impl Pool for Mem {
    fn read32(&self, off: u32) -> u32 {
        let b = self.bytes.borrow();
        u32::from_le_bytes(b[off as usize..off as usize + 4].try_into().unwrap())
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.writes.borrow_mut().push((off, v));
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

/// What the controller saw a split transaction name: device address, endpoint, endpoint speed bits, hub, port.
pub type Split = (u8, u8, u32, u8, u8);

pub struct State {
    mem: Mem,
    pub topo: Topology,
    pub version: u32,
    pub caplen: u32,
    pub ppc: bool,
    /// HCCPARAMS as read.
    pub hcc: u32,
    pub cmd: u32,
    pub intr: u32,
    pub frindex: u32,
    pub ctrlds: Option<u32>,
    pub plb: u32,
    pub asyncaddr: u32,
    pub cf: u32,
    sts: u32,
    pub owner: Vec<bool>,
    reset_start: Vec<Option<u64>>,
    pub time_us: u64,
    acc_us: u32,
    pub hc_resets: u32,
    pub reset_sticks: bool,
    pub never_halts: bool,
    /// Ignores RUN, as a controller whose clock is not running would.
    pub stuck_halted: bool,
    pub no_doorbell: bool,
    pub dummy_overlay: bool,
    pub problems: Vec<String>,
    /// Every operational register write in order: offset from CAPLENGTH, value.
    pub reg_writes: Vec<(u32, u32)>,
    /// Ports given to the companion, in order.
    pub handed_off: Vec<usize>,
    /// Reset pulses a root port signalled: port, start and end in microseconds.
    pub pulses: Vec<(usize, u64, u64)>,
    pub splits: Vec<Split>,
    /// Interrupt transactions that reached a device and found data.
    pub transactions: u32,
    /// Halt the next interrupt IN with this token status (as a device or the line failing it would).
    pub fault_interrupt: Option<u32>,
    ctl: Ctl,
}

#[derive(Clone)]
pub struct Sim(pub Rc<RefCell<State>>);

impl Sim {
    pub fn new(mem: Mem, topo: Topology) -> Sim {
        let ports = topo.root.len();
        Sim(Rc::new(RefCell::new(State {
            mem,
            topo,
            version: 0x0100,
            caplen: 0x20,
            ppc: true,
            hcc: 0,
            cmd: 0,
            intr: 0,
            frindex: 0,
            ctrlds: None,
            plb: 0,
            asyncaddr: 0,
            cf: 0,
            sts: 0,
            // before CONFIGFLAG is written every port belongs to a companion
            owner: vec![true; ports],
            reset_start: vec![None; ports],
            time_us: 0,
            acc_us: 0,
            hc_resets: 0,
            reset_sticks: false,
            never_halts: false,
            stuck_halted: false,
            no_doorbell: false,
            dummy_overlay: false,
            problems: Vec::new(),
            reg_writes: Vec::new(),
            handed_off: Vec::new(),
            pulses: Vec::new(),
            splits: Vec::new(),
            transactions: 0,
            fault_interrupt: None,
            ctl: Ctl::default(),
        })))
    }
}

fn running(cmd: u32) -> bool {
    cmd & CMD_RUN != 0
}

impl State {
    fn dma(&self, bus: u32, len: usize) -> usize {
        let off = bus.wrapping_sub(BUS_BASE) as usize;
        assert!(off + len <= POOL, "DMA to {bus:#x} (+{len}) is outside the pool");
        off
    }
    fn rd(&self, bus: u32) -> u32 {
        let o = self.dma(bus, 4);
        u32::from_le_bytes(self.mem.bytes.borrow()[o..o + 4].try_into().unwrap())
    }
    fn wr(&mut self, bus: u32, v: u32) {
        let o = self.dma(bus, 4);
        self.mem.bytes.borrow_mut()[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn rd_bytes(&self, bus: u32, n: usize) -> Vec<u8> {
        let o = self.dma(bus, n);
        self.mem.bytes.borrow()[o..o + n].to_vec()
    }
    fn wr_bytes(&mut self, bus: u32, d: &[u8]) {
        let o = self.dma(bus, d.len());
        self.mem.bytes.borrow_mut()[o..o + d.len()].copy_from_slice(d);
    }

    fn halted(&self) -> bool {
        self.stuck_halted || !running(self.cmd) && !self.never_halts
    }

    fn running(&self) -> bool {
        running(self.cmd) && !self.stuck_halted
    }

    fn portsc(&self, p: usize) -> u32 {
        let r = &self.topo.root[p];
        let power = if self.ppc { r.powered } else { true };
        if self.owner[p] {
            return PORT_OWNER | if power { PORT_POWER } else { 0 };
        }
        let mut v = 0;
        if power {
            v |= PORT_POWER;
        }
        if let Some(n) = &r.node {
            v |= PORT_CONNECT;
            // an idle full speed or high speed device holds J, a low speed one K
            if !r.enabled {
                v |= if n.low_speed { 1 << 10 } else { 2 << 10 };
            }
        }
        if r.enabled {
            v |= PORT_PE;
        }
        if r.conn_change {
            v |= PORT_CSC;
        }
        if self.reset_start[p].is_some() {
            v |= PORT_RESET;
        }
        v
    }

    fn read(&mut self, off: u32) -> u32 {
        if off == CAP_LENGTH_VERSION {
            return self.version << 16 | self.caplen;
        }
        if off == HCSPARAMS {
            return self.topo.root.len() as u32 | if self.ppc { HCS_PPC } else { 0 } | 2 << 12;
        }
        if off == HCCPARAMS {
            return self.hcc;
        }
        if off < self.caplen {
            return 0;
        }
        let o = off - self.caplen;
        match o {
            USBCMD => self.cmd,
            USBSTS => {
                let run = self.running();
                self.sts
                    | if self.halted() { STS_HALT } else { 0 }
                    | if run && self.cmd & CMD_ASE != 0 { STS_ASS } else { 0 }
                    | if run && self.cmd & CMD_PSE != 0 { STS_PSS } else { 0 }
            }
            USBINTR => self.intr,
            FRINDEX => self.frindex,
            CTRLDSSEGMENT => self.ctrlds.unwrap_or(0),
            PERIODICLISTBASE => self.plb,
            ASYNCLISTADDR => self.asyncaddr,
            CONFIGFLAG => self.cf,
            o if (PORTSC..PORTSC + 4 * self.topo.root.len() as u32).contains(&o) => self.portsc(((o - PORTSC) / 4) as usize),
            _ => 0,
        }
    }

    fn write(&mut self, off: u32, v: u32) {
        assert!(off >= self.caplen, "write to the capability registers at {off:#x}");
        self.reg_writes.push((off - self.caplen, v));
        match off - self.caplen {
            USBCMD => {
                if v & CMD_RESET != 0 {
                    if running(self.cmd) {
                        self.problems.push("HCRESET while the controller runs".into());
                    }
                    self.hc_resets += 1;
                    if self.reset_sticks {
                        self.cmd |= CMD_RESET;
                        return;
                    }
                    self.cmd = 0;
                    self.sts = 0;
                    self.intr = 0;
                    self.plb = 0;
                    self.asyncaddr = 0;
                    self.set_cf(0);
                    return;
                }
                self.cmd = v;
            }
            USBSTS => self.sts &= !(v & STS_CLEAR),
            USBINTR => self.intr = v,
            CTRLDSSEGMENT => self.ctrlds = Some(v),
            PERIODICLISTBASE => {
                assert_eq!(v & 0xfff, 0, "the frame list must be 4096-byte aligned");
                self.plb = v;
            }
            ASYNCLISTADDR => {
                assert_eq!(v & 0x1f, 0, "a queue head must be 32-byte aligned");
                self.asyncaddr = v;
            }
            CONFIGFLAG => self.set_cf(v & FLAG_CF),
            o if (PORTSC..PORTSC + 4 * self.topo.root.len() as u32).contains(&o) => self.write_port(((o - PORTSC) / 4) as usize, v),
            _ => {}
        }
    }

    fn set_cf(&mut self, v: u32) {
        self.cf = v;
        // setting it gives every port to this controller, clearing it to the companions
        self.owner.iter_mut().for_each(|o| *o = v == 0);
    }

    fn write_port(&mut self, p: usize, v: u32) {
        if v & PORT_OWNER != 0 && !self.owner[p] {
            self.owner[p] = true;
            self.topo.root[p].enabled = false;
            self.handed_off.push(p);
            return;
        }
        if self.owner[p] {
            return;
        }
        if v & PORT_CSC != 0 {
            self.topo.root[p].conn_change = false;
        }
        if self.ppc {
            let on = v & PORT_POWER != 0;
            self.topo.root[p].powered = on;
            if !on {
                self.topo.root[p].enabled = false;
            }
        }
        // writing 0 to the enable bit disables the port, writing 1 does nothing
        if v & PORT_PE == 0 {
            self.topo.root[p].enabled = false;
        }
        match (v & PORT_RESET != 0, self.reset_start[p]) {
            (true, None) => {
                self.topo.root[p].enabled = false;
                self.reset_start[p] = Some(self.time_us);
            }
            (false, Some(start)) => {
                self.reset_start[p] = None;
                let ms = (self.time_us - start) / 1000;
                self.pulses.push((p, start, self.time_us));
                if ms < 50 {
                    self.problems.push(std::format!("port {p} reset for {ms} ms"));
                }
                let r = &mut self.topo.root[p];
                if let Some(n) = &mut r.node {
                    n.addr = 0;
                    // only a device that chirps high speed leaves the port enabled
                    r.enabled = n.high_speed && r.powered;
                }
            }
            _ => {}
        }
    }

    fn advance(&mut self, us: u32) {
        self.time_us += us as u64;
        self.acc_us += us;
        while self.acc_us >= 125 {
            self.acc_us -= 125;
            if self.running() {
                self.microframe();
            }
        }
    }

    fn microframe(&mut self) {
        self.frindex = (self.frindex + 1) & 0x3fff;
        let uframe = self.frindex & 7;
        if self.cmd & CMD_PSE != 0 && self.plb != 0 {
            let mut link = self.rd(self.plb + ((self.frindex >> 3) & 1023) * 4);
            for _ in 0..16 {
                if link & LINK_T != 0 {
                    break;
                }
                assert_eq!(link & 6, LINK_QH, "the periodic list holds something that is not a queue head");
                let qh = link & !0x1f;
                let info2 = self.rd(qh + 8);
                // EHCI 1.0 3.6.2 and 4.10.7: either field zero in a periodic queue head is undefined, halted or not
                if (info2 & 0xff == 0 || info2 >> 30 == 0) && !self.problems.iter().any(|p| p.starts_with("periodic queue head")) {
                    self.problems.push(std::format!("periodic queue head at {qh:#x} has no S-mask or multiplier: {info2:#x}"));
                }
                if info2 & 0xff & (1 << uframe) != 0 {
                    self.visit(qh, true);
                }
                link = self.rd(qh);
            }
        }
        if self.cmd & CMD_ASE != 0 && self.asyncaddr != 0 {
            let mut qh = self.asyncaddr;
            for _ in 0..8 {
                assert_eq!(qh & 0x1f, 0, "queue head at {qh:#x} is misaligned");
                self.visit(qh, false);
                let n = self.rd(qh);
                assert_eq!(n & 6, LINK_QH, "the async list holds something that is not a queue head");
                qh = n & !0x1f;
                if qh == self.asyncaddr {
                    break;
                }
            }
            if self.cmd & CMD_IAAD != 0 && !self.no_doorbell {
                self.sts |= STS_IAA;
                self.cmd &= !CMD_IAAD;
            }
        }
    }

    fn visit(&mut self, qh: u32, periodic: bool) {
        assert_eq!(qh & 0x1f, 0, "queue head at {qh:#x} is misaligned");
        let (info1, info2) = (self.rd(qh + 4), self.rd(qh + 8));
        for _ in 0..2 {
            let tok = self.rd(qh + 0x18);
            if tok & QTD_HALT != 0 {
                return;
            }
            if tok & QTD_ACTIVE == 0 {
                let next = self.rd(qh + 0x10);
                if !self.advance_queue(qh, next, info1) {
                    return;
                }
                continue;
            }
            self.execute(qh, info1, info2, periodic);
            return;
        }
    }

    /// Takes the qTD at `next` into the overlay. False when there is nothing to run.
    fn advance_queue(&mut self, qh: u32, next: u32, info1: u32) -> bool {
        if next & LINK_T != 0 {
            return false;
        }
        assert_eq!(next & 0x1f, 0, "qTD at {next:#x} is misaligned");
        let tok = self.rd(next + 8);
        if tok & QTD_ACTIVE == 0 {
            if self.dummy_overlay {
                self.load(qh, next, info1);
            } else {
                self.wr(qh + 0x10, next);
            }
            return false;
        }
        self.load(qh, next, info1);
        true
    }

    fn load(&mut self, qh: u32, qtd: u32, info1: u32) {
        let (n, a, tok) = (self.rd(qtd), self.rd(qtd + 4), self.rd(qtd + 8));
        let old = self.rd(qh + 0x18);
        let tok = if info1 & QH_TOGGLE_CTL != 0 { tok } else { tok & !QTD_TOGGLE | old & QTD_TOGGLE };
        for i in 0..5 {
            let b = self.rd(qtd + 0xc + 4 * i);
            self.wr(qh + 0x1c + 4 * i, b);
        }
        self.wr(qh + 0x0c, qtd);
        self.wr(qh + 0x10, n);
        self.wr(qh + 0x14, a);
        self.wr(qh + 0x18, tok);
    }

    /// Ends the overlay's transfer: the token is written back to the qTD, the queue advances.
    fn finish(&mut self, qh: u32, info1: u32, token: u32, short: bool) {
        self.wr(qh + 0x18, token);
        let cur = self.rd(qh + 0x0c);
        self.wr(cur + 8, token);
        if token & QTD_HALT != 0 {
            return;
        }
        let (next, alt) = (self.rd(qh + 0x10), self.rd(qh + 0x14));
        if short && alt & LINK_T != 0 {
            self.problems.push("short packet with no alternate qTD: what the controller does then is not known".into());
        }
        let follow = if short && alt & LINK_T == 0 { alt } else { next };
        self.advance_queue(qh, follow, info1);
    }

    fn fail(&mut self, qh: u32, info1: u32, token: u32, status: u32, cerr: u32) {
        let t = token & !(QTD_ACTIVE | 3 << 10) | QTD_HALT | status | cerr << 10;
        self.finish(qh, info1, t, false);
    }

    fn execute(&mut self, qh: u32, info1: u32, info2: u32, periodic: bool) {
        let token = self.rd(qh + 0x18);
        let buf = self.rd(qh + 0x1c);
        let len = (token >> 16 & 0x7fff) as usize;
        let pid = token >> 8 & 3;
        let toggle = token & QTD_TOGGLE != 0;
        let (fa, en) = ((info1 & 0x7f) as u8, (info1 >> 8 & 0xf) as u8);
        let eps = info1 >> 12 & 3;
        let (hub, port) = ((info2 >> 16 & 0x7f) as u8, (info2 >> 23 & 0x7f) as u8);
        let cerr = token >> 10 & 3;
        let next_toggle = !toggle;
        let done = token & !(QTD_ACTIVE | QTD_TOGGLE) & !(0x7fff << 16);

        // the translator a full or low speed queue head names must be a high speed hub on the bus
        if eps != 2 {
            if hub == 0 || port == 0 {
                self.problems.push(std::format!("split queue head for address {fa} names no translator"));
            } else if periodic && (info2 >> 8 & 0xff == 0 || info2 & 0xff & 0x80 != 0) {
                self.problems.push("split interrupt queue head with a bad S-mask or C-mask".into());
            }
            self.splits.push((fa, en, eps, hub, port));
        }
        let reachable = self.topo.find(fa).is_some_and(|n| match eps {
            2 => n.high_speed,
            1 => n.low_speed,
            _ => !n.low_speed && !n.high_speed,
        }) && (eps == 2 || self.topo.find(hub).is_some_and(|h| h.high_speed));
        if !reachable {
            // three strikes of no answer
            self.fail(qh, info1, token, QTD_XACT, 0);
            return;
        }
        match pid {
            PID_SETUP => {
                if toggle {
                    self.problems.push("SETUP with DATA1".into());
                }
                if len != 8 {
                    self.problems.push(std::format!("SETUP of {len} bytes"));
                }
                let b: [u8; 8] = self.rd_bytes(buf, 8).try_into().unwrap();
                let s = Setup::from_bytes(&b);
                self.ctl = Ctl { setup: Some(s), ..Ctl::default() };
                if s.is_in() {
                    match self.topo.control(fa, &s, &[]) {
                        Some(r) => self.ctl.reply = r,
                        None => return self.stall(qh, info1, token),
                    }
                }
                self.finish(qh, info1, done | next_toggle as u32 * QTD_TOGGLE, false);
            }
            PID_IN if en == 0 && self.ctl.setup.is_some() => {
                let s = self.ctl.setup.unwrap();
                if len > 0 && s.is_in() {
                    if !toggle && self.ctl.sent == 0 {
                        self.problems.push("control data stage began with DATA0".into());
                    }
                    let avail = self.ctl.reply.len() - self.ctl.sent;
                    if avail > len {
                        return self.fail(qh, info1, token, QTD_BABBLE, cerr);
                    }
                    let chunk = self.ctl.reply[self.ctl.sent..].to_vec();
                    self.wr_bytes(buf, &chunk);
                    self.ctl.sent += avail;
                    let remaining = (len - avail) as u32;
                    self.finish(qh, info1, done | remaining << 16 | next_toggle as u32 * QTD_TOGGLE, remaining > 0);
                } else {
                    // status stage of an OUT or no-data request: the device acts now
                    if !toggle {
                        self.problems.push("status stage with DATA0".into());
                    }
                    let out = core::mem::take(&mut self.ctl.out);
                    match self.topo.control(fa, &s, &out) {
                        Some(_) => self.finish(qh, info1, done | next_toggle as u32 * QTD_TOGGLE, false),
                        None => self.stall(qh, info1, token),
                    }
                    self.ctl = Ctl::default();
                }
            }
            PID_OUT if en == 0 && self.ctl.setup.is_some() => {
                if len > 0 {
                    self.ctl.out = self.rd_bytes(buf, len);
                } else if !toggle {
                    // status stage of an IN request
                    self.problems.push("status stage with DATA0".into());
                }
                self.finish(qh, info1, done | next_toggle as u32 * QTD_TOGGLE, false);
                if len == 0 {
                    self.ctl = Ctl::default();
                }
            }
            PID_IN if periodic => {
                if let Some(status) = self.fault_interrupt.take() {
                    let c = if status & QTD_XACT != 0 { 0 } else { cerr };
                    return self.fail(qh, info1, token, status, c);
                }
                match self.topo.interrupt_in(fa, en) {
                    None => {} // NAK
                    Some(r) => {
                        if r.len() > len {
                            return self.fail(qh, info1, token, QTD_BABBLE, cerr);
                        }
                        self.transactions += 1;
                        self.wr_bytes(buf, &r);
                        let remaining = (len - r.len()) as u32;
                        self.finish(qh, info1, done | remaining << 16 | next_toggle as u32 * QTD_TOGGLE, remaining > 0);
                    }
                }
            }
            _ => {
                self.problems.push(std::format!("qTD with PID {pid} and endpoint {en} that the simulation does not model"));
                self.fail(qh, info1, token, QTD_XACT, 0);
            }
        }
    }

    /// STALL: halted with error credit left.
    fn stall(&mut self, qh: u32, info1: u32, token: u32) {
        let cerr = token >> 10 & 3;
        self.fail(qh, info1, token, 0, cerr);
    }
}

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

/// PCI configuration space: a few dwords, and a firmware that gives the controller up when the OS semaphore is
/// set (unless told not to).
pub struct SimCfg {
    pub dwords: BTreeMap<u32, u32>,
    pub writes: Vec<(u32, u32)>,
    pub bios_releases: bool,
}

impl SimCfg {
    pub fn new() -> SimCfg {
        SimCfg { dwords: BTreeMap::new(), writes: Vec::new(), bios_releases: true }
    }
}

impl Cfg for SimCfg {
    fn read32(&mut self, off: u32) -> u32 {
        self.dwords.get(&off).copied().unwrap_or(0)
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.writes.push((off, v));
        let mut v = v;
        if v & USBLEGSUP_OS != 0 && self.bios_releases {
            v &= !USBLEGSUP_BIOS;
        }
        self.dwords.insert(off, v);
    }
}
