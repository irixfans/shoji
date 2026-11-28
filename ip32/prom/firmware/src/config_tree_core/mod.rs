//! The ARC configuration tree: node storage, the tree entry points of the ARCS vector, and the
//! walker that runs each board installer and recurses into the nodes it made.
//!
//! A node is 0x38 bytes of 32-bit words: the 36-byte component a caller hands to `AddChild`
//! (class, type, flags, version and revision halfwords, key, affinity mask, configuration data
//! size, identifier length, identifier address), then parent, peer, child, driver entry and the
//! private copy of the configuration data. Nodes are named by their address.

pub mod ext;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
pub(crate) mod tests;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests_io;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests_path;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests_restart;

use crate::config_tree_core_regs::*;
use crate::rt::Global;
use ext::*;

pub const NODE_SIZE: u32 = 0x38;
/// Bytes of a node `AddChild` copies from the caller's component.
pub const COMPONENT_SIZE: u32 = 0x24;
pub const CLASS: u32 = 0x00;
pub const TYPE: u32 = 0x04;
pub const FLAGS: u32 = 0x08;
pub const VERSION: u32 = 0x0c;
pub const REVISION: u32 = 0x0e;
pub const KEY: u32 = 0x10;
pub const AFFINITY: u32 = 0x14;
pub const CONFIG_SIZE: u32 = 0x18;
pub const IDENT_LENGTH: u32 = 0x1c;
pub const IDENT: u32 = 0x20;
pub const PARENT: u32 = 0x24;
pub const PEER: u32 = 0x28;
pub const CHILD: u32 = 0x2c;
/// The driver's entry routine, set by `set_component_key` (the module map's name for it).
pub const DRIVER: u32 = 0x30;
pub const DATA: u32 = 0x34;
/// Configuration data starts with a word the caller owns, then four string addresses.
const DATA_STRINGS: [u32; 4] = [4, 8, 12, 16];

/// Component classes and types the firmware tests by number.
pub const CLASS_CONTROLLER: u32 = 5;
pub const TYPE_PROCESSOR: u32 = 1;

// Assertion and message text.
// 0x8104ade0, 0x8104ae10, 0x8104ae48, 0x8104ae50
const MSG_NO_INSTALL_NODE: &[u8] = b"cannont malloc space for RegisterInstall node\n\0";
const MSG_DIFFERENT: &[u8] = b"WARNING: AddChild %s(%d) different from system %s(%d).\n\0";
const WORD_VERSION: &[u8] = b"version\0";
const WORD_REVISION: &[u8] = b"revision\0";

/// The root of the tree: what `GetChild` of nothing returns.
pub static ROOT: Global<u32> = Global::new(0);
/// Installers queued by `register_install_node`: first and last node, the node being run and
/// the last node of the batch before it. A node is {component, next, routine}.
pub static INSTALL_HEAD: Global<u32> = Global::new(0);
pub static INSTALL_TAIL: Global<u32> = Global::new(0);
pub static INSTALL_CURRENT: Global<u32> = Global::new(0);
pub static INSTALL_BATCH_TAIL: Global<u32> = Global::new(0);
/// Results of `find_component_by_class`, and how many.
pub static CLASS_SEARCH_COUNT: Global<u32> = Global::new(0);
pub static CLASS_SEARCH_RESULTS: Global<[u32; 16]> = Global::new([0; 16]);

/// An installer adds the nodes of one board part under the component it is given.
pub type Installer = extern "C" fn(parent: u32);

/// Which components an installer runs under: the root, or the nodes another installer made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Under {
    Root,
    Record(usize),
}

/// A record's third word: a display's probe, which hands out the display and, given a pointer,
/// stores the display operations table there.
pub type Probe = extern "C" fn(out: u32) -> u32;

pub struct InstallRecord {
    pub routine: Installer,
    pub under: Under,
    pub probe: Option<Probe>,
}

/// The serial driver's installer, with the calling convention the walker uses.
#[cfg(target_arch = "mips")]
extern "C" fn serial_installer(parent: u32) {
    crate::console_serial::build_serial_nodes(parent);
}

