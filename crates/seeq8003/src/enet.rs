//! The Seeq 8003 behind HPC3's Ethernet DMA: descriptor rings, transmit, receive
//! and the interrupt path. The ring protocol is Linux `sgiseeq`'s (software
//! expectation), the HPC3 side its specification, section 2.4. `Shared::sync` is
//! where a port flushes if the ring block is cached. `isr` only latches; every
//! other call that touches registers runs with the interrupt held off.

use core::ptr::{read_volatile, write_volatile};

use hpc3::Regs;
use mmio::Block as RegBlock;
use hpc3::dma::{BCNT, EOX, EOXP, RX_OWN, TXD, TX_QUEUED, XIE};
use hpc3::enet::{self as hpc, ctrl, pair, reg as hreg, reset, RX, TX};
use crate::{control, frame_gap, reg as sreg, rx_cmd, rx_stat, tx_cmd, tx_stat, SeeqRegs};

pub const RING: usize = 16;
/// One descriptor per 128 bytes so a flush of one never touches a neighbour.
const DESC_STRIDE: usize = 128;
/// Receive and transmit buffers sit 2 KiB apart: none crosses a page.
pub const SLOT: usize = 2048;
/// Receive buffer byte count: a multiple of 8, room for the longest frame
/// plus the 2 pad bytes and the status byte (HPC3 2.4.2.2).
pub const RX_BUF_BYTES: u32 = 1584;
pub const HEADER: usize = 14;
pub const MAX_FRAME: usize = 1514;
/// Shorter frames are padded; the Seeq does not.
pub const MIN_FRAME: usize = 60;

const RX_DESCS: usize = 0;
const TX_DESCS: usize = RING * DESC_STRIDE;
const RX_BUFS: usize = 4096;
const TX_BUFS: usize = RX_BUFS + RING * SLOT;
/// Size of the shared block; its physical address must be page aligned.
pub const SHARED_BYTES: usize = TX_BUFS + RING * SLOT;
const _: () = assert!(TX_DESCS + RING * DESC_STRIDE == RX_BUFS);

/// Descriptor word offsets.
const PBUF: usize = 0;
const CNT: usize = 4;
const NEXT: usize = 8;

pub use ndis_eth::filter;

/// The receive match mode a filter needs. The Seeq has no multicast hash we
/// use: any multicast interest takes all of them and NDIS screens the list.
pub fn rx_mode_for(f: u32) -> u8 {
    if f & filter::PROMISCUOUS != 0 {
        rx_cmd::MATCH_ALL
    } else if f & (filter::MULTICAST | filter::ALL_MULTICAST) != 0 {
        rx_cmd::MATCH_MULTICAST
    } else if f & (filter::DIRECTED | filter::BROADCAST) != 0 {
        rx_cmd::MATCH_BROADCAST
    } else {
        rx_cmd::MATCH_NONE
    }
}

/// The shared block: `va` and `pa` name the same page-aligned memory of
/// `SHARED_BYTES`, physically contiguous, below 4 GiB.
#[derive(Clone, Copy)]
pub struct Block {
    pub va: *mut u8,
    pub pa: u32,
}

