//! SGI's heap: a circular list of blocks, each an 8-byte header (next
//! block's address, then a tag) and its data. Tags: 0 free, 0xbeefed used,
//! 0xaabbcc first block, 0xddeeff last block (two bare headers made by the
//! first call). `malloc` walks from the last search or free, merging free
//! neighbours, and grows from the bump area when nothing fits. State and
//! blocks sit at the stock addresses (`malloc_heap_regs`).

use crate::libc_string_mem::ram::{lw, sw};
use crate::libc_string_mem::{memmove, memset_zero};
use crate::malloc_heap_regs::*;
use crate::rt::Global;

const TAG_USED: u32 = 0xbeefed;
const TAG_FIRST: u32 = 0xaabbcc;
const TAG_LAST: u32 = 0xddeeff;

/// Bytes in the block area.
pub static HEAP_SIZE: Global<u32> = Global::new(0x80000);

fn heap_end() -> u32 {
    HEAP_BASE.wrapping_add(*HEAP_SIZE.get())
}

fn addr_ptr(a: u32) -> *mut u8 {
    a as usize as *mut u8
}

/// The line-size key of the secondary cache, or the primary data cache when
/// there is none, from the configuration tree.
fn cache_key() -> u32 {
    #[cfg(not(all(target_arch = "mips", not(test))))]
    {
        // line size 64
        0x60000
    }
    #[cfg(all(target_arch = "mips", not(test)))]
    {
        let cache = crate::config_tree_core::find_component_by_type(crate::config_tree_core::GetChild(0), 7);
        let cache = if cache == 0 {
            crate::config_tree_core::find_component_by_type(crate::config_tree_core::GetChild(0), 4)
        } else {
            cache
        };
        lw(cache + 16)
    }
}

/// Sets the alignment mask `malloc_aligned_dma` uses: the CPU set-up stores
/// the secondary cache line size less one, right after its own copy.
pub fn set_dma_align_mask(mask: u32) {
    sw(HEAP_ALIGN_MASK, mask);
}

/// Empties the heap and clears its blocks; sets the DMA alignment mask from
/// the cache line size unless the CPU set-up already did.
pub fn heap_init() {
    sw(HEAP_HEAD, 0);
    memset_zero(addr_ptr(HEAP_BASE), *HEAP_SIZE.get() as i32);
    if lw(HEAP_ALIGN_MASK) == 0 {
        let line_log2 = (cache_key() >> 16) & 0xff;
        sw(HEAP_ALIGN_MASK, (1u32 << (line_log2 & 0x1f)).wrapping_sub(1));
    }
}

/// `n` bytes from the free list or the bump area; null when `n` is 0 or the
/// heap is full.
pub fn malloc(n: u32) -> *mut u8 {
    addr_ptr(alloc(n))
}

fn alloc(n: u32) -> u32 {
    if n == 0 {
        return 0;
    }
    if lw(HEAP_HEAD) == 0 {
        sw(HEAP_BUMP, (HEAP_BASE + 7) & !7);
        let head = bump(8);
        sw(HEAP_HEAD, head);
        if head == 0 {
            return 0;
        }
        let last = bump(8);
        sw(HEAP_TAIL, last);
        if last == 0 {
            return 0;
        }
        sw(lw(HEAP_HEAD) + 4, TAG_FIRST);
        sw(lw(HEAP_HEAD), lw(HEAP_TAIL));
        sw(lw(HEAP_TAIL) + 4, TAG_LAST);
        sw(lw(HEAP_TAIL), lw(HEAP_HEAD));
        sw(HEAP_ROVER, lw(HEAP_HEAD));
    }
    let mut wrapped = false;
    let mut cur = lw(HEAP_ROVER);
    loop {
        let end = cur.wrapping_add(n).wrapping_add(15) & !7;
        if lw(cur + 4) != 0 {
            cur = lw(cur);
        } else {
            // A free block: merge the free blocks after it, then see whether it fits.
            let mut next = lw(cur);
            if lw(next + 4) == 0 {
                loop {
                    sw(cur, lw(next));
                    if next == lw(HEAP_ROVER) {
                        sw(HEAP_ROVER, cur);
                        wrapped = true;
                    }
                    next = lw(next);
                    if lw(next + 4) != 0 {
                        break;
                    }
                }
            }
            if next >= end {
                if next != end {
                    sw(HEAP_ROVER, end);
                    sw(lw(HEAP_ROVER), next);
                    sw(lw(HEAP_ROVER) + 4, 0);
                    sw(cur, lw(HEAP_ROVER));
                } else {
                    sw(HEAP_ROVER, next);
                }
                sw(cur + 4, TAG_USED);
                return cur + 8;
            }
            cur = lw(cur);
        }
        if cur == lw(HEAP_ROVER) || wrapped {
            break;
        }
    }
    if bump(n.wrapping_add(8)) == 0 {
        return 0;
    }
    let old = lw(HEAP_TAIL);
    let head = lw(HEAP_HEAD);
    let new_last = old.wrapping_add(n).wrapping_add(15) & !7;
    sw(HEAP_TAIL, new_last);
    sw(new_last, head);
    sw(lw(HEAP_TAIL) + 4, TAG_LAST);
    sw(old + 4, TAG_USED);
    sw(old, lw(HEAP_TAIL));
    old + 8
}

