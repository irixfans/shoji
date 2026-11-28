//! The `hinv` command: a summary of the configuration tree, or with `-t` every node (`-v` adds
//! flags and data, `-p` the path). Also the memory descriptor helpers the loader and monitor use.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

/// ARCS component class and type names, one text after another in the order of the numbers
/// (0x8105f610, 0x8105f62c); `nth_text` finds one.
const CLASS_NAMES: &[u8] = concat!(
    "system\0", // 0x81052ea0
    "processor\0", // 0x81052ea8
    "cache\0", // 0x81052eb4
    "memory\0", // 0x81052ebc
    "adapter\0", // 0x81052ec4
    "controller\0", // 0x81052ecc
    "peripheral\0", // 0x81052ed8
).as_bytes();

const TYPE_NAMES: &[u8] = concat!(
    "ARC\0", // 0x81052ee4
    "CPU\0", // 0x81052ee8
    "FPU\0", // 0x81052eec
    "primary icache\0", // 0x81052ef0
    "primary dcache\0", // 0x81052f00
    "secondary icache\0", // 0x81052f10
    "secondary dcache\0", // 0x81052f24
    "secondary cache\0", // 0x81052f38
    "ternary cache\0", // 0x81052f48
    "main\0", // 0x81052f58
    "EISA\0", // 0x81052f60
    "TC\0", // 0x81052f68
    "SCSI\0", // 0x81052f6c
    "DTI\0", // 0x81052f74
    "multi function\0", // 0x81052f78
    "disk\0", // 0x81052f88
    "tape\0", // 0x81052f90
    "CDROM\0", // 0x81052f98
    "WORM\0", // 0x81052fa0
    "serial\0", // 0x81052fa8
    "network\0", // 0x81052fb0
    "display\0", // 0x81052fb8
    "parallel\0", // 0x81052fc0
    "pointer\0", // 0x81052fcc
    "keyboard\0", // 0x81052fd4
    "audio\0", // 0x81052fe0
    "other\0", // 0x81052fe8
    "disk\0", // 0x81052ff0
    "floppy disk\0", // 0x81052ff8
    "tape\0", // 0x81053004
    "modem\0", // 0x8105300c
    "monitor\0", // 0x81053014
    "printer\0", // 0x8105301c
    "pointer\0", // 0x81053024
    "keyboard\0", // 0x8105302c
    "terminal\0", // 0x81053038
    "line\0", // 0x81053044
    "network\0", // 0x8105304c
    "PCI\0", // 0x81053054
    "bridge\0", // 0x81053058
    "other\0", // 0x81053060
).as_bytes();

/// Path-name keywords (0x8105fb00) and the component type each stands for, in the order the first
/// match wins. Only adapters, controllers and peripherals have one.
const PATH_NAMES: &[u8] = concat!(
    "scsi\0", // 0x81053d30
    "disk\0", // 0x81053d38
    "rdisk\0", // 0x81053d40
    "serial\0", // 0x81053d48
    "video\0", // 0x81053d50
    "keyboard\0", // 0x81053d58
    "pointer\0", // 0x81053d64
    "network\0", // 0x81053d6c
    "network\0", // 0x81053d74
    "multi\0", // 0x81053d7c
    "tape\0", // 0x81053d84
    "tape\0", // 0x81053d8c
    "line\0", // 0x81053d94
    "monitor\0", // 0x81053d9c
    "eisa\0", // 0x81053da4
    "cdrom\0", // 0x81053dac
    "disk\0", // 0x81053db4
    "worm\0", // 0x81053dbc
    "par\0", // 0x81053dc4
    "pointer\0", // 0x81053dc8
    "key\0", // 0x81053dd0
    "audio\0", // 0x81053dd4
    "fdisk\0", // 0x81053ddc
    "modem\0", // 0x81053de4
    "printer\0", // 0x81053dec
    "dti\0", // 0x81053df4
    "pci\0", // 0x81053df8
    "term\0", // 0x81053dfc
    "other\0", // 0x81053e04
    "other\0", // 0x81053e0c
).as_bytes();
const PATH_TYPES: [u8; 30] = [0xc, 0xf, 0x1b, 0x13, 0x15, 0x22, 0x21, 0x14, 0x25, 0xe, 0x10, 0x1d, 0x24, 0x1f, 0xa, 0x11, 0x11, 0x12, 0x16, 0x17, 0x18, 0x19, 0x1c, 0x1e, 0x20, 0xd, 0x26, 0x23, 0x1a, 0x28];

