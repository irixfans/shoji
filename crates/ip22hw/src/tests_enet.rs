extern crate std;
use std::boxed::Box;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::vec;
use std::vec::Vec;

use hpc3::*;
use mmio::Block as RegBlock;
use hpc3::dma::{BCNT, EOX, EOXP, RX_OWN, TXD, TX_QUEUED, XIE};
use seeq8003::enet::*;
use hpc3::enet::{self as hpc, ctrl, pair, reg as hreg, reset, RX, TX};
use seeq8003::{control, reg as sreg, rx_cmd, rx_stat, tx_cmd, tx_stat};

const PA: u32 = 0x0100_0000;
const SEEQ: u32 = Layout::ENET.wd;
const CHAN: u32 = Layout::ENET.dma;
const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Ev {
    /// Word write: offset from the HPC3 block, value.
    W32(u32, u32),
    /// Seeq register write: register, value.
    Seeq(u8, u8),
    Sync(usize, usize),
}

type Log = Rc<RefCell<Vec<Ev>>>;

#[repr(C, align(4096))]
struct Mem([u8; SHARED_BYTES]);

struct Cache(Log);

impl Shared for Cache {
    fn sync(&mut self, off: usize, len: usize) {
        self.0.borrow_mut().push(Ev::Sync(off, len));
    }
}

/// An HPC3 Ethernet pair and a Seeq, enough to run the rings: ch_active rules,
/// the interrupt latch, DMA to and from the shared block, the Seeq banks.
struct Fake {
    log: Log,
    mem: *mut u8,
    w: HashMap<u32, u32>,
    int: bool,
    rbo: bool,
    rx_cur: u32,
    tx_cur: u32,
    rx_act: u32,
    tx_act: u32,
    bank: u8,
    station: [u8; 6],
    seeq_ctl: Option<u8>,
    rx_cmd: u8,
    tx_cmd: u8,
    coll0: u8,
    /// Status the HPC3 copies into the control registers' low bits.
    tx_status: u32,
    stuck_reset: bool,
    stalls: u32,
}

impl Fake {
    fn new(mem: *mut u8, log: Log) -> Self {
        let mut f = Fake {
            log, mem, w: HashMap::new(), int: false, rbo: false, rx_cur: 0, tx_cur: 0,
            rx_act: 0, tx_act: 0, bank: 0, station: [0; 6], seeq_ctl: None, rx_cmd: 0,
            tx_cmd: 0, coll0: 0, tx_status: 0, stuck_reset: false, stalls: 0,
        };
        // power-on: both channels in reset
        f.w.insert(CHAN + pair::RESET, reset::CH_RESET);
        f
    }

    fn rd(&self, pa: u32) -> u32 {
        unsafe { (self.mem.add((pa - PA) as usize) as *const u32).read_volatile() }
    }
    fn wr(&mut self, pa: u32, v: u32) {
        unsafe { (self.mem.add((pa - PA) as usize) as *mut u32).write_volatile(v) }
    }
    fn bytes(&self, pa: u32, n: usize) -> Vec<u8> {
        (0..n).map(|i| unsafe { *self.mem.add((pa - PA) as usize + i) }).collect()
    }
    fn put(&mut self, pa: u32, d: &[u8]) {
        for (i, b) in d.iter().enumerate() {
            unsafe { *self.mem.add((pa - PA) as usize + i) = *b };
        }
    }

    fn in_reset(&self) -> bool {
        self.w[&(CHAN + pair::RESET)] & reset::CH_RESET != 0
    }
    fn active(&self, base: u32) -> bool {
        self.w.get(&(CHAN + base + hreg::CTRL)).copied().unwrap_or(0) & ctrl::ACTIVE != 0
    }
    fn set_active(&mut self, base: u32, on: bool) {
        let e = self.w.entry(CHAN + base + hreg::CTRL).or_insert(0);
        *e = (*e & !ctrl::ACTIVE) | if on { ctrl::ACTIVE } else { 0 };
    }
    fn ctrl_word(&self, base: u32) -> u32 {
        self.w.get(&(CHAN + base + hreg::CTRL)).copied().unwrap_or(0)
    }

