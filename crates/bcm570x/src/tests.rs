extern crate std;
use std::collections::BTreeMap;
use std::vec;
use std::vec::Vec;

use super::*;

const BUS: u32 = 0x0010_0000;
const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x01, 0x02, 0x03];

/// A software BCM5701 that follows the protocol of the drivers it is checked against (OpenBSD's `bge(4)`,
/// IRIX's values from chips): these tests show the driver keeps to that protocol, not that the chip does.
struct Fake {
    cfg: BTreeMap<u32, u32>,
    regs: BTreeMap<u64, u32>,
    sram: BTreeMap<u32, u32>,
    log: Vec<(&'static str, u64, u32)>,
    va: *mut u8,
    sent: Vec<Vec<u8>>,
    phy: BTreeMap<u8, u16>,
    mi_out: u32,
    bman_reads: u32,
    bman_never: bool,
    handshake: bool,
    chip_mac: [u8; 6],
    irq: bool,
    std_next: usize,
    ret_prod: usize,
    tx_cons: usize,
}

impl Fake {
    fn new(va: *mut u8) -> Fake {
        let mut phy = BTreeMap::new();
        phy.insert(BMCR, 0x1140u16);
        phy.insert(PHYID1, 0x20);
        phy.insert(PHYID2, 0x6110);
        phy.insert(ANAR, ANAR_ALL);
        // link up, negotiated, partner at gigabit full duplex
        phy.insert(BMSR, 0x792d);
        phy.insert(ANLPAR, 0x41e1);
        phy.insert(GTCR, 0x0200);
        phy.insert(GTSR, 0x7800);
        let mut cfg = BTreeMap::new();
        cfg.insert(cfg::PCISTATE, pci::STATE_PCI_MODE);
        cfg.insert(cfg::COMMAND, 0x0017);
        Fake {
            cfg,
            regs: BTreeMap::new(),
            sram: BTreeMap::new(),
            log: vec![],
            va,
            sent: vec![],
            phy,
            mi_out: 0,
            bman_reads: 0,
            bman_never: false,
            handshake: true,
            chip_mac: MAC,
            irq: false,
            std_next: 0,
            ret_prod: 0,
            tx_cons: 0,
        }
    }

    fn host(&self, bus: u64) -> *mut u8 {
        unsafe { self.va.add((bus - BUS as u64) as usize) }
    }

    fn h32(&self, bus: u64) -> u32 {
        unsafe { (self.host(bus) as *const u32).read_unaligned() }
    }

    fn put_h32(&mut self, bus: u64, v: u32) {
        unsafe { (self.host(bus) as *mut u32).write_unaligned(v) }
    }

    fn reg(&self, r: u64) -> u32 {
        self.regs.get(&r).copied().unwrap_or(0)
    }

    fn sram_at(&self, a: u32) -> u32 {
        self.sram.get(&a).copied().unwrap_or(0)
    }

    fn rcb_host(&self, base: u32) -> u64 {
        (self.sram_at(base) as u64) << 32 | self.sram_at(base + 4) as u64
    }

    fn std_ring(&self) -> u64 {
        (self.reg(reg::RX_STD_RCB) as u64) << 32 | self.reg(reg::RX_STD_RCB + 4) as u64
    }

    fn status_addr(&self) -> u64 {
        (self.reg(reg::HCC_STATUS_ADDR) as u64) << 32 | self.reg(reg::HCC_STATUS_ADDR + 4) as u64
    }

    fn update_status(&mut self) {
        let a = self.status_addr();
        let (rx, tx) = (self.ret_prod as u16, self.tx_cons as u16);
        self.put_h32(a, STATUS_UPDATED);
        self.put_h32(a + 16, rx as u32 | (tx as u32) << 16);
        self.irq = true;
    }

