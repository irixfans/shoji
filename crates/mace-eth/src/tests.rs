extern crate std;
use std::collections::{BTreeMap, VecDeque};
use std::vec;
use std::vec::Vec;

use super::*;

const BAR: u64 = 0x1f28_0000;
const BUS: u32 = 0x0010_0000;
const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x01, 0x02, 0x03];

/// A software MAC-110 that follows the specification's Ethernet chapter (table and page numbers
/// in the crate's source), so these tests show the driver keeps to that protocol, not that the
/// chip does.
struct Fake {
    regs: BTreeMap<u64, u64>,
    writes: Vec<(u64, u64)>,
    va: *mut u8,
    fifo: VecDeque<u32>,
    tx_read: usize,
    sent: Vec<Vec<u8>>,
    mii: BTreeMap<u8, u16>,
    mii_out: u64,
}

impl Fake {
    fn host(&self, bus: u64) -> *mut u8 {
        unsafe { self.va.add((bus - BUS as u64) as usize) }
    }

    fn be32_at(&self, bus: u64) -> u32 {
        u32::from_be(unsafe { (self.host(bus) as *const u32).read_unaligned() })
    }

    fn reg(&self, r: u64) -> u64 {
        self.regs.get(&r).copied().unwrap_or(0)
    }

    /// A frame arriving from the wire; false when the chip has no cluster for it.
    fn deliver(&mut self, frame: &[u8], flags: u32, valid: bool) -> bool {
        let Some(addr) = self.fifo.pop_front() else { return false };
        let st = (frame.len() as u32 + 4) | flags;
        let p = self.host(addr as u64);
        unsafe {
            (p as *mut u32).write(if valid { RXST_VALID } else { 0 }.to_be());
            (p.add(4) as *mut u32).write(st.to_be());
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p.add(RX_FRAME_AT), frame.len());
        }
        *self.regs.entry(reg::INT_STATUS).or_default() |= isr::RX_THRESHOLD as u64;
        true
    }

    /// The chip reads entries up to the new write pointer and writes each one's status vector back.
    fn transmit_to(&mut self, wptr: usize) {
        let ring = self.reg(reg::TX_RING_BASE);
        while self.tx_read != wptr {
            let e = ring + (self.tx_read * 128) as u64;
            let cmd = self.be32_at(e + 4);
            assert_eq!(self.be32_at(e), 0, "bits 63:28 are zero");
            assert_eq!(cmd & 0x0400_0000 | cmd & 0x0800_0000, 0, "one concatenation pointer only");
            assert!(cmd & TXCMD_PTR1 != 0 && cmd & TXCMD_INT != 0);
            let n = (cmd & 0xffff) as usize + 1;
            let off = (cmd >> 16 & 0x7f) as u64;
            assert!(off >= 8 && off % 8 == 0 && off + 8 == 128, "inline data ends on the entry's end");
            let (pl, pa) = (self.be32_at(e + 8), self.be32_at(e + 12));
            assert_eq!(pa % 8, 0, "pointers are 8-byte aligned");
            let rest = (pl & 0xffff) as usize + 1;
            assert_eq!(rest + 8, n, "inline bytes and pointer cover the frame");
            assert_eq!(pa as u64 / 4096, (pa as u64 + rest as u64 - 1) / 4096, "a buffer stays inside its 4 KiB page");
            let mut f = unsafe { core::slice::from_raw_parts(self.host(e + off), 8) }.to_vec();
            f.extend_from_slice(unsafe { core::slice::from_raw_parts(self.host(pa as u64), rest) });
            self.sent.push(f);
            let p = self.host(e);
            unsafe {
                (p as *mut u32).write((TXST_DONE).to_be());
                (p.add(4) as *mut u32).write((TXST_OK | n as u32).to_be());
            }
            self.tx_read = (self.tx_read + 1) % 64;
        }
        *self.regs.entry(reg::INT_STATUS).or_default() |= (isr::TX_SENT | isr::TX_EMPTY) as u64;
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 8, "the Ethernet registers are doublewords");
        let r = pa - BAR;
        let v = match r {
            reg::PHY_DATA => self.mii_out,
            _ => self.reg(r),
        };
        rule::wire64(v)
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 8);
        let (r, v) = (pa - BAR, rule::wire64(v));
        self.writes.push((r, v));
        match r {
            reg::INT_STATUS => {
                let c = self.reg(r) & !v;
                self.regs.insert(r, c);
            }
            reg::MAC_CONTROL => {
                if v & mac::RESET != 0 {
                    self.fifo.clear();
                    self.tx_read = 0;
                }
                self.regs.insert(r, v);
            }
            reg::RX_FIFO_DATA => {
                assert!(self.fifo.len() < 16, "the FIFO holds 16 clusters");
                self.fifo.push_back(v as u32 & !0xfff);
            }
            reg::TX_RING_PTR => {
                self.regs.insert(r, v);
                self.transmit_to(v as usize);
            }
            reg::PHY_READ_START => {
                let a = self.reg(reg::PHY_ADDRESS);
                let (phy, rg) = ((a >> 5 & 0x1f) as u8, (a & 0x1f) as u8);
                self.mii_out = if phy == 1 { self.mii.get(&rg).copied().unwrap_or(0) as u64 } else { 0xffff };
            }
            reg::PHY_DATA => {
                let a = self.reg(reg::PHY_ADDRESS);
                if a >> 5 & 0x1f == 1 {
                    self.mii.insert((a & 0x1f) as u8, v as u16);
                }
            }
            _ => {
                self.regs.insert(r, v);
            }
        }
    }

    fn sync(&mut self) {}
}

