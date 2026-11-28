//! The MACE PCI bridge (SGI's pci.c): configuration-space access through the address and data
//! pair, the registry the SCSI and Ethernet drivers add themselves to, and the start-up scan that
//! sizes each slot's base address registers and calls the attach routine of the matching driver.
//!
//! Records live in RAM as words at fixed offsets, named by address, as drivers read them.
//! A driver record (supplied by the driver): attach routine, detach routine, a third routine, vendor,
//! device, revision (all ones for any), then at 0x18 a halfword of flags (0x80: never attach at start-up).
//! A registry node: next, record. A device, 0x28 bytes: next, owner, configuration address, size of
//! the last memory window, vendor, device, revision, tag list, context, attached binding. A context,
//! 0x4c bytes: the next free window address at word 9 and the configuration address at word 17.

use crate::config_tree_core::ext::{component_template, memset_zero, r16, r32, static_addr, w32};
use crate::pci_regs::*;
use crate::rt::Global;
use ext::*;

const REC_ATTACH: u32 = 0x00;
const REC_DETACH: u32 = 0x04;
const REC_ID: u32 = 0x0c;
const REC_VENDOR: u32 = 0x0c;
const REC_DEVICE: u32 = 0x10;
const REC_FLAGS: u32 = 0x18;
const FLAG_NO_ATTACH: u32 = 0x80;

const NODE_NEXT: u32 = 0;
const NODE_RECORD: u32 = 4;
const NODE_SIZE: u32 = 8;

const DEV_NEXT: u32 = 0x00;
const DEV_OWNER: u32 = 0x04;
const DEV_CONFIG: u32 = 0x08;
const DEV_SIZE: u32 = 0x0c;
const DEV_ID: u32 = 0x10;
const DEV_VENDOR: u32 = 0x10;
const DEV_DEVICE: u32 = 0x14;
const DEV_REVISION: u32 = 0x18;
const DEV_TAGS: u32 = 0x1c;
const DEV_CONTEXT: u32 = 0x20;
const DEV_BINDING: u32 = 0x24;
const DEV_BYTES: u32 = 0x28;
const BINDING_RECORD: u32 = 4;
const CTX_WINDOW: u32 = 0x24;
const CTX_CONFIG: u32 = 0x44;
const CTX_BYTES: u32 = 0x4c;

/// The level the register warnings are logged at, and the detach flag bit.
const LOG_LEVEL: u32 = 4;
const DETACH_FORCE: u32 = 1;

// 0x8104b300 to 0x8104b4bc
const MSG_NO_FUNCTIONS: &[u8] = b"pci_register: no attach/detach functions defined\n\0";
const MSG_MALLOC_FAILED: &[u8] = b"pci_register: malloc failed\n\0";
const MSG_REGISTERING: &[u8] = b"pci_register: registering vendor 0x%x device 0x%x\n\0";
const MSG_FIND: &[u8] = b"find_reg: find match for 0x%x 0x%x\n\0";
const MSG_CHECK: &[u8] = b"check 0x%x 0x%x\n\0";
const MSG_NO_MATCH: &[u8] = b"no match\n\0";
const MSG_MATCH: &[u8] = b"match\n\0";
const MSG_GET_ACCESSING: &[u8] = b"pci_get_cfg: accessing 0x%x\0";
const MSG_PUT_RESERVED: &[u8] = b"pci_put_cfg: writing to reserved reg 0x%x\0";
const MSG_PUT_ACCESSING: &[u8] = b"pci_put_cfg: accessing 0x%x\0";
const BRIDGE_NAME: &[u8] = b"MACE-PCI\0";
const MSG_PARENT: &[u8] = b"pci_startup: parent node %s at 0x%x\n\0";
const MSG_CHECKING: &[u8] = b"pci_startup: checking config addr 0x%x slot %d\n\0";
const MSG_VENDOR: &[u8] = b"pci_startup: vendor id 0x%X\n\0";
const MSG_FOUND: &[u8] = b"pci_startup: found slot %d vend 0x%x, 0x%x, %d size 0x%x\n\0";

