//! The O2's MACE Ethernet MAC-110: transmit ring, receive cluster FIFO, filter, MII and interrupt path,
//! from the MACE specification's Ethernet chapter, OpenBSD's `mec(4)` and Linux's `meth` (see the README
//! for what each settles). `isr` only latches; every other call that touches registers runs with the
//! interrupt held off.
#![no_std]

use core::ptr::{read_volatile, write_volatile};

use crime::rule;
use mmio::Io;
use ndis_eth::{filter, mcast_hash, Counters};

/// The block's physical address in the MACE window.
pub const BASE: u64 = 0x1f28_0000;
/// Registers repeat through the 512 KiB block; the first 0x200 bytes are all there is.
pub const REG_LEN: u32 = 0x200;

pub mod reg {
    pub const MAC_CONTROL: u64 = 0x00;
    pub const INT_STATUS: u64 = 0x08;
    pub const DMA_CONTROL: u64 = 0x10;
    pub const TX_ALIAS: u64 = 0x20;
    pub const RX_ALIAS: u64 = 0x28;
    pub const TX_RING_PTR: u64 = 0x30;
    pub const PHY_DATA: u64 = 0x60;
    pub const PHY_ADDRESS: u64 = 0x68;
    pub const PHY_READ_START: u64 = 0x70;
    pub const STATION: u64 = 0xa0;
    pub const MCAST_HASH: u64 = 0xb0;
    pub const TX_RING_BASE: u64 = 0xb8;
    pub const RX_FIFO_DATA: u64 = 0x100;
}

pub mod mac {
    pub const RESET: u64 = 0x1;
    pub const FULL_DUPLEX: u64 = 0x2;
    pub const SPEED_100: u64 = 0x8;
    pub const FILTER_MASK: u64 = 0x60;
    /// Physical address, broadcast and multicast hash matches.
    pub const FILTER_HASH: u64 = 0x20;
    pub const FILTER_ALL_MULTI: u64 = 0x40;
    pub const FILTER_ALL: u64 = 0x60;
    /// The inter-packet gaps OpenBSD programs for half duplex: IPGT 21, IPGR1 17, IPGR2 11.
    pub const IPG_DEFAULT: u64 = 21 << 8 | 17 << 15 | 11 << 22;
    pub const IPG_MASK: u64 = 0x7f << 8 | 0x7f << 15 | 0x7f << 22;
}

pub mod isr {
    pub const TX_EMPTY: u32 = 0x01;
    pub const TX_SENT: u32 = 0x02;
    pub const TX_LINK_FAIL: u32 = 0x04;
    pub const TX_MEMORY: u32 = 0x08;
    pub const TX_ABORT: u32 = 0x10;
    pub const RX_THRESHOLD: u32 = 0x20;
    pub const RX_UNDERFLOW: u32 = 0x40;
    pub const RX_OVERFLOW: u32 = 0x80;
    /// The event flags; the bits above are aliases of pointers.
    pub const EVENTS: u32 = 0xff;
}

mod dma {
    pub const TX_INT: u64 = 0x1;
    pub const TX_ENABLE: u64 = 0x2;
    pub const RX_THRESHOLD_SHIFT: u32 = 4;
    pub const RX_INT: u64 = 0x200;
    /// Where in the cluster the frame's status word ends, in 64-bit words.
    pub const RX_OFFSET_SHIFT: u32 = 12;
    pub const RX_ENABLE: u64 = 0x8000;
}

/// The cluster FIFO holds 16 entries, and the receive interrupt follows "count differs from the
/// threshold": at 16 it fires as soon as the chip takes a buffer.
pub const RX_BUFS: usize = 16;
const RX_BUF: usize = 4096;
/// Status word, then three words the offset skips, then two bytes of padding before the frame.
const RX_OFFSET_WORDS: usize = 4;
const RX_FRAME_AT: usize = RX_OFFSET_WORDS * 8 + 2;