// 0x81052e90 to 0x81052e9c
const OPT_VERBOSE: &[u8] = b"-v\0";
const OPT_TREE: &[u8] = b"-t\0";
const OPT_PATH: &[u8] = b"-p\0";
const OPT_BATCH: &[u8] = b"-b\0";

/// The `hinv` options as the bits the walk tests.
const FLAG_VERBOSE: u32 = 1;
const FLAG_PATH: u32 = 2;
const FLAG_TREE: u32 = 4;
const FLAG_BATCH: u32 = 8;

/// The `n`th of the texts in `blob`, which hold their ends one after another.
fn nth_text(blob: &'static [u8], n: usize) -> &'static [u8] {
    let mut rest = blob;
    for _ in 0..n {
        let end = rest.iter().position(|&c| c == 0).unwrap_or(rest.len() - 1);
        rest = &rest[end + 1..];
    }
    &rest[..rest.iter().position(|&c| c == 0).unwrap_or(rest.len() - 1) + 1]
}

/// A node's class and type packed as the summary and the detail line test them: class in the top
/// byte, type in the low bits.
pub const fn component_key(class: u32, kind: u32) -> u32 {
    (class << 24) | kind
}

const KEY_SYSTEM: i32 = component_key(0, 0) as i32;
const KEY_CPU: i32 = component_key(1, 1) as i32;
const KEY_CACHE_FIRST: i32 = component_key(2, 3) as i32;
const KEY_MEMORY_MAIN: i32 = component_key(3, 9) as i32;
const KEY_MACE_NET: i32 = component_key(5, 0x14) as i32;
const KEY_GRAPHICS: i32 = component_key(5, 0x15) as i32;
const KEY_AUDIO: i32 = component_key(5, 0x19) as i32;
const KEY_SCSI_DEVICE: i32 = component_key(5, 0x1a) as i32;
const KEY_DISK: i32 = component_key(6, 0x1b) as i32;
const KEY_REMOVABLE: i32 = component_key(6, 0x1c) as i32;
const KEY_TAPE: i32 = component_key(6, 0x1d) as i32;
/// Types 3 to 8 of the cache class are the six cache kinds.
const CACHE_KINDS: u32 = 6;

/// The keyword the path of a node of class `class` and type `kind` has for it, empty for the
/// classes that have none and "unknown" for a type not in the table (0x810455d0).
pub fn path_name(class: u32, kind: u32) -> &'static [u8] {
    if !matches!(class, 4..=6) {
        return b"\0";
    }
    PATH_TYPES.iter().position(|&t| u32::from(t) == kind).map_or(&b"unknown\0"[..], |i| nth_text(PATH_NAMES, i))
}

/// A cache's size from its key's low halfword (log2 of 4 KB units) as count and unit; the shift
/// wraps in 32 bits as stock's does.
pub fn cache_size(log2_units: u32) -> (u32, bool) {
    if log2_units < 9 { ((1u32 << (log2_units & 31)) << 2, false) } else { (1u32 << ((log2_units + 0x18) & 31), true) }
}

/// The three words a cache node's key splits into for the detail line: the size in KB, the
/// lines per block and the bytes per line.
pub fn cache_detail(key: u32) -> (u32, u32, u32) {
    ((1u32 << (key & 0xffff & 31)) << 2, key >> 24, 1u32 << ((key >> 16) & 0xff & 31))
}

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(target_arch = "mips")]
mod target {
    use super::*;
    use crate::config_tree_core::{
        find_component_by_type, GetChild, GetConfigurationData, GetParent, GetPeer, CLASS, CONFIG_SIZE, FLAGS, IDENT, KEY, TYPE,
    };
    use crate::libc_stdio::printf_console;
    use crate::libc_string_mem::ram::{lbu, lw};
    use crate::libc_string_mem::{strcat, strcmp, strlen_046cc4, strncmp};
    use crate::memory_descriptors::GetMemoryDescriptor;
    use crate::rt::Global;

