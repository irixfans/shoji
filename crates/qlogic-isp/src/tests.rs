//! A chip written from the mailbox protocol (`devices/isp12160`): it keeps RISC RAM, answers the mailbox
//! commands the driver sends, and turns a request entry into a status entry when the in-pointer moves.
use super::*;
use std::vec::Vec;

#[repr(C, align(64))]
struct Mem([u8; 64 * 32]);

struct Sim {
    regs: [u16; 128],
    ram: Vec<u16>,
    log: Vec<u16>,
    req: *mut u8,
    resp: *mut u8,
    req_out: usize,
    resp_in: usize,
    req_n: usize,
    resp_n: usize,
    cmds: Vec<[u8; ENTRY]>,
    /// Completion code and residual the next status entry carries.
    next: (u16, u32),
    /// Microseconds of stalls before a command's status entry is posted, as when the host's disk is slow.
    late_us: u64,
    held: Option<[u8; ENTRY]>,
}

impl Sim {
    fn new(q: &Queues) -> Sim {
        Sim {
            regs: [0; 128],
            ram: std::vec![0; 0x10000],
            log: Vec::new(),
            req: q.req,
            resp: q.resp,
            req_out: 0,
            resp_in: 0,
            req_n: q.req_n.into(),
            resp_n: q.resp_n.into(),
            cmds: Vec::new(),
            next: (0, 0),
            late_us: 0,
            held: None,
        }
    }

    fn mailbox(&mut self) {
        let m = |s: &Sim, i: usize| s.regs[(reg::MBOX / 2) as usize + i];
        let cmd = m(self, 0);
        self.log.push(cmd);
        let base = (reg::MBOX / 2) as usize;
        let mut out: Option<[u16; 3]> = None;
        match cmd {
            op::WRITE_RAM_WORD => {
                let (a, w) = (usize::from(m(self, 1)), m(self, 2));
                self.ram[a] = w;
            }
            op::VERIFY_CSUM => {
                let a = usize::from(m(self, 1));
                let sum = (0..usize::from(self.ram[a + 3])).fold(0u16, |s, i| s.wrapping_add(self.ram[a + i]));
                out = Some([sum, sum, 0]);
            }
            op::ABOUT_FIRMWARE => out = Some([10, 4, 41]),
            op::GET_FIRMWARE_STATUS => out = Some([0, 256, 0]),
            _ => {}
        }
        self.regs[base] = 0x4000;
        if let Some(o) = out {
            self.regs[base + 1..base + 4].copy_from_slice(&o);
        }
        self.regs[(reg::SEMA / 2) as usize] = 1;
        self.regs[(reg::STATUS / 2) as usize] |= 6;
    }

    fn doorbell(&mut self, new_in: usize) {
        while self.req_out != new_in {
            let mut e = [0u8; ENTRY];
            unsafe { copy_nonoverlapping(self.req.add(self.req_out * ENTRY), e.as_mut_ptr(), ENTRY) };
            self.req_out = (self.req_out + 1) % self.req_n;
            if e[0] != TYPE_CMD {
                self.cmds.push(e);
                continue;
            }
            self.cmds.push(e);
            let mut s = [0u8; ENTRY];
            s[0] = TYPE_STATUS;
            s[1] = 1;
            s[4..8].copy_from_slice(&e[4..8]);
            s[8..10].copy_from_slice(&0x0202u16.to_le_bytes()); // check condition, sense valid
            s[10..12].copy_from_slice(&self.next.0.to_le_bytes());
            s[12..14].copy_from_slice(&0x0300u16.to_le_bytes());
            s[18..20].copy_from_slice(&18u16.to_le_bytes());
            s[20..24].copy_from_slice(&self.next.1.to_le_bytes());
            s[32..36].copy_from_slice(&[0x70, 0, 5, 0]);
            if self.late_us != 0 {
                self.held = Some(s);
            } else {
                self.post(s);
            }
        }
        self.regs[(reg::REQ / 2) as usize] = self.req_out as u16;
        self.regs[(reg::RESP / 2) as usize] = self.resp_in as u16;
        self.regs[(reg::STATUS / 2) as usize] |= 6;
    }

    fn post(&mut self, s: [u8; ENTRY]) {
        unsafe { copy_nonoverlapping(s.as_ptr(), self.resp.add(self.resp_in * ENTRY), ENTRY) };
        self.resp_in = (self.resp_in + 1) % self.resp_n;
        self.regs[(reg::RESP / 2) as usize] = self.resp_in as u16;
        self.regs[(reg::STATUS / 2) as usize] |= 6;
    }
}