pub trait Shared {
    /// Make CPU stores in `[off, off + len)` visible to the HPC3 and drop
    /// stale CPU lines over what the HPC3 wrote. A no-op for uncached memory.
    fn sync(&mut self, off: usize, len: usize);
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    /// The shared block is not page aligned.
    Unaligned,
    /// ch_reset did not clear.
    ResetStuck,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TxError {
    TooLong,
    Full,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub tx_ok: u32,
    pub tx_err: u32,
    pub rx_ok: u32,
    pub rx_err: u32,
    /// Frames lost to a full ring or a Seeq FIFO overflow.
    pub rx_no_buffer: u32,
    pub rx_crc: u32,
    /// Dribble errors.
    pub rx_align: u32,
    /// Collision status reports, counted per interrupt, not per frame.
    pub collisions: u32,
    pub max_collisions: u32,
    pub late_collisions: u32,
    pub underruns: u32,
}

impl From<Stats> for ndis_eth::Counters {
    fn from(s: Stats) -> Self {
        ndis_eth::Counters {
            tx_ok: s.tx_ok,
            tx_err: s.tx_err,
            rx_ok: s.rx_ok,
            rx_err: s.rx_err,
            rx_no_buffer: s.rx_no_buffer,
            rx_align: s.rx_align,
            collisions: s.collisions,
            max_collisions: s.max_collisions,
            late_collisions: s.late_collisions,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Default)]
pub struct Service {
    /// Transmit slots freed.
    pub tx_freed: u32,
}

/// A received frame, still in its ring buffer. Valid until the next
/// [`Nic::service`] recycles it.
#[derive(Clone, Copy, Debug)]
pub struct Rx {
    pub ptr: *const u8,
    pub len: usize,
}

pub struct Nic<B: RegBlock, M: Shared> {
    pub regs: Regs<B>,
    mem: M,
    blk: Block,
    mac: [u8; 6],
    edlc: bool,
    /// Extra inter-packet gap in microseconds; 0 is IRIX's default.
    ipg_us: i32,
    rx_mode: u8,
    /// Next receive descriptor to look at, how many were handed out since the
    /// last recycle, and which one carries the end-of-ring mark.
    rx_next: usize,
    rx_held: usize,
    rx_end: usize,
    tx_new: usize,
    tx_old: usize,
    latched_rx: u32,
    latched_tx: u32,
    hang_mark: Option<usize>,
    pub stats: Stats,
}

fn next(i: usize) -> usize {
    (i + 1) % RING
}

fn prev(i: usize) -> usize {
    (i + RING - 1) % RING
}

impl<B: RegBlock, M: Shared> Nic<B, M> {
    /// # Safety
    /// `blk` must cover `SHARED_BYTES` of memory nothing else uses.
    pub unsafe fn new(regs: Regs<B>, blk: Block, mem: M, mac: [u8; 6]) -> Result<Self, InitError> {
        if blk.pa % 4096 != 0 || (blk.va as usize) % 4096 != 0 {
            return Err(InitError::Unaligned);
        }
        Ok(Nic {
            regs,
            mem,
            blk,
            mac,
            edlc: false,
            ipg_us: 0,
            rx_mode: rx_cmd::MATCH_BROADCAST,
            rx_next: 0,
            rx_held: 0,
            rx_end: RING - 1,
            tx_new: 0,
            tx_old: 0,
            latched_rx: 0,
            latched_tx: 0,
            hang_mark: None,
            stats: Stats::default(),
        })
    }

    /// Set the extra inter-packet gap used by the next `init`.
    pub fn set_gap_us(&mut self, us: i32) {
        self.ipg_us = us;
    }

    pub fn mac(&self) -> [u8; 6] {
        self.mac
    }

    fn rd(&self, off: usize) -> u32 {
        unsafe { read_volatile(self.blk.va.add(off).cast::<u32>()) }
    }

    fn wr(&mut self, off: usize, v: u32) {
        unsafe { write_volatile(self.blk.va.add(off).cast::<u32>(), v) }
    }

    fn pa(&self, off: usize) -> u32 {
        self.blk.pa + off as u32
    }

    fn rx_desc(i: usize) -> usize {
        RX_DESCS + i * DESC_STRIDE
    }

    fn tx_desc(i: usize) -> usize {
        TX_DESCS + i * DESC_STRIDE
    }

    fn rx_buf(i: usize) -> usize {
        RX_BUFS + i * SLOT
    }

    fn tx_buf(i: usize) -> usize {
        TX_BUFS + i * SLOT
    }

    /// Read a descriptor's count word after the device may have written it.
    fn cnt_in(&mut self, desc: usize) -> u32 {
        self.mem.sync(desc, 16);
        self.rd(desc + CNT)
    }

    fn cnt_out(&mut self, desc: usize, v: u32) {
        self.wr(desc + CNT, v);
        self.mem.sync(desc, 16);
    }

