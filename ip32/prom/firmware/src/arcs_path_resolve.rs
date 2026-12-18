//! ARCS path names: `scsi(0)disk(1)partition(8)/unix`, `serial(0)`, `network(0)tftp()`. A name is
//! turned into a component of the configuration tree and the driver that opens it, and the
//! part after the device is kept for the filesystem named in it.

use crate::arcs_io::{
    E_COMPONENT, E_DRIVER, E_FS_DRIVER, E_FS_OP, E_FS_PATH, E_KEY, E_MODE, E_PARTITION, E_UNIT, MODE_CONSOLE_IN,
    MODE_CONSOLE_OUT,
};
use crate::config_tree_core::ext::*;
use crate::config_tree_core::{CHILD, CLASS, CLASS_CONTROLLER, DRIVER, GetChild, KEY, PARENT, PEER, TYPE};
use crate::rt::Global;

/// "Match any type": the whole path is searched for.
const ANY_TYPE: u32 = 0x29;
/// Type of the SCSI adapter: for a device two levels under one, the adapter's key is the unit and
/// the parent's key the device key.
const TYPE_SCSI_ADAPTER: u32 = 12;
const ENODEV: u32 = 13;
const EINVAL: u32 = 7;
const ENOMEM: u32 = 16;
const ENAMETOOLONG: u32 = 12;

// 0x8104b0c0 to 0x8104b0dc
const WORD_PARTITION: &[u8] = b"partition\0";
const WORD_BOOTP: &[u8] = b"bootp\0";
const WORD_TFTP: &[u8] = b"tftp\0";
const WORD_CONSOLE: &[u8] = b"console\0";

/// The text of a path left over after the component was found.
pub static PATH_REMAINDER: Global<u32> = Global::new(0);
/// Head of the list of registered device names. A node is {routine, type mask, 16-byte name,
/// next} in words 0, 1, 2 to 5 and 7.
pub static DEVICE_NAMES: Global<u32> = Global::new(0);
const NAME_NODE_SIZE: u32 = 32;
const NAME_AT: u32 = 8;
const NAME_NEXT: u32 = 28;
const NAME_MAX: u32 = 16;

/// A device keyword, how many of its characters a path must carry, and the component type it
/// names. The table is searched in order.
struct DeviceRow {
    name: &'static [u8],
    min_length: u32,
    component_type: u32,
}

const fn device(name: &'static [u8], min_length: u32, component_type: u32) -> DeviceRow {
    DeviceRow { name, min_length, component_type }
}

// 0x8105fb00
static DEVICE_TABLE: [DeviceRow; 30] = [
    device(b"scsi\0", 4, 12),
    device(b"disk\0", 4, 15),
    device(b"rdisk\0", 5, 27),
    device(b"serial\0", 6, 19),
    device(b"video\0", 5, 21),
    device(b"keyboard\0", 3, 34),
    device(b"pointer\0", 5, 33),
    device(b"network\0", 3, 20),
    device(b"network\0", 3, 37),
    device(b"multi\0", 4, 14),
    device(b"tape\0", 4, 16),
    device(b"tape\0", 4, 29),
    device(b"line\0", 4, 36),
    device(b"monitor\0", 7, 31),
    device(b"eisa\0", 4, 10),
    device(b"cdrom\0", 2, 17),
    device(b"disk\0", 4, 17),
    device(b"worm\0", 4, 18),
    device(b"par\0", 3, 22),
    device(b"pointer\0", 5, 23),
    device(b"key\0", 3, 24),
    device(b"audio\0", 5, 25),
    device(b"fdisk\0", 2, 28),
    device(b"modem\0", 5, 30),
    device(b"printer\0", 5, 32),
    device(b"dti\0", 3, 13),
    device(b"pci\0", 3, 38),
    device(b"term\0", 4, 35),
    device(b"other\0", 5, 26),
    device(b"other\0", 4, 40),
];

