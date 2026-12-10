extern crate std;
use std::boxed::Box;
use std::vec::Vec;

use hpc3::{Layout, Regs};
use mmio::Block as RegBlock;

use crate::enet::{Block, Nic, Shared, SHARED_BYTES};
use crate::{reg, tx_cmd};

const SEEQ: u32 = Layout::ENET.wd;

/// Reads 0 everywhere, so register 0 identifies an 80C03; every Seeq write is kept.
#[derive(Default)]
struct Log {
    seeq: Vec<(u8, u8)>,
}

impl RegBlock for Log {
    fn read8(&mut self, _: u32) -> u8 {
        0
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.seeq.push((((off - SEEQ) / 4) as u8, v));
    }
    fn read32(&mut self, _: u32) -> u32 {
        0
    }
    fn write32(&mut self, _: u32, _: u32) {}
    fn sync(&mut self) {}
    fn stall_us(&mut self, _: u32) {}
}

struct Uncached;

impl Shared for Uncached {
    fn sync(&mut self, _: usize, _: usize) {}
}

#[repr(C, align(4096))]
struct Mem([u8; SHARED_BYTES]);

#[test]
fn service_leaves_the_seeq_transmit_interrupts_enabled() {
    let mut mem = Box::new(Mem([0; SHARED_BYTES]));
    let blk = Block { va: mem.0.as_mut_ptr(), pa: 0x0100_0000 };
    let mut nic = unsafe { Nic::new(Regs::new(Log::default(), Layout::ENET), blk, Uncached, [2, 0, 0, 0, 0, 1]) }.unwrap();
    nic.init().unwrap();
    nic.service();
    // the transmit command carries the interrupt enables and the bank: the last write to it must
    // still enable all four, or the HPC3 never hears a frame has gone and never marks it sent
    let last = nic.regs.b.seeq.iter().rev().find(|w| w.0 == reg::TX).unwrap().1;
    assert_eq!(last & tx_cmd::INT_ALL, tx_cmd::INT_ALL);
    assert_eq!(last & tx_cmd::BANK2, tx_cmd::BANK2);
}
