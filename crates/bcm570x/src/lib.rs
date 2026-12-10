// The reset, ring and interrupt sequence is derived from OpenBSD's sys/dev/pci/if_bge.c (bge(4)), which
// carries the notice below. The values IRIX's driver programs come from the chips repository's
// devices/bcm5701 page, and the register layout from Broadcom's programmer's guide through it.
// docs/provenance.md lists which part comes from which source.
//
// Copyright (c) 2001 Wind River Systems
// Copyright (c) 1997, 1998, 1999, 2001
//	Bill Paul <wpaul@windriver.com>.  All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions
// are met:
// 1. Redistributions of source code must retain the above copyright
//    notice, this list of conditions and the following disclaimer.
// 2. Redistributions in binary form must reproduce the above copyright
//    notice, this list of conditions and the following disclaimer in the
//    documentation and/or other materials provided with the distribution.
// 3. All advertising materials mentioning features or use of this software
//    must display the following acknowledgement:
//	This product includes software developed by Bill Paul.
// 4. Neither the name of the author nor the names of any co-contributors
//    may be used to endorse or promote products derived from this software
//    without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY Bill Paul AND CONTRIBUTORS ``AS IS'' AND
// ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED.  IN NO EVENT SHALL Bill Paul OR THE VOICES IN HIS HEAD
// BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF
// THE POSSIBILITY OF SUCH DAMAGE.

//! The BCM5701's Ethernet MAC: global reset, the buffer manager and rings, the status block, transmit,
//! receive, the PHY through the MII management port and the interrupt latch. The sequence follows OpenBSD's
//! `bge(4)` (BSD licensed, little-endian host path) with the values chips' `devices/bcm5701` records for
//! IRIX's driver where the two differ. Descriptors live in host memory as little-endian words, the layout
//! `bge(4)` uses with the non-frame word swap set; the chip's own byte order is the model's and the PIC's
//! business. `isr` only latches; every other call that touches registers runs with the interrupt
//! held off, except the PHY and `rx_poll`.
#![no_std]

use core::ptr::{read_volatile, write_volatile};

use mmio::Io;
use ndis_eth::{filter, Counters};

#[cfg(not(target_endian = "little"))]
compile_error!("the descriptor rings are little-endian host memory");

/// PCI configuration offsets the chip adds to the standard header.
pub mod cfg {
    pub const COMMAND: u32 = 0x04;
    pub const CACHE_LINE: u32 = 0x0c;
    pub const MISC_CTL: u32 = 0x68;
    pub const DMA_RW_CTL: u32 = 0x6c;
    pub const PCISTATE: u32 = 0x70;
    pub const REG_BASE: u32 = 0x78;
    pub const MEM_BASE: u32 = 0x7c;
    pub const REG_DATA: u32 = 0x80;
    pub const MEM_DATA: u32 = 0x84;
}

/// Register offsets from BAR0. The first 256 bytes repeat configuration space.
pub mod reg {
    pub const PCISTATE: u64 = 0x70;
    pub const MBX_IRQ0: u64 = 0x204;
    pub const MBX_RX_STD_PROD: u64 = 0x26c;
    pub const MBX_RX_JUMBO_PROD: u64 = 0x274;
    pub const MBX_RX_MINI_PROD: u64 = 0x27c;
    pub const MBX_RX_CONS0: u64 = 0x284;
    pub const MBX_TX_PROD0: u64 = 0x304;
    pub const MBX_TX_NIC_PROD0: u64 = 0x384;
    pub const MAC_MODE: u64 = 0x400;
    pub const MAC_STS: u64 = 0x404;
    pub const MAC_EVT_ENB: u64 = 0x408;
    pub const LED_CTL: u64 = 0x40c;
    /// Four address slots of two words: the first two bytes, then the other four.
    pub const MAC_ADDR: u64 = 0x410;
    pub const TX_BACKOFF: u64 = 0x438;
    pub const RX_MTU: u64 = 0x43c;
    pub const MI_COMM: u64 = 0x44c;
    pub const MI_STS: u64 = 0x450;
    pub const MI_MODE: u64 = 0x454;
    pub const TX_MODE: u64 = 0x45c;
    pub const TX_LENGTHS: u64 = 0x464;
    pub const RX_MODE: u64 = 0x468;
    /// The 128-bit multicast hash, four words.
    pub const MAR0: u64 = 0x470;
    pub const RX_RULES_CFG: u64 = 0x500;
    pub const MAX_RX_FRAME_LOWAT: u64 = 0x504;
    pub const SDI_MODE: u64 = 0xc00;
    pub const SDI_STATS_CTL: u64 = 0xc08;
    pub const SDI_STATS_ENABLE: u64 = 0xc0c;
    pub const SDC_MODE: u64 = 0x1000;
    pub const SRS_MODE: u64 = 0x1400;
    pub const SBDI_MODE: u64 = 0x1800;
    pub const SBDC_MODE: u64 = 0x1c00;
    pub const RXLP_MODE: u64 = 0x2000;
    pub const RXLP_CFG: u64 = 0x2010;
    pub const RXLP_STATS_CTL: u64 = 0x2014;
    pub const RXLP_STATS_ENABLE: u64 = 0x2018;
    pub const RDBDI_MODE: u64 = 0x2400;
    pub const RX_JUMBO_RCB: u64 = 0x2440;
    pub const RX_STD_RCB: u64 = 0x2450;
    pub const RX_MINI_RCB: u64 = 0x2460;
    pub const RDC_MODE: u64 = 0x2800;
    pub const RBDI_MODE: u64 = 0x2c00;
    pub const RBDI_STD_REPL: u64 = 0x2c18;
    pub const RBDI_JUMBO_REPL: u64 = 0x2c1c;
    pub const RBDC_MODE: u64 = 0x3000;
    pub const RXLS_MODE: u64 = 0x3400;
    pub const MBCF_MODE: u64 = 0x3800;
    pub const HCC_MODE: u64 = 0x3c00;
    pub const HCC_RX_TICKS: u64 = 0x3c08;
    pub const HCC_TX_TICKS: u64 = 0x3c0c;
    pub const HCC_RX_MAX: u64 = 0x3c10;
    pub const HCC_TX_MAX: u64 = 0x3c14;
    pub const HCC_RX_TICKS_INT: u64 = 0x3c18;
    pub const HCC_TX_TICKS_INT: u64 = 0x3c1c;
    pub const HCC_RX_MAX_INT: u64 = 0x3c20;
    pub const HCC_TX_MAX_INT: u64 = 0x3c24;
    pub const HCC_STATS_TICKS: u64 = 0x3c28;
    pub const HCC_STATS_ADDR: u64 = 0x3c30;
    pub const HCC_STATUS_ADDR: u64 = 0x3c38;
    pub const HCC_STATS_BASE: u64 = 0x3c40;
    pub const HCC_STATUS_BASE: u64 = 0x3c44;
    pub const MARB_MODE: u64 = 0x4000;
    pub const BMAN_MODE: u64 = 0x4400;
    pub const MBUF_BASE: u64 = 0x4408;
    pub const MBUF_LEN: u64 = 0x440c;
    pub const MBUF_READDMA_LOW: u64 = 0x4410;
    pub const MBUF_MACRX_LOW: u64 = 0x4414;
    pub const MBUF_HIGH: u64 = 0x4418;
    pub const DMA_DESC_BASE: u64 = 0x442c;
    pub const DMA_DESC_LEN: u64 = 0x4430;
    pub const DMA_DESC_LOW: u64 = 0x4434;
    pub const DMA_DESC_HIGH: u64 = 0x4438;
    pub const RDMA_MODE: u64 = 0x4800;
    pub const WDMA_MODE: u64 = 0x4c00;
    pub const FTQ_RESET: u64 = 0x5c00;
    pub const DMAC_MODE: u64 = 0x6400;
    pub const MODE_CTL: u64 = 0x6800;
    pub const MISC_CFG: u64 = 0x6804;
    pub const MISC_LOCAL_CTL: u64 = 0x6808;
    /// The window onto the chip's SRAM, at the base `cfg::MEM_BASE` names.
    pub const SRAM_WINDOW: u64 = 0x8000;
}

