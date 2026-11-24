//! The `mem(base,width,region)` device: memory read and written as a file, `width` bytes at a
//! time, in the region the third number picks.

use super::ext;
use crate::memory_commands_regs::{HOST_DRIVER_ADDRESS, HOST_REGION_ADDRESS};
use crate::arcs_io::{E_BUFFER, E_COUNT, E_ERROR, E_KEY, E_PARTITION, E_UNIT};

/// A file entry's extra word: the region the entry is open on.
const E_REGION: u32 = 0x28;
/// The component node `mem()` makes: class, type, flags, version and revision, and the driver word.
const NODE_BYTES: u32 = 0x38;
const NODE_CLASS: u32 = 0;
const NODE_TYPE: u32 = 4;
const NODE_FLAGS: u32 = 8;
const NODE_VERSION: u32 = 0xc;
const NODE_REVISION: u32 = 0xe;
const NODE_DRIVER: u32 = 0x30;
const CLASS_MEMORY: u32 = 6;
const TYPE_MEMORY_DEVICE: u32 = 0x28;
const FLAGS_READ_WRITE: u32 = 0x60;
const VERSION: u16 = 1;
const REVISION: u16 = 10;

/// What a driver answers: bad argument, no memory, bad address.
const EINVAL: u32 = 7;
const EFAULT: u32 = 8;
const ENOMEM: u32 = 0x10;
const E_UNSUPPORTED: u32 = 0x14;

// 0x8104c680, 0x8104c6a0, 0x8104c6b0
const MSG_BAD_MODIFIER: &[u8] = b"unsupported address modifier\n\0";
const MSG_BAD_WIDTH: &[u8] = b"illegal width\n\0";
const MSG_BASE_OUTSIDE: &[u8] = b"base address outside region\n\0";

/// One region: the number a path names it by, where it starts and its size.
struct Region {
    key: u32,
    base: u32,
    size: u32,
}

/// 0x81058790: the one region, all of memory from 0. A zero size ends the table.
static REGIONS: [Region; 2] = [Region { key: 0, base: 0, size: u32::MAX }, Region { key: 0, base: 0, size: 0 }];

fn region_for(key: u32) -> Option<&'static Region> {
    let mut i = 0;
    if REGIONS[0].size == 0 {
        return None;
    }
    loop {
        if REGIONS[i].key == key {
            return Some(&REGIONS[i]);
        }
        i += 1;
        if REGIONS[i].size == 0 {
            return None;
        }
    }
}

/// The entry keeps the region's address. The host tests use SGI's table address and the one region,
/// since a host pointer does not fit a word.
fn region_address(r: &'static Region) -> u32 {
    if cfg!(test) { HOST_REGION_ADDRESS } else { r as *const Region as usize as u32 }
}

fn region_at(addr: u32) -> &'static Region {
    if cfg!(test) { &REGIONS[0] } else { unsafe { &*(addr as usize as *const Region) } }
}

/// The word the node's driver field holds. The host tests use SGI's address for the same reason.
fn driver_address() -> u32 {
    if cfg!(test) { HOST_DRIVER_ADDRESS } else { memory_driver as extern "C" fn(u32, u32) -> u32 as usize as u32 }
}

/// Open: finds the region, defaults the width and checks the width and the base against the region.
pub fn open_region(entry: u32) -> u32 {
    let fail = |msg: &[u8]| {
        ext::print(msg);
        ext::w32(entry + E_ERROR, E_UNSUPPORTED);
        E_UNSUPPORTED
    };
    let Some(region) = region_for(ext::r32(entry + E_PARTITION)) else {
        return fail(MSG_BAD_MODIFIER);
    };
    let mut width = ext::r32(entry + E_KEY);
    if width == 0 {
        width = 4;
        ext::w32(entry + E_KEY, 4);
    }
    if !matches!(width, 1 | 2 | 4) {
        return fail(MSG_BAD_WIDTH);
    }
    if region.size < ext::r32(entry + E_UNIT) {
        return fail(MSG_BASE_OUTSIDE);
    }
    ext::w32(entry + E_REGION, region_address(region));
    0
}

/// Read (`op` 1) or write (2) the entry's count of bytes at its position, which then advances;
/// past the region's end fails with 8, any other `op` with 7.
pub fn transfer(entry: u32, op: u32) -> u32 {
    let region = region_at(ext::r32(entry + E_REGION));
    let count = ext::r32(entry + E_COUNT);
    let position = ext::r32(entry + E_UNIT);
    if region.size < position.wrapping_add(count) {
        ext::w32(entry + E_ERROR, EFAULT);
        return EFAULT;
    }
    let memory = position.wrapping_add(region.base);
    let moved = match op {
        1 | 2 => {
            let buffer = ext::r32(entry + E_BUFFER);
            let width = ext::r32(entry + E_KEY);
            if op == 1 { copy_with_width(memory, buffer, count, width) } else { copy_with_width(buffer, memory, count, width) }
        }
        _ => {
            ext::w32(entry + E_ERROR, EINVAL);
            return EINVAL;
        }
    };
    if moved as i32 > 0 {
        // Stock reloads the position here.
        let position = ext::r32(entry + E_UNIT);
        ext::w32(entry + E_UNIT, position.wrapping_add(moved));
    }
    0
}