    fn global_reset(&mut self) {
        let keep = self.sram_at(sram::FIRMWARE_MAILBOX);
        self.regs.clear();
        self.sram.clear();
        self.regs.insert(reg::MAC_ADDR, u32::from(self.chip_mac[0]) << 8 | u32::from(self.chip_mac[1]));
        self.regs.insert(reg::MAC_ADDR + 4, u32::from_be_bytes([self.chip_mac[2], self.chip_mac[3], self.chip_mac[4], self.chip_mac[5]]));
        if self.handshake && keep == MAGIC {
            self.sram.insert(sram::FIRMWARE_MAILBOX, MAGIC_DONE);
        }
        self.std_next = 0;
        self.ret_prod = 0;
        self.tx_cons = 0;
        self.bman_reads = 0;
    }

    /// A frame arriving from the wire: false when the chip has no buffer for it.
    fn deliver(&mut self, frame: &[u8], error: bool) -> bool {
        let posted = self.reg(reg::MBX_RX_STD_PROD) as usize;
        if self.std_next == posted || self.reg(reg::RX_MODE) & ENABLE == 0 {
            return false;
        }
        let bd = self.std_ring() + (self.std_next * RX_BD) as u64;
        let (addr, len_idx, flags) = (self.h32(bd + 4) as u64, self.h32(bd + 8), self.h32(bd + 12));
        assert_eq!(self.h32(bd), 0, "buffers are below 4 GiB");
        assert_eq!(len_idx & 0xffff, RX_BUF as u32);
        assert_eq!(len_idx >> 16, self.std_next as u32, "the descriptor names its own slot");
        assert!(flags & RXBD_END != 0);
        unsafe { core::ptr::copy_nonoverlapping(frame.as_ptr(), self.host(addr), frame.len()) };
        let ret = self.rcb_host(sram::RETURN_RCB) + (self.ret_prod * RX_BD) as u64;
        self.put_h32(ret, 0);
        self.put_h32(ret + 4, addr as u32);
        self.put_h32(ret + 8, (frame.len() as u32 + 4) | (self.std_next as u32) << 16);
        self.put_h32(ret + 12, RXBD_END | if error { RXBD_ERROR as u32 } else { 0 });
        self.std_next = (self.std_next + 1) % STD_RING;
        self.ret_prod = (self.ret_prod + 1) % RETURN_RING;
        self.update_status();
        true
    }

    fn send_all(&mut self, upto: usize) {
        if upto == self.tx_cons {
            return;
        }
        let ring = self.rcb_host(sram::SEND_RCB);
        while self.tx_cons != upto {
            let bd = ring + (self.tx_cons * TX_BD) as u64;
            let (hi, lo, lf) = (self.h32(bd), self.h32(bd + 4), self.h32(bd + 8));
            assert_eq!(hi, 0);
            assert!(lf & TXBD_END != 0, "one descriptor per frame");
            let n = (lf >> 16) as usize;
            self.sent.push(unsafe { core::slice::from_raw_parts(self.host(lo as u64), n) }.to_vec());
            self.tx_cons = (self.tx_cons + 1) % TX_RING;
        }
        self.update_status();
    }
}

impl Io for Fake {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 4, "the registers are words");
        let v = match pa {
            r if r < 0x100 && r != reg::PCISTATE => self.cfg.get(&(r as u32)).copied().unwrap_or(0),
            reg::PCISTATE => self.cfg[&cfg::PCISTATE] & !pci::STATE_INTR_NOT_ACTIVE | if self.irq { 0 } else { pci::STATE_INTR_NOT_ACTIVE },
            r if r >= reg::SRAM_WINDOW => {
                let base = self.cfg.get(&cfg::MEM_BASE).copied().unwrap_or(0);
                self.sram_at(base + (r - reg::SRAM_WINDOW) as u32)
            }
            reg::BMAN_MODE => {
                self.bman_reads += 1;
                if self.bman_reads > 2 && !self.bman_never {
                    self.reg(pa)
                } else {
                    self.reg(pa) & !ENABLE
                }
            }
            reg::MI_COMM => self.mi_out,
            _ => self.reg(pa),
        };
        v as u64
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 4);
        let v = v as u32;
        self.log.push(("bar", pa, v));
        match pa {
            r if r >= reg::SRAM_WINDOW => {
                let base = self.cfg.get(&cfg::MEM_BASE).copied().unwrap_or(0);
                self.sram.insert(base + (r - reg::SRAM_WINDOW) as u32, v);
            }
            reg::MISC_CFG => {
                if v & MISC_CFG_RESET != 0 {
                    self.global_reset();
                }
                self.regs.insert(pa, v & !MISC_CFG_RESET);
            }
            reg::MBX_IRQ0 => {
                self.irq = false;
                self.regs.insert(pa, v);
            }
            reg::MBX_TX_PROD0 => {
                self.regs.insert(pa, v);
                self.send_all(v as usize);
            }
            reg::MAC_STS => {
                let c = self.reg(pa) & !v;
                self.regs.insert(pa, c);
            }
            reg::MI_COMM => {
                let (phy, r) = ((v >> 21 & 0x1f) as u8, (v >> 16 & 0x1f) as u8);
                assert_eq!(phy, PHY_ADDR);
                assert!(v & MI_BUSY != 0, "every access starts a transaction");
                if v & MI_READ != 0 {
                    self.mi_out = (v & 0x0fff_0000) | u32::from(self.phy.get(&r).copied().unwrap_or(0));
                } else {
                    assert!(v & MI_WRITE != 0);
                    self.phy.insert(r, v as u16);
                    if r == BMCR {
                        // a reset clears itself
                        let b = self.phy[&BMCR] & !BMCR_RESET;
                        self.phy.insert(BMCR, b);
                    }
                    self.mi_out = v & !MI_BUSY;
                }
            }
            _ => {
                self.regs.insert(pa, v);
            }
        }
    }

    fn sync(&mut self) {}
}