    /// Reset the channels and the Seeq, rebuild both rings and start receiving.
    /// The HAL has set GIO_MISC's descriptor-endian bit; counters and mode survive.
    pub fn init(&mut self) -> Result<(), InitError> {
        self.regs.enet_write(RX, pair::PIOCFG, hpc::PIOCFG);
        self.regs.enet_write(RX, pair::DMACFG, hpc::DMACFG);
        self.stop_channels();
        // ch_reset must be 0 before either channel can go active
        self.regs.enet_write(RX, pair::RESET, reset::CH_RESET | reset::CLRINT);
        self.regs.stall_us(20);
        self.regs.enet_write(RX, pair::RESET, 0);
        if self.regs.enet_read(RX, pair::RESET) & reset::CH_RESET != 0 {
            return Err(InitError::ResetStuck);
        }
        // endian is a channel setting: set it with ch_active masked off
        let endian = ctrl::ENDIAN_LITTLE | ctrl::ACTIVE_MASK;
        self.regs.enet_write(RX, hreg::CTRL, endian);
        self.regs.enet_write(TX, hreg::CTRL, endian);
        // the 80C03 reads 0 in the collision counter at register 0; the 8003 does not
        self.edlc = self.regs.seeq_read(sreg::STATION) == 0;

        self.build_rings();

        self.regs.seeq_write(sreg::TX, tx_cmd::BANK0);
        for i in 0..6 {
            self.regs.seeq_write(sreg::STATION + i as u8, self.mac[i]);
        }
        if self.edlc {
            self.regs.seeq_write(sreg::TX, tx_cmd::INT_ALL | tx_cmd::BANK2);
            self.regs.seeq_write(sreg::CONTROL, control::DEFAULT);
            self.regs.seeq_write(sreg::FRAME_GAP, frame_gap(self.ipg_us));
        } else {
            self.regs.seeq_write(sreg::TX, tx_cmd::INT_ALL);
        }
        self.regs.enet_write(RX, hreg::NBDP, self.pa(Self::rx_desc(0)));
        self.regs.enet_write(TX, hreg::NBDP, self.pa(Self::tx_desc(0)));
        self.start_rx();
        Ok(())
    }

    fn stop_channels(&mut self) {
        let off = ctrl::ENDIAN_LITTLE;
        self.regs.enet_write(RX, hreg::CTRL, off);
        self.regs.enet_write(TX, hreg::CTRL, off);
    }

    /// Stop DMA and hold the chip in reset, as the power-on state is.
    pub fn halt(&mut self) {
        self.stop_channels();
        self.regs.enet_write(RX, pair::RESET, reset::CH_RESET | reset::CLRINT);
    }

    fn build_rings(&mut self) {
        for i in 0..RING {
            let (d, b) = (Self::rx_desc(i), Self::rx_buf(i));
            let (pbuf, nxt) = (self.pa(b), self.pa(Self::rx_desc(next(i))));
            self.wr(d + PBUF, pbuf);
            self.wr(d + NEXT, nxt);
            self.wr(d + CNT, RX_OWN | EOXP | XIE | RX_BUF_BYTES | if i == RING - 1 { EOX } else { 0 });
            let (d, b) = (Self::tx_desc(i), Self::tx_buf(i));
            let (pbuf, nxt) = (self.pa(b), self.pa(Self::tx_desc(next(i))));
            self.wr(d + PBUF, pbuf);
            self.wr(d + NEXT, nxt);
            self.wr(d + CNT, EOX | TXD);
        }
        self.mem.sync(0, RX_BUFS);
        self.rx_next = 0;
        self.rx_held = 0;
        self.rx_end = RING - 1;
        self.tx_new = 0;
        self.tx_old = 0;
        self.latched_rx = 0;
        self.latched_tx = 0;
        self.hang_mark = None;
    }

    fn start_rx(&mut self) {
        self.regs.seeq_write(sreg::RX, self.rx_mode | rx_cmd::INT_ALL);
        self.regs.sync();
        self.regs.enet_write(RX, hreg::CTRL, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE);
    }

    /// Change the receive filter. A changed match mode restarts the interface:
    /// the Seeq may misbehave if it changes mid-frame (data sheet, p. 1-6).
    pub fn set_filter(&mut self, f: u32) -> Result<(), InitError> {
        let mode = rx_mode_for(f);
        if mode == self.rx_mode {
            return Ok(());
        }
        self.rx_mode = mode;
        self.init()
    }