/// Drivers by most recent first, devices found by the scan (same order), and the bridge's tree node.
static DRIVERS: Global<u32> = Global::new(0);
static DEVICES: Global<u32> = Global::new(0);
static BRIDGE: Global<u32> = Global::new(0);
/// Stock never sets this; with it set the registry and the scan print what they do.
pub static PCI_DEBUG: Global<u32> = Global::new(0);
pub static SCSI_CONTROLLER_LIMIT: Global<u32> = Global::new(0);

fn debug() -> bool {
    *PCI_DEBUG.get() != 0
}

/// Adds a driver record to the registry; -1 when it lacks an attach or detach routine or memory is short.
pub fn pci_register(record: u32) -> i32 {
    if r32(record + REC_ATTACH) == 0 || r32(record + REC_DETACH) == 0 {
        say(MSG_NO_FUNCTIONS, &[]);
        return -1;
    }
    let node = malloc(NODE_SIZE);
    if node == 0 {
        say(MSG_MALLOC_FAILED, &[]);
        return -1;
    }
    memset_zero(node, NODE_SIZE);
    w32(node + NODE_RECORD, record);
    w32(node + NODE_NEXT, *DRIVERS.get());
    *DRIVERS.get() = node;
    if debug() {
        say(MSG_REGISTERING, &[r32(r32(node + NODE_RECORD) + REC_VENDOR), r32(record + REC_DEVICE)]);
    }
    0
}

/// Takes a record out of the registry; with the force bit it first detaches the devices it is attached
/// to, without it -1 when one still is. The registry node is not freed.
pub fn unregister_driver(record: u32, flags: u32) -> i32 {
    let mut dev = *DEVICES.get();
    while dev != 0 {
        let binding = r32(dev + DEV_BINDING);
        if binding != 0 && r32(binding + BINDING_RECORD) == record {
            if flags & DETACH_FORCE != 0 {
                call3(r32(record + REC_DETACH), record, r32(dev + DEV_CONTEXT), flags);
                w32(dev + DEV_BINDING, 0);
            } else {
                return -1;
            }
        }
        dev = r32(dev + DEV_NEXT);
    }
    let mut prev = 0;
    let mut node = *DRIVERS.get();
    while node != 0 && r32(node + NODE_RECORD) != record {
        prev = node;
        node = r32(node + NODE_NEXT);
    }
    if node != 0 {
        if prev == 0 {
            *DRIVERS.get() = r32(node + NODE_NEXT);
        } else {
            w32(prev + NODE_NEXT, r32(node + NODE_NEXT));
        }
    }
    0
}

/// Whether the vendor, device and revision words at `want` fit those at `have`; a revision of all
/// ones on either side fits any.
pub fn ids_match(want: u32, have: u32) -> u32 {
    let (rev_have, rev_want) = (r32(have + 8), r32(want + 8));
    let revision = rev_have == rev_want || rev_want == u32::MAX || rev_have == u32::MAX;
    u32::from(r32(have) == r32(want) && r32(have + 4) == r32(want + 4) && revision)
}

/// The registry node whose record fits the ids at `ids`, or 0.
pub fn pci_find_reg(ids: u32) -> u32 {
    if debug() {
        say(MSG_FIND, &[r32(ids), r32(ids + 4)]);
    }
    let mut node = *DRIVERS.get();
    while node != 0 {
        if debug() {
            let record = r32(node + NODE_RECORD);
            say(MSG_CHECK, &[r32(record + REC_VENDOR), r32(record + REC_DEVICE)]);
        }
        if ids_match(ids, r32(node + NODE_RECORD) + REC_ID) != 0 {
            break;
        }
        node = r32(node + NODE_NEXT);
    }
    if debug() {
        say(if node == 0 { MSG_NO_MATCH } else { MSG_MATCH }, &[]);
    }
    node
}

/// A byte offset with its lane in the word reversed.
pub fn byte_lane_flip(offset: u32) -> u32 {
    (offset & 0xfc) | (3 - (offset & 3))
}