impl Bus for Fake {
    fn stall_us(&mut self, _: u32) {}

    fn cfg_read(&mut self, off: u32) -> u32 {
        match off {
            cfg::MEM_DATA => {
                let base = self.cfg.get(&cfg::MEM_BASE).copied().unwrap_or(0);
                self.sram_at(base)
            }
            _ => self.cfg.get(&off).copied().unwrap_or(0),
        }
    }

    fn cfg_write(&mut self, off: u32, v: u32) {
        self.log.push(("cfg", off as u64, v));
        match off {
            cfg::MEM_DATA => {
                let base = self.cfg.get(&cfg::MEM_BASE).copied().unwrap_or(0);
                self.sram.insert(base, v);
            }
            cfg::REG_DATA => {
                let base = self.cfg.get(&cfg::REG_BASE).copied().unwrap_or(0);
                self.io_write(base as u64, 4, v as u64);
            }
            cfg::COMMAND => {
                // the status half is read only
                let old = self.cfg.get(&off).copied().unwrap_or(0);
                self.cfg.insert(off, old & 0xffff_0000 | v & 0xffff);
            }
            cfg::PCISTATE => {
                // the bus mode bits are read only
                let old = self.cfg[&cfg::PCISTATE];
                self.cfg.insert(off, old & (pci::STATE_PCI_MODE | pci::STATE_INTR_NOT_ACTIVE) | v & !(pci::STATE_PCI_MODE | pci::STATE_INTR_NOT_ACTIVE));
            }
            _ => {
                self.cfg.insert(off, v);
            }
        }
    }
}

struct Rig {
    nic: Nic<Fake>,
    _mem: Vec<u8>,
}

fn rig_with(f: impl FnOnce(&mut Fake), mac: Option<[u8; 6]>) -> Rig {
    let mut mem = vec![0u8; SHARED_BYTES + SHARED_ALIGN];
    let skew = (SHARED_ALIGN - mem.as_ptr() as usize % SHARED_ALIGN) % SHARED_ALIGN;
    let va = unsafe { mem.as_mut_ptr().add(skew) };
    let mut fake = Fake::new(va);
    f(&mut fake);
    let nic = unsafe { Nic::new(fake, Block { va, bus: BUS }, mac).unwrap() };
    Rig { nic, _mem: mem }
}