    /// A frame arrives from the wire into the receive channel. False if the
    /// channel is stopped and the frame is lost.
    fn deliver(&mut self, frame: &[u8], status: u8) -> bool {
        if !self.active(RX) {
            return false;
        }
        let d = self.rx_cur;
        let (pbuf, cnt, nxt) = (self.rd(d), self.rd(d + 4), self.rd(d + 8));
        let size = cnt & BCNT;
        if frame.len() as u32 + 3 > size {
            // longer than the buffer: RBO, the channel stops, nothing is written back
            self.rbo = true;
            self.set_active(RX, false);
            self.int = true;
            return true;
        }
        self.put(pbuf + 2, frame);
        self.put(pbuf + 2 + frame.len() as u32, &[status]);
        // the write-back replaces the low half: residual in, bit 14 out
        self.wr(d + 4, (cnt & 0xffff_0000) | (size - (frame.len() as u32 + 3)));
        if cnt & EOX != 0 {
            self.set_active(RX, false);
        } else {
            self.rx_cur = nxt;
        }
        self.int = true;
        true
    }

    /// Run the transmit channel until it reaches a descriptor marked EOX.
    fn run_tx(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while self.active(TX) {
            let d = self.tx_cur;
            let (pbuf, cnt, nxt) = (self.rd(d), self.rd(d + 4), self.rd(d + 8));
            assert!(cnt & EOXP != 0, "a transmit buffer must end a packet");
            out.push(self.bytes(pbuf, (cnt & BCNT) as usize));
            self.wr(d + 4, (cnt & 0xffff_0000) | TXD);
            if cnt & EOX != 0 {
                self.set_active(TX, false);
            } else {
                self.tx_cur = nxt;
            }
            self.int = true;
        }
        out
    }

    /// The Seeq reports a late collision: the HPC3 stops without marking the packet sent.
    fn tx_abort(&mut self, status: u32) {
        self.set_active(TX, false);
        self.tx_status = status;
        self.int = true;
    }

    fn rx_active_count(&self) -> u32 {
        self.rx_act
    }
}

impl RegBlock for Fake {
    fn read8(&mut self, off: u32) -> u8 {
        assert!(off >= SEEQ && off < SEEQ + 0x20, "8-bit read outside the Seeq: {off:#x}");
        assert!(off & 3 == 0, "Seeq register read at lane +{}: only +0 reaches bits 7:0", off & 3);
        match ((off - SEEQ) / 4) as u8 {
            sreg::STATION if self.bank == 0 => self.coll0,
            sreg::RX => 0x80,
            sreg::TX => 0x88,
            _ => 0,
        }
    }
    fn write8(&mut self, off: u32, v: u8) {
        assert!(off >= SEEQ && off < SEEQ + 0x20, "8-bit write outside the Seeq: {off:#x}");
        assert!(off & 3 == 0, "Seeq register write at lane +{}: only +0 reaches bits 7:0", off & 3);
        let r = ((off - SEEQ) / 4) as u8;
        self.log.borrow_mut().push(Ev::Seeq(r, v));
        match r {
            sreg::RX => self.rx_cmd = v,
            sreg::TX => {
                self.tx_cmd = v;
                self.bank = (v >> 5) & 3;
            }
            0..=5 if self.bank == 0 => self.station[r as usize] = v,
            sreg::CONTROL if self.bank == 2 => self.seeq_ctl = Some(v),
            _ => {}
        }
    }
    fn read32(&mut self, off: u32) -> u32 {
        assert!(!(SEEQ..SEEQ + 0x20).contains(&off), "the Seeq is an 8-bit device: read32 {off:#x}");
        let v = self.w.get(&off).copied().unwrap_or(0);
        if off == CHAN + pair::RESET {
            return (v & !reset::CLRINT) | if self.int { reset::CLRINT } else { 0 };
        }
        if off == CHAN + RX + hreg::CTRL {
            let r = v | if self.rbo { ctrl::RBO } else { 0 } | 0x30;
            self.rbo = false;
            return r;
        }
        if off == CHAN + TX + hreg::CTRL {
            return v | self.tx_status;
        }
        v
    }
    fn write32(&mut self, off: u32, v: u32) {
        assert!(!(SEEQ..SEEQ + 0x20).contains(&off), "the Seeq is an 8-bit device: write32 {off:#x}");
        self.log.borrow_mut().push(Ev::W32(off, v));
        if off == CHAN + pair::RESET {
            let mut keep = v & reset::CH_RESET;
            if self.stuck_reset {
                keep |= reset::CH_RESET;
            }
            if v & reset::CLRINT != 0 {
                self.int = false;
            }
            self.w.insert(off, keep);
            if v & reset::CH_RESET != 0 {
                self.set_active(RX, false);
                self.set_active(TX, false);
            }
            return;
        }
        if off == CHAN + RX + hreg::NBDP {
            self.rx_cur = v;
        }
        if off == CHAN + TX + hreg::NBDP {
            self.tx_cur = v;
        }
        if off == CHAN + RX + hreg::CTRL || off == CHAN + TX + hreg::CTRL {
            let base = off - CHAN - hreg::CTRL;
            let was = self.active(base);
            // HPC3 3.2: ch_active takes the written value only while ch_active_mask
            // is 0 and ch_reset is clear; the mask bit is write-only
            let take = v & ctrl::ACTIVE_MASK == 0 && !self.in_reset();
            let active = if take { v & ctrl::ACTIVE != 0 } else { was };
            if active && !was {
                assert!(v & ctrl::ENDIAN_LITTLE != 0, "channel started big-endian on a little-endian CPU");
                if base == RX { self.rx_act += 1 } else { self.tx_act += 1 }
            }
            self.w.insert(off, (v & !(ctrl::ACTIVE | ctrl::ACTIVE_MASK)) | if active { ctrl::ACTIVE } else { 0 });
            return;
        }
        self.w.insert(off, v);
    }
    fn sync(&mut self) {}
    fn stall_us(&mut self, _: u32) {
        self.stalls += 1;
    }
}

