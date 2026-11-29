//! The pinned-memory services a miniport gives its display driver and ICD: lock a user buffer and return its pages, map
//! pinned memory, and keep the CPU's caches and the board's DMA coherent over a range.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinError {
    /// The range is not valid user memory, or the page list is too short for it.
    BadRange,
    /// The system could not lock or map the pages.
    NoMemory,
}

/// A miniport's implementation over the video port and the kernel; a host test supplies a recording one.
pub trait PinnedMemory {
    /// Locks `len` bytes at user address `user`, writes their physical page addresses into `pages` and returns how many.
    fn lock(&mut self, user: u32, len: u32, pages: &mut [u32]) -> Result<usize, PinError>;
    /// Releases what [`lock`](Self::lock) took for the same range.
    fn unlock(&mut self, user: u32, len: u32);
    /// Maps `len` bytes of pinned memory at physical address `phys` into the kernel and returns the address.
    fn map(&mut self, phys: u32, len: u32) -> Result<*mut u8, PinError>;
    /// Writes the data cache back over `[addr, addr + len)`, so the board reads what the CPU wrote.
    fn writeback(&mut self, addr: u32, len: u32);
    /// Discards the data cache over `[addr, addr + len)`, so the CPU reads what the board wrote.
    fn invalidate(&mut self, addr: u32, len: u32);
}