fn rig() -> Rig {
    let mut r = rig_with(|_| {}, None);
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
    r.nic.unmask();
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
fn a_block_that_is_not_page_aligned_is_refused() {
    let mut mem = vec![0u8; SHARED_BYTES + 2 * SHARED_ALIGN];
    let skew = (SHARED_ALIGN - mem.as_ptr() as usize % SHARED_ALIGN) % SHARED_ALIGN;
    let va = unsafe { mem.as_mut_ptr().add(skew + 64) };
    let fake = Fake::new(va);
    assert!(matches!(unsafe { Nic::new(fake, Block { va, bus: BUS }, None) }, Err(InitError::Unaligned)));
}

#[test]
fn the_station_address_comes_from_the_chip_unless_one_is_given() {
    let r = rig();
    assert_eq!(r.nic.mac(), MAC);
    let other = [2, 0, 0, 0, 0, 9];
    let mut g = rig_with(|_| {}, Some(other));
    g.nic.init().unwrap();
    assert_eq!(g.nic.mac(), other);
    // the address is written to all four transmit slots, first two bytes in the first word
    for i in 0..4u64 {
        assert_eq!(g.nic.io.reg(reg::MAC_ADDR + 8 * i), 0x0200);
        assert_eq!(g.nic.io.reg(reg::MAC_ADDR + 8 * i + 4), 9);
    }
}

#[test]
fn a_chip_with_no_address_and_none_given_is_refused() {
    let mut r = rig_with(|f| f.chip_mac = [0; 6], None);
    assert_eq!(r.nic.init(), Err(InitError::NoAddress));
    let mut g = rig_with(|f| f.chip_mac = [0; 6], Some(MAC));
    g.nic.init().unwrap();
}

#[test]
fn every_refusal_has_its_own_reason_for_the_log() {
    let all = [InitError::Unaligned, InitError::Engine, InitError::NoAddress];
    for (i, e) in all.iter().enumerate() {
        assert!(!e.reason().is_empty());
        assert!(all[..i].iter().all(|o| o.reason() != e.reason()));
    }
    assert!(InitError::NoAddress.reason().contains("NetworkAddress"));
}

#[test]
fn reset_follows_the_driver_order_and_leaves_the_swap_words() {
    let r = rig();
    let log = &r.nic.io.log;
    let pos = |kind: &str, off: u64, v: Option<u32>| log.iter().position(|&(k, o, x)| k == kind && o == off && v.map_or(true, |v| x == v)).unwrap();
    // the magic goes to the boot code's mailbox before the core clocks reset
    assert!(pos("cfg", cfg::MEM_DATA as u64, Some(MAGIC)) < pos("cfg", cfg::REG_DATA as u64, Some(MISC_CFG_RESET | MISC_CFG_66MHZ)));
    // the indirect register window points at the miscellaneous configuration register
    assert!(log.iter().any(|&(k, o, v)| k == "cfg" && o == cfg::REG_BASE as u64 && v == reg::MISC_CFG as u32));
    assert!(r.nic.firmware);
    // the swap word stays at what `bge(4)` sets for a little-endian host, with the interrupt not masked at the PCI part
    assert_eq!(r.nic.io.reg(reg::MODE_CTL) & 0x3f, 0x34);
    assert_eq!(r.nic.io.cfg[&cfg::MISC_CTL], pci::MISC_INDIRECT | pci::MISC_WORDSWAP | pci::MISC_INTA_CLEAR);
    assert_eq!(r.nic.io.reg(reg::MBX_IRQ0), 0);
}

#[test]
fn the_dma_control_word_is_irixs_for_the_bus_mode() {
    assert_eq!(rig().nic.io.cfg[&cfg::DMA_RW_CTL], 0x765b_0480);
    let mut x = rig_with(|f| { f.cfg.insert(cfg::PCISTATE, 0); }, None);
    x.nic.init().unwrap();
    assert_eq!(x.nic.io.cfg[&cfg::DMA_RW_CTL], 0x764b_0080);
}

/// A PCI-X capability at 0x48 with relaxed ordering enabled, behind a power-management capability at 0x40.
fn with_pcix(f: &mut Fake) {
    f.cfg.insert(cfg::COMMAND, 0x0017 | pci::STATUS_CAP_LIST);
    f.cfg.insert(pci::CAP_PTR, 0x40);
    f.cfg.insert(0x40, 0x0000_4801);
    f.cfg.insert(0x48, 0x0000_0007 | pci::PCIX_RELAXED_ORDERING);
}

#[test]
fn the_pcix_capability_is_found_and_relaxed_ordering_cleared_whatever_the_bus_mode() {
    // QEMU's IO9 model must present the capability even on a conventional bus (`tg3` insists)
    for state in [pci::STATE_PCI_MODE, 0] {
        let mut r = rig_with(|f| { with_pcix(f); f.cfg.insert(cfg::PCISTATE, state); }, None);
        r.nic.init().unwrap();
        assert!(r.nic.pcix);
        assert_eq!(r.nic.io.cfg[&0x48], 0x0000_0007, "relaxed ordering off, id and the rest kept");
        let want = if state == 0 { 0x764b_0080 } else { 0x765b_0480 };
        assert_eq!(r.nic.io.cfg[&cfg::DMA_RW_CTL], want);
    }
    assert!(!rig().nic.pcix, "no capability list: nothing to clear, bring-up still works");
}

#[test]
fn bring_up_does_not_depend_on_the_pci_revision_or_chip_id() {
    // the model's revision is 0x00, the IO9's capture shows 0x15, PG105 pairs 0x15 with an A3 chip id
    let run = |rev: u32, chip: u32| {
        let mut r = rig_with(|f| { f.cfg.insert(0x08, 0x0200_0000 | rev); f.cfg.insert(cfg::MISC_CTL, chip << 16); }, None);
        r.nic.init().unwrap();
        r.nic.io.log.iter().filter(|&&(k, o, _)| !(k == "cfg" && o == cfg::MISC_CTL as u64)).copied().collect::<Vec<_>>()
    };
    let base = run(0x00, 0x0105);
    assert_eq!(base, run(0x15, 0x0105));
    assert_eq!(base, run(0x25, 0x0003));
}

#[test]
fn a_missing_boot_code_handshake_is_noted_and_init_goes_on() {
    let mut r = rig_with(|f| f.handshake = false, None);
    r.nic.init().unwrap();
    assert!(!r.nic.firmware);
}

#[test]
fn the_buffer_manager_must_start_and_the_status_block_is_set_up() {
    let mut r = rig_with(|f| f.bman_never = true, None);
    assert_eq!(r.nic.init(), Err(InitError::Engine));
    let g = rig();
    let io = &g.nic.io;
    assert_eq!(io.reg(reg::HCC_MODE), 0x502);
    assert_eq!(io.status_addr(), (BUS as usize + STATUS_AT) as u64);
    assert_eq!(io.std_ring(), (BUS as usize + STD_RING_AT) as u64);
    assert_eq!(io.rcb_host(sram::SEND_RCB), (BUS as usize + TX_RING_AT) as u64);
    assert_eq!(io.rcb_host(sram::RETURN_RCB), (BUS as usize + RETURN_RING_AT) as u64);
    assert_eq!(io.sram_at(sram::SEND_RCB + 8), (TX_RING as u32) << 16);
    assert_eq!(io.sram_at(sram::SEND_RCB + 12), sram::SEND_RING);
    assert_eq!(io.sram_at(sram::SEND_RCB + 16 + 8), RCB_DISABLED, "the other send rings are off");
    assert_eq!(io.sram_at(sram::RETURN_RCB + 8), (RETURN_RING as u32) << 16);
    assert_eq!(io.reg(reg::RX_STD_RCB + 8), 0x05ee_0000);
    assert_eq!(io.reg(reg::RX_JUMBO_RCB + 8), RCB_DISABLED);
    assert_eq!(io.reg(reg::RX_MINI_RCB + 8), RCB_DISABLED);
    assert_eq!(io.reg(reg::MBX_RX_STD_PROD), RX_BUFS as u32);
    assert_eq!((io.reg(reg::HCC_RX_TICKS), io.reg(reg::HCC_TX_TICKS), io.reg(reg::HCC_RX_MAX), io.reg(reg::HCC_TX_MAX)), (900, 4500, 130, 64));
    assert_eq!(io.reg(reg::RX_MODE) & ENABLE, ENABLE);
    assert_eq!(io.reg(reg::TX_MODE) & ENABLE, ENABLE);
}

#[test]
fn the_phy_negotiates_everything_it_can() {
    let r = rig();
    let p = &r.nic.io.phy;
    assert_eq!(p[&ANAR], 0x01e1);
    assert_eq!(p[&GTCR], 0x0200);
    assert_eq!(p[&BMCR], BMCR_AUTONEG);
    assert_eq!(r.nic.phy_id, (0x20, 0x6110));
}

#[test]
fn the_link_sets_the_mac_port_mode_and_duplex() {
    let mut r = rig();
    assert_eq!(r.nic.link(), Link { up: true, mbit: 1000, full_duplex: true });
    assert_eq!(r.nic.io.reg(reg::MAC_MODE) & (MAC_PORT_MASK | MAC_HALF_DUPLEX), MAC_PORT_GMII);
    // a hundred megabit half duplex partner
    r.nic.io.phy.insert(GTSR, 0);
    r.nic.io.phy.insert(ANLPAR, 0x0081);
    assert_eq!(r.nic.link(), Link { up: true, mbit: 100, full_duplex: false });
    assert_eq!(r.nic.io.reg(reg::MAC_MODE) & (MAC_PORT_MASK | MAC_HALF_DUPLEX), MAC_PORT_MII | MAC_HALF_DUPLEX);
    r.nic.io.phy.insert(ANLPAR, 0x0041);
    assert_eq!(r.nic.link(), Link { up: true, mbit: 10, full_duplex: true });
    // no link, or no negotiation yet
    r.nic.io.phy.insert(BMSR, 0x7909);
    assert!(!r.nic.link().up);
}

#[test]
fn a_frame_goes_out_and_its_slot_comes_back() {
    let mut r = rig();
    let f = frame(100, 1);
    send(&mut r, &f);
    assert_eq!(r.nic.io.sent, vec![f]);
    assert_eq!(r.nic.io.reg(reg::MBX_TX_PROD0), 1);
    let s = r.nic.service();
    assert_eq!(s.tx_freed, 1);
    assert_eq!(r.nic.stats.tx_ok, 1);
}

#[test]
fn a_short_frame_is_padded_with_zeros_to_the_minimum() {
    let mut r = rig();
    let f = frame(42, 7);
    send(&mut r, &f);
    let got = &r.nic.io.sent[0];
    assert_eq!(got.len(), MIN_FRAME);
    assert_eq!(&got[..42], &f[..]);
    assert!(got[42..].iter().all(|&b| b == 0));
}

#[test]
fn the_transmit_ring_wraps_and_the_queue_is_bounded() {
    let mut r = rig();
    for i in 0..(TX_RING + 40) {
        send(&mut r, &frame(60 + i % 50, i as u8));
        if i % 3 == 2 {
            r.nic.service();
        }
    }
    assert_eq!(r.nic.io.sent.len(), TX_RING + 40);
    assert_eq!(r.nic.io.sent[TX_RING + 39], frame(60 + (TX_RING + 39) % 50, (TX_RING + 39) as u8));
    // with nothing reaped, the slots run out one short of the buffers
    let mut q = rig();
    q.nic.io.irq = false;
    let mut n = 0;
    while q.nic.tx_slot().is_some() {
        // the fake sends at once, so hold its status update by not reaping
        let f = frame(60, n as u8);
        q.nic.tx_slot().unwrap()[..60].copy_from_slice(&f);
        q.nic.tx_commit(60).unwrap();
        n += 1;
    }
    assert_eq!(n, TX_SLOTS - 1);
    assert_eq!(q.nic.tx_commit(60), Err(TxError::Full));
    assert_eq!(q.nic.tx_commit(MAX_FRAME + 1), Err(TxError::TooLong));
}

#[test]
fn the_link_comes_up_when_the_phy_finishes_negotiating() {
    // out of reset: negotiating, link down, the latched-low link bit
    let mut r = rig_with(|f| { f.phy.insert(BMSR, 0x7809); f.phy.insert(ANLPAR, 0); f.phy.insert(GTSR, 0); }, None);
    r.nic.init().unwrap();
    assert!(!r.nic.link().up);
    assert_eq!(r.nic.io.reg(reg::MAC_MODE) & MAC_PORT_MASK, MAC_PORT_GMII, "the port mode stays as init left it");
    // link up but the negotiation not complete is still down
    r.nic.io.phy.insert(BMSR, 0x7809 | BMSR_LINK);
    assert!(!r.nic.link().up);
    // settled at 100 Mbit/s full duplex, as QEMU's PHY answers (partner word equals ours)
    r.nic.io.phy.insert(BMSR, 0x792d);
    r.nic.io.phy.insert(ANLPAR, 0x01e1 | 1 << 14);
    assert_eq!(r.nic.link(), Link { up: true, mbit: 100, full_duplex: true });
    assert_eq!(r.nic.io.reg(reg::MAC_MODE) & (MAC_PORT_MASK | MAC_HALF_DUPLEX), MAC_PORT_MII);
}

#[test]
fn the_mac_address_registers_hold_the_chips_bytes_in_the_order_the_boot_code_wrote_them() {
    let r = rig_with(|f| f.chip_mac = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56], None);
    let mut r = r;
    r.nic.init().unwrap();
    assert_eq!(r.nic.mac(), [0x08, 0x00, 0x69, 0x12, 0x34, 0x56]);
    assert_eq!(r.nic.io.reg(reg::MAC_ADDR), 0x0800);
    assert_eq!(r.nic.io.reg(reg::MAC_ADDR + 4), 0x6912_3456);
    // a group address is not a station address
    let mut m = rig_with(|f| f.chip_mac = [0x01, 0, 0x5e, 0, 0, 1], None);
    assert_eq!(m.nic.init(), Err(InitError::NoAddress));
}

