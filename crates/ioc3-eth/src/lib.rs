//! The IOC3's Ethernet MAC: the descriptor rings, transmit, receive, the filter, the MII and the
//! interrupt path. Registers and descriptor layouts follow OpenBSD's `iec(4)` (BSD licensed) and
//! Linux's `ioc3-eth`, which agree (software expectation); no datasheet exists. The chip reads and
//! writes descriptors in big-endian byte order and leaves frame data as bytes. `isr` only latches;
//! every other call that touches registers runs with the interrupt held off.
#![no_std]

use core::ptr::{read_volatile, write_volatile};

use mmio::Io;
use ndis_eth::{filter, Counters};

/// Register offsets from the card's memory BAR0.
pub mod reg {
    pub const GPCR_S: u64 = 0x34;
    pub const GPPR5: u64 = 0x54;
    pub const MCR: u64 = 0xf0;
    pub const ISR: u64 = 0xf4;
    pub const IER: u64 = 0xf8;
    pub const RCSR: u64 = 0xfc;
    pub const RBR_H: u64 = 0x100;
    pub const RBR_L: u64 = 0x104;
    pub const RBAR: u64 = 0x108;
    pub const RCIR: u64 = 0x10c;
    pub const RPIR: u64 = 0x110;
    pub const RTR: u64 = 0x114;
    pub const TCSR: u64 = 0x118;
    pub const RSR: u64 = 0x11c;
    pub const TCDC: u64 = 0x120;
    pub const TBR_H: u64 = 0x128;
    pub const TBR_L: u64 = 0x12c;
    pub const TCIR: u64 = 0x130;
    pub const TPIR: u64 = 0x134;
    pub const MAR_H: u64 = 0x138;
    pub const MAR_L: u64 = 0x13c;
    pub const HAR_H: u64 = 0x140;
    pub const HAR_L: u64 = 0x144;
    pub const MICR: u64 = 0x148;
    pub const MIDR_R: u64 = 0x14c;
    pub const MIDR_W: u64 = 0x150;
    /// The receive buffer RAM, two 16-bit words per 32-bit access.
    pub const SSRAM: u64 = 0x4_0000;
}

pub mod mcr {
    pub const DUPLEX: u32 = 0x1;
    pub const PROMISC: u32 = 0x2;
    pub const PADEN: u32 = 0x4;
    pub const RXOFF_SHIFT: u32 = 3;
    pub const PARITY: u32 = 0x200;
    pub const LARGE_SSRAM: u32 = 0x1000;
    pub const TX_DMA: u32 = 0x2000;
    pub const TX: u32 = 0x4000;
    pub const RX_DMA: u32 = 0x8000;
    pub const RX: u32 = 0x1_0000;
    /// Set once the engines have gone idle after a reset (IRIX polls it).
    pub const IDLE: u32 = 0x20_0000;
    pub const RESET: u32 = 0x8000_0000;
}

pub mod isr {
    pub const RX_TIMER: u32 = 0x1;
    pub const RX_THRESHOLD: u32 = 0x2;
    pub const RX_OFLOW: u32 = 0x4;
    pub const RX_BUF_OFLOW: u32 = 0x8;
    pub const RX_MEMORY: u32 = 0x10;
    pub const RX_PARITY: u32 = 0x20;
    pub const TX_EMPTY: u32 = 0x1_0000;
    pub const TX_RETRY: u32 = 0x2_0000;
    pub const TX_EXDEF: u32 = 0x4_0000;
    pub const TX_LCOLL: u32 = 0x8_0000;
    pub const TX_GIANT: u32 = 0x10_0000;
    pub const TX_UFLOW: u32 = 0x20_0000;
    pub const TX_EXPLICIT: u32 = 0x40_0000;
    pub const TX_MEMORY: u32 = 0x200_0000;
    pub const TX_PARITY: u32 = 0x400_0000;
    pub const TX_ALL: u32 = 0x7ff_0000;
}

const TCSR_HALF: u32 = 21 << 16 | 21 << 8 | 21;
const TCSR_FULL: u32 = 17 << 16 | 11 << 8 | 21;
/// A produce index write takes effect only with this bit.
const PIR_SET: u32 = 0x8000_0000;
const TCIR_IDLE: u32 = 0x8000_0000;
/// Bit 0 of the transmit ring base selects the 128-entry ring (IRIX sets it); clear, the ring is shorter.
const TBR_LARGE_RING: u32 = 1;
const SEED: u32 = 0x4d69_6f64;
const GPCR_PHY_RESET: u32 = 0x20;