/// SRAM addresses (through the window with its base at zero).
pub mod sram {
    pub const SEND_RCB: u32 = 0x100;
    pub const RETURN_RCB: u32 = 0x200;
    pub const STATS_BLOCK: u32 = 0x300;
    pub const STATUS_BLOCK: u32 = 0xb00;
    pub const FIRMWARE_MAILBOX: u32 = 0xb50;
    pub const STD_RING: u32 = 0x6000;
    pub const JUMBO_RING: u32 = 0x7000;
    pub const SEND_RING: u32 = 0x4000;
}

pub mod pci {
    pub const MISC_INTA_CLEAR: u32 = 0x01;
    pub const MISC_MASK: u32 = 0x02;
    pub const MISC_WORDSWAP: u32 = 0x08;
    pub const MISC_PCISTATE_RW: u32 = 0x10;
    pub const MISC_INDIRECT: u32 = 0x80;
    pub const STATE_INTR_NOT_ACTIVE: u32 = 0x02;
    /// Set: conventional PCI. Clear: PCI-X.
    pub const STATE_PCI_MODE: u32 = 0x04;
    pub const STATE_ROM_ENABLE: u32 = 0x20;
    pub const STATE_ROM_RETRY: u32 = 0x40;
    pub const COMMAND_MWI: u32 = 0x10;
    /// Status register bit 4 (in the command dword's high half): a capability list exists.
    pub const STATUS_CAP_LIST: u32 = 0x10_0000;
    pub const CAP_PTR: u32 = 0x34;
    pub const CAP_PCIX: u32 = 0x07;
    /// PCI-X command register (the high half of the capability's first dword): relaxed ordering.
    pub const PCIX_RELAXED_ORDERING: u32 = 0x2_0000;
}

/// IRIX's two words for the 5701 (chips `devices/bcm5701`): conventional PCI, then PCI-X.
const DMA_RW_PCI: u32 = 0x765b_0480;
const DMA_RW_PCIX: u32 = 0x764b_0080;
const MISC_CTL_RESET: u32 = pci::MISC_INDIRECT | pci::MISC_MASK | pci::MISC_WORDSWAP | pci::MISC_PCISTATE_RW;
const MISC_CTL_RUN: u32 = pci::MISC_INDIRECT | pci::MISC_MASK | pci::MISC_WORDSWAP | pci::MISC_INTA_CLEAR;

const MODE_WORDSWAP_NONFRAME: u32 = 0x04;
const MODE_BYTESWAP_DATA: u32 = 0x10;
const MODE_WORDSWAP_DATA: u32 = 0x20;
const MODE_STACKUP: u32 = 0x1_0000;
const MODE_HOST_SEND_BDS: u32 = 0x2_0000;
const MODE_MAC_ATTN: u32 = 0x0400_0000;
/// What `bge(4)` sets on a little-endian host: the chip is big-endian inside and these put its words and
/// frame bytes in host order.
const MODE_SWAPS: u32 = MODE_WORDSWAP_NONFRAME | MODE_BYTESWAP_DATA | MODE_WORDSWAP_DATA;

const MISC_CFG_RESET: u32 = 1;
/// Timer prescaler for a 66 MHz core clock (65 in the field).
const MISC_CFG_66MHZ: u32 = 0x41 << 1;

const MAC_TXDMA: u32 = 0x20_0000;
const MAC_RXDMA: u32 = 0x40_0000;
const MAC_FRMHDR_DMA: u32 = 0x80_0000;
const MAC_STATS: u32 = 0x1000 | 0x800 | 0x8000 | 0x4000;
const MAC_HALF_DUPLEX: u32 = 0x2;
const MAC_PORT_MASK: u32 = 0xc;
const MAC_PORT_MII: u32 = 0x4;
const MAC_PORT_GMII: u32 = 0x8;
const MAC_STS_CLEAR: u32 = 0x10 | 0x8 | 0x40_0000 | 0x1000;
const MAC_EVT_LINK: u32 = 0x1000;