const TX_RING: usize = 64;
const TX_ENTRY: usize = 128;
/// Every frame puts its first eight bytes at the end of the ring entry and the rest behind a
/// concatenation pointer (at least 8 bytes must be inline, and the pointer needs 8-byte alignment).
const TX_INLINE: usize = 8;
const TX_INLINE_AT: usize = TX_ENTRY - TX_INLINE;
/// A frame is copied into slot `index % TX_SLOTS` and at most that many are queued, so a slot is
/// never reused before the chip is done with it (the ring is a multiple of it).
pub const TX_SLOTS: usize = 32;
const TX_BUF: usize = 2048;

const TX_RING_AT: usize = 0;
const RX_BUFS_AT: usize = TX_RING * TX_ENTRY;
const TX_BUFS_AT: usize = RX_BUFS_AT + RX_BUFS * RX_BUF;
/// The block the rings and buffers live in: physically contiguous below 4 GiB, its bus address
/// 8 KiB aligned (the transmit ring base register's low 13 bits are not there).
pub const SHARED_BYTES: usize = TX_BUFS_AT + TX_SLOTS * TX_BUF;
pub const SHARED_ALIGN: usize = 0x2000;

pub const HEADER: usize = ndis_eth::HEADER;
pub const MAX_FRAME: usize = ndis_eth::MAX_FRAME;
pub const MIN_FRAME: usize = 60;

const RXST_VALID: u32 = 0x8000_0000;
const RXST_LEN: u32 = 0xffff;
const RXST_VIOLATION: u32 = 1 << 16;
const RXST_CRC: u32 = 1 << 18;
const RXST_INVALID: u32 = 1 << 21;
const RXST_LONG: u32 = 1 << 22;
const RXST_BAD: u32 = 1 << 23;
const RXST_FATAL: u32 = RXST_VIOLATION | RXST_CRC | RXST_INVALID | RXST_LONG | RXST_BAD;

const TXST_DONE: u32 = 0x8000_0000;
const TXST_COLLISIONS: u32 = 0xf << 16;
const TXST_LATE: u32 = 1 << 20;
const TXST_OK: u32 = 1 << 23;
const TXST_EXCESS: u32 = 1 << 26;
const TXCMD_INT: u32 = 1 << 24;
const TXCMD_PTR1: u32 = 1 << 25;

const PHY_BUSY: u64 = 0x1_0000;

/// The MII registers the link check reads.
const BMCR: u8 = 0;
const BMSR: u8 = 1;
const ANAR: u8 = 4;
const ANLPAR: u8 = 5;
const BMCR_RESET: u16 = 0x8000;
const BMCR_AUTONEG: u16 = 0x1200;
const BMSR_LINK: u16 = 0x4;
const BMSR_AN_DONE: u16 = 0x20;
const AN_100_FULL: u16 = 0x0100;
const AN_100_HALF: u16 = 0x0080;
const AN_10_FULL: u16 = 0x0040;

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

/// A received frame, still in its cluster, without the FCS. Valid until the next [`Nic::service`]
/// hands the cluster back.
#[derive(Clone, Copy, Debug)]
pub struct Rx {
    pub ptr: *const u8,
    pub len: usize,
}

pub struct Nic<B: Bus> {
    pub io: B,
    bar: u64,
    blk: Block,
    mac: [u8; 6],
    phy: Option<u8>,
    mac_ctl: u64,
    /// The filter mode and multicast hash, which survive a reset.
    mode: u64,
    hash: u64,
    /// Next cluster the chip fills, and how many are out with the driver.
    rx_next: usize,
    rx_held: usize,
    /// Ring entries queued and reaped, counted modulo the ring.
    tx_new: usize,
    tx_old: usize,
    latched: u32,
    hang_mark: Option<usize>,
    pub stats: Counters,
}

impl<B: Bus> Nic<B> {
    /// # Safety
    /// `blk` must cover `SHARED_BYTES` of uncached memory nothing else uses; `bar` is the address
    /// register 0 is reached at through `io`.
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
            mac_ctl: 0,
            mode: mac::FILTER_HASH,
            hash: 0,
            rx_next: 0,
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