    // 0x81052d80, 0x81052da4 to 0x81052e64
    const NO_DESCRIPTORS: &[u8] = b"No memory descriptors available.\n\0";
    const DESCRIPTOR_LINE: &[u8] = b"Descriptor %2d: base = 0x%08lx, pages = %04ld, type = \0";
    const MEMORY_TYPES: &[u8] = concat!(
        "ExceptionBlock\n\0", // 0x81052ddc
        "SystemParameterBlock\n\0", // 0x81052dec
        "FreeContiguous\n\0", // 0x81052e04
        "FreeMemory\n\0", // 0x81052e14
        "BadMemory\n\0", // 0x81052e20
        "LoadedProgram\n\0", // 0x81052e2c
        "FirmwareTemporary\n\0", // 0x81052e3c
        "FirmwarePermanent\n\0", // 0x81052e50
    ).as_bytes();
    const UNKNOWN_TYPE: &[u8] = b"Unknown\n\0";
    /// Memory descriptor: type, first page, page count; a page is 4096 bytes. Type 3 is free.
    const DESC_TYPE: u32 = 0;
    const DESC_BASE: u32 = 4;
    const DESC_PAGES: u32 = 8;
    const PAGE_SHIFT: u32 = 12;
    const FREE_MEMORY: u32 = 3;

    // 0x8105306c, 0x81053090, 0x810530b0 to 0x81053100, 0x8105311c
    const NO_CFGDATA_SPACE: &[u8] = b"cannot malloc space for cfgdata\n\0";
    const CFGDATA_FAILED: &[u8] = b"GetConfigurationData FAILED!\n\0";
    const DATA_INDENT: &[u8] = b"%*sv: \0";
    const VENDOR_LINE: &[u8] = b"%s %s %s %s \0";
    const NETWORK_LINE: &[u8] = b"type: %s MTU: %u HW: \0";
    const HW_BYTE: &[u8] = b"%s%x\0";
    const SCSI_DISK_NAME: &[u8] = b"scsidisk\0";
    const SCSI_DISK_LINE: &[u8] = b"blocksize: %u maxblocks: %u\0";
    const DASH: &[u8] = b"-\0";
    const COLON: &[u8] = b":\0";
    const NOTHING: &[u8] = b"\0";
    const NEWLINE: &[u8] = b"\n\0";

    // 0x81053120 to 0x8105321c
    const INDENT: &[u8] = b"%*s\0";
    const CLASS_TYPE: &[u8] = b"%s %s\0";
    const INVALID_CLASS: &[u8] = b"invalid class\0";
    const INVALID_TYPE: &[u8] = b"invalid type\0";
    const SPACE_STRING: &[u8] = b" %s\0";
    const UNIT: &[u8] = b" unit %u\0";
    const CACHE_DETAIL: &[u8] = b" %d Kbytes (block %d lines, line %d bytes)\0";
    const MEGABYTES: &[u8] = b" %u Mbytes\0";
    const KEY_ONLY: &[u8] = b" key %u\0";
    const FLAGS_LINE: &[u8] = b" (%s%s%s%s%s%s%s )\0";
    const FLAG_TEXT: &[u8] = concat!(
        " Failed\0", // 0x810531b4
        " ReadOnly\0", // 0x810531c0
        " Removable\0", // 0x810531d0
        " ConsoleIn\0", // 0x810531e0
        " ConsoleOut\0", // 0x810531f0
        " Input\0", // 0x81053200
        " Output\0", // 0x8105320c
    ).as_bytes();
    const PATH_LINE: &[u8] = b"%*sp: %s\n\0";