#[test]
fn received_frames_arrive_whole_without_the_fcs_and_buffers_are_reposted() {
    let mut r = rig();
    for i in 0..10u8 {
        assert!(r.nic.io.deliver(&frame(60 + i as usize * 100, i), false));
    }
    let got = drain(&mut r);
    assert_eq!(got.len(), 10);
    for (i, g) in got.iter().enumerate() {
        assert_eq!(*g, frame(60 + i * 100, i as u8));
    }
    assert_eq!(r.nic.stats.rx_ok, 10);
    // the chip was told how far both rings have moved
    assert_eq!(r.nic.io.reg(reg::MBX_RX_CONS0), 10);
    assert_eq!(r.nic.io.reg(reg::MBX_RX_STD_PROD), (RX_BUFS + 10) as u32);
}

#[test]
fn receive_keeps_going_past_both_rings_wrapping() {
    let mut r = rig();
    for round in 0..40 {
        for i in 0..40u8 {
            assert!(r.nic.io.deliver(&frame(64 + i as usize, round as u8 ^ i), false), "round {round} frame {i}");
        }
        let got = drain(&mut r);
        assert_eq!(got.len(), 40);
        assert_eq!(got[39], frame(64 + 39, round as u8 ^ 39));
    }
}

#[test]
fn the_chip_runs_out_of_buffers_when_the_driver_does_not_service() {
    let mut r = rig();
    let mut n = 0;
    while r.nic.io.deliver(&frame(64, 1), false) {
        n += 1;
    }
    assert_eq!(n, RX_BUFS);
    assert_eq!(drain(&mut r).len(), RX_BUFS);
    assert!(r.nic.io.deliver(&frame(64, 2), false));
}