const SSRAM_SMALL: u64 = 0x2_0000;
const SSRAM_PATTERN: u32 = 0x55aa;
const SSRAM_DATA: u32 = 0xffff;

/// The receive pointer ring is 512 entries of 8 bytes, fixed in hardware.
const RX_RING: usize = 512;
/// Receive buffers: one 4 KiB page each (the chip writes a status pair and then the frame at
/// `RX_OFFSET`), 64 of them, which the small buffer RAM allows.
pub const RX_BUFS: usize = 64;
const RX_BUF: usize = 4096;
/// The frame starts here in a buffer: the MCR field counts 16-bit units, and 66 puts the IP header
/// on a 4-byte boundary and the frame on a different cache line than the status words.
const RX_OFFSET: usize = 66;
const TX_RING: usize = 128;
const TX_DESC: usize = 128;
/// Transmit buffers: a frame is copied into slot `index % TX_SLOTS`, and at most that many are
/// queued, so a slot is never reused before the chip is done with it (128 is a multiple of it).
pub const TX_SLOTS: usize = 32;
const TX_BUF: usize = 2048;
pub const HEADER: usize = ndis_eth::HEADER;
pub const MAX_FRAME: usize = ndis_eth::MAX_FRAME;
pub const MIN_FRAME: usize = 60;

const RX_PTRS: usize = 0;
const TX_DESCS: usize = 0x4000;
const RX_BUFS_AT: usize = 0x8000;
const TX_BUFS_AT: usize = RX_BUFS_AT + RX_BUFS * RX_BUF;
/// The block the rings and buffers live in. Its bus address must be 16 KiB aligned (OpenBSD found
/// the chip wants that by trial) and it must be physically contiguous below 4 GiB.
pub const SHARED_BYTES: usize = TX_BUFS_AT + TX_SLOTS * TX_BUF;
pub const SHARED_ALIGN: usize = 0x4000;
const _: () = assert!(TX_DESCS + TX_RING * TX_DESC == RX_BUFS_AT);
const _: () = assert!(RX_PTRS + RX_RING * 8 <= TX_DESCS);

const RXST_VALID: u32 = 0x8000_0000;
const RXST_LEN_SHIFT: u32 = 16;
const RXST_LEN_MASK: u32 = 0x7ff;
const RXERR_CRC: u32 = 0x1;
const RXERR_FRAME: u32 = 0x2;
const RXERR_CODE: u32 = 0x4;
const RXERR_PREAMBLE: u32 = 0x8;
const RXERR_LONG: u32 = 0x1000_0000;
const RXERR_BAD: u32 = 0x2000_0000;
const RXERR_GOOD: u32 = 0x4000_0000;
const RXERR_FATAL: u32 = RXERR_CRC | RXERR_FRAME | RXERR_CODE | RXERR_PREAMBLE | RXERR_LONG | RXERR_BAD;

const TXCMD_INT: u32 = 0x1000;
const TXCMD_PTR0: u32 = 0x2_0000;
/// A pointer's length is in bits 18:8 of the second word.
const TXLEN_SHIFT: u32 = 8;

/// The MII registers the link check reads.
const BMCR: u8 = 0;
const BMSR: u8 = 1;
const ANAR: u8 = 4;
const ANLPAR: u8 = 5;
const BMCR_RESET: u16 = 0x8000;
const BMCR_AUTONEG: u16 = 0x1200;
const BMSR_LINK: u16 = 0x4;
const BMSR_AN_DONE: u16 = 0x20;
/// 100 and 10 Mbit/s full duplex in the advertisement registers.
const AN_FULL: u16 = 0x0100 | 0x0040;

/// What the chip code needs beyond register access.
pub trait Bus: Io {
    fn stall_us(&mut self, us: u32);
}