    // 0x8105322c to 0x81053300
    const SCSI_DEVICE_LINE: &[u8] = b"%*s: Controller %lu ID %lu\n\0";
    const SCSI_DEVICE: &[u8] = b"SCSI Device\0";
    const SCSI_CDROM_LINE: &[u8] = b"%*s: scsi(%u)cdrom(%u)\n\0";
    const SCSI_CDROM: &[u8] = b"SCSI CDROM\0";
    const SCSI_DISK_PATH_LINE: &[u8] = b"%*s: scsi(%u)disk(%u)\n\0";
    const SCSI_DISK: &[u8] = b"SCSI Disk\0";
    const SCSI_TAPE_LINE: &[u8] = b"%*s: scsi(%u)tape(%u)\n\0";
    const SCSI_TAPE: &[u8] = b"SCSI Tape\0";
    const REMOVABLE_LINE: &[u8] = b"%*s: Controller %u, ID %u, removable media\n\0";
    const MEGABYTES_LINE: &[u8] = b"%*s: %u Mbytes\n\0";
    // 0x81053308 to 0x810534c0
    const MEMORY_SIZE: &[u8] = b"Memory size\0";
    const NAMED_LINE: &[u8] = b"%*s: %s\n\0";
    const SYSTEM: &[u8] = b"System\0";
    const PROCESSOR_LINE: &[u8] = b"%*s: %d Mhz %s\0";
    const PROCESSOR: &[u8] = b"Processor\0";
    const SECONDARY_CACHE: &[u8] = b", %dM secondary cache\0";
    const CPU_NUMBER: &[u8] = b", (cpu %u)\0";
    const WITH_FPU: &[u8] = b", with FPU\0";
    const CACHE_NAMES: &[u8] = concat!(
        "Primary I-cache size\0", // 0x81053390
        "Primary D-cache size\0", // 0x810533a8
        "Secondary I-cache size\0", // 0x810533c0
        "Secondary D-cache size\0", // 0x810533d8
        "Secondary cache size\0", // 0x81053378
        "Ternary cache size\0", // 0x810533f0
    ).as_bytes();
    const CACHE_MBYTES_LINE: &[u8] = b"%*s: %d Mbytes\n\0";
    const CACHE_KBYTES_LINE: &[u8] = b"%*s: %d Kbytes\n\0";
    const GRAPHICS: &[u8] = b"Graphics\0";
    const HAL2: &[u8] = b"HAL2\0";
    const IRIS_AUDIO_LINE: &[u8] = b"%*s: Iris Audio Processor: version %s revision %d.%d.%d\n\0";
    const AUDIO: &[u8] = b"Audio\0";
    const A2: &[u8] = b"A2\0";
    const AUDIO_LINE: &[u8] = b"%*s: %s version %d\n\0";
    const MACE: &[u8] = b"MACE\0";
    const NETWORK_NAME_LINE: &[u8] = b"%*s: %s\0";
    const NETWORK: &[u8] = b"Network\0";
    const REVISION: &[u8] = b" revision %d\n\0";
    const PATH_ELEMENT: &[u8] = b"(%u)\0";

    /// Summary lines put the label in a column this wide.
    const LABEL_WIDTH: u32 = 0x19;
    /// Whether the machine has more than one CPU; set by `hinv_command` before it walks the tree.
    static MULTI_CPU: Global<u32> = Global::new(0);
    /// The path of the node `hinv_fn_0456e4` last built.
    #[unsafe(link_section = ".bss.late")]
    static PATH_BUFFER: Global<[u8; 256]> = Global::new([0; 256]);

    fn ptr(a: u32) -> *const u8 {
        a as usize as *const u8
    }

    fn addr(p: *const u8) -> u32 {
        p as usize as u32
    }

    fn field(node: u32, offset: u32) -> u32 {
        lw(node + offset)
    }

    /// The free-memory descriptor with the most pages, or 0 (0x8103f830). Of equal ones the
    /// first wins.
    pub fn hinv_fn_03f830() -> u32 {
        let mut best = 0;
        let mut d = GetMemoryDescriptor(0);
        while d != 0 {
            if field(d, DESC_TYPE) == FREE_MEMORY && (best == 0 || (field(best, DESC_PAGES) as i32) < field(d, DESC_PAGES) as i32) {
                best = d;
            }
            d = GetMemoryDescriptor(d);
        }
        best
    }

    /// The first free-memory descriptor that starts at or below `address` and holds at least
    /// `length` bytes (the page count alone, as stock compares it), or 0 (0x8103f8b4).
    pub fn hinv_fn_03f8b4(address: u32, length: u32) -> u32 {
        let mut d = GetMemoryDescriptor(0);
        while d != 0 {
            if field(d, DESC_TYPE) == FREE_MEMORY
                && address >= field(d, DESC_BASE) << PAGE_SHIFT
                && field(d, DESC_PAGES) << PAGE_SHIFT >= length
            {
                return d;
            }
            d = GetMemoryDescriptor(d);
        }
        0
    }

