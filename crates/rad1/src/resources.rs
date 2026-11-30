//! The two start-up checks that need no hardware: which BAR the HAL assigned, and whether the ring landed under 4 GiB.

use core::ffi::c_void;

use crate::DMA_BYTES;

/// What the driver returns for a missing registry path, in `NTSTATUS` terms.
pub const STATUS_INVALID_PARAMETER: i32 = 0xc000_000du32 as i32;

/// Has the HAL place the card's BARs. `assign(registry, bus, slot)` stands for `HalAssignSlotResources`: NT 4.0's HAL refuses a null
/// registry path with `c000003b`, so the driver's own one (`DriverEntry`'s second argument) must reach it.
pub fn assign_bar0<R>(
    registry: *mut c_void, bus: u32, slot: u32, assign: impl FnOnce(*mut c_void, u32, u32) -> Result<R, i32>,
) -> Result<R, i32> {
    if registry.is_null() {
        return Err(STATUS_INVALID_PARAMETER);
    }
    assign(registry, bus, slot)
}

/// The first memory descriptor at least `min_len` long in a `CM_RESOURCE_LIST` (five header words, then four a descriptor: type,
/// start low, start high, length), as its low start word. Start high is ignored, as the MIPS driver always has.
pub fn memory_bar(words: &[u32], min_len: u32) -> Option<u32> {
    let count = *words.get(4)? as usize;
    words.get(5..)?.chunks_exact(4).take(count).find(|d| d[0] & 0xff == 3 && d[3] >= min_len).map(|d| d[1])
}

/// The engine's ring address is 32 bits, so the whole ring must end at or below 4 GiB.
pub fn ring_fits(logical: u64) -> bool {
    logical + DMA_BYTES as u64 <= 1 << 32
}