#[test]
fn a_frame_flagged_bad_is_counted_and_skipped_and_its_buffer_is_reused() {
    let mut r = rig();
    r.nic.io.deliver(&frame(80, 1), true);
    r.nic.io.deliver(&frame(90, 2), false);
    let got = drain(&mut r);
    assert_eq!(got, vec![frame(90, 2)]);
    assert_eq!((r.nic.stats.rx_err, r.nic.stats.rx_ok), (1, 1));
    assert_eq!(r.nic.io.reg(reg::MBX_RX_STD_PROD), (RX_BUFS + 2) as u32);
}

#[test]
fn the_interrupt_is_taken_masked_and_cleared() {
    let mut r = rig();
    assert!(!r.nic.isr(), "nothing pending");
    r.nic.io.deliver(&frame(70, 3), false);
    assert!(r.nic.io.irq);
    assert!(r.nic.isr());
    assert_eq!(r.nic.io.reg(reg::MBX_IRQ0), 1, "masked until the handler runs");
    assert_eq!(r.nic.io.h32((BUS as usize + STATUS_AT) as u64) , 0, "status word cleared");
    assert!(!r.nic.isr());
    r.nic.unmask();
    assert_eq!(r.nic.io.reg(reg::MBX_IRQ0), 0);
    assert_eq!(drain(&mut r).len(), 1);
}

