extern crate std;
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

use super::*;

const BAR: u64 = 0x0860_0000;
const BUS: u32 = 0x8000_0000;
const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x01, 0x02, 0x03];

/// A software IOC3 Ethernet: it follows the ring protocol of the drivers it is checked against
/// (OpenBSD's and Linux's), so these tests show the driver keeps to that protocol, not that the
/// chip does.
struct Fake {
    regs: BTreeMap<u64, u32>,
    writes: Vec<(u64, u32)>,
    va: *mut u8,
    sent: Vec<Vec<u8>>,
    mii: BTreeMap<u8, u16>,
    mii_out: u32,
    large_ssram: bool,
    ssram: BTreeMap<u64, u32>,
}

impl Fake {
    fn host(&self, bus: u64) -> *mut u8 {
        unsafe { self.va.add((bus - BUS as u64) as usize) }
    }

    fn be32_at(&self, bus: u64) -> u32 {
        u32::from_be(unsafe { (self.host(bus) as *const u32).read_unaligned() })
    }

    fn be64_at(&self, bus: u64) -> u64 {
        (self.be32_at(bus) as u64) << 32 | self.be32_at(bus + 4) as u64
    }

    fn reg(&self, r: u64) -> u32 {
        self.regs.get(&r).copied().unwrap_or(0)
    }