const ENABLE: u32 = 2;
const ENABLE_ATTN: u32 = 6;
const RX_MODE_PROMISC: u32 = 0x100;
const RX_MODE_KEEP_VLAN: u32 = 0x400;
const BMAN_LOMBUF_ATTN: u32 = 0x10;
const HCC_STATBLK_32: u32 = 0x100;
const HCC_CLRTICK_TXBD: u32 = 0x400;
const DMA_ALL_ATTNS: u32 = 0x3fe;
const LOCAL_CTL_IRIX: u32 = 0x9008;
const RCB_DISABLED: u32 = 2;

const MAGIC: u32 = 0x4b65_7654;
const MAGIC_DONE: u32 = 0xb49a_89ab;

const STATUS_UPDATED: u32 = 1;
const STATUS_LINK_CHANGED: u32 = 2;
const RXBD_END: u32 = 4;
const RXBD_ERROR: u16 = 0x400;
const TXBD_END: u32 = 4;

const MBUF_POOL: (u32, u32) = (0x8000, 0x18000);
const DMA_POOL: (u32, u32) = (0x2000, 0x2000);

/// The MII registers the link check reads.
const BMCR: u8 = 0;
const BMSR: u8 = 1;
const PHYID1: u8 = 2;
const PHYID2: u8 = 3;
const ANAR: u8 = 4;
const ANLPAR: u8 = 5;
const GTCR: u8 = 9;
const GTSR: u8 = 10;
const BMCR_RESET: u16 = 0x8000;
const BMCR_AUTONEG: u16 = 0x1200;
const BMSR_LINK: u16 = 0x4;
const BMSR_AN_DONE: u16 = 0x20;
/// 10 and 100 Mbit/s, half and full, and the 802.3 selector.
const ANAR_ALL: u16 = 0x01e1;
const GT_ADVERTISE_FULL: u16 = 0x0200;
const GT_PARTNER_FULL: u16 = 0x0800;
const GT_PARTNER_HALF: u16 = 0x0400;
const AN_100_FULL: u16 = 0x0100;
const AN_100_HALF: u16 = 0x0080;
const AN_10_FULL: u16 = 0x0040;
/// The PHY's MII address on the BCM5701.
pub const PHY_ADDR: u8 = 1;

pub const VENDOR: u16 = 0x14e4;
pub const DEVICE_ID: u16 = 0x1645;

/// Rings. The standard receive ring is 512 entries in the chip; buffers are posted by ring slot, so a
/// slot's buffer is `slot_buf[slot]`. The return ring, the send ring and the buffers are ours to size.
const STD_RING: usize = 512;
const RETURN_RING: usize = 512;
const TX_RING: usize = 512;
pub const RX_BUFS: usize = 64;
const RX_BUF: usize = 2048;
/// A send buffer holds a frame, and at most this many are queued, so a slot is never reused too soon
/// (the ring size is a multiple of it).
pub const TX_SLOTS: usize = 32;
const TX_BUF: usize = 2048;
const RX_BD: usize = 32;
const TX_BD: usize = 16;
const RECEIVE_MAX_FRAME: u32 = 1518;

const STD_RING_AT: usize = 0;
const RETURN_RING_AT: usize = STD_RING_AT + STD_RING * RX_BD;
const TX_RING_AT: usize = RETURN_RING_AT + RETURN_RING * RX_BD;
const STATUS_AT: usize = TX_RING_AT + TX_RING * TX_BD;
const STATS_AT: usize = STATUS_AT + 0x800;
const RX_BUFS_AT: usize = STATS_AT + 0x800;
const TX_BUFS_AT: usize = RX_BUFS_AT + RX_BUFS * RX_BUF;
/// The block the rings, the status block and the buffers live in: physically contiguous below 4 GiB.
pub const SHARED_BYTES: usize = TX_BUFS_AT + TX_SLOTS * TX_BUF;
pub const SHARED_ALIGN: usize = 0x1000;
const _: () = assert!(TX_RING % TX_SLOTS == 0 && STD_RING % RX_BUFS == 0);

pub const HEADER: usize = ndis_eth::HEADER;
pub const MAX_FRAME: usize = ndis_eth::MAX_FRAME;
pub const MIN_FRAME: usize = 60;
const FCS: usize = 4;

/// What the chip code needs beyond register access: delays and PCI configuration space.
pub trait Bus: Io {
    fn stall_us(&mut self, us: u32);
    fn cfg_read(&mut self, off: u32) -> u32;
    fn cfg_write(&mut self, off: u32, v: u32);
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
    /// The buffer manager, the flow-through queues or the coalescing engine never came up.
    Engine,
    /// No address was given and the chip's registers hold none.
    NoAddress,
}

impl InitError {
    /// What the driver logs when the adapter does not start.
    pub fn reason(&self) -> &'static str {
        match self {
            InitError::Unaligned => "the ring block is not aligned",
            InitError::Engine => "the chip's buffer engine did not start",
            InitError::NoAddress => "no NetworkAddress and the chip's address registers hold no unicast address",
        }
    }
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

/// A received frame, still in its buffer, without the FCS. Valid until the next [`Nic::service`] hands the
/// buffer back.
#[derive(Clone, Copy, Debug)]
pub struct Rx {
    pub ptr: *const u8,
    pub len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub up: bool,
    pub mbit: u32,
    pub full_duplex: bool,
}