struct Rig {
    nic: Nic<Fake, Cache>,
    log: Log,
    _mem: Box<Mem>,
}

fn rig_with(edlc: bool, setup: impl FnOnce(&mut Fake)) -> Rig {
    let mut mem = Box::new(Mem([0; SHARED_BYTES]));
    let log: Log = Default::default();
    let mut f = Fake::new(mem.0.as_mut_ptr(), log.clone());
    f.coll0 = if edlc { 0 } else { 7 };
    setup(&mut f);
    let blk = Block { va: mem.0.as_mut_ptr(), pa: PA };
    let nic = unsafe { Nic::new(Regs::new(f, Layout::ENET), blk, Cache(log.clone()), MAC) }.unwrap();
    Rig { nic, log, _mem: mem }
}

fn rig() -> Rig {
    let mut r = rig_with(true, |_| {});
    r.nic.init().unwrap();
    r
}

fn frame(src: [u8; 6], len: usize) -> Vec<u8> {
    let mut f = vec![0u8; len];
    f[..6].copy_from_slice(&[0xff; 6]);
    f[6..12].copy_from_slice(&src);
    for (i, b) in f.iter_mut().enumerate().skip(12) {
        *b = i as u8;
    }
    f
}

const PEER: [u8; 6] = [0x02, 0, 0, 0, 0, 1];
const GOOD: u8 = rx_stat::GOOD | rx_stat::END;

fn rx_desc(i: usize) -> u32 {
    PA + (i * 128) as u32
}
fn tx_desc(i: usize) -> u32 {
    PA + (RING * 128 + i * 128) as u32
}

fn recv(r: &mut Rig) -> Option<Vec<u8>> {
    r.nic.rx_poll().map(|x| unsafe { core::slice::from_raw_parts(x.ptr, x.len).to_vec() })
}

fn send(r: &mut Rig, data: &[u8]) -> Result<(), TxError> {
    let s = r.nic.tx_slot().ok_or(TxError::Full)?;
    s[..data.len()].copy_from_slice(data);
    r.nic.tx_commit(data.len())
}

// ---- init ----

#[test]
fn init_resets_before_activating_and_sets_endian_masked() {
    let r = rig();
    let log = r.log.borrow();
    let w32: Vec<(u32, u32)> =
        log.iter().filter_map(|e| if let Ev::W32(o, v) = e { Some((*o - CHAN, *v)) } else { None }).collect();
    let pulse = w32.iter().position(|&w| w == (pair::RESET, reset::CH_RESET | reset::CLRINT)).unwrap();
    assert_eq!(w32[pulse + 1], (pair::RESET, 0));
    let first_active = w32.iter().position(|&(o, v)| (o == RX + hreg::CTRL || o == TX + hreg::CTRL) && v & ctrl::ACTIVE != 0);
    assert!(first_active.unwrap() > pulse + 1);
    // endian lands with the mask set, before any start
    let endian = ctrl::ENDIAN_LITTLE | ctrl::ACTIVE_MASK;
    assert!(w32.iter().take(first_active.unwrap()).any(|&w| w == (RX + hreg::CTRL, endian)));
    assert!(w32.iter().take(first_active.unwrap()).any(|&w| w == (TX + hreg::CTRL, endian)));
    // the start is endian plus active with the mask clear
    assert_eq!(w32[first_active.unwrap()], (RX + hreg::CTRL, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE));
    drop(log);
    assert!(r.nic.regs.b.active(RX));
    assert!(!r.nic.regs.b.active(TX));
    assert_eq!(r.nic.regs.b.w[&(CHAN + pair::PIOCFG)], hpc::PIOCFG);
    assert_eq!(r.nic.regs.b.w[&(CHAN + pair::DMACFG)], hpc::DMACFG);
}