    /// A frame arriving from the wire; false when the chip has no buffer for it.
    fn deliver(&mut self, frame: &[u8], err: u32, valid: bool) -> bool {
        let (ci, pi) = ((self.reg(reg::RCIR) / 8) as u64, (self.reg(reg::RPIR) & 0xfff) as u64 / 8);
        if ci % 512 == pi % 512 {
            return false;
        }
        let rbr = self.reg(reg::RBR_L) as u64;
        let buf = self.be64_at(rbr + (ci % 512) * 8);
        let st = if valid { RXST_VALID } else { 0 } | ((frame.len() as u32 + 4) << RXST_LEN_SHIFT);
        let p = self.host(buf);
        unsafe {
            (p as *mut u32).write(st.to_be());
            (p.add(4) as *mut u32).write((err | RXERR_GOOD).to_be());
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p.add(RX_OFFSET), frame.len());
        }
        self.regs.insert(reg::RCIR, (((ci + 1) % 512) * 8) as u32);
        *self.regs.entry(reg::ISR).or_default() |= isr::RX_TIMER;
        true
    }

    fn send_all(&mut self, upto: u32) {
        // bit 0 of the base register selects 512 descriptors over 128 (QEMU's model; Linux leaves it clear)
        let entries = if self.reg(reg::TBR_L) & 1 != 0 { 512 } else { 128 };
        let tbr = (self.reg(reg::TBR_L) & !1) as u64;
        let mut at = self.reg(reg::TCIR) & !TCIR_IDLE;
        while at != upto {
            let d = tbr + at as u64;
            let (cmd, len) = (self.be32_at(d), self.be32_at(d + 4));
            assert!(cmd & TXCMD_PTR0 != 0 && cmd & 0x4_0000 == 0, "one pointer only");
            let n = (cmd & 0x7ff) as usize;
            assert_eq!(len >> 8 & 0x7ff, n as u32, "the pointer's length");
            let a = self.be64_at(d + 8);
            assert_eq!(a / 0x4000, (a + n as u64 - 1) / 0x4000, "a buffer must not cross 16 KiB");
            self.sent.push(unsafe { core::slice::from_raw_parts(self.host(a), n) }.to_vec());
            at = ((at as usize + TX_DESC) % (entries * TX_DESC)) as u32;
        }
        self.regs.insert(reg::TCIR, at | TCIR_IDLE);
        *self.regs.entry(reg::ISR).or_default() |= isr::TX_EXPLICIT;
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 4, "the Ethernet registers are words");
        let r = pa - BAR;
        if r >= reg::SSRAM && r < reg::SSRAM + 2 * SSRAM_SMALL {
            let big = r >= reg::SSRAM + SSRAM_SMALL;
            return if big && !self.large_ssram { 0 } else { self.ssram.get(&r).copied().unwrap_or(0) as u64 };
        }
        let v = match r {
            reg::MICR => 0,
            reg::MIDR_R => self.mii_out,
            reg::MCR => self.reg(reg::MCR) | if self.reg(reg::MCR) & mcr::RESET != 0 { mcr::IDLE } else { 0 },
            _ => self.reg(r),
        };
        v as u64
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 4);
        let (r, v) = (pa - BAR, v as u32);
        self.writes.push((r, v));
        match r {
            _ if r >= reg::SSRAM => {
                self.ssram.insert(r, v);
            }
            reg::ISR => {
                let c = self.reg(reg::ISR) & !v;
                self.regs.insert(reg::ISR, c);
            }
            reg::TPIR => {
                self.regs.insert(r, v);
                self.send_all(v);
            }
            reg::RPIR => {
                assert!(v & PIR_SET != 0, "a produce index needs the set bit");
                self.regs.insert(r, v & !PIR_SET);
            }
            reg::MICR => {
                let (phy, rg) = ((v >> 5 & 0x1f) as u8, (v & 0x1f) as u8);
                if v & 0x400 != 0 {
                    self.mii_out = if phy == 1 { self.mii.get(&rg).copied().unwrap_or(0) as u32 } else { 0xffff };
                } else if phy == 1 {
                    let d = self.reg(reg::MIDR_W) as u16;
                    self.mii.insert(rg, d);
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

fn rig_with(large: bool) -> Rig {
    let mut mem = vec![0u8; SHARED_BYTES + SHARED_ALIGN];
    let skew = (SHARED_ALIGN - mem.as_ptr() as usize % SHARED_ALIGN) % SHARED_ALIGN;
    let va = unsafe { mem.as_mut_ptr().add(skew) };
    let mut mii = BTreeMap::new();
    mii.insert(2, 0x20u16);
    mii.insert(1, 0x786d);
    mii.insert(4, 0x01e1);
    mii.insert(5, 0x41e1);
    let fake = Fake {
        regs: BTreeMap::new(),
        writes: Vec::new(),
        va,
        sent: Vec::new(),
        mii,
        mii_out: 0,
        large_ssram: large,
        ssram: BTreeMap::new(),
    };
    // the bus address is 16 KiB aligned like the memory
    let nic = unsafe { Nic::new(fake, BAR, Block { va, bus: BUS }, MAC).unwrap() };
    Rig { nic, _mem: mem }
}

fn rig() -> Rig {
    let mut r = rig_with(true);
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

#[test]
fn a_block_that_is_not_16_kib_aligned_is_refused() {
    let mut mem = vec![0u8; SHARED_BYTES + 2 * SHARED_ALIGN];
    let skew = (SHARED_ALIGN - mem.as_ptr() as usize % SHARED_ALIGN) % SHARED_ALIGN;
    let va = unsafe { mem.as_mut_ptr().add(skew + 4096) };
    let fake = Fake { regs: BTreeMap::new(), writes: vec![], va, sent: vec![], mii: BTreeMap::new(), mii_out: 0, large_ssram: true, ssram: BTreeMap::new() };
    assert!(matches!(unsafe { Nic::new(fake, BAR, Block { va, bus: BUS }, MAC) }, Err(InitError::Unaligned)));
}

#[test]
fn init_resets_then_programs_the_address_and_rings_then_starts_the_engines() {
    let r = rig();
    let w = &r.nic.io.writes;
    let pos = |reg_: u64, v: Option<u32>| w.iter().position(|&(a, x)| a == reg_ && v.map_or(true, |v| v == x)).unwrap();
    assert!(pos(reg::MCR, Some(mcr::RESET)) < pos(reg::MAR_L, None), "reset before the address");
    assert_eq!(r.nic.io.reg(reg::MAR_L), 0x0169_0008, "bytes 0 to 3, byte 0 lowest");
    assert_eq!(r.nic.io.reg(reg::MAR_H), 0x0302, "bytes 4 and 5 (the address is 08:00:69:01:02:03)");
    assert_eq!(r.nic.io.reg(reg::RBR_L), BUS + RX_PTRS as u32);
    assert_eq!(r.nic.io.reg(reg::TBR_L), BUS + TX_DESCS as u32, "the ring-size bit clear: 128 descriptors, as Linux drives the chip");
    assert_eq!(r.nic.io.reg(reg::RPIR), 64 * 8, "64 buffers handed over");
    let m = r.nic.io.reg(reg::MCR);
    let on = mcr::TX_DMA | mcr::TX | mcr::RX_DMA | mcr::RX | mcr::PADEN | mcr::PARITY | mcr::LARGE_SSRAM;
    assert_eq!(m & on, on);
    assert_eq!(m >> mcr::RXOFF_SHIFT & 0x3f, 33, "the frame starts at 66 bytes");
    assert!(pos(reg::MCR, Some(m)) > pos(reg::RPIR, None), "engines start after the rings are set up");
    assert!(pos(reg::IER, None) > pos(reg::MCR, Some(m)));
}

#[test]
fn the_buffer_ram_size_follows_the_probe() {
    let mut small = rig_with(false);
    small.nic.init().unwrap();
    assert_eq!(small.nic.io.reg(reg::MCR) & mcr::LARGE_SSRAM, 0);
    assert_eq!(rig().nic.io.reg(reg::MCR) & mcr::LARGE_SSRAM, mcr::LARGE_SSRAM);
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
fn the_ring_wraps_past_512_entries_and_64_buffers_with_nothing_lost() {
    let mut r = rig();
    let mut n = 0u32;
    for round in 0..40u32 {
        for k in 0..30u32 {
            let f = frame(64 + (n % 200) as usize, (n % 251) as u8);
            assert!(r.nic.io.deliver(&f, 0, true), "round {round} frame {k}: the chip ran out of buffers");
            n += 1;
        }
        let got = drain(&mut r);
        assert_eq!(got.len(), 30);
        for (k, g) in got.iter().enumerate() {
            let m = n - 30 + k as u32;
            assert_eq!(g, &frame(64 + (m % 200) as usize, (m % 251) as u8));
        }
    }
    assert_eq!(r.nic.stats.rx_ok, 1200);
    assert_eq!(r.nic.io.reg(reg::RPIR) / 8, (64 + 1200) % 512);
}

#[test]
fn the_chip_stops_when_every_buffer_is_out_and_resumes_when_they_come_back() {
    let mut r = rig();
    let mut sent = 0;
    while r.nic.io.deliver(&frame(80, sent as u8), 0, true) {
        sent += 1;
    }
    assert_eq!(sent, 64, "all 64 buffers, then nothing");
    assert_eq!(drain(&mut r).len(), 64);
    assert!(r.nic.io.deliver(&frame(80, 1), 0, true));
}

#[test]
fn bad_frames_are_dropped_and_counted() {
    let mut r = rig();
    let d = &mut r.nic.io;
    assert!(d.deliver(&frame(100, 1), RXERR_CRC, true));
    assert!(d.deliver(&frame(100, 2), RXERR_FRAME, true));
    assert!(d.deliver(&frame(100, 3), 0, false));
    assert!(d.deliver(&frame(40, 4), 0, true), "shorter than a minimum frame");
    assert!(d.deliver(&frame(1515, 5), 0, true), "longer than the maximum");
    assert!(d.deliver(&frame(100, 6), RXERR_BAD, true));
    assert!(d.deliver(&frame(100, 7), 0, true));
    let got = drain(&mut r);
    assert_eq!(got, vec![frame(100, 7)]);
    assert_eq!(r.nic.stats.rx_err, 6);
    assert_eq!(r.nic.stats.rx_align, 1);
}

#[test]
fn a_frame_without_the_good_bit_is_dropped() {
    let mut r = rig();
    assert!(r.nic.io.deliver(&frame(100, 1), 0, true));
    // clear the good bit the fake sets: the second status word is at +4 of buffer 0
    unsafe { (r.nic.blk.va.add(RX_BUFS_AT + 4) as *mut u32).write(0) };
    assert!(drain(&mut r).is_empty());
    assert_eq!(r.nic.stats.rx_err, 1);
}

#[test]
fn the_interrupt_latches_and_acknowledges_only_enabled_causes() {
    let mut r = rig();
    assert!(!r.nic.isr(), "nothing pending");
    *r.nic.io.regs.entry(reg::ISR).or_default() |= isr::TX_EMPTY;
    assert!(!r.nic.isr(), "TX_EMPTY is not enabled");
    assert_eq!(r.nic.io.reg(reg::ISR), isr::TX_EMPTY, "and is left alone");
    *r.nic.io.regs.entry(reg::ISR).or_default() |= isr::RX_TIMER;
    assert!(r.nic.isr());
    assert_eq!(r.nic.io.reg(reg::ISR), isr::TX_EMPTY);
}

#[test]
fn a_receive_overflow_is_counted_at_the_next_service() {
    let mut r = rig();
    *r.nic.io.regs.entry(reg::ISR).or_default() |= isr::RX_OFLOW;
    assert!(r.nic.isr());
    r.nic.service();
    assert_eq!(r.nic.stats.rx_no_buffer, 1);
}

fn send(r: &mut Rig, f: &[u8]) {
    r.nic.tx_slot().unwrap()[..f.len()].copy_from_slice(f);
    r.nic.tx_commit(f.len()).unwrap();
}

#[test]
fn a_transmit_builds_a_pointer_descriptor_and_kicks_the_producer_index() {
    let mut r = rig();
    let f = frame(300, 9);
    send(&mut r, &f);
    assert_eq!(r.nic.io.sent, vec![f.clone()]);
    assert_eq!(r.nic.io.reg(reg::TPIR), 128, "the byte offset of the next descriptor");
    let d = TX_DESCS;
    assert_eq!(r.nic.get32(d), TXCMD_INT | TXCMD_PTR0 | 300);
    assert_eq!(r.nic.get32(d + 4), 300 << 8);
    assert_eq!(r.nic.io.writes.last(), Some(&(reg::TPIR, 128)));
}

#[test]
fn short_frames_are_padded_to_60_bytes_with_zeros() {
    let mut r = rig();
    send(&mut r, &frame(42, 3));
    let s = &r.nic.io.sent[0];
    assert_eq!(s.len(), 60);
    assert_eq!(&s[..42], &frame(42, 3)[..]);
    assert!(s[42..].iter().all(|&b| b == 0));
}

#[test]
fn a_frame_over_the_maximum_is_refused() {
    let mut r = rig();
    assert_eq!(r.nic.tx_commit(MAX_FRAME + 1), Err(TxError::TooLong));
}

#[test]
fn completions_free_slots_and_the_ring_wraps_the_128_descriptors() {
    let mut r = rig();
    for n in 0..300u32 {
        let f = frame(60 + (n % 90) as usize, (n % 200) as u8);
        send(&mut r, &f);
        assert!(r.nic.isr());
        assert_eq!(r.nic.service().tx_freed, 1, "frame {n}");
        assert_eq!(r.nic.io.sent.last().unwrap(), &f);
    }
    assert_eq!(r.nic.stats.tx_ok, 300);
    assert_eq!(r.nic.io.sent.len(), 300);
}

#[test]
fn the_queue_is_one_short_of_its_buffers() {
    let mut r = rig();
    // the fake sends at once, so hold its completion back
    for n in 0..TX_SLOTS - 1 {
        send(&mut r, &frame(70, n as u8));
        r.nic.io.regs.insert(reg::TCIR, TCIR_IDLE);
    }
    assert!(r.nic.tx_slot().is_none());
    assert_eq!(r.nic.tx_commit(70), Err(TxError::Full));
    r.nic.io.regs.insert(reg::TCIR, (TX_SLOTS as u32 - 1) * 128 | TCIR_IDLE);
    r.nic.latched = isr::TX_EXPLICIT;
    assert_eq!(r.nic.service().tx_freed, 31);
    assert!(r.nic.tx_slot().is_some());
}

#[test]
fn a_stuck_transmit_is_a_hang_after_two_checks() {
    let mut r = rig();
    assert!(!r.nic.check_hang());
    send(&mut r, &frame(70, 1));
    r.nic.io.regs.insert(reg::TCIR, TCIR_IDLE);
    assert!(!r.nic.check_hang());
    assert!(r.nic.check_hang());
}

#[test]
fn reset_counts_the_lost_transmits_and_starts_over() {
    let mut r = rig();
    send(&mut r, &frame(70, 1));
    r.nic.io.regs.insert(reg::TCIR, TCIR_IDLE);
    assert_eq!(r.nic.reset(), Ok(1));
    assert_eq!(r.nic.stats.tx_err, 1);
    assert_eq!(r.nic.io.reg(reg::TPIR), 0);
}

#[test]
fn halt_stops_both_engines_and_masks_the_interrupt() {
    let mut r = rig();
    r.nic.halt();
    assert_eq!(r.nic.io.reg(reg::MCR) & (mcr::TX_DMA | mcr::RX_DMA | mcr::TX | mcr::RX), 0);
    assert_eq!(r.nic.io.reg(reg::IER), 0);
}

#[test]
fn promiscuous_mode_is_a_mac_bit_and_an_all_ones_hash() {
    let mut r = rig();
    r.nic.set_filter(filter::DIRECTED | filter::PROMISCUOUS, &[]);
    assert_eq!(r.nic.io.reg(reg::MCR) & mcr::PROMISC, mcr::PROMISC);
    assert_eq!((r.nic.io.reg(reg::HAR_H), r.nic.io.reg(reg::HAR_L)), (u32::MAX, u32::MAX));
    r.nic.set_filter(filter::DIRECTED | filter::BROADCAST, &[]);
    assert_eq!(r.nic.io.reg(reg::MCR) & mcr::PROMISC, 0);
    assert_eq!((r.nic.io.reg(reg::HAR_H), r.nic.io.reg(reg::HAR_L)), (0, 0));
}

#[test]
fn a_multicast_list_sets_one_hash_bit_per_address() {
    let mut r = rig();
    let a = [0x01, 0x00, 0x5e, 0, 0, 1];
    let b = [0x33, 0x33, 0, 0, 0, 2];
    r.nic.set_filter(filter::DIRECTED | filter::MULTICAST, &[a, b]);
    let h = (r.nic.io.reg(reg::HAR_H) as u64) << 32 | r.nic.io.reg(reg::HAR_L) as u64;
    assert_eq!(h, 1 << mcast_hash(&a) | 1 << mcast_hash(&b));
    r.nic.set_filter(filter::DIRECTED | filter::ALL_MULTICAST, &[]);
    assert_eq!(r.nic.io.reg(reg::HAR_L), u32::MAX);
    // the filter survives a reset
    r.nic.set_filter(filter::DIRECTED | filter::MULTICAST, &[a]);
    r.nic.init().unwrap();
    assert_eq!(r.nic.io.reg(reg::HAR_L) as u64 | (r.nic.io.reg(reg::HAR_H) as u64) << 32, 1 << mcast_hash(&a));
}

/// The bit-serial Ethernet CRC with a reflected register, which `mcast_hash` computes mirrored.
fn crc_reflected(addr: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in addr {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { crc >> 1 ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    crc
}

#[test]
fn the_hash_is_the_top_six_bits_of_the_ethernet_crc_register() {
    for a in [[0x01, 0, 0x5e, 0, 0, 1], [0xff; 6], [0x33, 0x33, 0, 0, 0, 2], [1, 2, 3, 4, 5, 6]] {
        assert_eq!(mcast_hash(&a), crc_reflected(&a).reverse_bits() >> 26, "{a:x?}");
    }
    assert!(mcast_hash(&[0xff; 6]) < 64);
}

#[test]
fn a_full_duplex_partner_sets_the_duplex_bit_and_the_gaps() {
    let mut r = rig();
    assert_eq!(r.nic.io.reg(reg::TCSR), TCSR_HALF);
    assert!(r.nic.link());
    assert_eq!(r.nic.io.reg(reg::MCR) & mcr::DUPLEX, mcr::DUPLEX);
    assert_eq!(r.nic.io.reg(reg::TCSR), TCSR_FULL);
    // a half duplex partner
    r.nic.io.mii.insert(5, 0x0021);
    r.nic.io.mii.insert(4, 0x0001);
    assert!(r.nic.link());
    assert_eq!(r.nic.io.reg(reg::MCR) & mcr::DUPLEX, 0);
    assert_eq!(r.nic.io.reg(reg::TCSR), TCSR_HALF);
}

#[test]
fn no_link_leaves_the_duplex_alone() {
    let mut r = rig();
    r.nic.io.mii.insert(1, 0x7849);
    assert!(!r.nic.link());
    assert_eq!(r.nic.io.reg(reg::TCSR), TCSR_HALF);
}

#[test]
fn the_phy_is_reset_and_negotiation_restarted() {
    let r = rig();
    assert_eq!(r.nic.io.mii.get(&0), Some(&BMCR_AUTONEG));
    assert_eq!(r.nic.phy, Some(1));
    // the reset line went low then high
    let w = &r.nic.io.writes;
    let lo = w.iter().position(|&x| x == (reg::GPPR5, 0)).unwrap();
    let hi = w.iter().position(|&x| x == (reg::GPPR5, 1)).unwrap();
    assert!(lo < hi);
}