pub struct Nic<B: Bus> {
    pub io: B,
    blk: Block,
    mac: [u8; 6],
    mac_given: bool,
    hash_all: bool,
    promisc: bool,
    link: Link,
    /// The chip's boot code answered the reset handshake.
    pub firmware: bool,
    /// A PCI-X capability is present; `tg3` refuses a 5701 without one, even on a conventional bus.
    pub pcix: bool,
    /// PHY identifier words, for the log.
    pub phy_id: (u16, u16),
    /// Slot in the standard ring the next buffer goes to.
    std_prod: usize,
    slot_buf: [u8; STD_RING],
    /// Return ring entries taken, and the ring slots whose buffers `service` posts again.
    rx_ci: usize,
    held: [u16; RX_BUFS],
    held_n: usize,
    tx_prod: usize,
    tx_cons: usize,
    latched_link: bool,
    hang_mark: Option<usize>,
    pub stats: Counters,
}

impl<B: Bus> Nic<B> {
    /// `mac` overrides the chip's station address (the `NetworkAddress` registry value).
    ///
    /// # Safety
    /// `blk` must cover `SHARED_BYTES` of memory nothing else uses.
    pub unsafe fn new(io: B, blk: Block, mac: Option<[u8; 6]>) -> Result<Self, InitError> {
        if blk.bus as usize % SHARED_ALIGN != 0 || blk.va as usize % SHARED_ALIGN != 0 {
            return Err(InitError::Unaligned);
        }
        Ok(Nic {
            io,
            blk,
            mac: mac.unwrap_or([0; 6]),
            mac_given: mac.is_some(),
            hash_all: false,
            promisc: false,
            link: Link { up: false, mbit: 0, full_duplex: true },
            firmware: false,
            pcix: false,
            phy_id: (0, 0),
            std_prod: 0,
            slot_buf: [0; STD_RING],
            rx_ci: 0,
            held: [0; RX_BUFS],
            held_n: 0,
            tx_prod: 0,
            tx_cons: 0,
            latched_link: false,
            hang_mark: None,
            stats: Counters::default(),
        })
    }

    pub fn mac(&self) -> [u8; 6] {
        self.mac
    }

    pub fn link_state(&self) -> Link {
        self.link
    }

    fn rd(&mut self, r: u64) -> u32 {
        self.io.read32(r)
    }

    fn wr(&mut self, r: u64, v: u32) {
        self.io.write32(r, v)
    }

    fn set(&mut self, r: u64, bits: u32) {
        let v = self.rd(r);
        self.wr(r, v | bits);
    }

    fn mem32(&self, off: usize) -> *mut u32 {
        unsafe { self.blk.va.add(off).cast::<u32>() }
    }

    fn put32(&mut self, off: usize, v: u32) {
        unsafe { write_volatile(self.mem32(off), v) }
    }

    fn get32(&self, off: usize) -> u32 {
        unsafe { read_volatile(self.mem32(off)) }
    }

    fn get16(&self, off: usize) -> u16 {
        unsafe { read_volatile(self.blk.va.add(off).cast::<u16>()) }
    }

    fn bus(&self, off: usize) -> u32 {
        self.blk.bus + off as u32
    }

    // ---- indirect access, as `bge(4)` does around the reset ----

    fn reg_ind_write(&mut self, r: u32, v: u32) {
        self.io.cfg_write(cfg::REG_BASE, r);
        self.io.cfg_write(cfg::REG_DATA, v);
        self.io.cfg_write(cfg::REG_BASE, 0);
    }

    fn mem_ind_write(&mut self, a: u32, v: u32) {
        self.io.cfg_write(cfg::MEM_BASE, a);
        self.io.cfg_write(cfg::MEM_DATA, v);
        self.io.cfg_write(cfg::MEM_BASE, 0);
    }

    fn mem_ind_read(&mut self, a: u32) -> u32 {
        self.io.cfg_write(cfg::MEM_BASE, a);
        let v = self.io.cfg_read(cfg::MEM_DATA);
        self.io.cfg_write(cfg::MEM_BASE, 0);
        v
    }

    /// A word of chip SRAM through the BAR's window (its base is zero after `chipinit`).
    fn sram_write(&mut self, a: u32, v: u32) {
        self.wr(reg::SRAM_WINDOW + a as u64, v);
    }

    // ---- MII ----

    fn mii_wait(&mut self) -> bool {
        for _ in 0..1000 {
            if self.rd(reg::MI_COMM) & MI_BUSY == 0 {
                return true;
            }
            self.io.stall_us(10);
        }
        false
    }

    fn mii_read(&mut self, r: u8) -> u16 {
        if !self.mii_wait() {
            return 0;
        }
        self.wr(reg::MI_COMM, MI_READ | MI_BUSY | (PHY_ADDR as u32) << 21 | (r as u32 & 0x1f) << 16);
        if !self.mii_wait() {
            return 0;
        }
        let v = self.rd(reg::MI_COMM);
        if v & MI_READ_FAILED != 0 {
            0
        } else {
            v as u16
        }
    }

    fn mii_write(&mut self, r: u8, v: u16) {
        if !self.mii_wait() {
            return;
        }
        self.wr(reg::MI_COMM, MI_WRITE | MI_BUSY | (PHY_ADDR as u32) << 21 | (r as u32 & 0x1f) << 16 | v as u32);
        self.mii_wait();
    }

    fn phy_start(&mut self) {
        self.phy_id = (self.mii_read(PHYID1), self.mii_read(PHYID2));
        self.mii_write(BMCR, BMCR_RESET);
        for _ in 0..100 {
            self.io.stall_us(1000);
            if self.mii_read(BMCR) & BMCR_RESET == 0 {
                break;
            }
        }
        self.mii_write(ANAR, ANAR_ALL);
        self.mii_write(GTCR, GT_ADVERTISE_FULL);
        self.mii_write(BMCR, BMCR_AUTONEG);
    }