#[test]
fn a_link_change_in_the_status_word_is_latched_for_the_handler() {
    let mut r = rig();
    let a = (BUS as usize + STATUS_AT) as u64;
    r.nic.io.put_h32(a, STATUS_UPDATED | STATUS_LINK_CHANGED);
    r.nic.io.irq = true;
    assert!(r.nic.isr());
    assert!(r.nic.take_link_event());
    assert!(!r.nic.take_link_event());
}

#[test]
fn the_filter_sets_promiscuous_mode_and_the_multicast_hash() {
    let mut r = rig();
    assert_eq!(r.nic.io.reg(reg::RX_MODE) & RX_MODE_PROMISC, 0);
    assert_eq!(r.nic.io.reg(reg::MAR0), 0);
    r.nic.set_filter(filter::DIRECTED | filter::BROADCAST | filter::MULTICAST);
    assert_eq!((r.nic.io.reg(reg::MAR0), r.nic.io.reg(reg::MAR0 + 12)), (!0, !0));
    assert_eq!(r.nic.io.reg(reg::RX_MODE) & RX_MODE_PROMISC, 0);
    r.nic.set_filter(filter::PROMISCUOUS);
    assert_eq!(r.nic.io.reg(reg::RX_MODE) & (RX_MODE_PROMISC | ENABLE), RX_MODE_PROMISC | ENABLE);
    r.nic.set_filter(filter::DIRECTED);
    assert_eq!((r.nic.io.reg(reg::MAR0), r.nic.io.reg(reg::RX_MODE) & RX_MODE_PROMISC), (0, 0));
}

