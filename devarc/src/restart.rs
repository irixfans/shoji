//! ARC restart blocks, one per CPU, chained from the SPB. Only CPU 0 runs; a
//! later SMP bring-up appends blocks with `chain`.
use crate::cpu::Global;
use crate::mem::{rd32, wr32};

pub const SIGNATURE: u32 = 0x4254_5352;
const WORDS: usize = 16;
/// ARC header words before the save area; the save area is the rest.
const HEADER_WORDS: usize = 10;
pub const MAX_CPUS: usize = 4;
const BLOCK_BYTES: u32 = (WORDS * 4) as u32;

static BLOCKS: Global<[[u32; WORDS]; MAX_CPUS]> = Global::new([[0; WORDS]; MAX_CPUS]);

fn addr(i: usize) -> u32 {
    BLOCKS.m()[i].as_ptr() as u32
}

/// Build the block for processor `id` (index `i`) and link it after block i-1.
pub fn chain(i: usize, id: u32, ready: bool) {
    let b = &mut BLOCKS.m()[i];
    b[0] = SIGNATURE;
    b[1] = BLOCK_BYTES;
    b[2] = 1 | (2 << 16); // Version 1, Revision 2 (two halfwords)
    b[3] = 0; // NextRSTB
    b[4] = 0; // RestartAddress: the OS fills it in if it supports restart
    b[5] = 0; // BootMasterId: CPU 0
    b[6] = id;
    b[7] = if ready { 0x40 } else { 0 }; // BootStatus: ProcessorReady
    b[8] = 0;
    b[9] = ((WORDS - HEADER_WORDS) * 4) as u32; // SaveAreaLength
    // save area: word 0 is a0 and word 1 the entry address of a processor being started
    let sum = b.iter().fold(0u32, |s, w| s.wrapping_add(*w));
    b[8] = sum.wrapping_neg();
    if i > 0 {
        let prev = i - 1;
        unsafe {
            wr32(addr(prev) + 12, addr(i));
            // The previous block's checksum covers its link, so redo it.
            let pb = &mut BLOCKS.m()[prev];
            pb[8] = 0;
            let s = pb.iter().fold(0u32, |s, w| s.wrapping_add(*w));
            pb[8] = s.wrapping_neg();
        }
    }
}

pub fn first() -> u32 {
    addr(0)
}

pub fn boot_started(i: usize) {
    // BootStarted and BootFinished are set just before control is transferred.
    unsafe {
        let a = addr(i) + 28;
        let v = rd32(a) | 0x3;
        wr32(a, v);
        let b = &mut BLOCKS.m()[i];
        b[8] = 0;
        let s = b.iter().fold(0u32, |s, w| s.wrapping_add(*w));
        b[8] = s.wrapping_neg();
    }
}
