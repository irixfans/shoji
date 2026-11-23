extern crate std;
use std::collections::VecDeque;
use std::vec::Vec;

use crate::backend::*;
use crate::dma::{self, Desc};
use crate::hpc3::{ctrl, set_descriptor_endian_little, Reg as Hpc, GIO_MISC, GIO_MISC_DESC_LITTLE};
use crate::scsi::*;
use crate::wd33c93::{aux, cmd, reg, st};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    R8(u32, u8),
    W8(u32, u8),
    R32(u32, u32),
    W32(u32, u32),
    Sync,
}

/// A recording register backend with just enough WD33C93A behind it for the
/// tests to script interrupts: indirect addressing, a register file, an
/// interrupt flag cleared by reading the status register, a data FIFO.
struct Fake {
    ops: Vec<Op>,
    addr: u8,
    wd: [u8; 32],
    int: bool,
    busy: bool,
    fifo: VecDeque<u8>,
    hpc: std::collections::HashMap<u32, u32>,
    stalls: u32,
    answer_reset: bool,
    /// Times the channel's ch_active went from 0 to 1.
    activations: u32,
}

const WD: u32 = Layout::SCSI0.wd;
const DMA: u32 = Layout::SCSI0.dma;

impl Fake {
    fn new() -> Self {
        Fake { ops: Vec::new(), addr: 0, wd: [0; 32], int: false, busy: false,
               fifo: VecDeque::new(), hpc: Default::default(), stalls: 0, answer_reset: true,
               activations: 0 }
    }
    /// Power-on state of the SCSI channel: ch_reset set (HPC3 3.3).
    fn power_on(mut self) -> Self {
        self.hpc.insert(DMA + Hpc::Ctrl as u32, ctrl::RESET);
        self
    }
    /// The HPC3 clears ch_active itself when a chain ends.
    fn channel_finished(&mut self) {
        *self.hpc.entry(DMA + Hpc::Ctrl as u32).or_insert(0) &= !ctrl::ACTIVE;
    }
    fn raise(&mut self, status: u8) {
        self.wd[reg::SCSI_STATUS as usize] = status;
        self.int = true;
    }
    fn aux(&self) -> u8 {
        (if self.int { aux::INT } else { 0 })
            | (if self.busy { aux::BSY } else { 0 })
            | (if self.fifo.is_empty() { 0 } else { aux::DBR })
    }
}

impl Backend for Fake {
    fn read8(&mut self, off: u32) -> u8 {
        let v = if off == WD {
            self.aux()
        } else if off == WD + 4 {
            let r = self.addr as usize;
            match self.addr {
                reg::SCSI_STATUS => { self.int = false; self.wd[r] }
                reg::DATA => self.fifo.pop_front().unwrap_or(0),
                _ => self.wd[r],
            }
        } else { panic!("read8 {off:#x}") };
        self.ops.push(Op::R8(off, v));
        v
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.ops.push(Op::W8(off, v));
        if off == WD { self.addr = v; }
        else if off == WD + 4 {
            self.wd[self.addr as usize] = v;
            // a Reset command answers with the reset status
            if self.answer_reset && self.addr == reg::COMMAND && v == cmd::RESET {
                let eaf = self.wd[reg::OWN_ID as usize] & 0x08 != 0;
                self.raise(if eaf { st::RESET_EAF } else { st::RESET });
            }
        }
        else { panic!("write8 {off:#x}") }
    }
    fn read32(&mut self, off: u32) -> u32 {
        assert!(!(WD..WD + 8).contains(&off), "WD33C93A is an 8-bit device: read32 {off:#x}");
        let v = *self.hpc.get(&off).unwrap_or(&0);
        self.ops.push(Op::R32(off, v));
        v
    }
    fn write32(&mut self, off: u32, v: u32) {
        assert!(!(WD..WD + 8).contains(&off), "WD33C93A is an 8-bit device: write32 {off:#x}");
        self.ops.push(Op::W32(off, v));
        let mut v = v;
        if off == DMA + Hpc::Ctrl as u32 {
            // HPC3 3.3: ch_active takes the written value only when ch_active_mask
            // is 0, and cannot become 1 while ch_reset is set; the mask bit
            // is write-only.
            let old = *self.hpc.get(&off).unwrap_or(&0);
            let active = if v & ctrl::ACTIVE_MASK != 0 || v & ctrl::RESET != 0 {
                old & ctrl::ACTIVE
            } else {
                v & ctrl::ACTIVE
            };
            if active != 0 && old & ctrl::ACTIVE == 0 {
                self.activations += 1;
            }
            v = (v & !(ctrl::ACTIVE | ctrl::ACTIVE_MASK)) | active;
            // the channel finishes a flush at once
            if v & ctrl::FLUSH != 0 {
                v &= !ctrl::ACTIVE;
            }
        }
        self.hpc.insert(off, v);
    }
    fn sync(&mut self) { self.ops.push(Op::Sync); }
    fn stall_us(&mut self, _: u32) { self.stalls += 1; }
}

