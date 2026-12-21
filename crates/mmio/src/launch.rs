//! Starting a processor as IRIX does on an Origin: through the PROM's launch entry (reset-vector slot 0x38) to a processor
//! that waits in the PROM's loop, for the IP27 and IP35 HALs.
use crate::{Backend, UNCACHED_MEMORY};

pub const LAUNCH_SLOT: u32 = 0x38;
pub const STATE_SLOT: u32 = 0x48;
/// Polls, a millisecond apart, before a processor that never waits or never takes its request is given up on.
pub const POLLS: u32 = 10_000;
const DIRECTORY: u64 = 0x2000;
const DIRECTORY_SIGNATURE: u64 = 0x434d_5f53_505f_5357;
/// What the PROM's loop writes at the head of its launch block on every pass.
const LOOP_SIGNATURE: u64 = 0xaddb_ead2_addb_ead3;
/// The state entry's answer while a request is posted and not yet taken.
const POSTED: u64 = 1;

/// A doubleword of the PROM's tables, which both its builds keep in SGI's big-endian order (`ip27/prom/src/hw.rs`).
fn sgi<B: Backend>(b: &mut B, pa: u64) -> u64 {
    b.read64(pa | UNCACHED_MEMORY).swap_bytes()
}

/// Whether the node whose memory starts at `node` holds the PROM's directory. After the chain loader's reset, where nothing of the
/// PROM runs, the layer clears the boot node's.
pub fn prom_route<B: Backend>(b: &mut B, node: u64) -> bool {
    sgi(b, node + DIRECTORY) == DIRECTORY_SIGNATURE
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launched {
    Taken,
    NotTaken,
    NeverWaited,
}

/// Launches `entry(arg)` on `slice` of node `nasid` (memory at `node`) and waits for it to be taken, as the kernel does. The loop
/// clears its block when it starts a pass, so the request goes out only once the processor waits there.
pub fn launch<B: Backend>(b: &mut B, node: u64, nasid: u8, slice: u8, entry: u32, arg: u32, mut pause: impl FnMut(&mut B)) -> Launched {
    if !prom_route(b, node) {
        return Launched::NeverWaited;
    }
    // the block as the loop finds it: the directory's first entry, offset +8 and stride +40
    let block = node + sgi(b, node + DIRECTORY + 8) + u64::from(slice) * sgi(b, node + DIRECTORY + 40);
    let mut polls = 0;
    while !(sgi(b, block) == LOOP_SIGNATURE && sgi(b, block + 8) == 0) {
        if polls == POLLS {
            return Launched::NeverWaited;
        }
        pause(b);
        polls += 1;
    }
    let (nasid, slice) = (u64::from(nasid), u64::from(slice));
    let kseg = |v: u32| v as i32 as i64 as u64;
    b.prom_call(LAUNCH_SLOT, [nasid, slice, kseg(entry), kseg(arg), 0, 0]);
    for _ in 0..POLLS {
        if b.prom_call(STATE_SLOT, [nasid, slice, 0, 0, 0, 0]) != POSTED {
            return Launched::Taken;
        }
        pause(b);
    }
    Launched::NotTaken
}

#[cfg(all(target_arch = "mips", feature = "kx"))]
extern "C" {
    fn mmio_launched();
    fn mmio_launched_calias_off();
}

/// The entry to launch with the ARC restart block as the argument: it starts the processor at the block's saved a0 and entry
/// address, as the layer's park code does. `calias_off`: the IP27's, which also turns its Hub's cached alias off.
#[cfg(all(target_arch = "mips", feature = "kx"))]
pub fn started(calias_off: bool) -> u32 {
    let f: unsafe extern "C" fn() = if calias_off { mmio_launched_calias_off } else { mmio_launched };
    f as usize as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::Recorder;

    const NODE1: u64 = 1 << 32;
    const LOOP: u64 = 0xaddb_ead2_addb_ead3;

    /// The PROM's tables as an LE processor reads them: in SGI's big-endian order.
    fn sgi(r: &mut Recorder, pa: u64, v: u64) {
        r.regs.insert(pa | UNCACHED_MEMORY, v.swap_bytes());
    }

    fn directory(r: &mut Recorder, node: u64) {
        sgi(r, node + 0x2000, 0x434d_5f53_505f_5357);
        sgi(r, node + 0x2008, 0x2400);
        sgi(r, node + 0x2028, 0x200);
    }

    /// Node 3's slice 1 in the PROM's loop, after `late` polls that find its block not set up yet.
    fn waiting_on_node3(late: usize) -> Recorder {
        let mut r = Recorder::new();
        let node = 3 << 32;
        directory(&mut r, node);
        sgi(&mut r, node + 0x2600, LOOP);
        for _ in 0..late {
            r.queue((node + 0x2600) | UNCACHED_MEMORY, 0);
        }
        r
    }

    #[test]
    fn a_launch_passes_the_six_arguments_and_waits_for_the_request_to_be_taken() {
        let mut r = waiting_on_node3(0);
        r.prom_answers.extend([0, 1, 1, 2]);
        let mut pauses = 0;
        assert_eq!(launch(&mut r, 3 << 32, 3, 1, 0x8012_3450, 0x8000_1040, |_| pauses += 1), Launched::Taken);
        let entry = 0xffff_ffff_8012_3450;
        let arg = 0xffff_ffff_8000_1040;
        assert_eq!(
            r.prom_calls(),
            [(LAUNCH_SLOT, [3, 1, entry, arg, 0, 0]), (STATE_SLOT, [3, 1, 0, 0, 0, 0]), (STATE_SLOT, [3, 1, 0, 0, 0, 0]), (STATE_SLOT, [3, 1, 0, 0, 0, 0])]
        );
        assert_eq!(pauses, 2);
    }

    #[test]
    fn a_processor_still_booting_is_launched_once_it_waits() {
        // the loop clears its block when it starts, so a request posted earlier would be lost
        let mut r = waiting_on_node3(5);
        r.prom_answers.extend([0, 2]);
        let mut pauses = 0;
        let mut calls_at_pause = std::vec::Vec::new();
        assert_eq!(launch(&mut r, 3 << 32, 3, 1, 0x8000_0000, 0, |b| { pauses += 1; calls_at_pause.push(b.prom_calls().len()) }), Launched::Taken);
        assert_eq!(pauses, 5);
        assert!(calls_at_pause.iter().all(|&n| n == 0), "launched before the processor waited");
    }

    #[test]
    fn a_launched_processor_is_not_waiting() {
        let mut r = waiting_on_node3(0);
        sgi(&mut r, (3 << 32) + 0x2608, 1);
        assert_eq!(launch(&mut r, 3 << 32, 3, 1, 0x8000_0000, 0, |_| {}), Launched::NeverWaited);
        assert!(r.prom_calls().is_empty());
    }

    #[test]
    fn a_node_without_the_directory_is_not_launched() {
        let mut r = Recorder::new();
        sgi(&mut r, NODE1 + 0x2600, LOOP);
        assert_eq!(launch(&mut r, NODE1, 1, 1, 0x8000_0000, 0, |_| {}), Launched::NeverWaited);
        assert!(r.prom_calls().is_empty() && r.io_writes().is_empty());
    }

    #[test]
    fn a_processor_that_never_waits_is_not_launched() {
        let mut r = waiting_on_node3(POLLS as usize + 1);
        assert_eq!(launch(&mut r, 3 << 32, 3, 1, 0x8000_0000, 0, |_| {}), Launched::NeverWaited);
        assert!(r.prom_calls().is_empty());
    }

    #[test]
    fn a_request_never_taken_is_given_up() {
        let mut r = waiting_on_node3(0);
        r.prom_answers.extend(core::iter::once(0).chain(core::iter::repeat_n(1, POLLS as usize + 1)));
        assert_eq!(launch(&mut r, 3 << 32, 3, 1, 0x8000_0000, 0, |_| {}), Launched::NotTaken);
        assert_eq!(r.prom_calls().len(), 1 + POLLS as usize);
    }

    #[test]
    fn the_proms_directory_marks_its_route() {
        let mut r = Recorder::new();
        directory(&mut r, 1 << 33);
        assert!(prom_route(&mut r, 1 << 33));
        r.regs.insert(0x2000 | UNCACHED_MEMORY, 0x434d_5f53_505f_5357);
        assert!(!prom_route(&mut r, 0), "a signature in the processor's own order is not the PROM's");
    }
}