    /// Read the link: what the partner and we agreed on, applied to the MAC's port mode and duplex.
    /// Call from the hang check and after a link event; the first call after `init` starts nothing, the
    /// negotiation began in `init`.
    pub fn link(&mut self) -> Link {
        // the link bit latches low: read twice
        let _ = self.mii_read(BMSR);
        let s = self.mii_read(BMSR);
        if s & BMSR_LINK == 0 || s & BMSR_AN_DONE == 0 {
            self.link.up = false;
            return self.link;
        }
        let gt = self.mii_read(GTSR) & (self.mii_read(GTCR) << 2);
        let an = self.mii_read(ANAR) & self.mii_read(ANLPAR);
        let (mbit, full) = if gt & GT_PARTNER_FULL != 0 {
            (1000, true)
        } else if gt & GT_PARTNER_HALF != 0 {
            (1000, false)
        } else if an & AN_100_FULL != 0 {
            (100, true)
        } else if an & AN_100_HALF != 0 {
            (100, false)
        } else if an & AN_10_FULL != 0 {
            (10, true)
        } else {
            (10, false)
        };
        let new = Link { up: true, mbit, full_duplex: full };
        if new != self.link {
            self.link = new;
            self.apply_link();
        }
        self.link
    }

    fn apply_link(&mut self) {
        let mut m = self.rd(reg::MAC_MODE) & !(MAC_PORT_MASK | MAC_HALF_DUPLEX);
        m |= if self.link.mbit == 1000 { MAC_PORT_GMII } else { MAC_PORT_MII };
        if !self.link.full_duplex {
            m |= MAC_HALF_DUPLEX;
        }
        self.wr(reg::MAC_MODE, m);
    }

    // ---- bring up ----

    /// A global reset: the core clocks, then the PCI state the reset zaps, the swap words and the boot
    /// code's handshake.
    fn reset_chip(&mut self) {
        self.pcix = self.find_pcix_cap().is_some();
        let command = self.io.cfg_read(cfg::COMMAND) & 0xffff;
        let cache_line = self.io.cfg_read(cfg::CACHE_LINE);
        self.io.cfg_write(cfg::MISC_CTL, MISC_CTL_RESET);
        self.mem_ind_write(sram::FIRMWARE_MAILBOX, MAGIC);
        self.reg_ind_write(reg::MISC_CFG as u32, MISC_CFG_RESET | MISC_CFG_66MHZ);
        self.io.stall_us(1000);
        self.io.cfg_write(cfg::MISC_CTL, MISC_CTL_RESET);
        self.io.cfg_write(cfg::PCISTATE, pci::STATE_ROM_ENABLE | pci::STATE_ROM_RETRY);
        self.io.cfg_write(cfg::CACHE_LINE, cache_line);
        self.io.cfg_write(cfg::COMMAND, command);
        self.clear_relaxed_ordering();
        self.wr(reg::MARB_MODE, ENABLE);
        self.wr(reg::MODE_CTL, MODE_SWAPS);
        self.firmware = false;
        for _ in 0..10_000 {
            if self.mem_ind_read(sram::FIRMWARE_MAILBOX) == MAGIC_DONE {
                self.firmware = true;
                break;
            }
            self.io.stall_us(100);
        }
    }

    /// Offset of the PCI-X capability, walking the list from the header's pointer.
    fn find_pcix_cap(&mut self) -> Option<u32> {
        if self.io.cfg_read(cfg::COMMAND) & pci::STATUS_CAP_LIST == 0 {
            return None;
        }
        let mut p = self.io.cfg_read(pci::CAP_PTR) & 0xfc;
        for _ in 0..48 {
            if p < 0x40 {
                return None;
            }
            let d = self.io.cfg_read(p);
            if d & 0xff == pci::CAP_PCIX {
                return Some(p);
            }
            p = d >> 8 & 0xfc;
        }
        None
    }

    /// PG105 step 11 and IRIX: a reset leaves PCI-X relaxed ordering as it found it, so clear it.
    fn clear_relaxed_ordering(&mut self) {
        if let Some(p) = self.find_pcix_cap() {
            let d = self.io.cfg_read(p);
            self.io.cfg_write(p, d & !pci::PCIX_RELAXED_ORDERING);
        }
    }

    fn chipinit(&mut self) {
        self.io.cfg_write(cfg::MISC_CTL, MISC_CTL_RUN);
        // the statistics and status blocks in chip memory start clear
        self.io.cfg_write(cfg::MEM_BASE, 0);
        let mut a = sram::STATS_BLOCK;
        while a < sram::STATUS_BLOCK + 0x100 {
            self.sram_write(a, 0);
            a += 4;
        }
        let state = self.rd(reg::PCISTATE);
        let dma = if state & pci::STATE_PCI_MODE != 0 { DMA_RW_PCI } else { DMA_RW_PCIX };
        self.io.cfg_write(cfg::DMA_RW_CTL, dma);
        self.wr(reg::MODE_CTL, MODE_SWAPS | MODE_MAC_ATTN | MODE_HOST_SEND_BDS);
        // memory write invalidate is not supported properly
        let cmd = self.io.cfg_read(cfg::COMMAND) & 0xffff & !pci::COMMAND_MWI;
        self.io.cfg_write(cfg::COMMAND, cmd);
        self.wr(reg::MISC_CFG, MISC_CFG_66MHZ);
    }

    fn wait_clear(&mut self, r: u64, bit: u32) -> bool {
        for _ in 0..2000 {
            if self.rd(r) & bit == 0 {
                return true;
            }
            self.io.stall_us(10);
        }
        false
    }

    fn rcb_write(&mut self, base: u32, host: u64, maxlen_flags: u32, nic: u32) {
        self.sram_write(base, (host >> 32) as u32);
        self.sram_write(base + 4, host as u32);
        self.sram_write(base + 8, maxlen_flags);
        self.sram_write(base + 12, nic);
    }