#[test]
fn init_programs_station_address_through_bank_zero_at_lane_zero() {
    let r = rig();
    assert_eq!(r.nic.regs.b.station, MAC);
    // the fake panics on any byte access off lane +0, so reaching here shows the lane
    let log = r.log.borrow();
    let bank0 = log.iter().position(|e| *e == Ev::Seeq(sreg::TX, tx_cmd::BANK0)).unwrap();
    let addr: Vec<_> = (0..6).map(|i| Ev::Seeq(sreg::STATION + i, MAC[i as usize])).collect();
    assert_eq!(&log[bank0 + 1..bank0 + 7], &addr[..]);
}

#[test]
#[should_panic(expected = "lane +3")]
fn the_fake_rejects_the_big_endian_lane() {
    let mut f = Fake::new(Box::leak(Box::new(Mem([0; SHARED_BYTES]))).0.as_mut_ptr(), Default::default());
    f.write8(SEEQ + 3, 0);
}

#[test]
fn init_enables_interrupts_and_the_80c03_control_register() {
    let r = rig();
    let b = &r.nic.regs.b;
    assert_eq!(b.tx_cmd, tx_cmd::INT_ALL | tx_cmd::BANK2);
    assert_eq!(b.seeq_ctl, Some(control::DEFAULT));
    assert_eq!(b.rx_cmd, rx_cmd::MATCH_BROADCAST | rx_cmd::INT_ALL);
}

#[test]
fn the_control_byte_is_the_one_irix_loads() {
    assert_eq!(control::DEFAULT, 0x37);
    assert_eq!(control::DEFAULT | control::MULTICAST_HASH, 0x3f);
}

#[test]
fn the_frame_gap_follows_the_irix_formula() {
    use seeq8003::frame_gap;
    assert_eq!(frame_gap(0), 0);
    assert_eq!(frame_gap(-5), 0);
    // g = (10 * 1 + 8) / 16 = 1; (-1 << 4) & 0xff
    assert_eq!(frame_gap(1), 0xf0);
    // g = (10 * 8 + 8) / 16 = 5
    assert_eq!(frame_gap(8), 0xb0);
    // 24 is the tunable's top and gives exactly 15; larger values clamp there
    assert_eq!(frame_gap(24), 0x10);
    assert_eq!(frame_gap(1000), 0x10);
}

#[test]
fn init_writes_the_gap_for_the_configured_delay() {
    let mut r = rig_with(true, |_| {});
    r.nic.set_gap_us(8);
    r.nic.init().unwrap();
    let log = r.log.borrow();
    assert!(log.contains(&Ev::Seeq(sreg::FRAME_GAP, 0xb0)));
}

#[test]
fn init_on_an_8003_skips_the_control_register() {
    let mut r = rig_with(false, |_| {});
    r.nic.init().unwrap();
    assert_eq!(r.nic.regs.b.tx_cmd, tx_cmd::INT_ALL);
    assert_eq!(r.nic.regs.b.seeq_ctl, None);
}

#[test]
fn init_builds_both_rings() {
    let r = rig();
    let f = &r.nic.regs.b;
    for i in 0..RING {
        let d = rx_desc(i);
        assert_eq!(f.rd(d), PA + 4096 + (i * SLOT) as u32, "rx buffer {i}");
        assert_eq!(f.rd(d + 8), rx_desc((i + 1) % RING), "rx link {i}");
        let end = if i == RING - 1 { EOX } else { 0 };
        assert_eq!(f.rd(d + 4), RX_OWN | EOXP | XIE | RX_BUF_BYTES | end, "rx count {i}");
        let t = tx_desc(i);
        assert_eq!(f.rd(t), PA + 4096 + (RING * SLOT) as u32 + (i * SLOT) as u32, "tx buffer {i}");
        assert_eq!(f.rd(t + 8), tx_desc((i + 1) % RING), "tx link {i}");
        assert_eq!(f.rd(t + 4), EOX | TXD, "tx count {i}");
    }
    assert_eq!(f.w[&(CHAN + RX + hreg::NBDP)], rx_desc(0));
    // receive buffers are multiples of 8, room for the longest frame, pad and status
    assert_eq!(RX_BUF_BYTES % 8, 0);
    assert!(RX_BUF_BYTES as usize >= 2 + MAX_FRAME + 1);
    // no buffer crosses a page
    for i in 0..RING {
        let a = 4096 + i * SLOT;
        assert_eq!(a / 4096, (a + RX_BUF_BYTES as usize - 1) / 4096);
    }
}