/// The shared block: `va` and `bus` name the same `SHARED_ALIGN`-aligned memory of `SHARED_BYTES`.
#[derive(Clone, Copy)]
pub struct Block {
    pub va: *mut u8,
    pub bus: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    Unaligned,
    /// The MII never went idle or no PHY answered.
    NoPhy,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TxError {
    TooLong,
    Full,
}

#[derive(Debug, PartialEq, Eq, Default)]
pub struct Service {
    /// Transmit slots freed.
    pub tx_freed: u32,
}

/// A received frame, still in its ring buffer, without the FCS. Valid until the next
/// [`Nic::service`] hands the buffer back.
#[derive(Clone, Copy, Debug)]
pub struct Rx {
    pub ptr: *const u8,
    pub len: usize,
}

/// The Ethernet CRC of the address with its bits fed the way BSD's `ether_crc32_be` does; the top
/// six bits select a bit of the 64-bit multicast hash.
pub fn mcast_hash(addr: &[u8; 6]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in addr {
        let mut d = b;
        for _ in 0..8 {
            let carry = (crc >> 31) ^ (d as u32 & 1);
            crc <<= 1;
            d >>= 1;
            if carry != 0 {
                crc = (crc ^ 0x04c1_1db7) | carry;
            }
        }
    }
    crc >> 26
}

pub struct Nic<B: Bus> {
    pub io: B,
    bar: u64,
    blk: Block,
    mac: [u8; 6],
    phy: Option<u8>,
    mcr: u32,
    full_duplex: bool,
    /// Hash and match mode for the current filter.
    hash: u64,
    /// Receive entries the chip has completed that software has taken, and the produce index
    /// (both counted in entries, modulo 512), and how many buffers are out waiting for `service`.
    rx_ci: usize,
    rx_pi: usize,
    rx_held: usize,
    tx_new: usize,
    tx_old: usize,
    latched: u32,
    hang_mark: Option<usize>,
    pub stats: Counters,
}

fn be32(v: u32) -> u32 {
    v.to_be()
}

impl<B: Bus> Nic<B> {
    /// # Safety
    /// `blk` must cover `SHARED_BYTES` of memory nothing else uses; `bar` is the offset a register
    /// at BAR0 + x is reached at through `io`.
    pub unsafe fn new(io: B, bar: u64, blk: Block, mac: [u8; 6]) -> Result<Self, InitError> {
        if blk.bus as usize % SHARED_ALIGN != 0 || blk.va as usize % SHARED_ALIGN != 0 {
            return Err(InitError::Unaligned);
        }
        Ok(Nic {
            io,
            bar,
            blk,
            mac,
            phy: None,
            mcr: 0,
            full_duplex: false,
            hash: 0,
            rx_ci: 0,
            rx_pi: 0,
            rx_held: 0,
            tx_new: 0,
            tx_old: 0,
            latched: 0,
            hang_mark: None,
            stats: Counters::default(),
        })
    }

    pub fn mac(&self) -> [u8; 6] {
        self.mac
    }

    fn rd(&mut self, r: u64) -> u32 {
        self.io.read32(self.bar + r)
    }

    fn wr(&mut self, r: u64, v: u32) {
        self.io.write32(self.bar + r, v)
    }

    fn word(&self, off: usize) -> *mut u32 {
        unsafe { self.blk.va.add(off).cast::<u32>() }
    }

    fn put32(&mut self, off: usize, v: u32) {
        unsafe { write_volatile(self.word(off), be32(v)) }
    }

    fn get32(&self, off: usize) -> u32 {
        be32(unsafe { read_volatile(self.word(off)) })
    }

    fn put64(&mut self, off: usize, v: u64) {
        self.put32(off, (v >> 32) as u32);
        self.put32(off + 4, v as u32);
    }

    fn bus(&self, off: usize) -> u32 {
        self.blk.bus + off as u32
    }

    // ---- MII ----

    fn mii_wait(&mut self) -> bool {
        for _ in 0..100 {
            if self.rd(reg::MICR) & 0x800 == 0 {
                return true;
            }
            self.io.stall_us(30);
        }
        false
    }

    fn mii_read(&mut self, phy: u8, r: u8) -> u16 {
        if !self.mii_wait() {
            return 0;
        }
        self.wr(reg::MICR, 0x400 | (phy as u32) << 5 | (r as u32 & 0x1f));
        self.io.stall_us(25);
        if self.mii_wait() {
            self.rd(reg::MIDR_R) as u16
        } else {
            0
        }
    }

    fn mii_write(&mut self, phy: u8, r: u8, v: u16) {
        if !self.mii_wait() {
            return;
        }
        self.wr(reg::MIDR_W, v as u32);
        self.io.stall_us(60);
        self.wr(reg::MICR, (phy as u32) << 5 | (r as u32 & 0x1f));
        self.io.stall_us(60);
        self.mii_wait();
    }

    fn find_phy(&mut self) -> Option<u8> {
        (0..32u8).find(|&p| {
            let id = self.mii_read(p, 2);
            id != 0 && id != 0xffff
        })
    }