    fn blockinit(&mut self) -> Result<(), InitError> {
        // the buffer pools, then the buffer manager, which reports started by reading its enable bit set
        self.wr(reg::MBUF_BASE, MBUF_POOL.0);
        self.wr(reg::MBUF_LEN, MBUF_POOL.1);
        self.wr(reg::DMA_DESC_BASE, DMA_POOL.0);
        self.wr(reg::DMA_DESC_LEN, DMA_POOL.1);
        self.wr(reg::MBUF_READDMA_LOW, 0x80);
        self.wr(reg::MBUF_MACRX_LOW, 0x20);
        self.wr(reg::MBUF_HIGH, 0xa0);
        self.wr(reg::DMA_DESC_LOW, 5);
        self.wr(reg::DMA_DESC_HIGH, 10);
        self.wr(reg::BMAN_MODE, ENABLE | BMAN_LOMBUF_ATTN);
        let mut started = false;
        for _ in 0..2000 {
            if self.rd(reg::BMAN_MODE) & ENABLE != 0 {
                started = true;
                break;
            }
            self.io.stall_us(10);
        }
        if !started {
            return Err(InitError::Engine);
        }
        self.wr(reg::FTQ_RESET, 0xffff_ffff);
        self.wr(reg::FTQ_RESET, 0);
        if !self.wait_clear(reg::FTQ_RESET, 0xffff_ffff) {
            return Err(InitError::Engine);
        }

        // receive rings: standard in use, jumbo and mini off
        let std = self.bus(STD_RING_AT) as u64;
        self.wr(reg::RX_STD_RCB, (std >> 32) as u32);
        self.wr(reg::RX_STD_RCB + 4, std as u32);
        self.wr(reg::RX_STD_RCB + 8, RECEIVE_MAX_FRAME << 16);
        self.wr(reg::RX_STD_RCB + 12, sram::STD_RING);
        self.wr(reg::MBX_RX_STD_PROD, 0);
        self.wr(reg::RX_JUMBO_RCB, 0);
        self.wr(reg::RX_JUMBO_RCB + 4, 0);
        self.wr(reg::RX_JUMBO_RCB + 8, RCB_DISABLED);
        self.wr(reg::RX_JUMBO_RCB + 12, sram::JUMBO_RING);
        self.wr(reg::MBX_RX_JUMBO_PROD, 0);
        self.wr(reg::RX_MINI_RCB + 8, RCB_DISABLED);
        self.wr(reg::MBX_RX_MINI_PROD, 0);
        self.wr(reg::RBDI_STD_REPL, 4);
        self.wr(reg::RBDI_JUMBO_REPL, 4);

        // send rings: all sixteen off, ring 0 in host memory
        for i in 0..16 {
            self.rcb_write(sram::SEND_RCB + i * 16, 0, RCB_DISABLED, 0);
        }
        let tx = self.bus(TX_RING_AT) as u64;
        self.rcb_write(sram::SEND_RCB, tx, (TX_RING as u32) << 16, sram::SEND_RING);
        for m in [reg::MBX_TX_PROD0, reg::MBX_TX_NIC_PROD0] {
            self.wr(m, 0);
        }

        // return rings: all sixteen off, ring 0 in host memory
        for i in 0..16u32 {
            self.rcb_write(sram::RETURN_RCB + i * 16, 0, (RETURN_RING as u32) << 16 | RCB_DISABLED, 0);
            self.wr(reg::MBX_RX_CONS0 + 8 * i as u64, 0);
        }
        let ret = self.bus(RETURN_RING_AT) as u64;
        self.rcb_write(sram::RETURN_RCB, ret, (RETURN_RING as u32) << 16, 0);

        let seed = self.mac.iter().fold(0u32, |s, &b| s + b as u32) & 0x3ff;
        self.wr(reg::TX_BACKOFF, seed);
        self.wr(reg::TX_LENGTHS, 0x2620);
        self.wr(reg::RX_RULES_CFG, 8);
        self.wr(reg::RXLP_CFG, 0x109);
        self.wr(reg::RXLP_STATS_ENABLE, 0x3f_ffff);
        self.wr(reg::RXLP_STATS_CTL, 1);

        // host coalescing: off until set up, then the status block and the default tick and frame counts
        self.wr(reg::HCC_MODE, 0);
        if !self.wait_clear(reg::HCC_MODE, ENABLE) {
            return Err(InitError::Engine);
        }
        self.wr(reg::HCC_RX_TICKS, 900);
        self.wr(reg::HCC_TX_TICKS, 4500);
        self.wr(reg::HCC_RX_MAX, 130);
        self.wr(reg::HCC_TX_MAX, 64);
        for r in [reg::HCC_RX_TICKS_INT, reg::HCC_TX_TICKS_INT, reg::HCC_RX_MAX_INT, reg::HCC_TX_MAX_INT] {
            self.wr(r, 0);
        }
        let stats = self.bus(STATS_AT);
        self.wr(reg::HCC_STATS_ADDR, 0);
        self.wr(reg::HCC_STATS_ADDR + 4, stats);
        self.wr(reg::HCC_STATS_BASE, sram::STATS_BLOCK);
        self.wr(reg::HCC_STATUS_BASE, sram::STATUS_BLOCK);
        self.wr(reg::HCC_STATS_TICKS, 1_000_000);
        let status = self.bus(STATUS_AT);
        self.wr(reg::HCC_STATUS_ADDR, 0);
        self.wr(reg::HCC_STATUS_ADDR + 4, status);
        for i in 0..8 {
            self.put32(STATUS_AT + i * 4, 0);
        }
        self.wr(reg::HCC_MODE, HCC_CLRTICK_TXBD | HCC_STATBLK_32 | ENABLE);

        // the state machines, in `bge(4)`'s order with IRIX's modes
        self.wr(reg::RBDC_MODE, ENABLE_ATTN);
        self.wr(reg::RXLP_MODE, ENABLE);
        self.wr(reg::RXLS_MODE, ENABLE);
        self.wr(reg::MAC_MODE, MAC_TXDMA | MAC_RXDMA | MAC_FRMHDR_DMA | MAC_STATS | MAC_PORT_GMII);
        self.io.stall_us(40);
        self.set(reg::MISC_LOCAL_CTL, LOCAL_CTL_IRIX);
        self.wr(reg::DMAC_MODE, ENABLE);
        self.wr(reg::WDMA_MODE, DMA_ALL_ATTNS | ENABLE);
        self.io.stall_us(40);
        self.wr(reg::RDMA_MODE, DMA_ALL_ATTNS | ENABLE);
        self.io.stall_us(40);
        self.wr(reg::RDC_MODE, ENABLE_ATTN);
        self.wr(reg::RBDI_MODE, ENABLE_ATTN);
        self.wr(reg::RDBDI_MODE, 0x12);
        self.wr(reg::MBCF_MODE, ENABLE);
        self.wr(reg::SBDC_MODE, ENABLE_ATTN);
        self.wr(reg::SDC_MODE, ENABLE);
        self.wr(reg::SDI_MODE, ENABLE);
        self.wr(reg::SBDI_MODE, ENABLE_ATTN);
        self.wr(reg::SRS_MODE, ENABLE_ATTN);
        self.wr(reg::SDI_STATS_ENABLE, 0xff_ffff);
        self.wr(reg::SDI_STATS_CTL, 3);
        // the PHY is polled, not auto-polled by the MAC
        self.wr(reg::MAC_STS, MAC_STS_CLEAR);
        self.wr(reg::MI_MODE, MI_MODE_CLOCK);
        self.wr(reg::LED_CTL, 0);
        self.wr(reg::MAC_STS, MAC_STS_CLEAR);
        self.wr(reg::MAC_EVT_ENB, MAC_EVT_LINK);
        Ok(())
    }

