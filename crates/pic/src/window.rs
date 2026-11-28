//! A head's four device windows: short views into PCI memory or I/O space inside the head's 8 MiB,
//! each aimed at a PCI megabyte by Device(n). Layout is the XBridge's with four windows instead of eight
//! (IP35 design section 3.3); a card's BARs must fit one, or take the big-window route the HAL lacks.
use crate::{device, Head, SLOTS};
use mmio::Io;

pub const WINDOWS: usize = SLOTS as usize;
/// Device(n): bits 11:0 name the PCI megabyte the window starts at, bit 12 chooses memory over I/O.
pub const BASE_MASK: u64 = 0xfff;
pub const MEMORY: u64 = 1 << 12;
/// Where window 0 starts in the head.
pub const FIRST: u64 = 0x20_0000;

/// Windows 0 and 1 span 2 MiB, the others 1 MiB.
pub const fn size_mib(n: usize) -> u16 {
    if n < 2 { 2 } else { 1 }
}

/// Offset in the head of window `n`: 0x20_0000, 0x40_0000, 0x60_0000, 0x70_0000.
pub const fn offset(n: usize) -> u64 {
    let big = if n < 2 { n } else { 2 };
    FIRST + big as u64 * (2 << 20) + (n - big) as u64 * (1 << 20)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Memory,
    Io,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Window {
    base_mib: u16,
    space: Space,
}

/// The HAL's table of one head's windows. Reset values are unknown, so every window starts free:
/// whatever the firmware left in Device(n) is replaced on first use, never read as a claim.
pub struct Windows {
    head: Head,
    w: [Option<Window>; WINDOWS],
}

impl Windows {
    pub const fn new(head: Head) -> Windows {
        Windows { head, w: [None; WINDOWS] }
    }

    /// The window serving `addr`, if one is aimed at its megabyte.
    pub fn find(&self, addr: u32, space: Space) -> Option<usize> {
        let mib = (addr >> 20) as u16;
        (0..WINDOWS).find(|&n| {
            self.w[n].is_some_and(|w| w.space == space && mib >= w.base_mib && mib < w.base_mib + size_mib(n))
        })
    }

    /// Aims a free window at the megabyte holding `addr` and programs it. The 1 MiB windows go first;
    /// a 2 MiB window starts on an even megabyte (an assumption from the XBridge's reset bases).
    pub fn alloc<B: Io>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<usize> {
        let n = [2, 3, 0, 1].into_iter().find(|&n| self.w[n].is_none())?;
        let base_mib = ((addr >> 20) as u16) & !(size_mib(n) - 1);
        self.w[n] = Some(Window { base_mib, space });
        let old = self.head.read(b, device(n as u8));
        let kind = if space == Space::Memory { MEMORY } else { 0 };
        self.head.write(b, device(n as u8), old & !(BASE_MASK | MEMORY) | base_mib as u64 | kind);
        Some(n)
    }

    /// The physical address of `addr` in its window, allocating one if need be.
    pub fn physical<B: Io>(&mut self, b: &mut B, addr: u32, space: Space) -> Option<u64> {
        let n = match self.find(addr, space) {
            Some(n) => n,
            None => self.alloc(b, addr, space)?,
        };
        let within = addr - ((self.w[n]?.base_mib as u32) << 20);
        Some(self.head.base() + offset(n) + within as u64)
    }
}