/// Size of a window from a base address register read back after all ones: the lowest set bit's
/// value, 1 for bit 0, never above 1 MiB.
pub fn bar_size_from_mask(mask: u32) -> u32 {
    if mask & 1 != 0 {
        return 1;
    }
    let (mut size, mut rest, mut left) = (1u32, mask >> 1, WINDOW_SIZE_LIMIT.trailing_zeros());
    loop {
        let hit = rest & 1 != 0;
        size <<= 1;
        left -= 1;
        if hit || left == 0 {
            return size;
        }
        rest >>= 1;
    }
}

/// The address space a window of `size` takes: 4 KiB at least, else rounded up to 4 KiB. The slot
/// is not used.
pub fn window_size(_slot: u32, size: u32) -> u32 {
    if size <= WINDOW_ALIGN { WINDOW_ALIGN } else { size.wrapping_add(WINDOW_ALIGN - 1) & !(WINDOW_ALIGN - 1) }
}

/// Reads register `reg` of the device at configuration address `addr`: the whole word for a base
/// address register, the sub-word the register's offset names for the 16- and 8-bit ones. -1 when the
/// bridge flags a master abort (and clears the flag). Odd offsets under 0x40 are warned about.
pub fn pci_get_cfg(addr: u32, reg: u32) -> u32 {
    bus_w32(CONFIG_ADDRESS, (reg & 0xfc).wrapping_add(addr));
    let data = bus_r32(CONFIG_DATA);
    if bus_r32(ERROR_FLAGS) & MASTER_ABORT != 0 {
        bus_w32(ERROR_FLAGS, bus_r32(ERROR_FLAGS) & !MASTER_ABORT);
        return u32::MAX;
    }
    match reg {
        0 | 2 | 4 | 6 => {
            if reg & 3 == 0 { data & 0xffff } else { data >> 16 }
        }
        8..=15 => (data >> (8 * (reg & 3))) & 0xff,
        0x10 | 0x14 | 0x18 | 0x1c | 0x20 | 0x24 => data,
        _ => {
            if (reg as i32) < 0x40 {
                log(LOG_LEVEL, MSG_GET_ACCESSING, reg);
            }
            data
        }
    }
}

/// Writes register `reg`: sub-word registers by read-modify-write of the word, the vendor, device,
/// class and header-type registers not at all (warned), base address registers whole. Always 0.
pub fn pci_put_cfg(addr: u32, reg: u32, value: u32) -> u32 {
    let config = (reg & 0xfc).wrapping_add(addr);
    bus_w32(CONFIG_ADDRESS, config);
    let old = bus_r32(CONFIG_DATA);
    let merged = match reg {
        0 | 2 | 8..=11 | 14 => {
            log(LOG_LEVEL, MSG_PUT_RESERVED, reg);
            return 0;
        }
        4 | 6 => {
            if reg & 3 == 0 { (old & !0xffff) | (value & 0xffff) } else { (old & 0xffff) | (value << 16) }
        }
        12 | 13 | 15 => {
            let shift = 8 * (reg & 3);
            (old & !(0xff << shift)) | ((value & 0xff) << shift)
        }
        0x10 | 0x14 | 0x18 | 0x1c | 0x20 | 0x24 => value,
        _ => {
            if (reg as i32) < 0x40 {
                log(LOG_LEVEL, MSG_PUT_ACCESSING, reg);
            }
            value
        }
    };
    bus_w32(CONFIG_ADDRESS, config);
    bus_w32(CONFIG_DATA, merged);
    0
}

/// Clears the bridge's error flags and writes its control word; also sets the SCSI controller limit.
pub fn pci_bridge_ctrl_init() {
    *SCSI_CONTROLLER_LIMIT.get() = SCSI_CONTROLLER_COUNT;
    bus_w32(ERROR_FLAGS, 0);
    bus_w32(CONTROL, CONTROL_START);
}