impl Bus for Fake {
    fn stall_us(&mut self, _: u32) {}
}

struct Rig {
    nic: Nic<Fake>,
    _mem: Vec<u8>,
}

fn rig_unstarted() -> Rig {
    let mut mem = vec![0u8; SHARED_BYTES + SHARED_ALIGN];
    let skew = (SHARED_ALIGN - mem.as_ptr() as usize % SHARED_ALIGN) % SHARED_ALIGN;
    let va = unsafe { mem.as_mut_ptr().add(skew) };
    let mut mii = BTreeMap::new();
    mii.insert(2, 0x20u16);
    mii.insert(1, 0x786d);
    mii.insert(4, 0x01e1);
    mii.insert(5, 0x41e1);
    let fake = Fake { regs: BTreeMap::new(), writes: Vec::new(), va, fifo: VecDeque::new(), tx_read: 0, sent: Vec::new(), mii, mii_out: 0 };
    let nic = unsafe { Nic::new(fake, BAR, Block { va, bus: BUS }, MAC).unwrap() };
    Rig { nic, _mem: mem }
}

fn rig() -> Rig {
    let mut r = rig_unstarted();
    r.nic.init().unwrap();
    r
}

fn frame(n: usize, tag: u8) -> Vec<u8> {
    let mut f = vec![tag; n];
    f[..6].copy_from_slice(&MAC);
    f[6..12].copy_from_slice(&[0x08, 0, 0x69, 0xaa, 0xbb, tag]);
    f[12..14].copy_from_slice(&[0x08, 0x00]);
    f
}

fn drain(r: &mut Rig) -> Vec<Vec<u8>> {
    let mut out = vec![];
    while let Some(rx) = r.nic.rx_poll() {
        out.push(unsafe { core::slice::from_raw_parts(rx.ptr, rx.len) }.to_vec());
    }
    r.nic.service();
    out
}

fn send(r: &mut Rig, f: &[u8]) {
    r.nic.tx_slot().unwrap()[..f.len()].copy_from_slice(f);
    r.nic.tx_commit(f.len()).unwrap();
}