/// An alternative spelling of a path: `dksc(0,1,2)` stands for `scsi(0)disk(1)part(2)`.
struct Alias {
    name: &'static [u8],
    format: &'static [u8],
    keys: u32,
}

// 0x81055834
static ALIASES: [Alias; 3] = [
    Alias { name: b"dksc\0", format: b"scsi(%d)disk(%d)part(%d)\0", keys: 3 },
    Alias { name: b"tpsc\0", format: b"scsi(%d)tape(%d)part(%d)\0", keys: 3 },
    Alias { name: b"bootp\0", format: b"network(%d)tftp()\0", keys: 1 },
];

/// A keyword that names a device by itself (`mem(`, `null(`) and the routine that makes it: it
/// gets the place to put the component, the file entry and the text after the keyword, and
/// returns 0 or an ARCS error code.
type KeywordHandler = unsafe extern "C" fn(component: *mut u32, entry: u32, rest: u32) -> u32;

struct Keyword {
    name: &'static [u8],
    length: u32,
    handler: KeywordHandler,
}

// 0x81055810: `mem` is the memory commands' device; `null` is the password module's, which only builds for the
// target.
#[cfg(target_arch = "mips")]
use crate::password::null_device_keyword;
#[cfg(not(target_arch = "mips"))]
unsafe extern "C" fn null_device_keyword(_: *mut u32, _: u32, _: u32) -> u32 {
    not_rebuilt("null() device")
}

fn not_rebuilt(what: &'static str) -> ! {
    #[cfg(target_arch = "mips")]
    crate::unreached(what);
    #[cfg(not(target_arch = "mips"))]
    panic!("{what}")
}
static KEYWORDS: [Keyword; 2] = [
    Keyword { name: b"mem\0", length: 3, handler: crate::memory_commands::memory_keyword },
    Keyword { name: b"null\0", length: 4, handler: null_device_keyword },
];

/// The routines that register the filesystems' names, in SGI's order (disk volume header,
/// network file transfer, tape volume).
pub static FILESYSTEM_INITS: [extern "C" fn(); 3] =
    [crate::fs_dvh::dvh_init, crate::net_boot::tftp_init, crate::fs_tpd::tpd_init];

/// What `parse_key_list` found: where the text goes on after the closing bracket (0 when the
/// list is malformed) and the numbers.
pub struct KeyList {
    pub end: u32,
    pub keys: [u32; 3],
}

/// Parse `(n,n,n)` at `s`, which points at the opening bracket: up to `max` numbers, each
/// optional.
pub fn parse_key_list(s: u32, max: u32) -> KeyList {
    let mut list = KeyList { end: 0, keys: [0; 3] };
    if r8(s + 1) == 0 {
        return list;
    }
    let mut p = s + 1;
    let mut c = r8(p);
    let mut i: u32 = 0;
    loop {
        if is_digit(c) {
            let (value, end) = strtoul(p);
            if let Some(slot) = list.keys.get_mut(i as usize) {
                *slot = value;
            }
            p = end;
            c = r8(p);
        }
        if c == u32::from(b')') {
            list.end = p + 1;
            return list;
        }
        i += 1;
        if c != u32::from(b',') || (max as i32) <= (i as i32) {
            return list;
        }
        p += 1;
        c = r8(p);
        if c == 0 {
            return list;
        }
    }
}

/// If the path starts with an alias, the path rewritten in the long form (in memory the caller
/// frees, and `true`); otherwise the path itself.
pub fn decode_adapter_prefix(path: u32) -> (u32, bool) {
    let open = strchr(path, u32::from(b'('));
    let length = open.wrapping_sub(path);
    if open == 0 || length == 0 {
        return (path, false);
    }
    for alias in &ALIASES {
        if strncmp(static_addr(alias.name), path, length) != 0 {
            continue;
        }
        let list = parse_key_list(path + length, alias.keys);
        if list.end == 0 {
            return (path, false);
        }
        let format_length = strlen(static_addr(alias.format));
        let rest_length = strlen(list.end);
        let buffer = malloc(rest_length + format_length + alias.keys * 10 + 1);
        if buffer == 0 {
            return (path, false);
        }
        sprintf3(buffer, alias.format, list.keys[0], list.keys[1], list.keys[2]);
        strcat(buffer, list.end);
        return (buffer, true);
    }
    (path, false)
}