/// The board's installers in SGI's order. The parts the boot to the first prompt does not need
/// (audio and SCSI installers) are not rebuilt yet and are added here, with
/// their tags, as they are.
#[cfg(target_arch = "mips")]
static INSTALL_RECORDS: [InstallRecord; 8] = [
    InstallRecord { routine: crate::config_ip32::build_cpu_cache_memory, under: Under::Root, probe: None },
    InstallRecord {
        routine: crate::gfx_crm_driver::install_crm_display,
        under: Under::Root,
        probe: Some(crate::gfx_crm_driver::display_probe),
    },
    InstallRecord { routine: crate::mace_ec::mace_ec_install, under: Under::Root, probe: None },
    InstallRecord { routine: serial_installer, under: Under::Root, probe: None },
    InstallRecord { routine: crate::audio_chime::install_audio, under: Under::Root, probe: None },
    InstallRecord { routine: crate::keyboard_ps2::install_ps2_nodes, under: Under::Root, probe: None },
    InstallRecord { routine: crate::scsi_adaptec::adp78_earlyinit_installer, under: Under::Root, probe: None },
    InstallRecord { routine: crate::pci::pci_startup, under: Under::Root, probe: None },
];

/// The install table, for the code that looks for a record's probe.
#[cfg(target_arch = "mips")]
pub fn install_records() -> &'static [InstallRecord] {
    &INSTALL_RECORDS
}

/// Reset the tree, build the root, then run every installer: the table's, then the ones other
/// installers queued, until none are left.
#[cfg(target_arch = "mips")]
pub fn build_config_tree() {
    build_config_tree_with(&INSTALL_RECORDS);
}

pub fn build_config_tree_with(records: &[InstallRecord]) {
    *INSTALL_TAIL.get() = 0;
    *INSTALL_HEAD.get() = 0;
    let root = crate::config_ip32::build_root_component();
    *ROOT.get() = root;
    walk_records(records, Under::Root, root);
    let mut node = *INSTALL_HEAD.get();
    loop {
        let tail = *INSTALL_TAIL.get();
        *INSTALL_TAIL.get() = 0;
        *INSTALL_HEAD.get() = 0;
        *INSTALL_CURRENT.get() = node;
        *INSTALL_BATCH_TAIL.get() = tail;
        while node != 0 {
            call1(r32(node + 8), r32(node));
            let next = r32(node + 4);
            *INSTALL_CURRENT.get() = next;
            free(node);
            node = *INSTALL_CURRENT.get();
        }
        node = *INSTALL_HEAD.get();
        if node == 0 {
            break;
        }
    }
}

/// Store the driver entry of a component (the module map calls this its key).
pub extern "C" fn set_component_key(component: u32, driver: u32) -> u32 {
    w32(component + DRIVER, driver);
    0
}

/// Queue `routine` (a code address taking the component) to run after the current installers.
/// Returns 0.
pub fn register_install_node(component: u32, routine: u32) -> u32 {
    let node = malloc(12);
    if node == 0 {
        panic(MSG_NO_INSTALL_NODE);
        return 0;
    }
    w32(node + 4, 0);
    w32(node, component);
    w32(node + 8, routine);
    if *INSTALL_HEAD.get() != 0 {
        w32(*INSTALL_TAIL.get() + 4, node);
        *INSTALL_TAIL.get() = node;
    } else {
        *INSTALL_TAIL.get() = node;
        *INSTALL_HEAD.get() = node;
    }
    0
}

/// ARCS GetPeer: the next sibling.
#[allow(non_snake_case)]
pub extern "C" fn GetPeer(component: u32) -> u32 {
    r32(component + PEER)
}

/// ARCS GetChild: the first child, or the root for 0.
#[allow(non_snake_case)]
pub extern "C" fn GetChild(component: u32) -> u32 {
    if component == 0 { *ROOT.get() } else { r32(component + CHILD) }
}

/// ARCS GetParent.
#[allow(non_snake_case)]
pub extern "C" fn GetParent(component: u32) -> u32 {
    r32(component + PARENT)
}

/// ARCS GetConfigurationData: copy the node's private data into `data`; 7 when it has none.
#[allow(non_snake_case)]
pub extern "C" fn GetConfigurationData(data: u32, component: u32) -> u32 {
    let size = r32(component + CONFIG_SIZE);
    let source = r32(component + DATA);
    if size != 0 && source != 0 {
        memmove(source, data, size);
        return 0;
    }
    7
}