    /// Lists the memory descriptors (0x8103f954).
    pub fn hinv_fn_03f954() {
        let mut d = GetMemoryDescriptor(0);
        if d == 0 {
            unsafe { printf_console(NO_DESCRIPTORS.as_ptr()) };
            return;
        }
        let mut n = 0u32;
        while d != 0 {
            unsafe { printf_console(DESCRIPTOR_LINE.as_ptr(), n, field(d, DESC_BASE) << PAGE_SHIFT, field(d, DESC_PAGES)) };
            n += 1;
            let text = if field(d, DESC_TYPE) < 8 { nth_text(MEMORY_TYPES, field(d, DESC_TYPE) as usize) } else { UNKNOWN_TYPE };
            unsafe { printf_console(text.as_ptr()) };
            d = GetMemoryDescriptor(d);
        }
    }

    /// Prints a node's configuration data (0x8103fc50): the four strings it starts with, then
    /// what its type adds. `depth` indents.
    pub fn print_component_data(node: u32, depth: u32) {
        let size = field(node, CONFIG_SIZE);
        if size == 0 {
            return;
        }
        let data = crate::malloc_heap::malloc(size);
        if data.is_null() {
            crate::panic_libsc_misc::panic(NO_CFGDATA_SPACE.as_ptr(), &[]);
        }
        let d = addr(data);
        if GetConfigurationData(d, node) != 0 {
            unsafe { printf_console(CFGDATA_FAILED.as_ptr()) };
        } else {
            unsafe { printf_console(DATA_INDENT.as_ptr(), depth << 1, NOTHING.as_ptr()) };
            let or_dash = |w: u32| if w != 0 { ptr(w) } else { DASH.as_ptr() };
            unsafe {
                printf_console(VENDOR_LINE.as_ptr(), or_dash(lw(d + 4)), or_dash(lw(d + 8)), or_dash(lw(d + 12)), or_dash(lw(d + 16)))
            };
            match field(node, TYPE) {
                0x14 => {
                    unsafe { printf_console(NETWORK_LINE.as_ptr(), ptr(d + 0x14), lw(d + 0x24)) };
                    for i in 0..lw(d + 0x28) {
                        let separator = if i != 0 { COLON } else { NOTHING };
                        unsafe { printf_console(HW_BYTE.as_ptr(), separator.as_ptr(), lbu(d + 0x2c + i)) };
                    }
                }
                0x1b => {
                    if strcmp(ptr(lw(d + 4)), SCSI_DISK_NAME.as_ptr()) == 0 {
                        unsafe { printf_console(SCSI_DISK_LINE.as_ptr(), lw(d + 0x14), lw(d + 0x18)) };
                    }
                }
                _ => {}
            }
            unsafe { printf_console(NEWLINE.as_ptr()) };
        }
        crate::malloc_heap::free(data);
    }