    /// Read the link: the duplex the partner and we agreed on, applied to the MAC. Returns whether
    /// the link is up. Call from the hang check; the first call after `init` starts a negotiation.
    pub fn link(&mut self) -> bool {
        let Some(p) = self.phy else { return true };
        // the link bit latches low: read twice
        let _ = self.mii_read(p, BMSR);
        let s = self.mii_read(p, BMSR);
        if s & BMSR_LINK == 0 || s & BMSR_AN_DONE == 0 {
            return s & BMSR_LINK != 0;
        }
        let full = (self.mii_read(p, ANAR) & self.mii_read(p, ANLPAR)) & AN_FULL != 0;
        if full != self.full_duplex {
            self.full_duplex = full;
            self.apply_duplex();
        }
        true
    }

    fn apply_duplex(&mut self) {
        if self.full_duplex {
            self.mcr |= mcr::DUPLEX;
        } else {
            self.mcr &= !mcr::DUPLEX;
        }
        let (tcsr, m) = (if self.full_duplex { TCSR_FULL } else { TCSR_HALF }, self.mcr);
        self.wr(reg::MCR, m);
        self.wr(reg::TCSR, tcsr);
    }

    // ---- bring up ----

    fn ssram_probe(&mut self) {
        // large unless the second probe word does not read back
        let m = mcr::PARITY | mcr::LARGE_SSRAM;
        self.wr(reg::MCR, m);
        self.wr(reg::SSRAM, SSRAM_PATTERN);
        self.wr(reg::SSRAM + SSRAM_SMALL, SSRAM_DATA ^ SSRAM_PATTERN);
        let (a, b) = (self.rd(reg::SSRAM), self.rd(reg::SSRAM + SSRAM_SMALL));
        let large = a & SSRAM_DATA == SSRAM_PATTERN && b == SSRAM_DATA ^ SSRAM_PATTERN;
        self.mcr = mcr::PARITY | if large { mcr::LARGE_SSRAM } else { 0 };
    }

    fn reset_chip(&mut self) {
        self.wr(reg::MCR, mcr::RESET);
        for _ in 0..1000 {
            if self.rd(reg::MCR) & mcr::IDLE != 0 {
                break;
            }
            self.io.stall_us(1);
        }
        self.io.stall_us(1000);
        self.wr(reg::MCR, 0);
        self.io.stall_us(1000);
        self.wr(reg::RBAR, 0);
    }

    /// Reset the PHY and the MAC, rebuild both rings and start both engines.
    pub fn init(&mut self) -> Result<(), InitError> {
        // the PHY's reset line is a GPIO: pulse it low
        self.wr(reg::GPPR5, 0);
        self.wr(reg::GPCR_S, GPCR_PHY_RESET);
        self.io.stall_us(10);
        self.wr(reg::GPPR5, 1);
        self.io.stall_us(1000);
        self.ssram_probe();
        self.reset_chip();
        let mac = self.mac;
        let low = u32::from_be_bytes([mac[3], mac[2], mac[1], mac[0]]);
        let high = u32::from_be_bytes([0, 0, mac[5], mac[4]]);
        self.wr(reg::MAR_H, high);
        self.wr(reg::MAR_L, low);
        // half duplex until the link check finds the partner's
        self.full_duplex = false;
        self.wr(reg::TCSR, TCSR_HALF);
        let _ = self.rd(reg::TCDC);
        self.wr(reg::RSR, SEED);
        self.wr(reg::HAR_H, (self.hash >> 32) as u32);
        self.wr(reg::HAR_L, self.hash as u32);

        self.build_rings();
        self.phy = self.find_phy();
        if let Some(p) = self.phy {
            self.mii_write(p, BMCR, BMCR_RESET);
            self.io.stall_us(1000);
            self.mii_write(p, BMCR, BMCR_AUTONEG);
        }

        let mut m = self.mcr & (mcr::PARITY | mcr::LARGE_SSRAM | mcr::PROMISC);
        m |= mcr::PADEN | mcr::TX_DMA | mcr::TX | mcr::RX_DMA | mcr::RX | ((RX_OFFSET as u32 >> 1) << mcr::RXOFF_SHIFT);
        self.mcr = m;
        self.wr(reg::ISR, 0xffff_ffff);
        self.wr(reg::MCR, m);
        // like Linux, the receive timer (zero: at once) is the per-frame event; the threshold is not used
        self.wr(
            reg::IER,
            isr::RX_TIMER | isr::RX_OFLOW | isr::RX_BUF_OFLOW | isr::RX_MEMORY | isr::RX_PARITY | (isr::TX_ALL & !isr::TX_EMPTY),
        );
        let _ = self.rd(reg::IER);
        Ok(())
    }

