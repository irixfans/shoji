//! What the miniport hands the display driver once the firmware runs: the event page, the desktop's context memory and a fixed pool of
//! GL contexts' memory, each as the pair of words the packets name it with and the kernel address the host reads it at. A display
//! driver cannot allocate contiguous memory, so the miniport does it once at start-up and this record carries the result across.
use crate::attach::Pipe;
use crate::events::{EventPage, HostPage};
use crate::glctx::{Addr, Slot};
use crate::startup::Memory;
use cmd_core::Wait;
use mmio::Lane;

/// The miniport's private request for [`StartReply`]. The kernel addresses are pointer-sized: both drivers are 32-bit.
pub const IOCTL_START: u32 = 0x0023_2010;
/// GL contexts the miniport has memory for; the desktop's is separate.
pub const POOL: usize = 4;

/// One context's memory: the slot number, the pairs the packets carry and the kernel addresses of the save area and return page.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotInfo {
    pub index: u32,
    pub save_hi: u32,
    pub save_lo: u32,
    pub rdata_hi: u32,
    pub rdata_lo: u32,
    pub save_va: usize,
    pub rdata_va: usize,
}

impl SlotInfo {
    pub const fn slot(&self) -> Slot {
        Slot { index: self.index, save: Addr { hi: self.save_hi, lo: self.save_lo }, rdata: Addr { hi: self.rdata_hi, lo: self.rdata_lo } }
    }

    /// The host's views of the save area and the return page.
    ///
    /// # Safety
    /// The two addresses are the miniport's pinned memory, valid for as long as the driver runs.
    pub unsafe fn pages(&self, lane: Lane) -> (HostPage, HostPage) {
        (HostPage::new(self.save_va, lane), HostPage::new(self.rdata_va, lane))
    }
}

/// What `IOCTL_START` returns. `started` is 0 when the firmware did not run (no files, or a refused load): the pipe then draws from
/// power-up and every other field is zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartReply {
    pub started: u32,
    /// The board set word of the configuration reply.
    pub board_set: u32,
    pub event_va: usize,
    pub event_hi: u32,
    pub event_lo: u32,
    pub desktop: SlotInfo,
    pub pool: [SlotInfo; POOL],
}

impl StartReply {
    /// The memory the start-up named, as the display driver's views of it.
    ///
    /// # Safety
    /// As [`SlotInfo::pages`], for every address in the record.
    pub unsafe fn memory(&self, lane: Lane) -> Memory {
        let (save, rdata) = self.desktop.pages(lane);
        Memory { event: HostPage::new(self.event_va, lane), event_addr: Addr { hi: self.event_hi, lo: self.event_lo }, desktop: self.desktop.slot(), desktop_save: save, desktop_rdata: rdata }
    }

    /// Where the pipe's events arrive, for the display driver's chip.
    ///
    /// # Safety
    /// As [`StartReply::memory`].
    pub unsafe fn events(&self, pipe: &Pipe, wait: Wait) -> EventPage {
        crate::startup::events(&self.memory(pipe.lanes.lane), pipe, wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_info_is_the_slot_it_was_made_from() {
        let i = SlotInfo { index: 3, save_hi: 1, save_lo: 0x9000, rdata_hi: 0x1000_0002, rdata_lo: 0x9100, save_va: 0, rdata_va: 0 };
        assert_eq!(i.slot(), Slot { index: 3, save: Addr { hi: 1, lo: 0x9000 }, rdata: Addr { hi: 0x1000_0002, lo: 0x9100 } });
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn the_record_is_the_size_both_sides_agree_on() {
        // five words, the desktop and the pool, seven words each
        assert_eq!(core::mem::size_of::<StartReply>(), 4 * (5 + 7 * (1 + POOL)));
    }
}