    fn read_mac(&mut self) -> Option<[u8; 6]> {
        let (hi, lo) = (self.rd(reg::MAC_ADDR), self.rd(reg::MAC_ADDR + 4));
        let m = [(hi >> 8) as u8, hi as u8, (lo >> 24) as u8, (lo >> 16) as u8, (lo >> 8) as u8, lo as u8];
        (m != [0; 6] && m[0] & 1 == 0).then_some(m)
    }

    /// Reset the chip and the PHY, rebuild the rings, start both engines and unmask the interrupt.
    pub fn init(&mut self) -> Result<(), InitError> {
        self.reset_chip();
        if !self.mac_given {
            self.mac = self.read_mac().ok_or(InitError::NoAddress)?;
        }
        self.chipinit();
        self.blockinit()?;
        self.link = Link { up: false, mbit: 0, full_duplex: true };
        self.std_prod = 0;
        self.rx_ci = 0;
        self.held_n = 0;
        self.tx_prod = 0;
        self.tx_cons = 0;
        self.latched_link = false;
        self.hang_mark = None;

        self.wr(reg::RX_MTU, RECEIVE_MAX_FRAME);
        let m = self.mac;
        let (hi, lo) = (u32::from(m[0]) << 8 | u32::from(m[1]), u32::from_be_bytes([m[2], m[3], m[4], m[5]]));
        for i in 0..4u64 {
            self.wr(reg::MAC_ADDR + 8 * i, hi);
            self.wr(reg::MAC_ADDR + 8 * i + 4, lo);
        }
        self.program_filter();

        // post the receive buffers
        for s in 0..RX_BUFS {
            self.post_rx(s as u8);
        }
        self.wr(reg::MBX_RX_STD_PROD, self.std_prod as u32);

        self.set(reg::TX_MODE, ENABLE);
        self.io.stall_us(100);
        let rx = self.rd(reg::RX_MODE) | RX_MODE_KEEP_VLAN | ENABLE;
        self.wr(reg::RX_MODE, rx);
        self.io.stall_us(10);
        self.wr(reg::MAX_RX_FRAME_LOWAT, 4);
        self.set(reg::MODE_CTL, MODE_STACKUP);
        self.phy_start();
        self.unmask_chip();
        Ok(())
    }

    fn unmask_chip(&mut self) {
        // INTA cleared and unmasked in the PCI part, then the mailbox
        let v = self.io.cfg_read(cfg::MISC_CTL);
        self.io.cfg_write(cfg::MISC_CTL, (v | pci::MISC_INTA_CLEAR) & !pci::MISC_MASK);
        self.wr(reg::MBX_IRQ0, 0);
    }

    /// Put buffer `b` in the next standard ring slot.
    fn post_rx(&mut self, b: u8) {
        let s = self.std_prod;
        let at = STD_RING_AT + s * RX_BD;
        let addr = self.bus(RX_BUFS_AT + b as usize * RX_BUF);
        self.put32(at, 0);
        self.put32(at + 4, addr);
        self.put32(at + 8, (RX_BUF as u32) | (s as u32) << 16);
        self.put32(at + 12, RXBD_END);
        for w in 4..8 {
            self.put32(at + w * 4, 0);
        }
        self.slot_buf[s] = b;
        self.std_prod = (s + 1) % STD_RING;
    }

    /// Mask the interrupt at the chip, from any context.
    pub fn mask(&mut self) {
        self.wr(reg::MBX_IRQ0, 1);
    }

    /// Stop the engines and reset the chip, so that nothing writes into memory a later boot stage uses.
    pub fn halt(&mut self) {
        self.mask();
        for r in [reg::RX_MODE, reg::TX_MODE, reg::MAC_MODE, reg::HCC_MODE, reg::RDMA_MODE, reg::WDMA_MODE, reg::DMAC_MODE] {
            self.wr(r, 0);
        }
        self.wr(reg::MISC_CFG, MISC_CFG_RESET | MISC_CFG_66MHZ);
        self.io.stall_us(1000);
    }

    /// Receive filter: promiscuous mode is a MAC bit; every multicast frame is passed whenever any
    /// multicast interest exists (NDIS drops what the protocols did not ask for), and none otherwise.
    /// Unicast and broadcast frames are always received.
    pub fn set_filter(&mut self, f: u32) {
        self.promisc = f & filter::PROMISCUOUS != 0;
        self.hash_all = f & (filter::PROMISCUOUS | filter::ALL_MULTICAST | filter::MULTICAST) != 0;
        self.program_filter();
    }

