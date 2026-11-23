//! The ARCS restart block: 0x228 bytes per CPU, chained from the system parameter block, that
//! tells a loaded program who the CPU is and what state to save. The CPU is named by the key of
//! the first processor in the configuration tree.

use crate::config_tree_core::ext::*;
use crate::config_tree_core::{CLASS, GetChild, GetPeer, KEY, TYPE, TYPE_PROCESSOR};
use crate::config_tree_core_regs::SPB_RESTART_BLOCK;
use crate::rt::Global;

pub const RESTART_BLOCK_SIZE: u32 = 0x228;
/// The signature word 0x42545352: the bytes "BTSR" in memory (the module map writes it RSTB).
pub const SIGNATURE: u32 = u32::from_be_bytes(*b"BTSR");
pub const VERSION: u32 = 1;
pub const REVISION: u32 = 10;
/// Save area length the block advertises.
const SAVE_AREA_LENGTH: u32 = 0x200;

// Field offsets: the ARCS restart block.
const LENGTH: u32 = 4;
const VERSION_FIELD: u32 = 8;
const REVISION_FIELD: u32 = 10;
const NEXT: u32 = 12;
const PROCESSOR_ID: u32 = 0x18;
const BOOT_STATUS: u32 = 0x1c;
const CHECKSUM: u32 = 0x20;
const SAVE_LENGTH: u32 = 0x24;

/// The key of the first processor, once found.
pub static CPU_KEY_KNOWN: Global<u32> = Global::new(0);
pub static CPU_KEY: Global<u32> = Global::new(0);

/// The key of the first processor in the tree, found once and remembered; all ones when the
/// tree has no root of class 0 or no processor.
pub fn cpu_key_of_tree() -> u32 {
    if *CPU_KEY_KNOWN.get() == 0 {
        let root = GetChild(0);
        if root == 0 || r32(root + CLASS) != 0 {
            return u32::MAX;
        }
        let mut node = GetChild(root);
        while node != 0 {
            if r32(node + CLASS) == 1 && r32(node + TYPE) == TYPE_PROCESSOR {
                *CPU_KEY.get() = r32(node + KEY);
                *CPU_KEY_KNOWN.get() = 1;
                break;
            }
            node = GetPeer(node);
        }
        if *CPU_KEY_KNOWN.get() == 0 {
            return u32::MAX;
        }
    }
    *CPU_KEY.get()
}

/// The restart block of the first processor, or 0.
pub fn restart_block_helper_a() -> u32 {
    find_restart_block(cpu_key_of_tree())
}

/// Whether that block's checksum word matches the checksum routine's answer.
pub fn restart_block_helper_b() -> bool {
    let block = restart_block_helper_a();
    block != 0 && restart_checksum_zero() == r32(block + CHECKSUM)
}

/// Clear `flags` in the first block's boot status and refresh its checksum word.
pub fn restart_block_helper_c(flags: u32) {
    let block = r32(SPB_RESTART_BLOCK);
    w32(block + BOOT_STATUS, r32(block + BOOT_STATUS) & !flags);
    w32(block + CHECKSUM, restart_checksum_zero());
}

/// Make the first processor's block: found, or allocated and chained from the parameter block;
/// then cleared and filled in. Nothing happens when there is no memory for a new one.
pub fn build_restart_block() {
    let key = cpu_key_of_tree();
    let mut block = find_restart_block(key);
    if block == 0 {
        block = alloc_restart_block(key);
        if block == 0 {
            return;
        }
    }
    let next = r32(block + NEXT);
    memset_zero(block, RESTART_BLOCK_SIZE);
    w32(block, SIGNATURE);
    w32(block + LENGTH, RESTART_BLOCK_SIZE);
    w16(block + VERSION_FIELD, VERSION);
    w16(block + REVISION_FIELD, REVISION);
    w32(block + NEXT, next);
    w32(block + SAVE_LENGTH, SAVE_AREA_LENGTH);
    w32(block + PROCESSOR_ID, key);
    w32(block + CHECKSUM, restart_checksum_zero());
}

/// Allocate a block and put it at the head of the chain the parameter block holds; 0 when out
/// of memory. The key is not used.
pub fn alloc_restart_block(_key: u32) -> u32 {
    let block = malloc(RESTART_BLOCK_SIZE);
    if block == 0 {
        return 0;
    }
    w32(block + NEXT, r32(SPB_RESTART_BLOCK));
    w32(SPB_RESTART_BLOCK, block);
    block
}

/// Set `flags` in the first block's boot status and refresh its checksum word. The menu loop
/// calls this with 0x40.
pub fn set_restart_flags(flags: u32) {
    let block = r32(SPB_RESTART_BLOCK);
    if block != 0 {
        w32(block + BOOT_STATUS, r32(block + BOOT_STATUS) | flags);
        w32(block + CHECKSUM, restart_checksum_zero());
    }
}

/// The block whose processor id is `key`, or 0.
pub fn find_restart_block(key: u32) -> u32 {
    let mut block = r32(SPB_RESTART_BLOCK);
    while block != 0 {
        if r32(block + PROCESSOR_ID) == key {
            return block;
        }
        block = r32(block + NEXT);
    }
    0
}

/// The checksum of a block: SGI's routine returns 0.
pub fn restart_checksum_zero() -> u32 {
    0
}

/// Host tests: the processor key is not known yet.
#[cfg(test)]
pub fn reset_for_test() {
    *CPU_KEY_KNOWN.get() = 0;
    *CPU_KEY.get() = 0;
}