fn fake_regs(f: Fake) -> Regs<Fake> {
    Regs::new(f, Layout::SCSI0)
}

fn ctl() -> Controller<Fake> {
    Controller::new(fake_regs(Fake::new()), Config::INDY)
}

/// The (register, value) pairs written through the indirect window.
fn wd_writes(ops: &[Op]) -> Vec<(u8, u8)> {
    let mut addr = 0;
    let mut out = Vec::new();
    for op in ops {
        match *op {
            Op::W8(o, v) if o == WD => addr = v,
            Op::W8(o, v) if o == WD + 4 => out.push((addr, v)),
            _ => {}
        }
    }
    out
}

/// HPC3 register writes as (offset in channel window, documented value).
fn hpc_writes(ops: &[Op]) -> Vec<(u32, u32)> {
    ops.iter().filter_map(|o| match *o {
        Op::W32(off, v) => Some((off - DMA, v)),
        _ => None,
    }).collect()
}

fn request(cdb: &[u8], dir: Dir, len: u32) -> Request {
    let mut c = [0u8; 12];
    c[..cdb.len()].copy_from_slice(cdb);
    Request { target: 3, lun: 0, cdb: c, cdb_len: cdb.len() as u8, dir, len }
}

const CHAIN: u32 = 0x0020_0000;

#[test]
fn word_registers_are_not_swapped_and_byte_registers_use_lane_zero() {
    assert!(!WORD_SWAP && LANE == 0);
    let mut r = fake_regs(Fake::new());
    r.hpc_write(Hpc::Ctrl, ctrl::ACTIVE);
    assert_eq!(r.b.ops.last(), Some(&Op::W32(DMA + 0x1004, ctrl::ACTIVE)));
    r.wd_write(reg::CONTROL, 0x20);
    assert_eq!(&r.b.ops[r.b.ops.len() - 2..], [Op::W8(WD, 1), Op::W8(WD + 4, 0x20)]);
}

#[test]
fn descriptor_endian_bit_is_set_without_disturbing_the_rest_of_gio_misc() {
    let mut r = fake_regs(Fake::new());
    r.b.hpc.insert(GIO_MISC, 1);
    set_descriptor_endian_little(&mut r);
    assert_eq!(r.b.hpc[&GIO_MISC], 1 | GIO_MISC_DESC_LITTLE);
}

#[test]
fn chain_splits_at_pages_and_ends_with_a_zero_length_eox() {
    let mut out = [Desc::default(); 8];
    // 6000 bytes starting 0x800 into a page: 2048 + 3952
    let runs = [(0x1000_0800u32, 6000u32)];
    let n = dma::build(&mut out, CHAIN, runs.into_iter()).unwrap();
    assert_eq!(n, 3);
    assert_eq!((out[0].buf, out[0].cnt, out[0].next), (0x1000_0800, 2048, CHAIN + 16));
    assert_eq!((out[1].buf, out[1].cnt, out[1].next), (0x1000_1000, 3952, CHAIN + 32));
    assert_eq!((out[2].buf, out[2].cnt), (0, 0x8000_0000));
}

#[test]
fn chain_keeps_separate_runs_separate() {
    let mut out = [Desc::default(); 8];
    let runs = [(0x1000_0000u32, 512u32), (0x2000_0000, 512)];
    let n = dma::build(&mut out, CHAIN, runs.into_iter()).unwrap();
    assert_eq!(n, 3);
    assert_eq!((out[1].buf, out[1].cnt), (0x2000_0000, 512));
}