    /// Prints one node as a line: class, type, identifier and what its key means, with its
    /// flags under `-v`, then its data under `-v` and its path under `-p` (0x8103fe44).
    pub fn print_component_raw(node: u32, depth: u32, flags: u32) {
        let class = field(node, CLASS);
        let kind = field(node, TYPE);
        let key = component_key(class, kind) as i32;
        let indent = depth << 1;
        unsafe { printf_console(INDENT.as_ptr(), indent, NOTHING.as_ptr()) };
        let class_name = if (class as i32) < 7 { nth_text(CLASS_NAMES, class as usize) } else { INVALID_CLASS };
        let type_name = if (kind as i32) < 0x29 { nth_text(TYPE_NAMES, kind as usize) } else { INVALID_TYPE };
        unsafe { printf_console(CLASS_TYPE.as_ptr(), class_name.as_ptr(), type_name.as_ptr()) };
        let ident = field(node, IDENT);
        if ident != 0 {
            unsafe { printf_console(SPACE_STRING.as_ptr(), ptr(ident)) };
        }
        let node_key = field(node, KEY);
        if key < component_key(3, 10) as i32 {
            let cache_index = (key as u32).wrapping_sub(KEY_CACHE_FIRST as u32);
            if key < component_key(2, 9) as i32 && cache_index < CACHE_KINDS {
                let (kbytes, lines, bytes) = cache_detail(node_key);
                unsafe { printf_console(CACHE_DETAIL.as_ptr(), kbytes, lines, bytes) };
            } else if key == KEY_MEMORY_MAIN {
                unsafe { printf_console(MEGABYTES.as_ptr(), node_key >> 8) };
            } else {
                unsafe { printf_console(KEY_ONLY.as_ptr(), node_key) };
            }
        } else if key == KEY_DISK || key == KEY_TAPE {
            unsafe { printf_console(UNIT.as_ptr(), node_key) };
        } else {
            unsafe { printf_console(KEY_ONLY.as_ptr(), node_key) };
        }
        if flags & FLAG_VERBOSE != 0 {
            let f = field(node, FLAGS);
            if f != 0 {
                let t = |bit: u32, i: usize| if f & bit != 0 { nth_text(FLAG_TEXT, i) } else { NOTHING };
                unsafe {
                    printf_console(
                        FLAGS_LINE.as_ptr(),
                        t(1, 0).as_ptr(),
                        t(2, 1).as_ptr(),
                        t(4, 2).as_ptr(),
                        t(8, 3).as_ptr(),
                        t(0x10, 4).as_ptr(),
                        t(0x20, 5).as_ptr(),
                        t(0x40, 6).as_ptr(),
                    )
                };
            }
        }
        unsafe { printf_console(NEWLINE.as_ptr()) };
        if flags & FLAG_VERBOSE != 0 {
            print_component_data(node, depth);
        }
        if flags & FLAG_PATH != 0 && !hinv_fn_0456e4(node).is_null() {
            let path = hinv_fn_0456e4(node);
            unsafe { printf_console(PATH_LINE.as_ptr(), indent, NOTHING.as_ptr(), path) };
        }
    }