/// ARCS AddChild: copy `component` (and its identifier and configuration data) into a new node
/// and link it as the last child of `parent`; 0 when out of memory. Warns when the component's
/// version or revision differs from the system parameter block's.
#[allow(non_snake_case)]
pub extern "C" fn AddChild(parent: u32, component: u32, data: u32) -> u32 {
    let version = r16(SPB_VERSION);
    if version != 0 {
        if version != r16(component + VERSION) {
            printf4(MSG_DIFFERENT, static_addr(WORD_VERSION), r16(component + VERSION), static_addr(WORD_VERSION), version);
        }
        let revision = r16(SPB_REVISION);
        if revision != r16(component + REVISION) {
            printf4(MSG_DIFFERENT, static_addr(WORD_REVISION), r16(component + REVISION), static_addr(WORD_REVISION), revision);
        }
    }
    let node = malloc(NODE_SIZE);
    if node == 0 {
        return 0;
    }
    memmove(component, node, COMPONENT_SIZE);
    // Stock reads the node's data word before it is set when the identifier copy fails; it
    // is taken as empty here.
    if !copy_identifier(node, component) {
        free_node_parts(node, false);
        return 0;
    }
    if !copy_data(node, data) {
        free_node_parts(node, true);
        return 0;
    }
    w32(node + PEER, 0);
    w32(node + CHILD, 0);
    w32(node + DRIVER, 0);
    w32(node + PARENT, parent);
    if parent != 0 {
        let mut slot = parent + CHILD;
        while r32(slot) != 0 {
            slot = r32(slot) + PEER;
        }
        w32(slot, node);
    }
    node
}

/// AddChild for a component the firmware declares as a `repr(C)` struct of nine words (the version and
/// revision are two halfwords of the fourth), which a little-endian CPU holds in its own order.
#[cfg(target_arch = "mips")]
pub fn add_struct_child(parent: u32, component: *const u32, data: u32) -> u32 {
    if !cfg!(target_endian = "little") {
        return AddChild(parent, component as usize as u32, data);
    }
    let mut words = [0u32; 9];
    for (i, w) in words.iter_mut().enumerate() {
        *w = unsafe { component.add(i).read() };
    }
    words[3] = words[3].rotate_left(16);
    add_words_child(parent, words, data)
}

/// AddChild for nine words in the CPU's own order, the version and revision packed in the fourth.
#[cfg(target_arch = "mips")]
pub fn add_words_child(parent: u32, mut words: [u32; 9], data: u32) -> u32 {
    if cfg!(target_endian = "little") {
        for w in words.iter_mut() {
            *w = crate::be::Be::be(*w);
        }
    }
    AddChild(parent, words.as_ptr() as usize as u32, data)
}

/// A private copy of the identifier; false when out of memory.
fn copy_identifier(node: u32, component: u32) -> bool {
    let length = r32(component + IDENT_LENGTH);
    if length == 0 {
        w32(node + IDENT, 0);
        return true;
    }
    let copy = malloc(length + 1);
    w32(node + IDENT, copy);
    if copy == 0 {
        return false;
    }
    strncpy(copy, r32(component + IDENT), length + 1);
    true
}

/// A private copy of the configuration data and of the four strings it names; false when out
/// of memory. With no size or no data the node has none.
fn copy_data(node: u32, data: u32) -> bool {
    let size = r32(node + CONFIG_SIZE);
    if size == 0 || data == 0 {
        w32(node + DATA, 0);
        return true;
    }
    let copy = malloc(size);
    w32(node + DATA, copy);
    if copy == 0 {
        return false;
    }
    memmove(data, copy, size);
    for offset in DATA_STRINGS {
        if r32(data + offset) != 0 {
            let string = strdup(r32(data + offset));
            w32(copy + offset, string);
            if string == 0 {
                return false;
            }
        }
    }
    true
}

