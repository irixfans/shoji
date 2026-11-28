//! The board's part of the configuration tree (IP32k.c): the root, the processor with its
//! floating-point unit and caches, and the memory, plus the strings that name the console.

use crate::config_tree_core::ext::*;
use crate::config_tree_core::{AddChild, IDENT, KEY, TYPE};

// 0x81049820 to 0x810498f0: processor identifiers by PRId family, then the same with FPC.
const NAME_UNKNOWN: &[u8] = b"MIPS-?????\0";
const NAME_UNKNOWN_FPU: &[u8] = b"MIPS-?????FPC\0";
// The leading space is in the firmware's string.
const NAME_RM7000: &[u8] = b" QED-RM7000\0";
const NAME_RM7000_FPU: &[u8] = b" QED-RM7000FPC\0";

// 0x81049900 to 0x81049988
const FILE: &[u8] = b"IP32k.c\0";
const ASSERT_IMPOSSIBLE: &[u8] = b"0\0";
const ASSERT_ROOT: &[u8] = b"root\0";
const ASSERT_CPU: &[u8] = b"cpu\0";
const ASSERT_FPU: &[u8] = b"fpu\0";
const ASSERT_CACHE: &[u8] = b"cache\0";
const ASSERT_MEM: &[u8] = b"mem\0";

// 0x810496f0, 0x8104971c, 0x81049748 to 0x81049750 (the console names)
const MSG_MALLOC_FAILED: &[u8] = b"Cannot malloc %s component of config tree.\n\0";
const MSG_INCOMPLETE: &[u8] = b"Incomplete config tree -- cannot continue.\n\0";
const CONSOLE_VIDEO: &[u8] = b"video()\0";
const CONSOLE_SERIAL0: &[u8] = b"serial(0)\0";
const CONSOLE_KEYBOARD: &[u8] = b"keyboard()\0";
const CONSOLE_POINTER: &[u8] = b"pointer()\0";

// Component classes and types of the nodes this board builds.
const CLASS_SYSTEM: u32 = 0;
const CLASS_PROCESSOR: u32 = 1;
const CLASS_CACHE: u32 = 2;
const CLASS_MEMORY: u32 = 3;
const TYPE_SYSTEM: u32 = 0;
const TYPE_CPU: u32 = 1;
const TYPE_FPU: u32 = 2;
const TYPE_PRIMARY_ICACHE: u32 = 3;
const TYPE_PRIMARY_DCACHE: u32 = 4;
const TYPE_SECONDARY_CACHE: u32 = 7;
const TYPE_THIRD_CACHE: u32 = 8;
const TYPE_MEMORY: u32 = 9;
/// Version 1, revision 10: what the system parameter block says.
const VERSION_REVISION: u32 = 1 << 16 | 10;

// 0x81054f74 to 0x81055004: identifier text and length the templates carry.
const ROOT_NAME: &[u8] = b"SGI-IP32\0";
const CPU_NAME: &[u8] = b"MIPS-R4000\0";
const FPU_NAME: &[u8] = b"MIPS-R4000FPC\0";

/// PRId family numbers (bits 15:8) the identifier tables know.
const FAMILY_R4400: u32 = 0x04;
const FAMILY_R10000: u32 = 0x09;
const FAMILY_R12000: u32 = 0x0e;
const FAMILY_R4600: u32 = 0x20;
const FAMILY_R4700: u32 = 0x21;
const FAMILY_R5000: u32 = 0x23;
const FAMILY_RM7000: u32 = 0x27;

/// Send one character to the polled serial transmitter.
pub fn console_char_out_raw(c: u32) {
    serial_tx_raw(c);
}

/// Say which component of the tree could not be allocated, and that the tree is unusable.
pub fn config_malloc_failed(component: u32) {
    printf1(MSG_MALLOC_FAILED, component);
    printf0(MSG_INCOMPLETE);
}

pub fn console_name_video() -> *const u8 {
    CONSOLE_VIDEO.as_ptr()
}
pub fn console_name_serial0() -> *const u8 {
    CONSOLE_SERIAL0.as_ptr()
}
pub fn console_name_keyboard() -> *const u8 {
    CONSOLE_KEYBOARD.as_ptr()
}
pub fn console_name_pointer() -> *const u8 {
    CONSOLE_POINTER.as_ptr()
}

/// The smallest `n` with `1 << n` at least `value`; 0 for a value below 2.
pub fn log2_ceil(value: i32) -> u32 {
    let (mut bits, mut power) = (0, 1i32);
    if value >= 2 {
        loop {
            power = power.wrapping_shl(1);
            bits += 1;
            if power >= value {
                break;
            }
        }
    }
    bits
}

/// The processor's identifier for a PRId family.
pub fn cpu_name(family: u32) -> &'static [u8] {
    match family {
        FAMILY_R4400 => b"MIPS-R4400\0",
        FAMILY_R10000 => b"MIPS-R10000\0",
        FAMILY_R12000 => b"MIPS-R12000\0",
        FAMILY_R4600 => b"MIPS-R4600\0",
        FAMILY_R4700 => b"MIPS-R4700\0",
        FAMILY_R5000 => b"MIPS-R5000\0",
        FAMILY_RM7000 => NAME_RM7000,
        _ => NAME_UNKNOWN,
    }
}