impl Hw for Sim {
    fn read(&mut self, off: u32) -> u16 {
        self.regs[(off / 2) as usize]
    }

    fn write(&mut self, off: u32, v: u16) {
        match off {
            reg::CTRL => self.regs[(off / 2) as usize] = v & !1, // the soft reset clears at once
            reg::HCCR if v >> 12 == hccr::SET_HOST_INT => self.mailbox(),
            reg::HCCR if v >> 12 == hccr::CLR_RISC_INT => self.regs[(reg::STATUS / 2) as usize] = 0,
            reg::HCCR => {}
            reg::SEMA => self.regs[(off / 2) as usize] = v,
            reg::REQ => self.doorbell(usize::from(v)),
            reg::RESP => {
                assert_eq!(usize::from(v), self.resp_in, "the host consumes up to the chip's pointer");
            }
            _ => self.regs[(off / 2) as usize] = v,
        }
    }

    fn stall_us(&mut self, us: u32) {
        self.late_us = self.late_us.saturating_sub(us.into());
        if self.late_us == 0 {
            if let Some(s) = self.held.take() {
                self.post(s);
            }
        }
    }
}

fn chip(mem: &mut Mem, req_n: u16) -> Isp<Sim> {
    let p = mem.0.as_mut_ptr();
    let q = Queues { req: p, resp: unsafe { p.add(64 * 16) }, req_bus: 0x8000_1000, resp_bus: 0x8000_2000, req_n, resp_n: 16 };
    Isp::new(Sim::new(&q), q)
}

fn cmd<'a>(cdb: &'a [u8], segs: &'a [(u32, u32)]) -> Cmd<'a> {
    Cmd { bus: 1, target: 3, lun: 0, cdb, read: true, write: false, timeout_s: 10, handle: 7, segs }
}

#[test]
fn the_firmware_is_a_whole_image_that_sums_to_zero() {
    let w: Vec<u16> = FIRMWARE.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    assert_eq!((w[1], usize::from(w[3])), (0x1041, w.len()));
    assert_eq!(w.iter().fold(0u16, |s, &x| s.wrapping_add(x)), 0);
}

#[test]
fn start_loads_runs_and_configures_in_the_documented_order() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 16);
    let info = isp.start(FIRMWARE).expect("starts");
    assert_eq!((info.version, info.max_requests), ([10, 4, 41], 256));
    let s = isp.hw().log.clone();
    let first = |o: u16| s.iter().position(|&c| c == o).unwrap();
    assert_eq!(s[0], op::NOP);
    assert!(first(op::NOP) < first(op::WRITE_RAM_WORD) && first(op::VERIFY_CSUM) < first(op::EXEC_FIRMWARE));
    assert!(first(op::EXEC_FIRMWARE) < first(op::ABOUT_FIRMWARE) && first(op::SET_CLOCK_RATE) < first(op::INIT_REQ_QUEUE));
    assert_eq!(first(op::INIT_REQ_QUEUE) + 1, first(op::INIT_RSP_QUEUE));
    assert_eq!(*s.last().unwrap(), op::INIT_RSP_QUEUE);
    // both buses get an initiator id, every target its parameters and every LUN a queue
    assert_eq!(s.iter().filter(|&&c| c == op::SET_INITIATOR_ID).count(), BUSES);
    assert_eq!(s.iter().filter(|&&c| c == op::SET_TARGET_PARAMETERS).count(), BUSES * TARGETS);
    assert_eq!(s.iter().filter(|&&c| c == op::SET_DEVICE_QUEUE).count(), BUSES * TARGETS * LUNS);
    let ram = &isp.hw().ram;
    assert_eq!(&ram[0x1000..0x1004], &[0x0804, 0x1041, 0, 0x36c9]);
    let w: Vec<u16> = FIRMWARE.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    assert_eq!(&ram[0x1000..0x1000 + w.len()], &w[..]);
}

#[test]
fn a_bad_image_is_refused_and_a_corrupt_one_fails_its_checksum() {
    let mut mem = Mem([0; 64 * 32]);
    assert_eq!(chip(&mut mem, 16).start(&FIRMWARE[..6]), Err(Error::Firmware));
    let mut bad = FIRMWARE.to_vec();
    bad[100] ^= 1;
    assert_eq!(chip(&mut mem, 16).start(&bad), Err(Error::Firmware));
}