/// One `name(number)` token at the start of a path.
pub struct Token {
    /// The path when a token was found, else 0.
    pub name: u32,
    /// What follows the token (the whole path when none was found).
    pub rest: u32,
    pub key: u32,
    /// Length of the name.
    pub length: u32,
}

pub fn parse_one_component(path: u32) -> Token {
    let open = strchr(path, u32::from(b'('));
    if open != 0 {
        let close = strchr(open, u32::from(b')'));
        if close != 0 {
            let (key, end) = strtoul(open + 1);
            if end == close {
                return Token { name: path, rest: close + 1, key, length: open - path };
            }
        }
    }
    Token { name: 0, rest: path, key: 0, length: 0 }
}

/// A path that starts with a keyword from the keyword table: the handler's result (0 when no
/// keyword matches), with the component the handler made in `component`.
pub fn match_filesystem_keyword(path: u32, entry: u32, component: &mut u32) -> u32 {
    let open = strchr(path, u32::from(b'('));
    let length = open.wrapping_sub(path);
    if open == 0 || length == 0 {
        return 0;
    }
    for keyword in &KEYWORDS {
        if length == keyword.length && strncmp(path, static_addr(keyword.name), length) == 0 {
            return unsafe { (keyword.handler)(component, entry, path + length) };
        }
    }
    0
}

/// Search the tree from `component` for the node a path names. Type 0x29 means the path starts
/// here and its tokens say which types to look for; any other is the type, with `key`, of a
/// node to find. The path left over goes to `PATH_REMAINDER`. Returns the node, or 0.
pub fn find_component_for_path(component: u32, component_type: u32, key: u32, path: u32) -> u32 {
    if component == 0 {
        return 0;
    }
    let here = component_type == ANY_TYPE || (component_type == r32(component + TYPE) && key == r32(component + KEY));
    if here {
        let token = parse_one_component(path);
        let mut matched = false;
        if token.name != 0 {
            for row in &DEVICE_TABLE {
                if token.length < row.min_length || strncmp(token.name, static_addr(row.name), token.length) != 0 {
                    continue;
                }
                matched = true;
                let found =
                    find_component_for_path(r32(component + CHILD), row.component_type, token.key, token.rest);
                if found != 0 {
                    return found;
                }
            }
        }
        if !matched {
            *PATH_REMAINDER.get() = path;
            return if component_type != ANY_TYPE { component } else { 0 };
        }
    }
    let found = find_component_for_path(r32(component + CHILD), component_type, key, path);
    if found != 0 {
        return found;
    }
    find_component_for_path(r32(component + PEER), component_type, key, path)
}

/// ARCS GetComponent: the node a path names, or 0.
#[allow(non_snake_case)]
pub extern "C" fn GetComponent(path: *const u8) -> u32 {
    get_component(path as usize as u32)
}

pub fn get_component(path: u32) -> u32 {
    let (path, allocated) = decode_adapter_prefix(path);
    let found = find_component_for_path(GetChild(0), ANY_TYPE, 0, path);
    if allocated {
        free(path);
    }
    found
}

/// Fill in a file entry for `path`: node, driver, unit numbers, filesystem and file name.
/// Returns 0 or an ARCS error (13 no such device, 7 bad name).
pub fn resolve_path_and_driver(path: u32, entry: u32) -> u32 {
    let mut component = 0;
    let rc = match_filesystem_keyword(path, entry, &mut component);
    if (rc as i32) > 0 {
        return rc;
    }
    if component != 0 {
        return finish(entry, component);
    }
    let (path, allocated) = decode_adapter_prefix(path);
    let rc = locate(path, entry);
    if allocated {
        free(path);
    }
    rc
}