/// The floating-point unit's identifier for a PRId family.
pub fn fpu_name(family: u32) -> &'static [u8] {
    match family {
        FAMILY_R4400 => b"MIPS-R4400FPC\0",
        FAMILY_R10000 => b"MIPS-R10000FPC\0",
        FAMILY_R12000 => b"MIPS-R12000FPC\0",
        FAMILY_R4600 => b"MIPS-R4600FPC\0",
        FAMILY_R4700 => b"MIPS-R4700FPC\0",
        FAMILY_R5000 => b"MIPS-R5000FPC\0",
        FAMILY_RM7000 => NAME_RM7000_FPU,
        _ => NAME_UNKNOWN_FPU,
    }
}

/// Name the processor node for the CPU running and give it key 0.
pub fn cpu_identifier_by_prid(node: u32) {
    let family = read_prid_normalised() >> 8;
    w32(node + IDENT, static_addr(cpu_name(family)));
    w32(node + KEY, 0);
}

/// Name the floating-point node for the CPU running.
pub fn fpu_identifier_by_prid(node: u32) {
    let family = read_prid_normalised() >> 8;
    w32(node + IDENT, static_addr(fpu_name(family)));
}

/// The memory node's key: the memory size in 4 KB pages.
pub fn memory_component_key(node: u32) {
    w32(node + KEY, memory_size_bytes() >> 12);
}

/// A cache key: one line per block (the top byte), log2 of the line size, log2 of the size in
/// pages.
pub fn cache_key(line: u32, size: u32) -> u32 {
    1 << 24 | (log2_ceil(line as i32) & 0xff) << 16 | (log2_ceil((size >> 12) as i32) & 0xffff)
}

/// Set a cache node's key from the geometry the CPU set-up recorded, by the node's type.
pub fn cache_component_key(node: u32) {
    let g = cache_geometry();
    let key = match r32(node + TYPE) {
        TYPE_PRIMARY_ICACHE => cache_key(g.icache_line, g.icache_size),
        TYPE_PRIMARY_DCACHE => cache_key(g.dcache_line, g.dcache_size),
        TYPE_SECONDARY_CACHE if g.tcache_size == 0 => cache_key(g.scache_line, g.scache_size),
        TYPE_SECONDARY_CACHE => cache_key(g.tcache_line, g.tcache_size),
        TYPE_THIRD_CACHE => cache_key(g.scache_line, g.scache_size),
        _ => {
            assert_fail(ASSERT_IMPOSSIBLE, FILE, 986);
            // Stock stores whatever its stack held.
            0
        }
    };
    w32(node + KEY, key);
}

fn component(class: u32, ty: u32, affinity: u32, ident_length: u32, ident: &'static [u8]) -> u32 {
    let ident = if ident.is_empty() { 0 } else { static_addr(ident) };
    component_template([class, ty, 0, VERSION_REVISION, 0, affinity, 0, ident_length, ident])
}

/// Add the root node (the system) to the empty tree; 0 after an assertion when it cannot.
pub fn build_root_component() -> u32 {
    let root = AddChild(0, component(CLASS_SYSTEM, TYPE_SYSTEM, 0, 9, ROOT_NAME), 0);
    if root == 0 {
        assert_fail(ASSERT_ROOT, FILE, 1003);
    }
    root
}

/// A child of `parent` from a template, or `None` after the assertion.
fn add(parent: u32, template: u32, what: &'static [u8], line: u32) -> Option<u32> {
    let node = AddChild(parent, template, 0);
    if node == 0 {
        assert_fail(what, FILE, line);
        return None;
    }
    Some(node)
}

/// An installer: the processor under `parent`, then its floating-point unit, its caches and
/// the memory, all as children of the processor.
pub extern "C" fn build_cpu_cache_memory(parent: u32) {
    // After a failed assertion stock goes on with a null node and stores through it; here the
    // installer stops.
    let Some(cpu) = add(parent, component(CLASS_PROCESSOR, TYPE_CPU, 1, 0xb, CPU_NAME), ASSERT_CPU, 1026) else {
        return;
    };
    cpu_identifier_by_prid(cpu);
    let Some(fpu) = add(cpu, component(CLASS_PROCESSOR, TYPE_FPU, 1, 0xe, FPU_NAME), ASSERT_FPU, 1031) else {
        return;
    };
    fpu_identifier_by_prid(fpu);
    let cache = || component(CLASS_CACHE, TYPE_PRIMARY_ICACHE, 1, 0, b"");
    let Some(icache) = add(cpu, cache(), ASSERT_CACHE, 1036) else { return };
    cache_component_key(icache);
    let Some(dcache) = add(cpu, cache(), ASSERT_CACHE, 1040) else { return };
    w32(dcache + TYPE, TYPE_PRIMARY_DCACHE);
    cache_component_key(dcache);
    let g = cache_geometry();
    let secondary_present = g.scache_size != 0 || g.scache_size_copy != 0;
    if g.tcache_size == 0 {
        if secondary_present {
            let Some(n) = add(cpu, cache(), ASSERT_CACHE, 1071) else { return };
            w32(n + TYPE, TYPE_SECONDARY_CACHE);
            cache_component_key(n);
        }
    } else {
        let Some(n) = add(cpu, cache(), ASSERT_CACHE, 1058) else { return };
        w32(n + TYPE, TYPE_SECONDARY_CACHE);
        cache_component_key(n);
        if secondary_present {
            let Some(n) = add(cpu, cache(), ASSERT_CACHE, 1063) else { return };
            w32(n + TYPE, TYPE_THIRD_CACHE);
            cache_component_key(n);
        }
    }
    let memory = component(CLASS_MEMORY, TYPE_MEMORY, 1, 0, b"");
    let Some(mem) = add(cpu, memory, ASSERT_MEM, 1078) else { return };
    memory_component_key(mem);
}