#[test]
fn init_stops_on_a_sticky_reset_and_on_a_misaligned_block() {
    let mut r = rig_with(true, |f| f.stuck_reset = true);
    assert_eq!(r.nic.init(), Err(InitError::ResetStuck));
    let mut mem = Box::new(Mem([0; SHARED_BYTES]));
    let f = Fake::new(mem.0.as_mut_ptr(), Default::default());
    let blk = Block { va: mem.0.as_mut_ptr(), pa: PA + 8 };
    assert!(matches!(
        unsafe { Nic::new(Regs::new(f, Layout::ENET), blk, Cache(Default::default()), MAC) },
        Err(InitError::Unaligned)
    ));
}

#[test]
fn halt_stops_dma_and_holds_reset() {
    let mut r = rig();
    r.nic.halt();
    let f = &r.nic.regs.b;
    assert!(!f.active(RX) && !f.active(TX));
    assert!(f.in_reset());
}

// ---- receive ----

#[test]
fn receive_parses_pad_frame_and_status() {
    let mut r = rig();
    let fr = frame(PEER, 64);
    assert!(r.nic.regs.b.deliver(&fr, GOOD));
    let x = r.nic.rx_poll().unwrap();
    // the frame starts 2 bytes into the buffer; the status byte follows it
    assert_eq!(x.ptr as usize, r._mem.0.as_ptr() as usize + 4096 + 2);
    assert_eq!(x.len, 64);
    assert_eq!(unsafe { core::slice::from_raw_parts(x.ptr, x.len) }, &fr[..]);
    assert_eq!(r.nic.stats.rx_ok, 1);
    assert!(r.nic.rx_poll().is_none());
}

#[test]
fn receive_length_comes_from_the_residual() {
    let mut r = rig();
    for len in [14usize, 60, 61, 1514] {
        assert!(r.nic.regs.b.deliver(&frame(PEER, len), GOOD));
        assert_eq!(recv(&mut r).unwrap().len(), len);
        r.nic.service();
    }
}

#[test]
fn receive_skips_bad_status_own_frames_and_a_corrupt_residual() {
    let mut r = rig();
    r.nic.regs.b.deliver(&frame(PEER, 64), rx_stat::CRC | rx_stat::END);
    r.nic.regs.b.deliver(&frame(PEER, 64), rx_stat::DRIBBLE | rx_stat::END);
    r.nic.regs.b.deliver(&frame(MAC, 64), GOOD);
    r.nic.regs.b.deliver(&frame(PEER, 70), GOOD);
    // a write-back no frame could produce: more residual than the buffer
    r.nic.regs.b.wr(rx_desc(4) + 4, 1700);
    r.nic.regs.b.rx_cur = rx_desc(5);
    r.nic.regs.b.deliver(&frame(PEER, 80), GOOD);
    assert_eq!(recv(&mut r).unwrap().len(), 70);
    assert_eq!(recv(&mut r).unwrap().len(), 80);
    assert!(recv(&mut r).is_none());
    let s = r.nic.stats;
    assert_eq!((s.rx_ok, s.rx_err, s.rx_crc, s.rx_align), (2, 3, 1, 1));
}