/// Free what a node owns and the node: its identifier, and its data with the four string
/// addresses in it, whoever they belong to.
fn free_node_parts(node: u32, has_data: bool) {
    free(r32(node + IDENT));
    let data = if has_data { r32(node + DATA) } else { 0 };
    if data != 0 {
        for offset in DATA_STRINGS {
            free(r32(data + offset));
        }
        free(data);
    }
    free(node);
}

/// ARCS DeleteComponent: unlink and free a node with no children; 7 for a bad node.
#[allow(non_snake_case)]
pub extern "C" fn DeleteComponent(node: u32) -> u32 {
    if node == 0 || r32(node + CHILD) != 0 {
        return 7;
    }
    let parent = r32(node + PARENT);
    if parent == 0 {
        *ROOT.get() = r32(node + PEER);
        return 0;
    }
    let mut previous = 0;
    let mut sibling = r32(parent + CHILD);
    while sibling != node && sibling != 0 {
        previous = sibling;
        sibling = r32(sibling + PEER);
    }
    if previous == 0 {
        w32(parent + CHILD, r32(node + PEER));
    } else {
        w32(previous + PEER, r32(node + PEER));
    }
    free_node_parts(node, true);
    0
}

/// ARCS SaveConfiguration: the CPU save routine of the build does not exist here.
#[allow(non_snake_case)]
pub extern "C" fn SaveConfiguration() -> u32 {
    crash_hook_cpu_savecfg();
    0
}

/// Run every installer in `records` placed under `under` for `parent`, then recurse into the
/// nodes that installer added, running the installers placed under it.
pub fn walk_records(records: &[InstallRecord], under: Under, parent: u32) {
    let mut previous = 0;
    let mut last = 0;
    for (i, record) in records.iter().enumerate() {
        if record.under != under {
            continue;
        }
        (record.routine)(parent);
        let mut child = if previous == 0 { GetChild(parent) } else { GetPeer(previous) };
        while child != 0 {
            walk_records(records, Under::Record(i), child);
            last = child;
            child = GetPeer(child);
        }
        previous = last;
    }
}

/// Search the tree below and after `component` for peripherals of the two types the boot
/// device search wants (class 5, types 0x10 and 0x11), appending each child of such a node to
/// `CLASS_SEARCH_RESULTS`. Stock keeps appending past 16 entries; here the extras are dropped.
pub fn find_component_by_class(mut component: u32) {
    while component != 0 && *CLASS_SEARCH_COUNT.get() < 16 {
        if r32(component + CLASS) == CLASS_CONTROLLER && matches!(r32(component + TYPE), 0x10 | 0x11) {
            let mut child = GetChild(component);
            while child != 0 {
                let count = *CLASS_SEARCH_COUNT.get() as usize;
                if let Some(slot) = CLASS_SEARCH_RESULTS.get().get_mut(count) {
                    *slot = child;
                }
                *CLASS_SEARCH_COUNT.get() += 1;
                child = GetPeer(child);
            }
        }
        find_component_by_class(GetChild(component));
        component = GetPeer(component);
    }
}

/// The first node of `component_type` in depth-first order starting at `component`, with its
/// peers searched after its children; 0 when none.
pub fn find_component_by_type(component: u32, component_type: u32) -> u32 {
    if component == 0 {
        return 0;
    }
    if r32(component + TYPE) == component_type {
        return component;
    }
    let found = find_component_by_type(GetChild(component), component_type);
    if found != 0 {
        return found;
    }
    find_component_by_type(GetPeer(component), component_type)
}

/// How many nodes of `component_type` there are from `component` down and across. The module
/// map calls this a search by key; it compares the type word.
pub fn find_component_by_key(component: u32, component_type: u32) -> u32 {
    if component == 0 {
        return 0;
    }
    u32::from(r32(component + TYPE) == component_type)
        + find_component_by_key(GetChild(component), component_type)
        + find_component_by_key(GetPeer(component), component_type)
}

/// Host tests: an empty tree and no queued installers.
#[cfg(test)]
pub fn reset_for_test() {
    for g in [&ROOT, &INSTALL_HEAD, &INSTALL_TAIL, &INSTALL_CURRENT, &INSTALL_BATCH_TAIL, &CLASS_SEARCH_COUNT] {
        *g.get() = 0;
    }
    *CLASS_SEARCH_RESULTS.get() = [0; 16];
}