    /// Prints the summary line of a node that has one (0x810401b8): the system, processors,
    /// caches, memory, graphics, audio, network and SCSI devices. `flags` is the `hinv` options.
    pub fn hinv_print_summary(node: u32, flags: u32) {
        let key = component_key(field(node, CLASS), field(node, TYPE)) as i32;
        let parent = GetParent(node);
        let node_key = field(node, KEY);
        let ident = field(node, IDENT);
        let width = LABEL_WIDTH;
        if key >= component_key(5, 0x16) as i32 {
            match key {
                KEY_AUDIO => {
                    if strcmp(HAL2.as_ptr(), ptr(ident)) == 0 {
                        unsafe {
                            printf_console(
                                IRIS_AUDIO_LINE.as_ptr(),
                                width,
                                AUDIO.as_ptr(),
                                A2.as_ptr(),
                                (node_key >> 12) & 7,
                                (node_key >> 4) & 0xf,
                                node_key & 0xf,
                            )
                        };
                    } else {
                        unsafe { printf_console(AUDIO_LINE.as_ptr(), width, AUDIO.as_ptr(), ptr(ident), node_key) };
                    }
                }
                KEY_SCSI_DEVICE => {
                    if field(parent, TYPE) == 0xc {
                        unsafe { printf_console(SCSI_DEVICE_LINE.as_ptr(), width, SCSI_DEVICE.as_ptr(), field(parent, KEY), node_key) };
                    }
                }
                KEY_DISK | KEY_REMOVABLE | KEY_TAPE => {
                    let controller = GetParent(parent);
                    if field(controller, TYPE) != 0xc {
                        return;
                    }
                    let (unit, adapter) = (field(parent, KEY), field(controller, KEY));
                    match key {
                        KEY_DISK if field(parent, TYPE) == 0x11 => {
                            unsafe { printf_console(SCSI_CDROM_LINE.as_ptr(), width, SCSI_CDROM.as_ptr(), adapter, unit) };
                        }
                        KEY_DISK => {
                            unsafe { printf_console(SCSI_DISK_PATH_LINE.as_ptr(), width, SCSI_DISK.as_ptr(), adapter, unit) };
                        }
                        KEY_TAPE => {
                            unsafe { printf_console(SCSI_TAPE_LINE.as_ptr(), width, SCSI_TAPE.as_ptr(), adapter, unit) };
                        }
                        _ => {
                            unsafe { printf_console(REMOVABLE_LINE.as_ptr(), width, SCSI_DISK.as_ptr(), adapter, unit) };
                        }
                    }
                }
                _ => {}
            }
        } else if key >= component_key(2, 9) as i32 {
            match key {
                KEY_MEMORY_MAIN => {
                    unsafe { printf_console(MEGABYTES_LINE.as_ptr(), width, MEMORY_SIZE.as_ptr(), node_key >> 8) };
                }
                KEY_MACE_NET => {
                    if strncmp(MACE.as_ptr(), ptr(ident), 4) == 0 {
                        unsafe { printf_console(NETWORK_NAME_LINE.as_ptr(), width, NETWORK.as_ptr(), ptr(ident + 5)) };
                        unsafe { printf_console(REVISION.as_ptr(), node_key) };
                    }
                }
                KEY_GRAPHICS => {
                    unsafe { printf_console(NAMED_LINE.as_ptr(), width, GRAPHICS.as_ptr(), ptr(ident + 4)) };
                }
                _ => {}
            }
        } else if key >= component_key(1, 2) as i32 {
            let index = (key as u32).wrapping_sub(KEY_CACHE_FIRST as u32);
            if index < CACHE_KINDS {
                if *MULTI_CPU.get() != 0 && flags & FLAG_VERBOSE == 0 {
                    return;
                }
                let (count, megabytes) = cache_size(node_key & 0xffff);
                let line = if megabytes { CACHE_MBYTES_LINE } else { CACHE_KBYTES_LINE };
                unsafe { printf_console(line.as_ptr(), width, nth_text(CACHE_NAMES, index as usize).as_ptr(), count) };
            }
        } else if key == KEY_SYSTEM {
            unsafe { printf_console(NAMED_LINE.as_ptr(), width, SYSTEM.as_ptr(), ptr(ident + 4)) };
        } else if key == KEY_CPU {
            let mhz = crate::cpu_clock::cpu_mhz_private_vector();
            unsafe { printf_console(PROCESSOR_LINE.as_ptr(), width, PROCESSOR.as_ptr(), mhz, ptr(ident + 5)) };
            if *MULTI_CPU.get() != 0 {
                let l2 = find_component_by_type(node, 7);
                if l2 != 0 && field(l2, TYPE) == 7 {
                    let size = 1i32.wrapping_shl(field(l2, KEY) & 0xffff & 31);
                    unsafe { printf_console(SECONDARY_CACHE.as_ptr(), (size + if size < 0 { 255 } else { 0 }) >> 8) };
                }
            }
            if node_key != 0 {
                unsafe { printf_console(CPU_NUMBER.as_ptr(), node_key) };
            }
            let child = GetChild(node);
            if child != 0 && field(child, TYPE) == 2 && *MULTI_CPU.get() == 0 {
                unsafe { printf_console(WITH_FPU.as_ptr()) };
            }
            unsafe { printf_console(NEWLINE.as_ptr()) };
        }
    }

    /// Prints `node` and everything after it at its level, each followed by its children one
    /// level deeper (0x81040778).
    pub fn hinv_fn_040778(node: u32, depth: u32, flags: u32) {
        let mut n = node;
        while n != 0 {
            if flags & FLAG_TREE != 0 {
                print_component_raw(n, depth, flags);
            } else {
                hinv_print_summary(n, flags);
            }
            hinv_fn_040778(GetChild(n), depth + 1, flags);
            n = GetPeer(n);
        }
    }

    /// `path_name` of a node as a pointer to its text (0x810455d0).
    pub fn hinv_fn_0455d0(node: u32) -> *const u8 {
        path_name(field(node, CLASS), field(node, TYPE)).as_ptr()
    }

    /// Appends the path of `node` (its parent's path, then its keyword and "(key)") to the text
    /// at `end`, and returns where the text now ends (0x81045644).
    pub fn hinv_fn_045644(node: u32, end: *mut u8) -> *mut u8 {
        if node == 0 {
            return end;
        }
        let mut e = hinv_fn_045644(GetParent(node), end);
        let name = hinv_fn_0455d0(node);
        strcat(e, name);
        e = unsafe { e.add(strlen_046cc4(e) as usize) };
        if unsafe { *name } != 0 {
            unsafe { crate::libc_stdio::sprintf(e, PATH_ELEMENT.as_ptr(), field(node, KEY)) };
            e = unsafe { e.add(strlen_046cc4(e) as usize) };
        }
        e
    }