#[test]
fn a_full_ring_stops_at_the_end_mark_and_recycle_restarts_it() {
    let mut r = rig();
    for _ in 0..RING {
        assert!(r.nic.regs.b.deliver(&frame(PEER, 64), GOOD));
    }
    assert!(!r.nic.regs.b.active(RX), "stops at the descriptor marked EOX");
    assert!(!r.nic.regs.b.deliver(&frame(PEER, 64), GOOD), "a frame meeting a stopped channel is lost");
    let mut n = 0;
    while recv(&mut r).is_some() {
        n += 1;
    }
    assert_eq!(n, RING);
    r.nic.service();
    let f = &r.nic.regs.b;
    assert!(f.active(RX));
    assert_eq!(f.rx_active_count(), 2);
    assert_eq!(f.w[&(CHAN + RX + hreg::NBDP)], rx_desc(0));
    // every buffer is the HPC3's again, and exactly one carries the end mark
    let ends: Vec<_> = (0..RING).filter(|&i| f.rd(rx_desc(i) + 4) & EOX != 0).collect();
    assert_eq!(ends, [RING - 1]);
    assert!((0..RING).all(|i| f.rd(rx_desc(i) + 4) & RX_OWN != 0));
}

#[test]
fn recycle_moves_the_end_mark_behind_the_polled_buffers() {
    let mut r = rig();
    for _ in 0..3 {
        r.nic.regs.b.deliver(&frame(PEER, 64), GOOD);
    }
    for _ in 0..3 {
        assert!(recv(&mut r).is_some());
    }
    r.nic.service();
    let f = &r.nic.regs.b;
    let ends: Vec<_> = (0..RING).filter(|&i| f.rd(rx_desc(i) + 4) & EOX != 0).collect();
    assert_eq!(ends, [2]);
    assert!((0..3).all(|i| f.rd(rx_desc(i) + 4) & RX_OWN != 0));
    assert_eq!(f.rx_active_count(), 1, "still running: no restart");
}

#[test]
fn a_held_frame_is_not_overwritten_until_service() {
    let mut r = rig();
    r.nic.regs.b.deliver(&frame(PEER, 64), GOOD);
    let x = r.nic.rx_poll().unwrap();
    let before = unsafe { core::slice::from_raw_parts(x.ptr, x.len).to_vec() };
    r.nic.regs.b.deliver(&frame(PEER, 70), GOOD);
    assert_eq!(unsafe { core::slice::from_raw_parts(x.ptr, x.len) }, &before[..]);
}

#[test]
fn an_oversize_frame_stops_the_channel_and_service_restarts_it() {
    let mut r = rig();
    r.nic.regs.b.deliver(&frame(PEER, 1582), GOOD); // 1582 + 3 > 1584
    assert!(!r.nic.regs.b.active(RX));
    assert!(r.nic.isr());
    assert!(recv(&mut r).is_none());
    r.nic.service();
    assert_eq!(r.nic.stats.rx_no_buffer, 1);
    assert!(r.nic.regs.b.active(RX));
    assert_eq!(r.nic.regs.b.w[&(CHAN + RX + hreg::NBDP)], rx_desc(0));
    assert!(r.nic.regs.b.deliver(&frame(PEER, 64), GOOD));
    assert_eq!(recv(&mut r).unwrap().len(), 64);
}

// ---- transmit ----

#[test]
fn transmit_queues_a_descriptor_and_starts_the_channel() {
    let mut r = rig();
    let fr = frame(PEER, 100);
    send(&mut r, &fr).unwrap();
    let f = &r.nic.regs.b;
    assert_eq!(f.rd(tx_desc(0) + 4), 100 | TX_QUEUED | EOXP | XIE | EOX);
    assert!(f.active(TX));
    assert_eq!(f.w[&(CHAN + TX + hreg::NBDP)], tx_desc(0));
    assert_eq!(f.ctrl_word(TX) & ctrl::ENDIAN_LITTLE, ctrl::ENDIAN_LITTLE);
    let sent = r.nic.regs.b.run_tx();
    assert_eq!(sent, [fr]);
}

#[test]
fn transmit_pads_short_frames_with_zeros() {
    let mut r = rig();
    r.nic.tx_slot().unwrap().fill(0xaa);
    send(&mut r, &frame(PEER, 20)).unwrap();
    let sent = r.nic.regs.b.run_tx();
    assert_eq!(sent[0].len(), MIN_FRAME);
    assert_eq!(&sent[0][..20], &frame(PEER, 20)[..]);
    assert!(sent[0][20..].iter().all(|&b| b == 0));
}

#[test]
fn transmit_flushes_the_buffer_then_the_descriptor_before_starting() {
    let mut r = rig();
    r.log.borrow_mut().clear();
    send(&mut r, &frame(PEER, 100)).unwrap();
    let log = r.log.borrow();
    let tx_buf = 4096 + RING * SLOT;
    let buf = log.iter().position(|e| *e == Ev::Sync(tx_buf, 100)).unwrap();
    let desc = log.iter().position(|e| *e == Ev::Sync(RING * 128, 16)).unwrap();
    let start = log.iter().position(|e| *e == Ev::W32(CHAN + TX + hreg::CTRL, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE)).unwrap();
    assert!(buf < desc && desc < start);
}