/// Tree installer: adds the bridge under `parent`, scans slots 1 to 3, gives each present device
/// (except the skipped bridge chip) windows from 0x1000 up, then calls the attach routine of
/// each registered driver that fits, in slot order, and links the devices into the device list.
pub extern "C" fn pci_startup(parent: u32) {
    pci_bridge_ctrl_init();
    if debug() {
        say(MSG_PARENT, &[r32(parent + crate::config_tree_core::IDENT), parent]);
    }
    let template = component_template([
        BRIDGE_CLASS,
        BRIDGE_TYPE,
        0,
        BRIDGE_VERSION_REVISION,
        0,
        0,
        0,
        BRIDGE_NAME.len() as u32 - 1,
        static_addr(BRIDGE_NAME),
    ]);
    *BRIDGE.get() = add_child(parent, template);
    let mut found = [0u32; SLOT_LIMIT as usize];
    let mut window = FIRST_WINDOW;
    let mut config = FIRST_SLOT_ADDRESS;
    for slot in 1..SLOT_LIMIT {
        if debug() {
            say(MSG_CHECKING, &[config, slot]);
        }
        let vendor = pci_get_cfg(config, REG_VENDOR) & 0xffff;
        if debug() {
            say(MSG_VENDOR, &[vendor]);
        }
        if vendor != 0 && vendor != NO_VENDOR {
            let dev = malloc(DEV_BYTES);
            memset_zero(dev, DEV_BYTES);
            found[slot as usize] = dev;
            w32(dev + DEV_OWNER, 0);
            w32(dev + DEV_CONFIG, config);
            w32(dev + DEV_VENDOR, vendor);
            w32(dev + DEV_DEVICE, pci_get_cfg(config, REG_DEVICE) & 0xffff);
            w32(dev + DEV_REVISION, pci_get_cfg(config, REG_REVISION) & 0xff);
            pci_put_cfg(config, REG_COMMAND, 0);
            let ctx = malloc(CTX_BYTES);
            memset_zero(ctx, CTX_BYTES);
            w32(dev + DEV_CONTEXT, ctx);
            w32(ctx + CTX_CONFIG, config);
            w32(ctx + CTX_WINDOW, window);
            if !(r32(dev + DEV_VENDOR) == SKIP_VENDOR && r32(dev + DEV_DEVICE) == SKIP_DEVICE) {
                let mut bar = REG_FIRST_BAR;
                while bar != REG_BAR_END {
                    pci_put_cfg(config, bar, u32::MAX);
                    let back = pci_get_cfg(config, bar);
                    if back & BAR_IO == 0 && back & BAR_ADDRESS_MASK != 0 {
                        w32(dev + DEV_SIZE, bar_size_from_mask(back & BAR_ADDRESS_MASK));
                        pci_put_cfg(config, bar, window | WINDOW_BIT);
                        window = window.wrapping_add(window_size(slot, r32(dev + DEV_SIZE)));
                    }
                    bar += BAR_STEP;
                }
            }
            if debug() {
                let (vendor, device) = (r32(dev + DEV_VENDOR), r32(dev + DEV_DEVICE));
                say(MSG_FOUND, &[slot, vendor, device, r32(dev + DEV_REVISION), r32(dev + DEV_SIZE)]);
            }
        }
        config = config.wrapping_add(SLOT_STRIDE);
    }
    for &dev in &found[1..] {
        if dev == 0 {
            continue;
        }
        let node = pci_find_reg(dev + DEV_ID);
        if node != 0 {
            let record = r32(node + NODE_RECORD);
            if r16(record + REC_FLAGS) & FLAG_NO_ATTACH == 0 {
                call3(r32(record + REC_ATTACH), record, r32(dev + DEV_CONTEXT), *BRIDGE.get());
            }
        }
        w32(dev + DEV_NEXT, *DEVICES.get());
        *DEVICES.get() = dev;
    }
}