/// `n` bytes (rounded up to eight) from the bump area, or null when it would
/// reach the end of the heap.
pub fn heap_bump_alloc(n: u32) -> *mut u8 {
    addr_ptr(bump(n))
}

fn bump(n: u32) -> u32 {
    let at = lw(HEAP_BUMP);
    let next = at.wrapping_add(n.wrapping_add(7) & !7);
    if next < heap_end() {
        sw(HEAP_BUMP, next);
        at
    } else {
        0
    }
}

/// Releases a block returned by `malloc`: ignored for anything else. Free
/// blocks that follow it are merged, and the next search starts here.
pub fn free(p: *mut u8) {
    let p = p as u32;
    if p == 0 || lw(p - 4) != TAG_USED {
        return;
    }
    let header = p - 8;
    if header < HEAP_BASE || header >= heap_end() {
        return;
    }
    sw(header + 4, 0);
    sw(HEAP_ROVER, header);
    let mut next = lw(header);
    if lw(next + 4) != 0 {
        return;
    }
    loop {
        sw(header, lw(next));
        next = lw(next);
        if lw(next + 4) != 0 {
            return;
        }
    }
}

/// Resizes by freeing first, then allocating and moving the data (it can
/// land on the same block). Null with `n` 0 or when `p` is not a block.
pub fn realloc(p: *mut u8, n: u32) -> *mut u8 {
    let old = p as u32;
    if old == 0 {
        return malloc(n);
    }
    if n == 0 {
        free(p);
        return core::ptr::null_mut();
    }
    if lw(old - 4) != TAG_USED {
        return core::ptr::null_mut();
    }
    let header = old - 8;
    let room = lw(header).wrapping_sub(header).wrapping_sub(8);
    let keep = if n < room { n } else { room };
    free(p);
    let new = alloc(n);
    if new != old && new != 0 {
        memmove(addr_ptr(old), addr_ptr(new), keep);
    }
    addr_ptr(new)
}

/// The stock routine that only calls `calloc`.
pub fn malloc_heap_fn_03b5d0(count: u32, size: u32) -> *mut u8 {
    calloc(count, size)
}

/// `count * size` zeroed bytes.
pub fn calloc(count: u32, size: u32) -> *mut u8 {
    let total = count.wrapping_mul(size);
    let p = alloc(total);
    if p != 0 {
        memset_zero(addr_ptr(p), total as i32);
    }
    addr_ptr(p)
}

/// `size` bytes at a multiple of `align` (a power of two, else null); the
/// leftover front and tail of the block become free blocks.
pub fn memalign(size: u32, align: u32) -> *mut u8 {
    if align & align.wrapping_sub(1) != 0 {
        return core::ptr::null_mut();
    }
    if align < 9 {
        return malloc(size);
    }
    let raw = alloc(size.wrapping_add(align));
    if raw == 0 {
        return core::ptr::null_mut();
    }
    let mask = align - 1;
    let mut at = raw;
    if raw & mask != 0 {
        let next = lw(raw - 8);
        at = raw.wrapping_add(mask) & !mask;
        sw(at - 4, TAG_USED);
        sw(at - 8, next);
        sw(raw - 8, at - 8);
        sw(raw - 4, 0);
    }
    let end = at.wrapping_add(size).wrapping_add(7) & !7;
    if end < lw(at - 8) {
        let header = at - 8;
        let next = lw(header);
        sw(end + 4, 0);
        sw(end, next);
        sw(header, end);
    }
    addr_ptr(at)
}

/// `free` under another name.
pub fn free_alias_a(p: *mut u8) {
    free(p)
}

/// `memalign` to the DMA alignment (the cache line size).
pub fn malloc_aligned_dma(size: u32) -> *mut u8 {
    memalign(size, lw(HEAP_ALIGN_MASK).wrapping_add(1))
}

/// `free` under another name.
pub fn free_alias_b(p: *mut u8) {
    free(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libc_string_mem::ram::imp::run_vectors;

    const VECTORS: &str = include_str!("../tests/vectors/malloc_heap.vec");

    fn p(a: u32) -> *mut u8 {
        a as usize as *mut u8
    }

    fn dispatch(name: &str, a: &[u32]) -> (u32, u32) {
        let r = match name {
            "heap_init" => {
                heap_init();
                return (0, 0);
            }
            "malloc" => malloc(a[0]) as usize as u32,
            "heap_bump_alloc" => heap_bump_alloc(a[0]) as usize as u32,
            "free" => {
                free(p(a[0]));
                return (0, 0);
            }
            "free_alias_a" => {
                free_alias_a(p(a[0]));
                return (0, 0);
            }
            "free_alias_b" => {
                free_alias_b(p(a[0]));
                return (0, 0);
            }
            "realloc" => realloc(p(a[0]), a[1]) as usize as u32,
            "malloc_heap_fn_03b5d0" => malloc_heap_fn_03b5d0(a[0], a[1]) as usize as u32,
            "calloc" => calloc(a[0], a[1]) as usize as u32,
            "memalign" => memalign(a[0], a[1]) as usize as u32,
            "malloc_aligned_dma" => malloc_aligned_dma(a[0]) as usize as u32,
            other => panic!("{other}"),
        };
        (r, 0)
    }

    #[test]
    fn matches_the_stock_routines() {
        assert!(run_vectors(VECTORS, &mut dispatch) > 50);
    }
}