    fn build_rings(&mut self) {
        for i in 0..RX_RING {
            let a = self.bus(RX_BUFS_AT + (i % RX_BUFS) * RX_BUF);
            self.put64(RX_PTRS + i * 8, a as u64);
        }
        for i in 0..RX_BUFS {
            self.put32(RX_BUFS_AT + i * RX_BUF, 0);
        }
        for i in 0..TX_RING {
            self.put32(TX_DESCS + i * TX_DESC, 0);
        }
        self.rx_ci = 0;
        self.rx_pi = RX_BUFS;
        self.rx_held = 0;
        self.tx_new = 0;
        self.tx_old = 0;
        self.latched = 0;
        self.hang_mark = None;
        let (rb, tb) = (self.bus(RX_PTRS), self.bus(TX_DESCS));
        self.wr(reg::TBR_H, 0);
        self.wr(reg::TBR_L, tb | TBR_LARGE_RING);
        self.wr(reg::TCIR, 0);
        self.wr(reg::TPIR, 0);
        let _ = self.rd(reg::TCIR);
        self.wr(reg::RBR_H, 0);
        self.wr(reg::RBR_L, rb);
        self.wr(reg::RCIR, 0);
        self.wr(reg::RPIR, (RX_BUFS as u32 * 8) | PIR_SET);
        self.wr(reg::RCSR, 15);
        self.wr(reg::RTR, 0);
    }

    /// Stop both engines and mask the interrupt.
    pub fn halt(&mut self) {
        self.mcr &= !(mcr::TX_DMA | mcr::RX_DMA | mcr::TX | mcr::RX);
        let m = self.mcr;
        self.wr(reg::MCR, m);
        self.wr(reg::IER, 0);
    }

    /// Change the receive filter: promiscuous mode is a MAC bit, multicast interest a 64-bit hash of
    /// the addresses (all ones for "all multicast"). Unicast and broadcast frames are always
    /// received; NDIS drops what the protocols did not ask for.
    pub fn set_filter(&mut self, f: u32, list: &[[u8; 6]]) {
        self.hash = if f & (filter::PROMISCUOUS | filter::ALL_MULTICAST) != 0 {
            u64::MAX
        } else if f & filter::MULTICAST != 0 {
            list.iter().fold(0u64, |h, a| h | 1 << mcast_hash(a))
        } else {
            0
        };
        self.mcr = if f & filter::PROMISCUOUS != 0 { self.mcr | mcr::PROMISC } else { self.mcr & !mcr::PROMISC };
        let (h, m) = (self.hash, self.mcr);
        self.wr(reg::HAR_H, (h >> 32) as u32);
        self.wr(reg::HAR_L, h as u32);
        self.wr(reg::MCR, m);
    }

    // ---- interrupt ----

    /// Latch and acknowledge the enabled causes for the deferred handler.
    pub fn isr(&mut self) -> bool {
        let s = self.rd(reg::ISR) & self.rd(reg::IER);
        if s == 0 {
            return false;
        }
        self.wr(reg::ISR, s);
        self.latched |= s;
        true
    }

    // ---- receive ----

    /// Next good frame, or none. Bad frames are counted and skipped.
    pub fn rx_poll(&mut self) -> Option<Rx> {
        let ci = (self.rd(reg::RCIR) as usize & 0xfff) / 8 % RX_RING;
        while self.rx_ci != ci && self.rx_held < RX_BUFS {
            let b = RX_BUFS_AT + (self.rx_ci % RX_BUFS) * RX_BUF;
            self.rx_ci = (self.rx_ci + 1) % RX_RING;
            self.rx_held += 1;
            let (st, err) = (self.get32(b), self.get32(b + 4));
            let len = (st >> RXST_LEN_SHIFT & RXST_LEN_MASK) as usize;
            // the byte count includes the FCS
            if st & RXST_VALID == 0 || !(MIN_FRAME + 4..=MAX_FRAME + 4).contains(&len) {
                self.stats.rx_err += 1;
                continue;
            }
            if err & RXERR_FATAL != 0 || err & RXERR_GOOD == 0 {
                self.stats.rx_err += 1;
                if err & RXERR_FRAME != 0 {
                    self.stats.rx_align += 1;
                }
                continue;
            }
            self.stats.rx_ok += 1;
            return Some(Rx { ptr: unsafe { self.blk.va.add(b + RX_OFFSET) }, len: len - 4 });
        }
        None
    }

