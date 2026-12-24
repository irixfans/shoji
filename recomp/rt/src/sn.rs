//! What the Origin PROMs' hand-written routines share: the fault report, and for the PROMs that run before there is RAM
//! the cache clears and the cache-as-RAM claim.

use crate::Frame;
use core::ptr::write_volatile;

/// The node's Hub or Bedrock registers, uncached.
const HUB: usize = 0x9200_0000_0100_0000;

/// Leaves Cause, the PC and BadVAddr in the processor-number register, as SGI's handlers do, and returns the lamp code:
/// 0xc0 plus the exception code, or 0xff at error level, where the PC is ErrorEPC.
///
/// # Safety
/// Kernel mode with 64-bit addressing.
pub unsafe fn report_fault(frame: &Frame) -> u8 {
    let error = frame.status & 4 != 0;
    let pc = if error { crate::dmfc0::<30>() } else { frame.epc as u64 };
    for value in [frame.cause as u64, pc, frame.bad_vaddr as u64] {
        write_volatile((HUB + 0x20) as *mut u64, value.to_be());
    }
    if error {
        0xff
    } else {
        0xc0 | (frame.cause >> 2) as u8 & 31
    }
}