    /// Latch the interrupt cause for the deferred handler: clrint drops the
    /// line, and RBO, which the control read clears, is kept.
    pub fn isr(&mut self) -> bool {
        if self.regs.enet_read(RX, pair::RESET) & reset::CLRINT == 0 {
            return false;
        }
        self.regs.enet_write(RX, pair::RESET, reset::CLRINT);
        self.latched_rx |= self.regs.enet_read(RX, hreg::CTRL) & (ctrl::RBO | 0xff);
        self.latched_tx |= self.regs.enet_read(TX, hreg::CTRL) & 0xff;
        true
    }

    /// Next good frame, or none. Bad frames, our own and anything the
    /// HPC3 wrote back inconsistently are counted and skipped.
    pub fn rx_poll(&mut self) -> Option<Rx> {
        while self.rx_held < RING {
            let i = self.rx_next;
            let d = Self::rx_desc(i);
            let cnt = self.cnt_in(d);
            if cnt & RX_OWN != 0 {
                return None;
            }
            self.rx_next = next(i);
            self.rx_held += 1;
            let resid = cnt & BCNT;
            if resid + 3 > RX_BUF_BYTES {
                self.stats.rx_err += 1;
                continue;
            }
            let len = (RX_BUF_BYTES - resid - 3) as usize;
            let b = Self::rx_buf(i);
            self.mem.sync(b, 2 + len + 1);
            let status = unsafe { read_volatile(self.blk.va.add(b + 2 + len)) };
            if status & rx_stat::GOOD == 0 {
                self.rx_error(status);
                continue;
            }
            let frame = unsafe { self.blk.va.add(b + 2) };
            if !(HEADER..=MAX_FRAME).contains(&len) {
                self.stats.rx_err += 1;
                continue;
            }
            // the Seeq hears our own broadcasts
            let src = unsafe { core::slice::from_raw_parts(frame.add(6), 6) };
            if src == self.mac {
                continue;
            }
            self.stats.rx_ok += 1;
            return Some(Rx { ptr: frame, len });
        }
        None
    }

    fn rx_error(&mut self, status: u8) {
        self.stats.rx_err += 1;
        if status & rx_stat::CRC != 0 {
            self.stats.rx_crc += 1;
        }
        if status & rx_stat::DRIBBLE != 0 {
            self.stats.rx_align += 1;
        }
    }

    /// Hand polled buffers back, move the end mark behind them, restart a
    /// stopped channel, then reap transmits. Run after `rx_poll`'s frames are done.
    pub fn service(&mut self) -> Service {
        self.rx_recycle();
        Service { tx_freed: self.tx_reap() }
    }

    fn rx_recycle(&mut self) {
        let rx = core::mem::take(&mut self.latched_rx);
        if rx & (ctrl::RBO | rx_stat::OVERFLOW as u32) != 0 {
            self.stats.rx_no_buffer += 1;
        }
        let held = self.rx_held;
        if held > 0 {
            let rearm = RX_OWN | EOXP | XIE | RX_BUF_BYTES;
            // the new end mark goes in first: the channel must never find a
            // ring with no end
            let end = prev(self.rx_next);
            self.cnt_out(Self::rx_desc(end), rearm | EOX);
            for k in 0..held {
                let i = (self.rx_next + RING - held + k) % RING;
                if i != end {
                    self.cnt_out(Self::rx_desc(i), rearm);
                }
            }
            if end != self.rx_end {
                let d = Self::rx_desc(self.rx_end);
                let c = self.cnt_in(d);
                self.cnt_out(d, c & !EOX);
                self.rx_end = end;
            }
            self.rx_held = 0;
        }
        if self.regs.enet_read(RX, hreg::CTRL) & ctrl::ACTIVE == 0 {
            let d = self.pa(Self::rx_desc(self.rx_next));
            self.regs.enet_write(RX, hreg::NBDP, d);
            self.start_rx();
        }
    }

    fn tx_avail(&self) -> usize {
        (self.tx_old + RING - self.tx_new - 1) % RING
    }

    /// The next free transmit buffer, to fill and then `tx_commit`.
    pub fn tx_slot(&mut self) -> Option<&mut [u8]> {
        if self.tx_avail() == 0 {
            return None;
        }
        let b = Self::tx_buf(self.tx_new);
        Some(unsafe { core::slice::from_raw_parts_mut(self.blk.va.add(b), SLOT) })
    }