    /// The MII address the PHY answered at, once `init` has looked.
    pub fn phy(&self) -> Option<u8> {
        self.phy
    }

    fn rd(&mut self, r: u64) -> u64 {
        rule::read64(&mut self.io, self.bar + r)
    }

    fn wr(&mut self, r: u64, v: u64) {
        rule::write64(&mut self.io, self.bar + r, v)
    }

    fn word(&self, off: usize) -> *mut u32 {
        unsafe { self.blk.va.add(off).cast::<u32>() }
    }

    fn put32(&mut self, off: usize, v: u32) {
        unsafe { write_volatile(self.word(off), v.to_be()) }
    }

    fn get32(&self, off: usize) -> u32 {
        u32::from_be(unsafe { read_volatile(self.word(off)) })
    }

    fn bus(&self, off: usize) -> u32 {
        self.blk.bus + off as u32
    }

    // ---- MII ----

    fn mii_wait(&mut self) -> bool {
        for _ in 0..100 {
            if self.rd(reg::PHY_DATA) & PHY_BUSY == 0 {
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
        self.wr(reg::PHY_ADDRESS, (phy as u64) << 5 | (r as u64 & 0x1f));
        self.wr(reg::PHY_READ_START, 1);
        for _ in 0..20 {
            self.io.stall_us(25);
            let v = self.rd(reg::PHY_DATA);
            if v & PHY_BUSY == 0 {
                return v as u16;
            }
        }
        0
    }

    fn mii_write(&mut self, phy: u8, r: u8, v: u16) {
        if !self.mii_wait() {
            return;
        }
        self.wr(reg::PHY_ADDRESS, (phy as u64) << 5 | (r as u64 & 0x1f));
        self.wr(reg::PHY_DATA, v as u64);
        self.mii_wait();
    }

    fn find_phy(&mut self) -> Option<u8> {
        (0..32u8).find(|&p| {
            let id = self.mii_read(p, 2);
            id != 0 && id != 0xffff
        })
    }

    /// Read the link and apply the negotiated speed and duplex to the MAC. Returns whether the link is
    /// up. Call from the hang check.
    pub fn link(&mut self) -> bool {
        let Some(p) = self.phy else { return true };
        // the link bit latches low: read twice
        let _ = self.mii_read(p, BMSR);
        let s = self.mii_read(p, BMSR);
        if s & BMSR_LINK == 0 || s & BMSR_AN_DONE == 0 {
            return s & BMSR_LINK != 0;
        }
        let common = self.mii_read(p, ANAR) & self.mii_read(p, ANLPAR);
        let full = common & (AN_100_FULL | AN_10_FULL) != 0;
        let fast = common & (AN_100_FULL | AN_100_HALF) != 0;
        let mut c = self.mac_ctl & !(mac::FULL_DUPLEX | mac::SPEED_100 | mac::IPG_MASK);
        if fast {
            c |= mac::SPEED_100;
        }
        c |= if full { mac::FULL_DUPLEX } else { mac::IPG_DEFAULT };
        if c != self.mac_ctl {
            self.mac_ctl = c;
            self.wr(reg::MAC_CONTROL, c);
        }
        true
    }

    // ---- bring up ----

    fn reset_mac(&mut self) {
        // the engines stop before the pulse that returns the ring pointers to zero
        self.wr(reg::DMA_CONTROL, 0);
        self.wr(reg::MAC_CONTROL, mac::RESET);
        self.io.stall_us(1000);
        self.wr(reg::MAC_CONTROL, 0);
        self.io.stall_us(1000);
    }

    /// Reset the MAC and PHY, rebuild the ring and the cluster FIFO and start both DMA engines.
    pub fn init(&mut self) -> Result<(), InitError> {
        self.reset_mac();
        // the first byte on the wire is in bits 47:40
        let a = self.mac.iter().fold(0u64, |a, &b| a << 8 | b as u64);
        self.wr(reg::STATION, a);
        // 100 Mbit/s half duplex until the link check finds what the partner offers
        self.mac_ctl = mac::SPEED_100 | mac::IPG_DEFAULT | self.mode;
        self.wr(reg::MAC_CONTROL, self.mac_ctl);

        self.phy = self.find_phy();
        if let Some(p) = self.phy {
            self.mii_write(p, BMCR, BMCR_RESET);
            for _ in 0..100 {
                if self.mii_read(p, BMCR) & BMCR_RESET == 0 {
                    break;
                }
                self.io.stall_us(1000);
            }
            self.mii_write(p, BMCR, BMCR_AUTONEG);
        }

        let h = self.hash;
        self.wr(reg::MCAST_HASH, h);
        for i in 0..TX_RING {
            self.put32(TX_RING_AT + i * TX_ENTRY, 0);
            self.put32(TX_RING_AT + i * TX_ENTRY + 4, 0);
        }
        let base = self.bus(TX_RING_AT) as u64;
        self.wr(reg::TX_RING_BASE, base);
        self.tx_new = 0;
        self.tx_old = 0;
        self.rx_next = 0;
        self.rx_held = 0;
        self.latched = 0;
        self.hang_mark = None;
        for i in 0..RX_BUFS {
            self.arm(i);
        }
        self.wr(reg::INT_STATUS, isr::EVENTS as u64);
        self.wr(
            reg::DMA_CONTROL,
            (RX_OFFSET_WORDS as u64) << dma::RX_OFFSET_SHIFT
                | (RX_BUFS as u64) << dma::RX_THRESHOLD_SHIFT
                | dma::TX_ENABLE
                | dma::RX_ENABLE
                | dma::RX_INT,
        );
        Ok(())
    }

    /// Clear cluster `i`'s status word and give it to the chip.
    fn arm(&mut self, i: usize) {
        let b = RX_BUFS_AT + i * RX_BUF;
        self.put32(b, 0);
        self.put32(b + 4, 0);
        self.io.sync();
        let a = self.bus(b) as u64;
        self.wr(reg::RX_FIFO_DATA, a);
    }

    /// Stop both DMA engines and the interrupts they raise.
    pub fn halt(&mut self) {
        self.wr(reg::DMA_CONTROL, 0);
    }

    /// Change the receive filter. Mode 1 is the floor because mode 0 drops broadcast; NDIS drops what
    /// the protocols did not ask for.
    pub fn set_filter(&mut self, f: u32, list: &[[u8; 6]]) {
        let (mode, hash) = if f & filter::PROMISCUOUS != 0 {
            (mac::FILTER_ALL, u64::MAX)
        } else if f & filter::ALL_MULTICAST != 0 {
            (mac::FILTER_ALL_MULTI, u64::MAX)
        } else if f & filter::MULTICAST != 0 {
            (mac::FILTER_HASH, list.iter().fold(0u64, |h, a| h | 1 << mcast_hash(a)))
        } else {
            (mac::FILTER_HASH, 0)
        };
        self.hash = hash;
        self.mode = mode;
        self.mac_ctl = self.mac_ctl & !mac::FILTER_MASK | mode;
        let c = self.mac_ctl;
        self.wr(reg::MCAST_HASH, hash);
        self.wr(reg::MAC_CONTROL, c);
    }

    // ---- interrupt ----

    /// Latch and acknowledge the event flags. The receive and transmit interrupts follow a condition,
    /// so they are switched off here (back on in `service` and `tx_commit`) or they would refire at once.
    pub fn isr(&mut self) -> bool {
        let s = (self.rd(reg::INT_STATUS) as u32) & isr::EVENTS;
        if s == 0 {
            return false;
        }
        self.wr(reg::INT_STATUS, s as u64);
        if s & (isr::RX_THRESHOLD | isr::RX_UNDERFLOW) != 0 {
            self.wr(reg::RX_ALIAS, 0);
        }
        if s & (isr::TX_EMPTY | isr::TX_SENT) != 0 {
            self.wr(reg::TX_ALIAS, 0);
        }
        self.latched |= s;
        true
    }

    // ---- receive ----

    /// Next good frame, or none. Bad frames are counted and skipped.
    pub fn rx_poll(&mut self) -> Option<Rx> {
        while self.rx_held < RX_BUFS {
            let b = RX_BUFS_AT + self.rx_next * RX_BUF;
            let (hi, lo) = (self.get32(b), self.get32(b + 4));
            if hi & RXST_VALID == 0 {
                return None;
            }
            self.rx_next = (self.rx_next + 1) % RX_BUFS;
            self.rx_held += 1;
            // the byte count includes the FCS
            let len = (lo & RXST_LEN) as usize;
            if lo & RXST_FATAL != 0 || !(MIN_FRAME + 4..=MAX_FRAME + 4).contains(&len) {
                self.stats.rx_err += 1;
                continue;
            }
            self.stats.rx_ok += 1;
            return Some(Rx { ptr: unsafe { self.blk.va.add(b + RX_FRAME_AT) }, len: len - 4 });
        }
        None
    }

    /// Hand the polled clusters back, switch the receive interrupt on again, then reap transmits.
    /// Run after `rx_poll`'s frames are done.
    pub fn service(&mut self) -> Service {
        let l = core::mem::take(&mut self.latched);
        if l & (isr::RX_UNDERFLOW | isr::RX_OVERFLOW) != 0 {
            self.stats.rx_no_buffer += 1;
        }
        if l & (isr::TX_LINK_FAIL | isr::TX_MEMORY | isr::TX_ABORT) != 0 {
            self.stats.tx_err += 1;
        }
        let held = self.rx_held;
        for k in 0..held {
            self.arm((self.rx_next + RX_BUFS - held + k) % RX_BUFS);
        }
        self.rx_held = 0;
        self.wr(reg::RX_ALIAS, (RX_BUFS as u64) << dma::RX_THRESHOLD_SHIFT | dma::RX_INT);
        Service { tx_freed: self.tx_reap() }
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
        let slot = TX_BUFS_AT + (i % TX_SLOTS) * TX_BUF;
        let len = if len < MIN_FRAME {
            unsafe { core::ptr::write_bytes(self.blk.va.add(slot + len), 0, MIN_FRAME - len) };
            MIN_FRAME
        } else {
            len
        };
        let e = TX_RING_AT + i * TX_ENTRY;
        unsafe { core::ptr::copy_nonoverlapping(self.blk.va.add(slot), self.blk.va.add(e + TX_INLINE_AT), TX_INLINE) };
        let ptr = self.bus(slot + TX_INLINE);
        self.put32(e + 8, ((len - TX_INLINE - 1) as u32) & 0xffff);
        self.put32(e + 12, ptr);
        self.put32(e + 4, (len - 1) as u32 | (TX_INLINE_AT as u32) << 16 | TXCMD_INT | TXCMD_PTR1);
        self.put32(e, 0);
        self.tx_new = (i + 1) % TX_RING;
        let n = self.tx_new as u64;
        self.io.sync();
        self.wr(reg::TX_ALIAS, dma::TX_INT);
        self.wr(reg::TX_RING_PTR, n);
        Ok(())
    }

    /// Count what the chip reports for each entry it has finished and free it.
    fn tx_reap(&mut self) -> u32 {
        let mut freed = 0;
        while self.tx_old != self.tx_new {
            let e = TX_RING_AT + self.tx_old * TX_ENTRY;
            let (hi, lo) = (self.get32(e), self.get32(e + 4));
            if hi & TXST_DONE == 0 {
                break;
            }
            if lo & TXST_OK != 0 {
                self.stats.tx_ok += 1;
                self.stats.collisions += (lo & TXST_COLLISIONS) >> 16;
            } else {
                self.stats.tx_err += 1;
            }
            if lo & TXST_LATE != 0 {
                self.stats.late_collisions += 1;
            }
            if lo & TXST_EXCESS != 0 {
                self.stats.max_collisions += 1;
            }
            self.tx_old = (self.tx_old + 1) % TX_RING;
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