    fn program_filter(&mut self) {
        let h = if self.hash_all { 0xffff_ffff } else { 0 };
        for i in 0..4 {
            self.wr(reg::MAR0 + 4 * i, h);
        }
        let mut m = self.rd(reg::RX_MODE) & !RX_MODE_PROMISC;
        if self.promisc {
            m |= RX_MODE_PROMISC;
        }
        self.wr(reg::RX_MODE, m);
    }

    // ---- interrupt ----

    /// Acknowledge and mask the interrupt for the deferred handler. False when the chip is not
    /// interrupting.
    pub fn isr(&mut self) -> bool {
        let s = self.get32(STATUS_AT);
        if s & STATUS_UPDATED == 0 && self.rd(reg::PCISTATE) & pci::STATE_INTR_NOT_ACTIVE != 0 {
            return false;
        }
        self.wr(reg::MBX_IRQ0, 1);
        if s & STATUS_LINK_CHANGED != 0 {
            self.latched_link = true;
        }
        self.put32(STATUS_AT, 0);
        true
    }

    /// Unmask the interrupt, before the indices are read: an update after it interrupts again.
    pub fn unmask(&mut self) {
        self.wr(reg::MBX_IRQ0, 0);
    }

    /// A link change was latched since the last call.
    pub fn take_link_event(&mut self) -> bool {
        core::mem::take(&mut self.latched_link)
    }

    // ---- receive ----

    /// Next good frame, or none. Bad frames are counted and skipped.
    pub fn rx_poll(&mut self) -> Option<Rx> {
        let prod = self.get16(STATUS_AT + 16) as usize % RETURN_RING;
        while self.rx_ci != prod && self.held_n < RX_BUFS {
            let at = RETURN_RING_AT + self.rx_ci * RX_BD;
            self.rx_ci = (self.rx_ci + 1) % RETURN_RING;
            let (len, idx, flags) = (self.get16(at + 8) as usize, self.get16(at + 10) as usize, self.get16(at + 12));
            if idx >= STD_RING {
                self.stats.rx_err += 1;
                continue;
            }
            self.held[self.held_n] = idx as u16;
            self.held_n += 1;
            if flags & RXBD_ERROR != 0 || !(HEADER + FCS..=MAX_FRAME + FCS).contains(&len) {
                self.stats.rx_err += 1;
                continue;
            }
            self.stats.rx_ok += 1;
            let b = self.slot_buf[idx] as usize;
            return Some(Rx { ptr: unsafe { self.blk.va.add(RX_BUFS_AT + b * RX_BUF) }, len: len - FCS });
        }
        None
    }

    /// Hand the polled buffers back, tell the chip how far the return ring has been read, then reap
    /// transmits. Run after `rx_poll`'s frames are done.
    pub fn service(&mut self) -> Service {
        let n = core::mem::take(&mut self.held_n);
        if n > 0 {
            for i in 0..n {
                let b = self.slot_buf[self.held[i] as usize];
                self.post_rx(b);
            }
            self.io.sync();
            self.wr(reg::MBX_RX_STD_PROD, self.std_prod as u32);
        }
        let ci = self.rx_ci as u32;
        self.wr(reg::MBX_RX_CONS0, ci);
        Service { tx_freed: self.tx_reap() }
    }

    // ---- transmit ----

    fn tx_pending(&self) -> usize {
        (self.tx_prod + TX_RING - self.tx_cons) % TX_RING
    }

    /// The next free transmit buffer, to fill and then `tx_commit`.
    pub fn tx_slot(&mut self) -> Option<&mut [u8]> {
        if self.tx_pending() >= TX_SLOTS - 1 {
            return None;
        }
        let b = TX_BUFS_AT + (self.tx_prod % TX_SLOTS) * TX_BUF;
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
        let i = self.tx_prod;
        let b = TX_BUFS_AT + (i % TX_SLOTS) * TX_BUF;
        let len = if len < MIN_FRAME {
            unsafe { core::ptr::write_bytes(self.blk.va.add(b + len), 0, MIN_FRAME - len) };
            MIN_FRAME
        } else {
            len
        };
        let at = TX_RING_AT + i * TX_BD;
        let addr = self.bus(b);
        self.put32(at, 0);
        self.put32(at + 4, addr);
        self.put32(at + 8, (len as u32) << 16 | TXBD_END);
        self.put32(at + 12, 0);
        self.tx_prod = (i + 1) % TX_RING;
        self.io.sync();
        let p = self.tx_prod as u32;
        self.wr(reg::MBX_TX_PROD0, p);
        Ok(())
    }

    /// Free the descriptors the chip has passed.
    fn tx_reap(&mut self) -> u32 {
        let cons = self.get16(STATUS_AT + 18) as usize % TX_RING;
        let mut freed = 0;
        while self.tx_cons != cons && self.tx_cons != self.tx_prod {
            self.tx_cons = (self.tx_cons + 1) % TX_RING;
            self.stats.tx_ok += 1;
            freed += 1;
        }
        freed
    }

    /// True when a transmit has sat unreaped across two checks.
    pub fn check_hang(&mut self) -> bool {
        if self.tx_cons == self.tx_prod {
            self.hang_mark = None;
            return false;
        }
        let stuck = self.hang_mark == Some(self.tx_cons);
        self.hang_mark = Some(self.tx_cons);
        stuck
    }

    /// Abandon what is queued and start over. Returns how many transmits were lost.
    pub fn reset(&mut self) -> Result<usize, InitError> {
        let lost = self.tx_pending();
        self.stats.tx_err += lost as u32;
        self.mask();
        self.init()?;
        Ok(lost)
    }
}

const MI_BUSY: u32 = 0x2000_0000;
const MI_READ: u32 = 0x0800_0000;
const MI_WRITE: u32 = 0x0400_0000;
const MI_READ_FAILED: u32 = 0x1000_0000;
/// The MII clock divisor field IRIX leaves, with auto-polling off.
const MI_MODE_CLOCK: u32 = 0x000c_0000;

#[cfg(test)]
mod tests;