fn finish(entry: u32, component: u32) -> u32 {
    w32(entry + E_COMPONENT, component);
    w32(entry + E_DRIVER, r32(component + DRIVER));
    0
}

/// The part of `resolve_path_and_driver` that finds the node in the tree and reads what the
/// path says after it.
fn locate(path: u32, entry: u32) -> u32 {
    let mut component = find_component_for_path(GetChild(0), ANY_TYPE, 0, path);
    if component == 0 {
        return ENODEV;
    }
    if r32(component + DRIVER) == 0 {
        // A controller with no driver of its own: use the first of its children that has one.
        if r32(component + CLASS) == CLASS_CONTROLLER {
            loop {
                component = r32(component + CHILD);
                if component == 0 || r32(component + DRIVER) != 0 || r32(component + CLASS) != CLASS_CONTROLLER {
                    break;
                }
            }
        }
        if component == 0 || r32(component + DRIVER) == 0 {
            return ENODEV;
        }
    }
    w32(entry + E_KEY, r32(component + KEY));
    let parent = r32(component + PARENT);
    if parent != 0 {
        let grandparent = r32(parent + PARENT);
        if grandparent != 0 && r32(grandparent + TYPE) == TYPE_SCSI_ADAPTER {
            w32(entry + E_UNIT, r32(grandparent + KEY));
            w32(entry + E_KEY, r32(parent + KEY));
        } else {
            w32(entry + E_UNIT, r32(parent + KEY));
        }
    }
    w32(entry + E_PARTITION, 0);
    let mut token = parse_one_component(*PATH_REMAINDER.get());
    if token.name != 0 && token.length >= 4 && strncmp(token.name, static_addr(WORD_PARTITION), token.length) == 0 {
        w32(entry + E_PARTITION, token.key);
        token = parse_one_component(token.rest);
    }
    let mut name = token.name;
    if name != 0 {
        let mut length = token.length;
        if strncmp(name, static_addr(WORD_BOOTP), 5) == 0 {
            name = static_addr(WORD_TFTP);
            length = 4;
        }
        if strncmp(name, static_addr(WORD_CONSOLE), 7) == 0 {
            match token.key {
                0 => w32(entry + E_MODE, r32(entry + E_MODE) | MODE_CONSOLE_IN),
                1 => w32(entry + E_MODE, r32(entry + E_MODE) | MODE_CONSOLE_OUT),
                _ => return EINVAL,
            }
            name = 0;
        } else {
            let filesystem = path_match_name(name, length);
            if filesystem != 0 {
                if token.key != 0 {
                    return EINVAL;
                }
                w32(entry + E_FS_DRIVER, filesystem);
                name = 0;
            }
        }
    }
    let rest = if name != 0 { name } else { token.rest };
    if r8(rest) != 0 {
        let copy = malloc(strlen(rest) + 1);
        w32(entry + E_FS_PATH, copy);
        if copy != 0 {
            strcpy(copy, rest);
        }
    }
    finish(entry, component)
}

/// Empty the list of device names, then run each filesystem's registration routine.
pub fn init_filesystem_drivers() {
    init_filesystems(&FILESYSTEM_INITS);
}

/// `init_filesystem_drivers` with the routines given: the recorded stock run had none to call.
pub fn init_filesystems(inits: &[extern "C" fn()]) {
    *DEVICE_NAMES.get() = 0;
    for init in inits {
        init();
    }
}

/// Private vector 5: register `name` (at most 16 characters) for the filesystem whose entry
/// routine is `routine`, for component types in `type_mask`. 0, or 16 and 12.
pub extern "C" fn register_device_name(routine: u32, name: u32, type_mask: u32) -> u32 {
    let node = malloc(NAME_NODE_SIZE);
    if node == 0 {
        return ENOMEM;
    }
    if strlen(name) > NAME_MAX {
        free(node);
        return ENAMETOOLONG;
    }
    strcpy(node + NAME_AT, name);
    w32(node, routine);
    w32(node + 4, type_mask);
    w32(node + NAME_NEXT, *DEVICE_NAMES.get());
    *DEVICE_NAMES.get() = node;
    0
}