#[test]
fn chain_rejects_overflow_and_misalignment() {
    let mut out = [Desc::default(); 2];
    let runs = [(0x1000u32, 100u32), (0x3000, 100)];
    assert_eq!(dma::build(&mut out, CHAIN, runs.into_iter()), Err(dma::ChainError::TooLong));
    assert_eq!(dma::build(&mut out, CHAIN + 4, [(0u32, 1u32)].into_iter()), Err(dma::ChainError::Unaligned));
}

#[test]
fn init_resets_channel_then_chip() {
    let mut c = ctl();
    c.init().unwrap();
    let ops = &c.regs.b.ops;
    assert_eq!(hpc_writes(ops), [(0x1004, ctrl::RESET), (0x1004, 0)]);
    assert_eq!(wd_writes(ops), [(reg::OWN_ID, 7 | 0x80 | 0x08), (reg::COMMAND, cmd::RESET)]);
}

#[test]
fn init_reports_a_chip_that_never_answers() {
    let mut c = ctl();
    c.regs.b.answer_reset = false;
    assert_eq!(c.init(), Err(InitError::NoInterrupt));
}

#[test]
fn inquiry_programs_the_select_and_transfer_and_completes_on_0x16() {
    let mut c = ctl();
    c.start(&request(&[0x12, 0, 0, 0, 36, 0], Dir::In, 36), CHAIN).unwrap();
    let w = wd_writes(&c.regs.b.ops);
    assert_eq!(w, [
        (reg::DEST_ID, 0x40 | 3), (reg::TARGET_LUN, 0), (reg::SOURCE_ID, 0),
        (reg::CONTROL, 0x20), (reg::SYNC, 0), (reg::TIMEOUT, 63),
        (3, 0x12), (4, 0), (5, 0), (6, 0), (7, 36), (8, 0),
        (0x12, 0), (0x13, 0), (0x14, 36),
        (reg::COMMAND_PHASE, 0), (reg::COMMAND, cmd::SEL_ATN_XFER),
    ]);
    assert_eq!(hpc_writes(&c.regs.b.ops), [
        (0x1004, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE_MASK), (0x0004, CHAIN),
        (0x1004, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE)]);
    // the stores are ordered ahead of the start: sync, then a read of the channel
    let ops = &c.regs.b.ops;
    let s = ops.iter().position(|o| *o == Op::Sync).unwrap();
    // ch_active_mask is write-only, so the read shows only the endian bit
    assert_eq!(ops[s + 1], Op::R32(DMA + 0x1004, ctrl::ENDIAN_LITTLE));
    assert_eq!(ops[s + 2], Op::W32(DMA + 0x1004, ctrl::ENDIAN_LITTLE | ctrl::ACTIVE));

    c.regs.b.wd[reg::TARGET_LUN as usize] = 0; // GOOD
    c.regs.b.wd[0x14] = 0; // the chip counted all 36 bytes
    c.regs.b.raise(st::SEL_XFER_DONE);
    c.regs.b.ops.clear();
    let done = c.interrupt();
    assert_eq!(done, Irq::Handled(Some(Completion { result: Ok(()), scsi_status: 0, transferred: 36 })));
    // a receive is flushed to memory, then the channel is cleared
    assert_eq!(hpc_writes(&c.regs.b.ops),
               [(0x1004, ctrl::ENDIAN_LITTLE | ctrl::FLUSH | ctrl::ACTIVE_MASK), (0x1004, 0)]);
    assert!(!c.busy());
}

#[test]
fn start_clears_power_on_channel_reset_and_leaves_active_to_the_last_write() {
    let mut c = Controller::new(fake_regs(Fake::new().power_on()), Config::INDY);
    c.start(&request(&[0x12, 0, 0, 0, 36, 0], Dir::In, 36), CHAIN).unwrap();
    let w = hpc_writes(&c.regs.b.ops);
    assert!(w[0].1 & ctrl::RESET == 0, "ch_reset must be 0 before ch_active is set");
    assert!(w[0].1 & ctrl::ACTIVE_MASK != 0 && w[0].1 & ctrl::ACTIVE == 0, "setup must not touch ch_active");
    assert!(w[2].1 & ctrl::ACTIVE_MASK == 0 && w[2].1 & ctrl::ACTIVE != 0);
    assert_eq!(c.regs.b.hpc[&(DMA + 0x1004)], ctrl::ENDIAN_LITTLE | ctrl::ACTIVE);
    assert_eq!(c.regs.b.activations, 1);
}