#[test]
fn halt_masks_stops_the_engines_and_resets_the_chip() {
    let mut r = rig();
    r.nic.halt();
    // the global reset cleared the registers, so none of the engines is left on
    assert_eq!(r.nic.io.reg(reg::MAC_MODE) & (MAC_TXDMA | MAC_RXDMA), 0);
    assert_eq!(r.nic.io.reg(reg::RX_MODE) & ENABLE, 0);
    assert_eq!(r.nic.io.reg(reg::HCC_MODE) & ENABLE, 0);
    assert!(r.nic.io.log.iter().any(|&(k, o, v)| k == "bar" && o == reg::MBX_IRQ0 && v == 1));
}

#[test]
fn a_transmit_that_never_completes_is_a_hang_after_two_checks() {
    let mut r = rig();
    assert!(!r.nic.check_hang());
    // nothing reaps the slot
    send(&mut r, &frame(60, 1));
    assert!(!r.nic.check_hang());
    assert!(r.nic.check_hang());
    r.nic.service();
    assert!(!r.nic.check_hang());
}

#[test]
fn reset_reports_what_was_lost_and_brings_the_chip_back() {
    let mut r = rig();
    // a frame queued but not reaped
    send(&mut r, &frame(60, 1));
    let lost = r.nic.reset().unwrap();
    assert_eq!(lost, 1);
    assert_eq!(r.nic.stats.tx_err, 1);
    send(&mut r, &frame(60, 2));
    assert_eq!(r.nic.io.sent.len(), 2);
    assert!(r.nic.io.deliver(&frame(70, 9), false));
    assert_eq!(drain(&mut r), vec![frame(70, 9)]);
}