#[test]
fn a_block_that_is_not_8_kib_aligned_is_refused() {
    let mut mem = vec![0u8; SHARED_BYTES + 2 * SHARED_ALIGN];
    let skew = (SHARED_ALIGN - mem.as_ptr() as usize % SHARED_ALIGN) % SHARED_ALIGN;
    let va = unsafe { mem.as_mut_ptr().add(skew + 4096) };
    let fake = Fake { regs: BTreeMap::new(), writes: vec![], va, fifo: VecDeque::new(), tx_read: 0, sent: vec![], mii: BTreeMap::new(), mii_out: 0 };
    assert!(matches!(unsafe { Nic::new(fake, BAR, Block { va, bus: BUS }, MAC) }, Err(InitError::Unaligned)));
}

#[test]
fn init_resets_then_programs_the_address_and_ring_then_starts_the_engines() {
    let r = rig();
    let w = &r.nic.io.writes;
    let pos = |reg_: u64, v: Option<u64>| w.iter().position(|&(a, x)| a == reg_ && v.map_or(true, |v| v == x)).unwrap();
    assert!(pos(reg::MAC_CONTROL, Some(mac::RESET)) < pos(reg::STATION, None), "reset before the address");
    assert_eq!(r.nic.io.reg(reg::STATION), 0x0800_6901_0203, "the first byte on the wire in bits 47:40");
    assert_eq!(r.nic.io.reg(reg::TX_RING_BASE), BUS as u64 + TX_RING_AT as u64);
    assert_eq!(r.nic.io.fifo.len(), 16, "every cluster handed over");
    assert_eq!(r.nic.io.fifo[3], BUS + RX_BUFS_AT as u32 + 3 * 4096);
    let d = r.nic.io.reg(reg::DMA_CONTROL);
    assert_eq!(d, 4 << 12 | 16 << 4 | 0x2 | 0x8000 | 0x200, "frame at word 4, threshold 16, both engines, receive interrupt");
    assert!(pos(reg::DMA_CONTROL, Some(d)) > pos(reg::RX_FIFO_DATA, None), "engines start after the FIFO is filled");
    assert_eq!(r.nic.io.reg(reg::MAC_CONTROL) & mac::FILTER_MASK, mac::FILTER_HASH, "broadcast is accepted from the start");
}

#[test]
fn received_frames_come_out_in_order_without_the_fcs() {
    let mut r = rig();
    for t in 0..10u8 {
        assert!(r.nic.io.deliver(&frame(60 + t as usize, t), 0, true));
    }
    assert!(r.nic.isr());
    let got = drain(&mut r);
    assert_eq!(got.len(), 10);
    for (t, g) in got.iter().enumerate() {
        assert_eq!(g, &frame(60 + t, t as u8));
    }
    assert_eq!(r.nic.stats.rx_ok, 10);
}

#[test]
fn clusters_wrap_around_the_fifo_with_nothing_lost() {
    let mut r = rig();
    let mut n = 0u32;
    for round in 0..40u32 {
        for k in 0..12u32 {
            let f = frame(64 + (n % 200) as usize, (n % 251) as u8);
            assert!(r.nic.io.deliver(&f, 0, true), "round {round} frame {k}: the chip ran out of clusters");
            n += 1;
        }
        let got = drain(&mut r);
        assert_eq!(got.len(), 12);
        for (k, g) in got.iter().enumerate() {
            let m = n - 12 + k as u32;
            assert_eq!(g, &frame(64 + (m % 200) as usize, (m % 251) as u8));
        }
    }
    assert_eq!(r.nic.stats.rx_ok, 480);
}

#[test]
fn the_chip_stops_when_every_cluster_is_out_and_resumes_when_they_come_back() {
    let mut r = rig();
    let mut sent = 0;
    while r.nic.io.deliver(&frame(80, sent as u8), 0, true) {
        sent += 1;
    }
    assert_eq!(sent, 16);
    assert_eq!(drain(&mut r).len(), 16);
    assert!(r.nic.io.deliver(&frame(80, 1), 0, true));
}

