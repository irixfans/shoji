//! A free list of 64 KiB tiles of uncached memory, used for buffers the display and network
//! hardware reads or writes: the first word of a free tile is the address of the next.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::dma_tile_pool_regs::*;
use crate::rt::Global;

/// The head of the free list, and the span of addresses a tile may have.
static FREE_HEAD: Global<u32> = Global::new(0);
static POOL_START: Global<u32> = Global::new(0);
static POOL_END: Global<u32> = Global::new(0);

const MSG_BAD_TILE: &[u8] = b"freeTile: invalid tile address\0";

/// Whether `tile` is a tile of the pool: inside its span and 64 KiB aligned.
pub fn is_pool_tile(tile: u32, start: u32, end: u32) -> bool {
    tile >= start && tile < end && tile & (TILE_BYTES - 1) == 0
}

#[cfg(target_arch = "mips")]
fn link(tile: u32, next: u32) {
    crate::hw::w32(tile, next);
}

/// Chain `TILE_COUNT` tiles from `POOL_BASE`; the last one links to nothing.
#[cfg(target_arch = "mips")]
pub fn dma_tile_pool_init() {
    *FREE_HEAD.get() = POOL_BASE;
    *POOL_START.get() = POOL_BASE;
    link(POOL_BASE, POOL_BASE + TILE_BYTES);
    let mut next = POOL_BASE + TILE_BYTES;
    let mut group = 1;
    let mut tile;
    // Stock links four tiles per pass and the last link of each pass is the next pass's first tile.
    loop {
        tile = next;
        link(tile, tile + TILE_BYTES);
        link(tile + TILE_BYTES, tile + 2 * TILE_BYTES);
        link(tile + 2 * TILE_BYTES, tile + 3 * TILE_BYTES);
        next = tile + 4 * TILE_BYTES;
        link(tile + 3 * TILE_BYTES, next);
        group += 4;
        if group == TILE_COUNT {
            break;
        }
    }
    *POOL_END.get() = next;
    link(next - TILE_BYTES, 0);
}

/// Take the first free tile (null when none is left).
pub fn dma_tile_pool_fn_002bac() -> u32 {
    let head = *FREE_HEAD.get();
    if head == 0 {
        return 0;
    }
    #[cfg(target_arch = "mips")]
    {
        *FREE_HEAD.get() = crate::hw::r32(head);
    }
    head
}

/// Give a tile back: complain if it is not one, clear CRIME's memory-control register, zero
/// the tile and push it on the list.
#[allow(non_snake_case)]
#[cfg(target_arch = "mips")]
pub fn freeTile(tile: u32) {
    if !is_pool_tile(tile, *POOL_START.get(), *POOL_END.get()) {
        crate::panic_libsc_misc::panic(MSG_BAD_TILE.as_ptr(), &[]);
    }
    crate::hw::w64(CRIME_MEM_CONTROL, 0);
    crate::libc_string_mem::memset_zero(tile as usize as *mut u8, TILE_BYTES as i32);
    link(tile, *FREE_HEAD.get());
    *FREE_HEAD.get() = tile;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_check_wants_the_span_and_alignment() {
        assert!(is_pool_tile(0xa110_0000, 0xa110_0000, 0xa125_0000));
        assert!(is_pool_tile(0xa124_0000, 0xa110_0000, 0xa125_0000));
        assert!(!is_pool_tile(0xa125_0000, 0xa110_0000, 0xa125_0000));
        assert!(!is_pool_tile(0xa110_8000, 0xa110_0000, 0xa125_0000));
        assert!(!is_pool_tile(0xa10f_0000, 0xa110_0000, 0xa125_0000));
    }
}
