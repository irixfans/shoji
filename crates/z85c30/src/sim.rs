//! A simulated 85C30 behind the IOC2's four byte ports, for host tests. It models the pointer
//! protocol, the WR0 commands and WR9 resets, the control registers a driver programs, byte
//! transmit and receive, RR0, RR1, RR3, RR12, RR13 and RR15, and derives the baud rate from the
//! generator registers, and local loopback. Limits: reset values are zero (unknown on hardware), no FIFO depth, no
//! SDLC, no WR7', no vector registers; a baud rate generator always runs from PCLK.
use crate::regs::*;
use mmio::Io;
use std::collections::VecDeque;
use std::vec::Vec;

#[derive(Default)]
struct Chan {
    wr: [u8; 16],
    ptr: u8,
    rx: VecDeque<(u8, u8)>,
    busy_polls: u32,
    tx_int_pending: bool,
    ext_pending: bool,
    sent: Vec<u8>,
    dcd: bool,
    cts: bool,
    brk: bool,
    ovr: bool,
}

pub struct Scc {
    base: u64,
    ch: [Chan; 2],
    pclk: u32,
    /// Reads of RR0 that still show the transmit buffer full after a byte is written.
    pub tx_polls: u32,
    pub ius_resets: u32,
    pub error_resets: u32,
    pub ext_resets: u32,
}

const B: usize = 0;
const A: usize = 1;

impl Scc {
    /// `base` is the address of channel B's command port.
    pub fn new(base: u64, pclk: u32) -> Scc {
        Scc {
            base,
            ch: [Chan::default(), Chan::default()],
            pclk,
            tx_polls: 0,
            ius_resets: 0,
            error_resets: 0,
            ext_resets: 0,
        }
    }

    pub fn ioc2(pclk: u32) -> Scc {
        Scc::new(crate::IOC2_B_CMD, pclk)
    }

    /// Queues a received byte with RR1 error bits for channel `a` (true) or B.
    pub fn inject_rx(&mut self, a: bool, c: u8, err: u8) {
        self.ch[a as usize].rx.push_back((c, err));
    }

    pub fn sent(&self, a: bool) -> &[u8] {
        &self.ch[a as usize].sent
    }

    pub fn wr(&self, a: bool, n: u8) -> u8 {
        self.ch[a as usize].wr[n as usize]
    }

    pub fn set_modem(&mut self, a: bool, dcd: bool, cts: bool) {
        let c = &mut self.ch[a as usize];
        if c.dcd != dcd || c.cts != cts {
            c.ext_pending = true;
        }
        c.dcd = dcd;
        c.cts = cts;
    }

    /// Sets the sticky overrun bit of RR1, which stays until an error reset.
    pub fn inject_overrun(&mut self, a: bool) {
        self.ch[a as usize].ovr = true;
    }

    /// Raises or drops the break condition RR0 bit 7 shows.
    pub fn set_break(&mut self, a: bool, on: bool) {
        self.ch[a as usize].brk = on;
    }

    /// The baud rate the channel's registers produce, if its generator drives both clocks.
    pub fn baud(&self, a: bool) -> Option<u32> {
        let c = &self.ch[a as usize];
        let brg_clocks = c.wr[11] & 0x78 == 0x50;
        let mode = match c.wr[4] >> 6 {
            0 => 1,
            1 => 16,
            2 => 32,
            _ => 64,
        };
        if c.wr[14] & WR14_BRG_ENABLE == 0 || !brg_clocks {
            return None;
        }
        let tc = c.wr[12] as u64 | (c.wr[13] as u64) << 8;
        Some((self.pclk as u64 / (2 * mode * (tc + 2))) as u32)
    }

    /// Whether the interrupt output is asserted.
    pub fn irq(&self) -> bool {
        self.pending_bits() != 0 && self.ch[A].wr[9] & WR9_MIE != 0
    }

    fn pending_bits(&self) -> u8 {
        let mut v = 0;
        for (i, shift) in [(B, 0), (A, 3)] {
            let c = &self.ch[i];
            if c.ext_pending && c.wr[1] & WR1_EXT_INT != 0 {
                v |= RR3_B_EXT << shift;
            }
            if c.tx_int_pending && c.wr[1] & WR1_TX_INT != 0 {
                v |= RR3_B_TX << shift;
            }
            if !c.rx.is_empty() && (c.wr[1] >> 3) & 3 != 0 {
                v |= RR3_B_RX << shift;
            }
        }
        v
    }