#[test]
fn bad_frames_are_dropped_and_counted() {
    let mut r = rig();
    let d = &mut r.nic.io;
    assert!(d.deliver(&frame(100, 1), RXST_CRC, true));
    assert!(d.deliver(&frame(100, 2), RXST_VIOLATION, true));
    assert!(d.deliver(&frame(100, 4), RXST_BAD, true));
    assert!(d.deliver(&frame(40, 5), 0, true), "shorter than a minimum frame");
    assert!(d.deliver(&frame(1515, 6), 0, true), "longer than the maximum");
    assert!(d.deliver(&frame(100, 7), 0, true));
    let got = drain(&mut r);
    assert_eq!(got, vec![frame(100, 7)]);
    assert_eq!(r.nic.stats.rx_err, 5);
}

#[test]
fn a_cluster_the_chip_has_not_written_is_not_taken() {
    let mut r = rig();
    assert!(r.nic.io.deliver(&frame(100, 1), 0, false));
    assert!(drain(&mut r).is_empty());
    assert_eq!(r.nic.stats.rx_err, 0);
}

#[test]
fn the_interrupt_latches_and_acknowledges_the_event_flags_and_switches_the_conditions_off() {
    let mut r = rig();
    assert!(!r.nic.isr(), "nothing pending");
    // bits 12:8 are the FIFO's read pointer, not an event
    r.nic.io.regs.insert(reg::INT_STATUS, 0x0300);
    assert!(!r.nic.isr());
    assert_eq!(r.nic.io.reg(reg::INT_STATUS), 0x0300);
    assert!(r.nic.io.deliver(&frame(100, 1), 0, true));
    assert!(r.nic.isr());
    assert_eq!(r.nic.io.reg(reg::INT_STATUS) & 0xff, 0);
    assert_eq!(r.nic.io.reg(reg::RX_ALIAS), 0, "the receive interrupt is off until service");
    r.nic.service();
    assert_eq!(r.nic.io.reg(reg::RX_ALIAS), 16 << 4 | 0x200, "and back on, threshold 16");
}

#[test]
fn an_underflow_is_counted_at_the_next_service() {
    let mut r = rig();
    r.nic.io.regs.insert(reg::INT_STATUS, isr::RX_UNDERFLOW as u64);
    assert!(r.nic.isr());
    r.nic.service();
    assert_eq!(r.nic.stats.rx_no_buffer, 1);
}

#[test]
fn a_frame_goes_out_as_eight_inline_bytes_and_a_pointer_and_pads_to_the_minimum() {
    let mut r = rig();
    send(&mut r, &frame(100, 9));
    send(&mut r, &frame(42, 10));
    assert_eq!(r.nic.io.sent[0], frame(100, 9));
    let mut short = frame(42, 10);
    short.resize(60, 0);
    assert_eq!(r.nic.io.sent[1], short);
    assert_eq!(r.nic.io.reg(reg::TX_ALIAS), 1, "the transmit interrupt is on for the sent flag");
    assert_eq!(r.nic.io.reg(reg::TX_RING_PTR), 2);
}

#[test]
fn completions_are_reaped_and_counted_and_the_ring_wraps_past_64_entries() {
    let mut r = rig();
    for i in 0..300u32 {
        let f = frame(60 + (i % 100) as usize, (i % 251) as u8);
        send(&mut r, &f);
        assert!(r.nic.isr());
        assert_eq!(r.nic.service().tx_freed, 1, "frame {i}");
        assert_eq!(r.nic.io.sent.last().unwrap(), &f);
    }
    assert_eq!(r.nic.stats.tx_ok, 300);
    assert!(!r.nic.check_hang());
}

#[test]
fn a_full_set_of_slots_refuses_a_frame_until_the_sent_ones_are_reaped() {
    let mut r = rig();
    for n in 0..TX_SLOTS - 1 {
        send(&mut r, &frame(70, n as u8));
    }
    assert!(r.nic.tx_slot().is_none());
    assert_eq!(r.nic.tx_commit(70), Err(TxError::Full));
    assert_eq!(r.nic.service().tx_freed, (TX_SLOTS - 1) as u32);
    assert!(r.nic.tx_slot().is_some());
}

