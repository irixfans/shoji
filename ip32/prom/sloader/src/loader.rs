//! The loader proper, after reset has built the cache-resident stack: find
//! `post1` and `firmware`, hand over to `post1`, and fall back to the serial
//! recovery loader when that is impossible or `post1` returns.

use crate::hw::Hw;
use crate::regs;
use crate::segment::{self, Window};

/// Clear the two lamp bits of the ISA miscellaneous register as two word
/// accesses, high word first.
fn clear_lamps(h: &mut impl Hw) {
    let hi = h.r32(regs::MACE_ISA_MISC);
    let lo = h.r32(regs::MACE_ISA_MISC + 4);
    h.w32(regs::MACE_ISA_MISC, hi);
    h.w32(regs::MACE_ISA_MISC + 4, lo & !regs::ISA_MISC_LAMPS);
}

/// Everything before the endless fallback: look for the two segments, clear
/// the lamps, and enter `post1` with the start reason, the `firmware`
/// segment and the battery counter. Returns when `post1` is missing, the
/// firmware is missing, or `post1` returns.
pub fn boot<H: Hw>(h: &mut H, w: &Window, reason: u32, battery: i32) {
    // A shifted loader takes the post1 after itself, the one built for its byte order.
    let own = Window { base: regs::FLASH_BASE + regs::FLASH_SHIFT, ..*w };
    let post1 = segment::find_checked(h, &own, b"post1");
    let firmware = segment::find_segment(h, w, b"firmware", 0);
    clear_lamps(h);
    if post1 != 0 && firmware != 0 && h.call(post1, reason, firmware, battery) == 0 {
        return;
    }
    clear_lamps(h);
}

/// Called by the reset sequence once the stack exists. Never returns.
#[cfg(target_arch = "mips")]
#[unsafe(no_mangle)]
pub extern "C" fn loader_main(reason: u32, battery: i32) -> ! {
    let mut bus = crate::hw::Mmio;
    boot(&mut bus, &segment::FLASH, reason, battery);
    loop {
        crate::serial::recover(&mut bus);
    }
}