    fn reset_channel(&mut self, i: usize) {
        let c = &mut self.ch[i];
        c.wr = [0; 16];
        c.ptr = 0;
        c.busy_polls = 0;
        c.tx_int_pending = false;
        c.ext_pending = false;
    }

    fn decode(&self, pa: u64, bytes: u8) -> (usize, bool) {
        assert_eq!(bytes, 1, "the SCC takes byte accesses only (pa {pa:#x})");
        let off = (pa - self.base) >> 2;
        assert!(off < 4, "pa {pa:#x} outside the SCC");
        (if off & 2 != 0 { A } else { B }, off & 1 != 0)
    }

    fn write_data(&mut self, i: usize, v: u8) {
        let polls = self.tx_polls;
        let c = &mut self.ch[i];
        assert_eq!(c.busy_polls, 0, "byte written while the transmit buffer is full");
        // A byte written with the transmitter disabled is held, not sent (data sheet).
        if c.wr[5] & WR5_TX_ENABLE != 0 {
            c.sent.push(v);
            if c.wr[14] & WR14_LOOPBACK != 0 {
                c.rx.push_back((v, 0));
            }
            c.busy_polls = polls;
            if polls == 0 {
                c.tx_int_pending = true;
            }
        }
    }

    fn write_ctl(&mut self, i: usize, v: u8) {
        let p = self.ch[i].ptr;
        self.ch[i].ptr = 0;
        if p == 0 {
            self.ch[i].ptr = v & 7;
            match (v >> 3) & 7 {
                1 => self.ch[i].ptr |= 8,
                2 => {
                    self.ch[i].ext_pending = false;
                    self.ext_resets += 1;
                }
                5 => self.ch[i].tx_int_pending = false,
                6 => {
                    self.error_resets += 1;
                    self.ch[i].ovr = false;
                }
                7 => self.ius_resets += 1,
                _ => {}
            }
            if self.ch[i].ptr == 0 {
                self.ch[i].wr[0] = v;
            }
            return;
        }
        match p {
            8 => self.write_data(i, v),
            9 => {
                // WR9 is shared; the reset field acts on the named channels.
                match v >> 6 {
                    1 => self.reset_channel(B),
                    2 => self.reset_channel(A),
                    3 => {
                        self.reset_channel(B);
                        self.reset_channel(A);
                    }
                    _ => {}
                }
                self.ch[A].wr[9] = v & 0x3f;
                self.ch[B].wr[9] = v & 0x3f;
            }
            2 => {
                self.ch[A].wr[2] = v;
                self.ch[B].wr[2] = v;
            }
            n => self.ch[i].wr[n as usize] = v,
        }
    }

    fn read_ctl(&mut self, i: usize) -> u8 {
        let p = self.ch[i].ptr;
        self.ch[i].ptr = 0;
        let c = &mut self.ch[i];
        match p {
            0 => {
                let mut v = 0;
                if !c.rx.is_empty() {
                    v |= RR0_RX_AVAIL;
                }
                if c.busy_polls > 0 {
                    c.busy_polls -= 1;
                    if c.busy_polls == 0 {
                        c.tx_int_pending = true;
                    }
                } else {
                    v |= RR0_TX_EMPTY;
                }
                if c.dcd {
                    v |= RR0_DCD;
                }
                if c.cts {
                    v |= RR0_CTS;
                }
                if c.brk {
                    v |= RR0_BREAK;
                }
                v
            }
            1 => {
                c.rx.front().map_or(0, |&(_, e)| e)
                    | if c.ovr { RR1_OVERRUN } else { 0 }
                    | if c.busy_polls == 0 { RR1_ALL_SENT } else { 0 }
            }
            3 => {
                if i == A {
                    self.pending_bits()
                } else {
                    0
                }
            }
            8 => c.rx.pop_front().map_or(0, |(d, _)| d),
            12 => c.wr[12],
            13 => c.wr[13],
            15 => c.wr[15],
            n => panic!("simulated SCC: read register {n} not modelled"),
        }
    }
}

impl Io for Scc {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let (i, data) = self.decode(pa, bytes);
        if data {
            self.ch[i].rx.pop_front().map_or(0, |(d, _)| d) as u64
        } else {
            self.read_ctl(i) as u64
        }
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let (i, data) = self.decode(pa, bytes);
        if data {
            self.write_data(i, v as u8);
        } else {
            self.write_ctl(i, v as u8);
        }
    }

    fn sync(&mut self) {}
}