    /// The path of `node` in the shared path buffer, or null when it comes out empty
    /// (0x810456e4).
    pub fn hinv_fn_0456e4(node: u32) -> *const u8 {
        let buf = PATH_BUFFER.as_ptr().cast::<u8>();
        unsafe { *buf = 0 };
        hinv_fn_045644(node, buf);
        if unsafe { *buf } != 0 { buf } else { core::ptr::null() }
    }

    /// `hinv [-v] [-t [-p]]`; `-b` is hidden and calls the console input vector 11 without printing
    /// (0x8103fb00). Returns 1, which prints the usage, for an unknown option.
    pub fn hinv_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
        let mut flags = 0;
        for i in 1..argc as usize {
            let arg = unsafe { *argv.add(i) };
            flags |= if strcmp(arg, OPT_VERBOSE.as_ptr()) == 0 {
                FLAG_VERBOSE
            } else if strcmp(arg, OPT_TREE.as_ptr()) == 0 {
                FLAG_TREE
            } else if strcmp(arg, OPT_PATH.as_ptr()) == 0 {
                FLAG_PATH
            } else if strcmp(arg, OPT_BATCH.as_ptr()) == 0 {
                FLAG_BATCH
            } else {
                return 1;
            };
        }
        if flags & FLAG_BATCH != 0 {
            crate::console_input_ring::private_vector_11_return();
            return 0;
        }
        *MULTI_CPU.get() = u32::from(crate::libc_stdio::count_cpus_in_tree() >= 2);
        hinv_fn_040778(GetChild(0), 0, flags);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What SGI's routine did under Unicorn (tests/record/monitor_stock.py): the path keyword
    /// for every type of each class.
    const STOCK: &str = include_str!("../tests/monitor_stock.txt");

    #[test]
    fn path_keywords_match_the_stock_routine() {
        let mut classes = 0;
        for l in STOCK.lines().filter(|l| l.starts_with("pathname ")) {
            let f: Vec<&str> = l.split(' ').collect();
            let class: u32 = f[1].parse().unwrap();
            for (kind, want) in f[3].split(',').enumerate() {
                let want: String = if want == "-" { String::new() } else { (0..want.len() / 2).map(|i| u8::from_str_radix(&want[2 * i..2 * i + 2], 16).unwrap() as char).collect() };
                let got = path_name(class, kind as u32);
                assert_eq!(String::from_utf8_lossy(&got[..got.len() - 1]), want, "class {class} type {kind}");
            }
            classes += 1;
        }
        assert_eq!(classes, 9);
    }

    /// The cache lines of SGI's printers for size codes 0 to 47 and 0xffff, and for a spread of keys
    /// (tests/record/hinv_check.py record).
    const CACHE: &str = include_str!("../tests/hinv_stock.txt");

    #[test]
    fn cache_sizes_wrap_the_way_stock_shifts() {
        let mut n = 0;
        for l in CACHE.lines().filter(|l| l.starts_with("cachesize ")) {
            let (code, want) = l["cachesize ".len()..].split_once(" => ").unwrap();
            let (count, mb) = cache_size(code.parse().unwrap());
            assert_eq!(format!("{} {}", count as i32, if mb { "Mbytes" } else { "Kbytes" }), want, "size code {code}");
            n += 1;
        }
        assert_eq!(n, 49);
    }

    #[test]
    fn cache_details_match_the_stock_line() {
        let mut n = 0;
        for l in CACHE.lines().filter(|l| l.starts_with("cachedetail ")) {
            let (key, want) = l["cachedetail ".len()..].split_once(" => ").unwrap();
            let (kb, lines, bytes) = cache_detail(u32::from_str_radix(key, 16).unwrap());
            assert_eq!(format!("{} Kbytes (block {} lines, line {} bytes)", kb as i32, lines as i32, bytes as i32), want, "key {key}");
            n += 1;
        }
        assert_eq!(n, 8);
    }
}