/// Detaches and unlinks every device whose owner word is `owner`; the devices stay allocated.
pub fn release_devices(owner: u32, flags: u32) -> u32 {
    let mut dev = *DEVICES.get();
    let mut prev = 0;
    while dev != 0 {
        if r32(dev + DEV_OWNER) == owner {
            let binding = r32(dev + DEV_BINDING);
            if binding != 0 {
                let record = r32(binding + BINDING_RECORD);
                call3(r32(record + REC_DETACH), record, r32(dev + DEV_CONTEXT), flags);
                free(r32(dev + DEV_BINDING));
                w32(dev + DEV_BINDING, 0);
            }
            if prev == 0 {
                *DEVICES.get() = r32(dev + DEV_NEXT);
            } else {
                w32(prev + DEV_NEXT, r32(dev + DEV_NEXT));
            }
        } else {
            prev = dev;
        }
        dev = r32(dev + DEV_NEXT);
    }
    0
}

fn device_of_context(context: u32) -> u32 {
    let mut dev = *DEVICES.get();
    while dev != 0 && r32(dev + DEV_CONTEXT) != context {
        dev = r32(dev + DEV_NEXT);
    }
    dev
}

/// For the device with `context`: allocates a two-word node (itself, `tag`) and drops it. Stock never
/// links it into the tag list, and with no memory it stores through a null pointer; here that store
/// is left out.
pub fn add_device_tag(context: u32, tag: u32) -> u32 {
    if device_of_context(context) != 0 {
        let node = malloc(NODE_SIZE);
        if node != 0 {
            w32(node, node);
            w32(node + 4, tag);
        }
    }
    0
}

/// For the device with `context`: unlinks and frees the first node of its tag list whose second
/// word is `tag`.
pub fn remove_device_tag(context: u32, tag: u32) -> u32 {
    let dev = device_of_context(context);
    if dev != 0 {
        let mut prev = 0;
        let mut node = r32(dev + DEV_TAGS);
        while node != 0 && r32(node + 4) != tag {
            prev = node;
            node = r32(node);
        }
        if node != 0 {
            if prev == 0 {
                w32(dev + DEV_TAGS, r32(node));
            } else {
                w32(prev, r32(node));
            }
            free(node);
        }
    }
    0
}

pub use add_device_tag as pci_fn_0122e4;
pub use bar_size_from_mask as pci_helper_b;
pub use byte_lane_flip as unlisted_code_011bb4;
pub use ids_match as pci_helper_a;
pub use release_devices as pci_fn_01221c;
pub use remove_device_tag as pci_fn_012344;
pub use unregister_driver as pci_fn_011974;
pub use window_size as pci_helper_c;

#[cfg(target_arch = "mips")]
mod ext {
    pub use crate::config_tree_core::ext::{free, malloc};
    pub use crate::hw::{r32 as bus_r32, w32 as bus_w32};

    pub fn add_child(parent: u32, component: u32) -> u32 {
        crate::config_tree_core::AddChild(parent, component, 0)
    }

    pub fn log(level: u32, msg: &'static [u8], arg: u32) {
        crate::boot_start_system::boot_start_system_fn_045d80(level, msg.as_ptr(), arg);
    }

    /// printf to the console; the formats take up to five arguments.
    pub fn say(fmt: &'static [u8], args: &[u32]) {
        let f = fmt.as_ptr();
        unsafe {
            match *args {
                [] => crate::libc_stdio::printf_console(f),
                [a] => crate::libc_stdio::printf_console(f, a),
                [a, b] => crate::libc_stdio::printf_console(f, a, b),
                [a, b, c, d, e] => crate::libc_stdio::printf_console(f, a, b, c, d, e),
                _ => unreachable!(),
            };
        }
    }

    /// Call a driver routine, which the registry holds by address.
    pub fn call3(routine: u32, a: u32, b: u32, c: u32) -> u32 {
        let f: extern "C" fn(u32, u32, u32) -> u32 = unsafe { core::mem::transmute(routine as usize) };
        f(a, b, c)
    }
}

#[cfg(all(test, not(target_arch = "mips")))]
mod ext {
    pub use crate::pci_world_tests::*;
}

#[cfg(all(test, not(target_arch = "mips")))]
#[path = "pci_tests.rs"]
pub(crate) mod tests;