#[test]
fn a_second_frame_extends_the_running_chain() {
    let mut r = rig();
    send(&mut r, &frame(PEER, 100)).unwrap();
    send(&mut r, &frame(PEER, 101)).unwrap();
    let f = &r.nic.regs.b;
    assert_eq!(f.rd(tx_desc(0) + 4) & EOX, 0, "the old end comes off");
    assert_eq!(f.rd(tx_desc(1) + 4) & EOX, EOX);
    assert_eq!(f.tx_act, 1, "the channel was already running");
    let sent = r.nic.regs.b.run_tx();
    assert_eq!(sent.iter().map(Vec::len).collect::<Vec<_>>(), [100, 101]);
}

#[test]
fn service_reaps_sent_frames() {
    let mut r = rig();
    send(&mut r, &frame(PEER, 100)).unwrap();
    r.nic.regs.b.run_tx();
    assert!(r.nic.isr());
    let s = r.nic.service();
    assert_eq!(s.tx_freed, 1);
    assert_eq!(r.nic.stats.tx_ok, 1);
    let c = r.nic.regs.b.rd(tx_desc(0) + 4);
    assert_eq!(c & (TX_QUEUED | XIE), 0);
    assert_eq!(c & EOX, EOX);
    assert_eq!(r.nic.service().tx_freed, 0);
}

#[test]
fn the_transmit_ring_holds_one_less_than_its_size() {
    let mut r = rig();
    for _ in 0..RING - 1 {
        send(&mut r, &frame(PEER, 64)).unwrap();
    }
    assert_eq!(send(&mut r, &frame(PEER, 64)), Err(TxError::Full));
    assert!(r.nic.tx_slot().is_none());
    assert_eq!(r.nic.regs.b.run_tx().len(), RING - 1);
    r.nic.isr();
    assert_eq!(r.nic.service().tx_freed as usize, RING - 1);
    send(&mut r, &frame(PEER, 64)).unwrap();
    assert_eq!(r.nic.regs.b.rd(tx_desc(RING - 1) + 4) & EOX, EOX);
    assert!(r.nic.regs.b.active(TX), "restarted for the wrapped slot");
}

#[test]
fn an_oversize_frame_is_refused() {
    let mut r = rig();
    r.nic.tx_slot().unwrap();
    assert_eq!(r.nic.tx_commit(MAX_FRAME + 1), Err(TxError::TooLong));
    assert!(send(&mut r, &frame(PEER, MAX_FRAME)).is_ok());
}

#[test]
fn a_channel_that_stopped_on_a_collision_restarts_at_the_unsent_frame() {
    let mut r = rig();
    send(&mut r, &frame(PEER, 100)).unwrap();
    send(&mut r, &frame(PEER, 101)).unwrap();
    r.nic.regs.b.tx_abort(tx_stat::LATE_COLLISION as u32);
    assert!(r.nic.isr());
    r.nic.service();
    assert_eq!(r.nic.stats.late_collisions, 1);
    assert!(r.nic.regs.b.active(TX));
    assert_eq!(r.nic.regs.b.w[&(CHAN + TX + hreg::NBDP)], tx_desc(0));
    r.nic.regs.b.tx_status = 0;
    let sent = r.nic.regs.b.run_tx();
    assert_eq!(sent.len(), 2);
}

// ---- interrupts ----

#[test]
fn the_isr_ignores_an_interrupt_that_is_not_ours() {
    let mut r = rig();
    r.log.borrow_mut().clear();
    assert!(!r.nic.isr());
    assert!(r.log.borrow().is_empty(), "no write when nothing is pending");
}

#[test]
fn the_isr_clears_the_line_with_clrint_and_does_not_need_a_control_read_for_it() {
    let mut r = rig();
    r.nic.regs.b.deliver(&frame(PEER, 64), GOOD);
    assert!(r.nic.regs.b.int);
    r.log.borrow_mut().clear();
    assert!(r.nic.isr());
    assert!(!r.nic.regs.b.int);
    let log = r.log.borrow();
    assert_eq!(log[0], Ev::W32(CHAN + pair::RESET, reset::CLRINT));
    assert!(!r.nic.isr());
}