#[test]
fn a_command_is_a_marker_then_a_type_1_entry_with_the_bus_in_the_device_byte() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 16);
    isp.start(FIRMWARE).unwrap();
    isp.submit(&cmd(&[0x28, 0, 0, 0, 0, 8, 0, 0, 1, 0], &[(0x8000_3000, 512)])).unwrap();
    let c = isp.hw().cmds.clone();
    assert_eq!(c.len(), 2);
    assert_eq!(&c[0][..2], &[TYPE_MARKER, 1]);
    assert_eq!(u16::from_le_bytes([c[0][8], c[0][9]]), 0x8000, "bus 1 is bit 7 of the target byte");
    let e = &c[1];
    assert_eq!(&e[..2], &[TYPE_CMD, 1]);
    assert_eq!(u32::from_le_bytes([e[4], e[5], e[6], e[7]]), 7);
    assert_eq!(u16::from_le_bytes([e[8], e[9]]), 0x8300, "bus 1, target 3, LUN 0");
    assert_eq!((e[10], u16::from_le_bytes([e[12], e[13]]), e[16], e[18]), (10, DIR_READ, 10, 1));
    assert_eq!(&e[20..24], &[0x28, 0, 0, 0]);
    assert_eq!(u32::from_le_bytes([e[32], e[33], e[34], e[35]]), 0x8000_3000);
    assert_eq!(u32::from_le_bytes([e[36], e[37], e[38], e[39]]), 512);
    // the marker is sent once per bus until a reset
    isp.submit(&cmd(&[0, 0, 0, 0, 0, 0], &[])).unwrap();
    assert_eq!(isp.hw().cmds.len(), 3);
    isp.reset_bus(1, 0).unwrap();
    isp.submit(&cmd(&[0, 0, 0, 0, 0, 0], &[])).unwrap();
    assert_eq!(isp.hw().cmds[3][0], TYPE_MARKER);
}

#[test]
fn eighteen_segments_take_a_command_entry_and_two_continuations() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 16);
    isp.start(FIRMWARE).unwrap();
    let segs: Vec<(u32, u32)> = (0..18).map(|i| (0x8000_0000 + i * 4096, 4096)).collect();
    isp.submit(&Cmd { bus: 0, ..cmd(&[0x28; 10], &segs) }).unwrap();
    let c = isp.hw().cmds.clone();
    assert_eq!(c.len(), 4, "marker, command, two continuations");
    assert_eq!((c[1][1], c[1][18]), (3, 18));
    assert_eq!(&c[2][..2], &[TYPE_CONT, 1]);
    assert_eq!(u32::from_le_bytes([c[2][8], c[2][9], c[2][10], c[2][11]]), 0x8000_4000, "segment 4 starts the first continuation");
    assert_eq!(u32::from_le_bytes([c[3][8], c[3][9], c[3][10], c[3][11]]), 0x8000_b000, "segment 11 the second");
    assert_eq!(u32::from_le_bytes([c[3][56], c[3][57], c[3][58], c[3][59]]), 0x8001_1000, "segment 17 is the last");
}

#[test]
fn a_full_ring_refuses_and_a_command_too_big_for_the_ring_is_refused_outright() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 4);
    isp.start(FIRMWARE).unwrap();
    isp.req_in = 3; // the chip's out-pointer is still 0, so the ring has no room
    isp.hw().req_out = 0;
    assert_eq!(isp.submit(&cmd(&[0; 6], &[])), Err(SubmitError::Full), "marker and command need two entries, none is free");
    let segs: Vec<(u32, u32)> = (0..30).map(|i| (i, 1)).collect();
    assert_eq!(isp.submit(&cmd(&[0; 6], &segs)), Err(SubmitError::TooBig));
}

#[test]
fn the_interrupt_returns_each_completion_and_moves_the_response_out_pointer() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 16);
    isp.start(FIRMWARE).unwrap();
    isp.hw().next = (completion::UNDERRUN, 100);
    let d = isp.run(&cmd(&[0x28; 10], &[(0x8000_3000, 512)])).expect("completes");
    assert_eq!((d.handle, d.status(), d.completion, d.resid), (7, 2, completion::UNDERRUN, 100));
    assert!(d.sense_valid() && d.sense_len == 18 && d.state_flags & completion::STATE_GOT_TARGET != 0);
    assert_eq!(&d.sense[..4], &[0x70, 0, 5, 0]);
    assert_eq!(isp.interrupt(&mut |_| panic!("nothing left")), Irq::default());
}