    /// Hand the polled buffers back, then reap transmits. Run after `rx_poll`'s frames are done.
    pub fn service(&mut self) -> Service {
        let l = core::mem::take(&mut self.latched);
        if l & (isr::RX_OFLOW | isr::RX_BUF_OFLOW) != 0 {
            self.stats.rx_no_buffer += 1;
        }
        let held = self.rx_held;
        if held > 0 {
            for k in 0..held {
                let b = RX_BUFS_AT + ((self.rx_ci + RX_RING - held + k) % RX_RING % RX_BUFS) * RX_BUF;
                self.put32(b, 0);
            }
            self.rx_pi = (self.rx_pi + held) % RX_RING;
            self.rx_held = 0;
            let pi = (self.rx_pi as u32 * 8) | PIR_SET;
            self.wr(reg::RPIR, pi);
        }
        Service { tx_freed: self.tx_reap(l) }
    }

    // ---- transmit ----

    fn tx_pending(&self) -> usize {
        (self.tx_new + TX_RING - self.tx_old) % TX_RING
    }

    /// The next free transmit buffer, to fill and then `tx_commit`.
    pub fn tx_slot(&mut self) -> Option<&mut [u8]> {
        if self.tx_pending() >= TX_SLOTS - 1 {
            return None;
        }
        let b = TX_BUFS_AT + (self.tx_new % TX_SLOTS) * TX_BUF;
        Some(unsafe { core::slice::from_raw_parts_mut(self.blk.va.add(b), TX_BUF) })
    }

    /// Queue the frame of `len` bytes in the slot `tx_slot` gave.
    pub fn tx_commit(&mut self, len: usize) -> Result<(), TxError> {
        if len > MAX_FRAME {
            return Err(TxError::TooLong);
        }
        if self.tx_pending() >= TX_SLOTS - 1 {
            return Err(TxError::Full);
        }
        let i = self.tx_new;
        let b = TX_BUFS_AT + (i % TX_SLOTS) * TX_BUF;
        let len = if len < MIN_FRAME {
            unsafe { core::ptr::write_bytes(self.blk.va.add(b + len), 0, MIN_FRAME - len) };
            MIN_FRAME
        } else {
            len
        };
        let d = TX_DESCS + i * TX_DESC;
        let addr = self.bus(b);
        self.put64(d + 8, addr as u64);
        self.put64(d + 16, 0);
        self.put32(d + 4, (len as u32) << TXLEN_SHIFT);
        self.put32(d, TXCMD_INT | TXCMD_PTR0 | len as u32);
        self.tx_new = (i + 1) % TX_RING;
        let pi = (self.tx_new * TX_DESC) as u32;
        self.io.sync();
        self.wr(reg::TPIR, pi);
        Ok(())
    }

    /// Count what the interrupt said went wrong and free the descriptors the chip has passed.
    fn tx_reap(&mut self, latched: u32) -> u32 {
        if latched & (isr::TX_UFLOW | isr::TX_RETRY | isr::TX_GIANT | isr::TX_MEMORY | isr::TX_PARITY) != 0 {
            self.stats.tx_err += 1;
        }
        if latched & isr::TX_RETRY != 0 {
            self.stats.max_collisions += 1;
        }
        if latched & isr::TX_LCOLL != 0 {
            self.stats.late_collisions += 1;
        }
        if latched & isr::TX_EXPLICIT != 0 {
            // the collision counter clears on read
            self.stats.collisions += self.rd(reg::TCDC) & 0xffff;
        }
        let tcir = self.rd(reg::TCIR) & !TCIR_IDLE;
        let last = (tcir as usize / TX_DESC) % TX_RING;
        let mut freed = 0;
        while self.tx_old != last && self.tx_old != self.tx_new {
            self.tx_old = (self.tx_old + 1) % TX_RING;
            self.stats.tx_ok += 1;
            freed += 1;
        }
        freed
    }

    /// True when a transmit has sat unreaped across two checks.
    pub fn check_hang(&mut self) -> bool {
        if self.tx_old == self.tx_new {
            self.hang_mark = None;
            return false;
        }
        let stuck = self.hang_mark == Some(self.tx_old);
        self.hang_mark = Some(self.tx_old);
        stuck
    }

    /// Abandon what is queued and start over. Returns how many transmits were lost.
    pub fn reset(&mut self) -> Result<usize, InitError> {
        let lost = self.tx_pending();
        self.stats.tx_err += lost as u32;
        self.init()?;
        Ok(lost)
    }
}

#[cfg(test)]
mod tests;