/// Private vector 6: drop a registered name; 7 when there is none of that name.
pub extern "C" fn unregister_device_name(name: u32) -> u32 {
    let mut node = *DEVICE_NAMES.get();
    let mut previous = node;
    while node != 0 && strcmp(node + NAME_AT, name) != 0 {
        previous = node;
        node = r32(node + NAME_NEXT);
    }
    if node == 0 {
        return EINVAL;
    }
    if node == *DEVICE_NAMES.get() {
        *DEVICE_NAMES.get() = r32(node + NAME_NEXT);
    } else {
        w32(previous + NAME_NEXT, r32(node + NAME_NEXT));
    }
    free(node);
    0
}

/// The bit a registered filesystem must have set to accept a component of this type.
fn type_mask_for(component_type: u32) -> Option<u32> {
    match component_type {
        15 | 17 | 18 | 27 => Some(139),
        16 | 29 => Some(36),
        20 | 37 => Some(80),
        28 => Some(33),
        _ => None,
    }
}

/// Ask each registered filesystem that suits the entry's component to probe it; the first that
/// accepts becomes the entry's filesystem driver. 0, or 7 when none does.
pub fn path_name_helper(entry: u32) -> u32 {
    let component = r32(entry + E_COMPONENT);
    let mut node = *DEVICE_NAMES.get();
    w32(entry + E_FS_DRIVER, 0);
    w32(entry + E_FS_OP, 0);
    let Some(mask) = type_mask_for(r32(component + TYPE)) else {
        return EINVAL;
    };
    while node != 0 {
        if (r32(node + 4) & mask) != 0 && call1(r32(node), entry + E_FS_OP) == 0 {
            w32(entry + E_FS_DRIVER, r32(node));
            return 0;
        }
        node = r32(node + NAME_NEXT);
    }
    EINVAL
}

/// The entry routine of the registered filesystem called `name` (of `length` characters), or 0.
pub fn path_match_name(name: u32, length: u32) -> u32 {
    let mut node = *DEVICE_NAMES.get();
    while node != 0 {
        if strncmp(name, node + NAME_AT, length) == 0 && strlen(node + NAME_AT) == length {
            return r32(node);
        }
        node = r32(node + NAME_NEXT);
    }
    0
}

/// Host tests: no names registered, no path left over.
#[cfg(test)]
pub fn reset_for_test() {
    *PATH_REMAINDER.get() = 0;
    *DEVICE_NAMES.get() = 0;
}

#[cfg(test)]
mod filesystem_init_tests {
    use super::FILESYSTEM_INITS;

    // Stock runs the volume header, network and tape hooks; with none called, every `dksc(...)NAME` open fails ENXIO.
    #[test]
    fn the_table_holds_the_three_stock_hooks_in_order() {
        let got: Vec<usize> = FILESYSTEM_INITS.iter().map(|f| *f as usize).collect();
        let want = [
            crate::fs_dvh::dvh_init as extern "C" fn() as usize,
            crate::net_boot::tftp_init as extern "C" fn() as usize,
            crate::fs_tpd::tpd_init as extern "C" fn() as usize,
        ];
        assert_eq!(got, want);
    }

    // start.rs builds only for the target, so its sequence is read as text: SGI registers the filesystems right after the drivers start.
    #[test]
    fn start_registers_the_filesystems_after_the_drivers() {
        let src = include_str!("start.rs");
        let drivers = src.find("console_open::start_all_drivers();").unwrap();
        let fs = src.find("arcs_path_resolve::init_filesystem_drivers();").expect("start never registers the filesystems");
        let mbuf = src.find("net_stack::mbuf_init();").unwrap();
        assert!(drivers < fs && fs < mbuf);
    }
}