#[test]
fn the_isr_keeps_rbo_which_a_control_read_would_lose() {
    let mut r = rig();
    r.nic.regs.b.deliver(&frame(PEER, 1582), GOOD);
    assert!(r.nic.isr());
    assert!(!r.nic.regs.b.rbo, "the isr's read cleared it");
    r.nic.service();
    assert_eq!(r.nic.stats.rx_no_buffer, 1);
    r.nic.service();
    assert_eq!(r.nic.stats.rx_no_buffer, 1, "counted once");
}

#[test]
fn transmit_errors_are_counted_once_from_the_latched_status() {
    let mut r = rig();
    send(&mut r, &frame(PEER, 64)).unwrap();
    r.nic.regs.b.tx_abort((tx_stat::TRY16 | tx_stat::COLLISION | tx_stat::UNDERFLOW) as u32);
    r.nic.isr();
    r.nic.service();
    r.nic.service();
    let s = r.nic.stats;
    assert_eq!((s.tx_err, s.max_collisions, s.underruns, s.collisions), (2, 1, 1, 1));
}

#[test]
fn service_clears_the_80c03_collision_counters() {
    let mut r = rig();
    r.log.borrow_mut().clear();
    r.nic.service();
    let log = r.log.borrow();
    let w: Vec<_> = log.iter().filter_map(|e| if let Ev::Seeq(r, v) = e { Some((*r, *v)) } else { None }).collect();
    assert_eq!(
        w,
        [
            (sreg::CONTROL, control::DEFAULT & !control::COLLISION_COUNT),
            (sreg::CONTROL, control::DEFAULT)
        ]
    );
}

// ---- filter, reset, hang ----

#[test]
fn the_filter_picks_the_match_mode() {
    use filter::*;
    assert_eq!(rx_mode_for(0), rx_cmd::MATCH_NONE);
    assert_eq!(rx_mode_for(DIRECTED), rx_cmd::MATCH_BROADCAST);
    assert_eq!(rx_mode_for(DIRECTED | BROADCAST), rx_cmd::MATCH_BROADCAST);
    assert_eq!(rx_mode_for(DIRECTED | BROADCAST | MULTICAST), rx_cmd::MATCH_MULTICAST);
    assert_eq!(rx_mode_for(ALL_MULTICAST), rx_cmd::MATCH_MULTICAST);
    assert_eq!(rx_mode_for(DIRECTED | PROMISCUOUS), rx_cmd::MATCH_ALL);
}

#[test]
fn a_changed_filter_restarts_the_interface_and_the_same_one_does_not() {
    let mut r = rig();
    r.log.borrow_mut().clear();
    r.nic.set_filter(filter::DIRECTED | filter::BROADCAST).unwrap();
    assert!(r.log.borrow().is_empty());
    r.nic.set_filter(filter::DIRECTED | filter::BROADCAST | filter::MULTICAST).unwrap();
    assert_eq!(r.nic.regs.b.rx_cmd, rx_cmd::MATCH_MULTICAST | rx_cmd::INT_ALL);
    assert!(r.nic.regs.b.active(RX));
    // the restart kept the filter for the next one
    r.nic.reset().unwrap();
    assert_eq!(r.nic.regs.b.rx_cmd, rx_cmd::MATCH_MULTICAST | rx_cmd::INT_ALL);
}

#[test]
fn reset_drops_queued_frames_and_rebuilds() {
    let mut r = rig();
    send(&mut r, &frame(PEER, 64)).unwrap();
    send(&mut r, &frame(PEER, 64)).unwrap();
    assert_eq!(r.nic.reset(), Ok(2));
    assert_eq!(r.nic.stats.tx_err, 2);
    assert!(!r.nic.regs.b.active(TX));
    assert!(r.nic.regs.b.active(RX));
    assert!(r.nic.tx_slot().is_some());
    assert_eq!(r.nic.regs.b.rd(tx_desc(0) + 4), EOX | TXD);
}

#[test]
fn hang_needs_the_same_frame_stuck_across_two_checks() {
    let mut r = rig();
    assert!(!r.nic.check_hang());
    send(&mut r, &frame(PEER, 64)).unwrap();
    assert!(!r.nic.check_hang());
    assert!(r.nic.check_hang());
    r.nic.regs.b.run_tx();
    r.nic.isr();
    r.nic.service();
    assert!(!r.nic.check_hang());
    send(&mut r, &frame(PEER, 64)).unwrap();
    assert!(!r.nic.check_hang(), "a new frame starts the count again");
}