    /// Queue the frame of `len` bytes in the slot `tx_slot` gave.
    pub fn tx_commit(&mut self, len: usize) -> Result<(), TxError> {
        if len > MAX_FRAME {
            return Err(TxError::TooLong);
        }
        if self.tx_avail() == 0 {
            return Err(TxError::Full);
        }
        let i = self.tx_new;
        let b = Self::tx_buf(i);
        let len = if len < MIN_FRAME {
            unsafe { core::ptr::write_bytes(self.blk.va.add(b + len), 0, MIN_FRAME - len) };
            MIN_FRAME
        } else {
            len
        };
        self.mem.sync(b, len);
        // the new end goes in before the old one comes off, so the HPC3 sees
        // either a finished chain or a longer one, never a half-built entry
        self.cnt_out(Self::tx_desc(i), len as u32 | TX_QUEUED | EOXP | XIE | EOX);
        if self.tx_old != self.tx_new {
            let p = Self::tx_desc(prev(i));
            let c = self.cnt_in(p);
            self.cnt_out(p, c & !EOX);
        }
        self.tx_new = next(i);
        if self.regs.enet_read(TX, hreg::CTRL) & ctrl::ACTIVE == 0 {
            self.kick_tx();
        }
        Ok(())
    }

    /// Restart the transmit channel at the first descriptor that is queued
    /// and not yet sent. Only safe while the channel is inactive.
    fn kick_tx(&mut self) {
        let mut i = self.tx_old;
        for _ in 0..RING {
            let c = self.cnt_in(Self::tx_desc(i));
            if c & (TX_QUEUED | TXD) == TX_QUEUED | TXD {
                i = next(i);
            } else {
                break;
            }
        }
        if self.cnt_in(Self::tx_desc(i)) & TX_QUEUED != 0 {
            let d = self.pa(Self::tx_desc(i));
            self.regs.enet_write(TX, hreg::NBDP, d);
            self.regs.sync();
            self.regs.enet_write(TX, hreg::CTRL, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE);
        }
    }

    /// Free the buffers the HPC3 has sent, restart a stopped channel on the
    /// first one it did not, and count what the interrupt said went wrong.
    fn tx_reap(&mut self) -> u32 {
        let latched = core::mem::take(&mut self.latched_tx);
        let status = self.regs.enet_read(TX, hreg::CTRL);
        // only what the interrupt latched counts: the status bits in the
        // control register stay set until the next Seeq event
        let seen = latched;
        if seen & tx_stat::TRY16 as u32 != 0 {
            self.stats.tx_err += 1;
            self.stats.max_collisions += 1;
        }
        if seen & tx_stat::UNDERFLOW as u32 != 0 {
            self.stats.tx_err += 1;
            self.stats.underruns += 1;
        }
        if seen & tx_stat::LATE_COLLISION as u32 != 0 {
            self.stats.late_collisions += 1;
        }
        if seen & tx_stat::COLLISION as u32 != 0 {
            self.stats.collisions += 1;
        }
        if self.edlc {
            // 0 then 1 on the count enable clears the Seeq's collision counters; bank 2 is
            // still selected from init, and a transmit command write here would drop its enables
            self.regs.seeq_write(sreg::CONTROL, control::DEFAULT & !control::COLLISION_COUNT);
            self.regs.seeq_write(sreg::CONTROL, control::DEFAULT);
        }
        let mut freed = 0;
        while self.tx_old != self.tx_new {
            let d = Self::tx_desc(self.tx_old);
            let c = self.cnt_in(d);
            if c & TX_QUEUED == 0 {
                break;
            }
            if c & TXD == 0 {
                if status & ctrl::ACTIVE == 0 {
                    let pa = self.pa(d);
                    self.regs.enet_write(TX, hreg::NBDP, pa);
                    self.regs.sync();
                    self.regs.enet_write(TX, hreg::CTRL, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE);
                }
                break;
            }
            self.stats.tx_ok += 1;
            freed += 1;
            self.cnt_out(d, (c & !(TX_QUEUED | XIE)) | EOX);
            self.tx_old = next(self.tx_old);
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
        let lost = (self.tx_new + RING - self.tx_old) % RING;
        self.stats.tx_err += lost as u32;
        self.init()?;
        Ok(lost)
    }
}