/// Copies `count` bytes in units of `width`, dropping to a smaller unit where the two ends are
/// not aligned alike; a bus sync follows each store. Other widths copy nothing and return 0.
pub fn copy_with_width(src: u32, dst: u32, count: u32, width: u32) -> u32 {
    let (mut src, mut dst, mut left) = (src, dst, count);
    let bytes_until = |src: &mut u32, dst: &mut u32, left: &mut u32, mask: u32| {
        if *left != 0 && *src & mask != 0 {
            loop {
                ext::w8(*dst, ext::r8(*src));
                ext::sync();
                *src = src.wrapping_add(1);
                *left -= 1;
                *dst = dst.wrapping_add(1);
                if *left == 0 || *src & mask == 0 {
                    break;
                }
            }
        }
    };
    let halves = |src: &mut u32, dst: &mut u32, left: &mut u32| {
        if (*dst ^ *src) & 1 == 0 {
            bytes_until(src, dst, left, 1);
            while *left >= 2 {
                ext::w16(*dst, ext::r16(*src));
                ext::sync();
                *src = src.wrapping_add(2);
                *dst = dst.wrapping_add(2);
                *left -= 2;
            }
        }
    };
    match width {
        1 => {}
        2 => halves(&mut src, &mut dst, &mut left),
        4 => {
            if (dst ^ src) & 3 == 0 {
                bytes_until(&mut src, &mut dst, &mut left, 3);
                while left >= 4 {
                    ext::w32(dst, ext::r32(src));
                    ext::sync();
                    src = src.wrapping_add(4);
                    dst = dst.wrapping_add(4);
                    left -= 4;
                }
            }
            halves(&mut src, &mut dst, &mut left);
        }
        _ => return 0,
    }
    while left != 0 {
        ext::w8(dst, ext::r8(src));
        ext::sync();
        src = src.wrapping_add(1);
        dst = dst.wrapping_add(1);
        left -= 1;
    }
    count
}

/// The driver: `op` in the entry's first word picks open, close (which frees the node), read or
/// write; initialise does nothing, and anything else is bad argument.
pub extern "C" fn memory_driver(node: u32, entry: u32) -> u32 {
    match ext::r32(entry) {
        0 => 0,
        1 => open_region(entry),
        2 => {
            ext::free(node);
            0
        }
        3 => transfer(entry, 1),
        4 => transfer(entry, 2),
        _ => {
            ext::w32(entry + E_ERROR, EINVAL);
            EINVAL
        }
    }
}

/// The `mem` path keyword: parses `(base,width,region)`, makes the component node and leaves the
/// numbers in the file entry. 7 for a bad list, 0x10 when the node cannot be allocated.
pub extern "C" fn memory_keyword(component: *mut u32, entry: u32, rest: u32) -> u32 {
    let list = ext::parse_key_list(rest);
    if list.end == 0 || ext::r8(list.end) != 0 {
        return EINVAL;
    }
    let node = ext::alloc_node(NODE_BYTES);
    if node == 0 {
        return ENOMEM;
    }
    ext::w32(node + NODE_DRIVER, driver_address());
    ext::w32(node + NODE_CLASS, CLASS_MEMORY);
    ext::w32(node + NODE_TYPE, TYPE_MEMORY_DEVICE);
    ext::w32(node + NODE_FLAGS, FLAGS_READ_WRITE);
    ext::w16(node + NODE_VERSION, VERSION);
    ext::w16(node + NODE_REVISION, REVISION);
    ext::w32(component as usize as u32, node);
    ext::w32(entry + E_UNIT, list.keys[0]);
    ext::w32(entry + E_KEY, list.keys[1]);
    ext::w32(entry + E_PARTITION, list.keys[2]);
    0
}

/// Flushes the caches, then runs `func(a0, a1, a2, func)` on the stack ending at `stack` (the
/// caller's when 0). Assembly that follows the stock routine closely.
#[cfg(not(test))]
mod stack {
    unsafe extern "C" {
        pub fn call_on_stack(a0: u32, a1: u32, a2: u32, func: extern "C" fn(u32, u32, u32, u32) -> u32, stack: u32) -> u32;
    }

    core::arch::global_asm!(
        r#"
        .set push
        .set noreorder
        .set noat
        .section .text.memory_call_on_stack, "ax"
        .globl call_on_stack
        .type call_on_stack, @function
    call_on_stack:
        addiu $sp, $sp, -0x18
        sw $ra, 0x14($sp)
        sw $a0, 0x18($sp)
        sw $a1, 0x1c($sp)
        sw $a2, 0x20($sp)
        jal {flush}
        sw $a3, 0x24($sp)
        lw $v1, 0x28($sp)
        lw $a0, 0x18($sp)
        lw $a1, 0x1c($sp)
        lw $a2, 0x20($sp)
        bnez $v1, 1f
        lw $a3, 0x24($sp)
        move $v1, $sp
    1:
        addiu $v1, $v1, -0x10
        sw $sp, 0($v1)
        addiu $v1, $v1, -0x10
        jalr $a3
        move $sp, $v1
        addiu $sp, $sp, 0x10
        lw $v1, 0($sp)
        move $sp, $v1
        lw $ra, 0x14($sp)
        addiu $sp, $sp, 0x18
        jr $ra
        nop
        .size call_on_stack, . - call_on_stack
        .set pop
        "#,
        flush = sym flush_all_caches
    );

    extern "C" fn flush_all_caches() {
        crate::cpu::flush_all();
    }
}
#[cfg(not(test))]
pub use stack::call_on_stack as memory_commands_fn_0163a0;