#[test]
fn an_oversized_frame_is_refused() {
    let mut r = rig();
    assert_eq!(r.nic.tx_commit(MAX_FRAME + 1), Err(TxError::TooLong));
}

#[test]
fn a_transmit_that_stays_unreaped_across_two_checks_is_a_hang() {
    let mut r = rig();
    send(&mut r, &frame(70, 1));
    assert!(!r.nic.check_hang());
    assert!(r.nic.check_hang());
    r.nic.service();
    assert!(!r.nic.check_hang());
}

#[test]
fn filter_modes_follow_the_packet_filter_and_the_hash_follows_the_list() {
    let mut r = rig();
    let a = [0x01, 0x00, 0x5e, 0x00, 0x00, 0x01];
    let b = [0x33, 0x33, 0x00, 0x00, 0x00, 0x02];
    r.nic.set_filter(filter::DIRECTED | filter::BROADCAST | filter::MULTICAST, &[a, b]);
    assert_eq!(r.nic.io.reg(reg::MAC_CONTROL) & mac::FILTER_MASK, mac::FILTER_HASH);
    assert_eq!(r.nic.io.reg(reg::MCAST_HASH), 1 << mcast_hash(&a) | 1 << mcast_hash(&b));
    r.nic.set_filter(filter::DIRECTED | filter::ALL_MULTICAST, &[]);
    assert_eq!(r.nic.io.reg(reg::MAC_CONTROL) & mac::FILTER_MASK, mac::FILTER_ALL_MULTI);
    assert_eq!(r.nic.io.reg(reg::MCAST_HASH), u64::MAX);
    r.nic.set_filter(filter::PROMISCUOUS, &[]);
    assert_eq!(r.nic.io.reg(reg::MAC_CONTROL) & mac::FILTER_MASK, mac::FILTER_ALL);
    r.nic.set_filter(filter::DIRECTED | filter::BROADCAST, &[]);
    assert_eq!(r.nic.io.reg(reg::MAC_CONTROL) & mac::FILTER_MASK, mac::FILTER_HASH, "broadcast needs mode 1");
    assert_eq!(r.nic.io.reg(reg::MCAST_HASH), 0);
}

#[test]
fn the_filter_survives_a_reset() {
    let mut r = rig();
    r.nic.set_filter(filter::PROMISCUOUS, &[]);
    r.nic.reset().unwrap();
    assert_eq!(r.nic.io.reg(reg::MAC_CONTROL) & mac::FILTER_MASK, mac::FILTER_ALL);
    assert_eq!(r.nic.io.reg(reg::MCAST_HASH), u64::MAX);
}

#[test]
fn the_link_check_applies_the_speed_and_duplex_both_ends_offer() {
    let mut r = rig();
    // 100 Mbit/s full duplex on both sides, link up, negotiation done
    assert!(r.nic.link());
    let c = r.nic.io.reg(reg::MAC_CONTROL);
    assert_eq!(c & mac::FULL_DUPLEX, mac::FULL_DUPLEX);
    assert_eq!(c & mac::SPEED_100, mac::SPEED_100);
    assert_eq!(c & mac::IPG_MASK, 0);
    // the partner drops to 10 Mbit/s half duplex
    r.nic.io.mii.insert(5, 0x0021);
    r.nic.io.mii.insert(4, 0x0021);
    assert!(r.nic.link());
    let c = r.nic.io.reg(reg::MAC_CONTROL);
    assert_eq!(c & (mac::FULL_DUPLEX | mac::SPEED_100), 0);
    assert_eq!(c & mac::IPG_MASK, mac::IPG_DEFAULT);
}

#[test]
fn a_link_that_is_down_is_reported() {
    let mut r = rig();
    r.nic.io.mii.insert(1, 0x7869);
    assert!(!r.nic.link());
}

#[test]
fn no_phy_means_no_link_check() {
    let mut r = rig_unstarted();
    r.nic.io.mii.clear();
    r.nic.init().unwrap();
    assert!(r.nic.link());
}