#[test]
fn flush_does_not_restart_a_channel_that_already_finished() {
    let mut c = ctl();
    c.start(&request(&[0x12, 0, 0, 0, 36, 0], Dir::In, 36), CHAIN).unwrap();
    // the chain ended on its own: HPC3 dropped ch_active before the chip's interrupt
    c.regs.b.channel_finished();
    c.regs.b.wd[0x14] = 0;
    c.regs.b.raise(st::SEL_XFER_DONE);
    assert!(matches!(c.interrupt(), Irq::Handled(Some(Completion { result: Ok(()), .. }))));
    assert_eq!(c.regs.b.activations, 1, "only the start may set ch_active");
}

#[test]
fn read10_uses_a_ten_byte_cdb_and_data_in() {
    let mut c = ctl();
    let cdb = [0x28, 0, 0, 0, 0x10, 0, 0, 0, 8, 0];
    c.start(&request(&cdb, Dir::In, 4096), CHAIN).unwrap();
    let w = wd_writes(&c.regs.b.ops);
    let cdb_writes: Vec<_> = w.iter().filter(|(r, _)| (3..=0x0e).contains(r)).collect();
    assert_eq!(cdb_writes.len(), 10);
    assert_eq!(*cdb_writes[0], (3, 0x28));
    assert_eq!(*cdb_writes[9], (12, 0));
    assert!(w.contains(&(0x13, 0x10)) && w.contains(&(0x14, 0)));
    assert_eq!(w.last(), Some(&(reg::COMMAND, cmd::SEL_ATN_XFER)));
}

#[test]
fn write10_sets_the_out_direction_and_skips_the_flush() {
    let mut c = ctl();
    let cdb = [0x2a, 0, 0, 0, 0x10, 0, 0, 0, 1, 0];
    c.start(&request(&cdb, Dir::Out, 512), CHAIN).unwrap();
    let w = wd_writes(&c.regs.b.ops);
    assert!(w.contains(&(reg::DEST_ID, 3)), "no data-in expectation for a write");
    let out = ctrl::ENDIAN_LITTLE | ctrl::DIR_OUT;
    assert_eq!(hpc_writes(&c.regs.b.ops),
               [(0x1004, out | ctrl::ACTIVE_MASK), (0x0004, CHAIN), (0x1004, out | ctrl::ACTIVE)]);

    c.regs.b.wd[0x13] = 0;
    c.regs.b.wd[0x14] = 0;
    c.regs.b.raise(st::SEL_XFER_DONE);
    c.regs.b.ops.clear();
    assert!(matches!(c.interrupt(), Irq::Handled(Some(Completion { result: Ok(()), transferred: 512, .. }))));
    assert_eq!(hpc_writes(&c.regs.b.ops), [(0x1004, 0)]);
}

#[test]
fn check_condition_status_comes_from_the_target_lun_register() {
    let mut c = ctl();
    c.start(&request(&[0, 0, 0, 0, 0, 0], Dir::None, 0), 0).unwrap();
    assert!(hpc_writes(&c.regs.b.ops).is_empty(), "no data phase, no DMA");
    c.regs.b.wd[reg::TARGET_LUN as usize] = 2;
    c.regs.b.raise(st::SEL_XFER_DONE);
    assert_eq!(c.interrupt(), Irq::Handled(Some(Completion { result: Ok(()), scsi_status: 2, transferred: 0 })));
}

#[test]
fn selection_timeout_stops_the_channel() {
    let mut c = ctl();
    c.start(&request(&[0x12, 0, 0, 0, 36, 0], Dir::In, 36), CHAIN).unwrap();
    c.regs.b.raise(st::SEL_TIMEOUT);
    c.regs.b.ops.clear();
    let Irq::Handled(Some(done)) = c.interrupt() else { panic!() };
    assert_eq!(done.result, Err(Failure::SelectionTimeout));
    assert!(hpc_writes(&c.regs.b.ops).contains(&(0x1004, 0)));
}