#[test]
fn a_command_the_chip_answers_late_still_completes() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 16);
    isp.start(FIRMWARE).unwrap();
    isp.hw().late_us = 30_000_000;
    let d = isp.run(&cmd(&[0x28; 10], &[(0x8000_3000, 512)])).expect("completes");
    assert_eq!(d.handle, 7);
}

#[test]
fn an_asynchronous_bus_reset_is_reported_and_the_next_command_gets_a_marker() {
    let mut mem = Mem([0; 64 * 32]);
    let mut isp = chip(&mut mem, 16);
    isp.start(FIRMWARE).unwrap();
    isp.submit(&cmd(&[0; 6], &[])).unwrap();
    let h = isp.hw();
    h.regs[(reg::MBOX / 2) as usize] = ASYNC_BUS_RESET;
    h.regs[(reg::MBOX / 2) as usize + 6] = 1;
    h.regs[(reg::SEMA / 2) as usize] = 1;
    let irq = isp.interrupt(&mut |_| {});
    assert_eq!((irq.handled, irq.bus_reset), (true, 0b10));
    assert_eq!(isp.hw().regs[(reg::SEMA / 2) as usize], 0, "the mailbox is released");
    let before = isp.hw().cmds.len();
    isp.submit(&cmd(&[0; 6], &[])).unwrap();
    assert_eq!(isp.hw().cmds[before][0], TYPE_MARKER);
}

const fn mem(start: u64, len: u32) -> Range {
    Range { start, len, memory: true }
}

#[test]
fn the_register_window_comes_from_the_ranges_alone() {
    // what ScsiPort keeps for the crash dump: the I/O BAR, then the memory BAR
    let ranges = [Range { start: 0x1000, len: 0x100, memory: false }, mem(0x0a00_0000, 0x1000)];
    assert_eq!(register_window(&ranges), Some(0x0a00_0000));
}

#[test]
fn a_range_that_is_not_the_register_file_is_not_taken_for_it() {
    assert_eq!(register_window(&[]), None, "a dump with no saved ranges");
    assert_eq!(register_window(&[Range { start: 0x1000, len: 0x100, memory: false }]), None, "port space is not the memory BAR");
    assert_eq!(register_window(&[mem(0x0a00_0000, 0)]), None, "ScsiPort's empty range");
    assert_eq!(register_window(&[mem(0x0a00_0000, REGS_LEN - 1)]), None, "too short to hold the registers");
}

#[test]
fn the_ids_scsiport_matches_on_are_the_chips_pci_ids_in_hex() {
    let hex = |s: &[u8]| u16::from_str_radix(core::str::from_utf8(s).unwrap(), 16).unwrap();
    assert_eq!((hex(VENDOR_ID), hex(DEVICE_ID)), (PCI_VENDOR, PCI_DEVICE));
}

#[test]
fn the_rings_fit_what_the_crash_dump_leaves_for_the_uncached_extension() {
    // ql12160 asks for no SRB extension
    assert_eq!(dump_uncached_room(0), 8168);
    assert!(QUEUE_BYTES <= dump_uncached_room(0), "{QUEUE_BYTES} bytes asked, {} left", dump_uncached_room(0));
}

#[test]
fn the_response_ring_holds_a_status_for_every_command_in_flight_and_a_marker_per_bus() {
    assert!(usize::from(RESP_RING) > MAX_OUT + BUSES);
}

#[test]
fn more_commands_than_the_response_ring_holds_complete_one_after_another() {
    #[repr(C, align(64))]
    struct Rings([u8; QUEUE_BYTES]);
    let mut rings = Rings([0; QUEUE_BYTES]);
    let p = rings.0.as_mut_ptr();
    let q = Queues {
        req: p,
        resp: unsafe { p.add(usize::from(REQ_RING) * ENTRY) },
        req_bus: 0x8000_1000,
        resp_bus: 0x8000_2000,
        req_n: REQ_RING,
        resp_n: RESP_RING,
    };
    let mut isp = Isp::new(Sim::new(&q), q);
    isp.start(FIRMWARE).unwrap();
    for h in 1..=u32::from(RESP_RING) * 2 + 3 {
        let d = isp.run(&Cmd { handle: h, ..cmd(&[0; 6], &[]) }).expect("completes");
        assert_eq!(d.handle, h);
    }
}
