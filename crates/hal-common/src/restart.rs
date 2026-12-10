//! The restart blocks the firmware stage parks secondary processors on, and the release of one. The stage polls
//! a block's status word on another processor, so every access is volatile.

/// Status bit: the parked processor is waiting for a start.
pub const READY: u32 = 0x40;
/// Status bit: the kernel has released the processor.
pub const START: u32 = 0x100;

const NEXT: usize = 3;
const STATUS: usize = 7;
const A0: usize = 10;
const FIR: usize = 11;

/// One restart block, as the stage lays it out in words.
#[derive(Clone, Copy)]
pub struct Block(*mut u32);

impl Block {
    /// The block `ptr` names, which must be a block's first word.
    pub fn from_ptr(ptr: *mut u32) -> Block {
        Block(ptr)
    }

    /// The block a pointer word holds, or `None` for null.
    ///
    /// # Safety
    /// `word` must be readable.
    pub unsafe fn at(word: *const u32) -> Option<Block> {
        let p = core::ptr::read_volatile(word) as usize as *mut u32;
        (!p.is_null()).then_some(Block(p))
    }

    /// The block after this one, if the stage parked another.
    ///
    /// # Safety
    /// The block must be mapped.
    pub unsafe fn next(self) -> Option<Block> {
        Block::at(self.0.add(NEXT))
    }

    /// # Safety
    /// The block must be mapped.
    pub unsafe fn status(self) -> u32 {
        core::ptr::read_volatile(self.0.add(STATUS))
    }

    /// Where the parked processor resumes: its first argument and its program counter.
    ///
    /// # Safety
    /// The block must be mapped.
    pub unsafe fn set_context(self, a0: u32, fir: u32) {
        core::ptr::write_volatile(self.0.add(A0), a0);
        core::ptr::write_volatile(self.0.add(FIR), fir);
    }

    /// Release the processor: `status` is what `status` read, with START added.
    ///
    /// # Safety
    /// The block must be mapped.
    pub unsafe fn start(self, status: u32) {
        core::ptr::write_volatile(self.0.add(STATUS), status | START);
    }

    /// The block's address, as the kernel's PRCB records it.
    pub fn address(self) -> u32 {
        self.0 as usize as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_writes_the_context_then_sets_start_in_the_status() {
        let mut words = [0u32; 12];
        words[STATUS] = READY;
        let b = Block::from_ptr(words.as_mut_ptr());
        unsafe {
            assert_eq!(b.status(), READY);
            b.set_context(0xa0, 0xf1);
            b.start(READY);
        }
        assert_eq!((words[A0], words[FIR], words[STATUS]), (0xa0, 0xf1, READY | START));
    }

    #[test]
    fn a_null_link_ends_the_chain() {
        let words = [0u32; 12];
        assert!(unsafe { Block::at(&words[NEXT]) }.is_none());
    }
}