#[test]
fn the_isr_reads_chip_status_then_the_channel_control_register() {
    let mut c = ctl();
    c.start(&request(&[0, 0, 0, 0, 0, 0], Dir::None, 0), 0).unwrap();
    c.regs.b.raise(st::SEL_XFER_DONE);
    c.regs.b.ops.clear();
    c.interrupt();
    let ops = &c.regs.b.ops;
    let status = ops.iter().position(|o| *o == Op::W8(WD, reg::SCSI_STATUS)).unwrap();
    let hpc = ops.iter().position(|o| matches!(o, Op::R32(off, _) if *off == DMA + 0x1004)).unwrap();
    assert!(status < hpc);
}

#[test]
fn interrupt_state_machine_ignores_foreign_and_stray_interrupts() {
    let mut c = ctl();
    assert_eq!(c.interrupt(), Irq::NotMine);
    // bus-free after a completed command arrives with the controller idle
    c.regs.b.raise(st::DISCONNECT);
    assert_eq!(c.interrupt(), Irq::Handled(None));
    assert!(!c.regs.b.int);
}

#[test]
fn second_start_while_running_is_refused() {
    let mut c = ctl();
    let r = request(&[0, 0, 0, 0, 0, 0], Dir::None, 0);
    c.start(&r, 0).unwrap();
    assert_eq!(c.start(&r, 0), Err(StartError::Busy));
}

#[test]
fn start_clears_a_pending_bus_free_interrupt_first() {
    let mut c = ctl();
    c.regs.b.raise(st::DISCONNECT);
    c.start(&request(&[0, 0, 0, 0, 0, 0], Dir::None, 0), 0).unwrap();
    assert!(!c.regs.b.int);
}

#[test]
fn short_data_phase_finishes_status_and_message_by_hand() {
    let mut c = ctl();
    c.start(&request(&[0x12, 0, 0, 0, 255, 0], Dir::In, 255), CHAIN).unwrap();
    // target sent 36 bytes then went to Status; the chip still counts 219
    c.regs.b.wd[0x12] = 0;
    c.regs.b.wd[0x13] = 0;
    c.regs.b.wd[0x14] = 219;
    c.regs.b.fifo.push_back(0x00); // status byte
    c.regs.b.raise(st::UNEXPECTED_BASE | 0b011);
    assert_eq!(c.interrupt(), Irq::Handled(None));
    assert!(c.busy());

    c.regs.b.fifo.push_back(0x00); // Command Complete
    c.regs.b.raise(st::XFER_DONE_BASE | 0b111);
    assert_eq!(c.interrupt(), Irq::Handled(None));

    c.regs.b.raise(st::PAUSED_MSG_IN);
    assert_eq!(c.interrupt(), Irq::Handled(None));
    assert_eq!(wd_writes(&c.regs.b.ops).last(), Some(&(reg::COMMAND, cmd::NEGATE_ACK)));

    c.regs.b.raise(st::DISCONNECT);
    assert_eq!(c.interrupt(),
               Irq::Handled(Some(Completion { result: Ok(()), scsi_status: 0, transferred: 36 })));
    let cmds: Vec<u8> = wd_writes(&c.regs.b.ops).into_iter()
        .filter(|(r, _)| *r == reg::COMMAND).map(|(_, v)| v).collect();
    assert_eq!(cmds, [cmd::SEL_ATN_XFER, cmd::TRANSFER_INFO | cmd::SBT,
                      cmd::TRANSFER_INFO | cmd::SBT, cmd::NEGATE_ACK]);
}

#[test]
fn unhandled_phase_fails_the_request_and_resets() {
    let mut c = ctl();
    c.start(&request(&[0x12, 0, 0, 0, 36, 0], Dir::In, 36), CHAIN).unwrap();
    c.regs.b.raise(st::UNEXPECTED_BASE | 0b110);
    let Irq::Handled(Some(done)) = c.interrupt() else { panic!() };
    assert_eq!(done.result, Err(Failure::Phase(0x4e)));
    assert!(!c.busy());
}

#[test]
fn reset_drops_the_running_request() {
    let mut c = ctl();
    c.start(&request(&[0, 0, 0, 0, 0, 0], Dir::None, 0), 0).unwrap();
    let (lost, r) = c.reset();
    assert!(r.is_ok());
    assert_eq!(lost.unwrap().result, Err(Failure::Reset));
    assert!(!c.busy());
}

#[test]
fn timeout_register_follows_the_clock() {
    assert_eq!(crate::wd33c93::timeout_value(250, 20), 63);
    assert_eq!(crate::wd33c93::timeout_value(1000, 20), 250);
}
