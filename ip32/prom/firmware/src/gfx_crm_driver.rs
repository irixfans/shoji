//! The CRM display driver: the configuration-tree installer for the display controller and its
//! monitor, the driver entry the console opens through, and the framebuffer console's open, close,
//! write and ioctl.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

#[cfg(target_arch = "mips")]
use crate::config_tree_core::{AddChild, set_component_key};
#[cfg(target_arch = "mips")]
use crate::gfx_crm_driver_regs::*;
#[cfg(target_arch = "mips")]
use crate::gfx_terminal::{Hw, Target};
#[cfg(target_arch = "mips")]
use crate::hw::{r32, w32};
use crate::rt::Global;

// 0x810519e4 .. 0x81051a40
const CRM_NAME: &[u8] = b"CRM\0";
const MONITOR_NAME: &[u8] = b"Monitor\0";
const ID_REV_B: &[u8] = b"SGI-CRM, Rev B\0";
const ID_REV_C: &[u8] = b"SGI-CRM, Rev C\0";
const ID_REV_UNKNOWN: &[u8] = b"SGI-CRM, Rev ?\0";
const GFX_VAR: &[u8] = b"gfx\0";
const GFX_DEAD: &[u8] = b"dead\0";
const GFX_ALIVE: &[u8] = b"alive\0";
const PAGECOLOR_VAR: &[u8] = b"pagecolor\0";

/// The text the identifier is given: 14 characters and the end.
const ID_COPY_LEN: usize = 15;
const ID_LENGTH: u32 = 14;

/// A component as the tree records it (class and type: controller 5, display 0x15; peripheral 6,
/// monitor 0x1f); the installer fills in the controller's identifier text.
#[repr(C)]
pub struct ComponentTemplate {
    class: u32,
    kind: u32,
    flags: u32,
    version: u16,
    revision: u16,
    key: u32,
    affinity: u32,
    config_size: u32,
    id_length: u32,
    identifier: *const u8,
}

unsafe impl Sync for ComponentTemplate {}

/// The controller's identifier buffer is 16 bytes of zeros that the installer overwrites.
static EMPTY_ID: [u8; 1] = [0];

static CONTROLLER_TEMPLATE: ComponentTemplate = ComponentTemplate {
    class: 5,
    kind: 0x15,
    flags: 0x50,
    version: 1,
    revision: 10,
    key: 0,
    affinity: 1,
    config_size: 0,
    id_length: 0x10,
    identifier: EMPTY_ID.as_ptr(),
};

static MONITOR_TEMPLATE: ComponentTemplate = ComponentTemplate {
    class: 6,
    kind: 0x1f,
    flags: 0,
    version: 1,
    revision: 10,
    key: 0,
    affinity: 1,
    config_size: 0,
    id_length: 0,
    identifier: core::ptr::null(),
};

/// The controller's key word and identifier length, in the tree node.
const NODE_KEY: u32 = 0x10;
const NODE_ID_LENGTH: u32 = 0x1c;
const NODE_ID: u32 = 0x20;

/// Which CRM revision the installer saw: 0 unknown, 1 Rev B, 2 Rev C.
pub static CRM_REVISION: Global<u8> = Global::new(0);
/// How many display controllers have been given a key, counted again from 0 at each scan.
static DISPLAY_COUNT: Global<u32> = Global::new(0);
/// Opens that have not been closed, whether the display opened, and whether it is initialised.
static OPEN_COUNT: Global<u32> = Global::new(0);
static OPENED: Global<u32> = Global::new(0);
static INITIALISED: Global<u32> = Global::new(0);
/// The probe has handed the display out once.
static PROBED: Global<u32> = Global::new(0);

// Request words and codes of the driver entry (the driver's `Request`).
const REQ_OP: u32 = 0;
const REQ_UNIT: u32 = 4;
const REQ_BUFFER: u32 = 0xc;
const REQ_COUNT: u32 = 0x10;
const REQ_STATUS: u32 = 0x20;
const REQ_FLAGS: u32 = 0x2c;
const OP_START: u32 = 0;
const OP_OPEN: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_WRITE: u32 = 4;
const OP_IOCTL: u32 = 0x10;
const FLAG_WRITE_PROTECT: u32 = 0x1000;
const STATUS_BUSY: u32 = 7;
const STATUS_NO_DEVICE: u32 = 8;
const STATUS_BAD_UNIT: u32 = 20;
pub const IOCTL_SET_JUMP_BUFFER: u32 = 0x6701;
pub const IOCTL_SET_CAPTION: u32 = 0x6702;
const IOCTL_REOPEN: u32 = 0x7404;
const IOCTL_CONSOLE_SYNC: u32 = 0x740d;
const FAILED: u32 = u32::MAX;
const OPS_GET_SIZE: u32 = 8;
const OPS_INIT: u32 = 0;

/// 0x8102f8a0: GetMemoryDescriptor, called through the firmware vector.
#[cfg(target_arch = "mips")]
pub fn gfx_crm_driver_fn_02f8a0(previous: u32) -> u32 {
    let vector = r32(crate::config_tree_core_regs::SPB_FIRMWARE_VECTOR);
    let f: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(r32(vector + 0x48) as usize) };
    f(previous)
}

/// The text of the revision, and the byte the installer keeps: Rev B or Rev C by bit 0 of the
/// render engine's revision word.
fn revision_text(word: u32) -> (&'static [u8], u8) {
    if word & 1 == 0 {
        (ID_REV_B, 1)
    } else if word & 1 == 1 {
        (ID_REV_C, 2)
    } else {
        (ID_REV_UNKNOWN, 0)
    }
}

/// 0x8102f8d0: add the display controller and its monitor to the tree, but only on a CRIME of the
/// later revision.
#[cfg(target_arch = "mips")]
pub extern "C" fn install_crm_display(parent: u32) {
    let id = r32(CRIME_ID);
    if id == CRIME_ID_REV_1_0 {
        *CRM_REVISION.get() = 0;
        return;
    }
    if id != CRIME_ID_REV_1_1 {
        return;
    }
    let controller = crate::config_tree_core::add_struct_child(parent, &CONTROLLER_TEMPLATE as *const _ as *const u32, 0);
    if controller == 0 {
        // Stock goes on to store through address 0x10 and faults.
        crate::config_ip32::config_malloc_failed(CRM_NAME.as_ptr() as usize as u32);
        return;
    }
    w32(controller + NODE_KEY, *DISPLAY_COUNT.get());
    *DISPLAY_COUNT.get() += 1;
    let (text, revision) = revision_text(r32(RENDER_ENGINE_REVISION));
    let id_buffer = r32(controller + NODE_ID);
    for i in 0..ID_COPY_LEN {
        crate::hw::w8(id_buffer + i as u32, text[i]);
    }
    w32(controller + NODE_ID_LENGTH, ID_LENGTH);
    *CRM_REVISION.get() = revision;
    set_component_key(controller, crm_driver_dispatch as *const () as usize as u32);
    if crate::config_tree_core::add_struct_child(controller, &MONITOR_TEMPLATE as *const _ as *const u32, 0) == 0 {
        crate::config_ip32::config_malloc_failed(MONITOR_NAME.as_ptr() as usize as u32);
    }
}

/// 0x8102fae0: the display's probe (the install record's third word): with no pointer, hand out the
/// render engine once (after the display module's bring-up on a restart); with one, store the operations table.
#[cfg(target_arch = "mips")]
pub extern "C" fn display_probe(out: u32) -> u32 {
    if out != 0 {
        w32(out, crate::gbe_display::display_ops_table());
        *PROBED.get() = 0;
        return 0;
    }
    if *PROBED.get() != 0 {
        return 0;
    }
    *PROBED.get() = 1;
    if r32(CRIME_ID) == CRIME_ID_REV_1_1 && *crate::start::FIRST_START.get() == 0 {
        crate::gbe_display::display_init(0);
    }
    RENDER_ENGINE_BASE
}

/// 0x8102fb70: find the display through the install table's probes, start it and set the terminal's
/// colour map up. Returns 0, or -1 when there is no display. A second call without `again` does nothing.
#[cfg(target_arch = "mips")]
pub fn init_display(again: u32) -> u32 {
    if *INITIALISED.get() != 0 && again == 0 {
        return 0;
    }
    *DISPLAY_COUNT.get() = 0;
    for record in crate::config_tree_core::install_records() {
        let Some(probe) = record.probe else { continue };
        let handle = probe(0);
        if handle == 0 {
            let mut scratch = 0u32;
            probe(&mut scratch as *mut u32 as usize as u32);
            continue;
        }
        *INITIALISED.get() = 1;
        let d = crate::gfx_terminal::display_address();
        w32(d + crate::gfx_terminal::off::HANDLE, handle);
        probe(d);
        let mut size = [0u32; 2];
        let mut hw = Target;
        hw.ops(d, OPS_GET_SIZE, &[handle, size.as_mut_ptr() as usize as u32, size.as_mut_ptr().wrapping_add(1) as usize as u32]);
        // The operation stores the two sizes through the bus accessors, big-endian words.
        size = size.map(crate::be::Be::be);
        hw.ops(d, OPS_INIT, &[handle, 1]);
        w32(d + crate::gfx_terminal::off::WIDTH, size[0]);
        w32(d + crate::gfx_terminal::off::HEIGHT, size[1]);
        crate::gfx_terminal::init_colormap(&mut hw, d);
        return 0;
    }
    FAILED
}

/// 0x8102fca4: the console's character sink while the display is the console: out of the serial
/// port, with a carriage return before each line feed.
#[cfg(target_arch = "mips")]
pub extern "C" fn driver_print_char(c: u32) {
    if c == 10 {
        crate::config_ip32::console_char_out_raw(13);
    }
    crate::config_ip32::console_char_out_raw(c & 0xff);
}

/// 0x8102fce0: make the display usable for the console: take over the print sink, start the display
/// the first time and the terminal with it. Returns whether a display exists.
#[cfg(target_arch = "mips")]
pub fn prepare_display() -> u32 {
    crate::libc_stdio::set_print_state_word(driver_print_char as *const () as usize as u32);
    let present = crate::console_open::DISPLAY_DRIVER_PRESENT.get();
    if *present == 0 {
        let rc = init_display(0);
        *present = u32::from(rc != FAILED);
        if rc != FAILED {
            crate::gfx_terminal::init_terminal(&mut Target);
        }
    } else {
        crate::gui_toolkit::gui_toolkit_fn_03caa0(crate::gfx_terminal::display_address());
    }
    *present
}

/// 0x8102fd64: write `count` bytes to the display console.
#[cfg(target_arch = "mips")]
pub fn gfx_crm_driver_fn_02fd64(bytes: *const u8, count: u32) -> u32 {
    u32::from(crate::gfx_terminal::write(&mut Target, bytes as usize as u32, count as i32) != 0)
}

/// 0x8102fd90: the driver's start: no opens.
pub fn crm_empty_stub() -> u32 {
    *OPEN_COUNT.get() = 0;
    0
}

/// 0x8102fda4: open for the console. A write-protected open is refused.
#[cfg(target_arch = "mips")]
pub fn open_display(request: u32) -> u32 {
    if r32(request + REQ_FLAGS) & FLAG_WRITE_PROTECT != 0 {
        w32(request + REQ_STATUS, STATUS_BUSY);
        return STATUS_BUSY;
    }
    prepare_display();
    open_unit(request, 0)
}

/// 0x8102fdf0: open unit 0, starting the display unless it is already open (`again` forces it).
/// Sets the `gfx` variable to alive, or dead when there is no display.
#[cfg(target_arch = "mips")]
pub fn open_unit(request: u32, again: u32) -> u32 {
    use crate::env_core::{getenv, setenv_force};
    if r32(request + REQ_UNIT) != 0 {
        w32(request + REQ_STATUS, STATUS_BAD_UNIT);
        return STATUS_BAD_UNIT;
    }
    if again == 0 && *OPEN_COUNT.get() != 0 {
        *OPEN_COUNT.get() += 1;
        return 0;
    }
    *OPENED.get() = 0;
    if init_display(again) == FAILED {
        *OPEN_COUNT.get() = OPEN_COUNT.get().wrapping_sub(1);
        setenv_force(GFX_VAR.as_ptr(), GFX_DEAD.as_ptr());
        w32(request + REQ_STATUS, STATUS_NO_DEVICE);
        return STATUS_NO_DEVICE;
    }
    if getenv(GFX_VAR.as_ptr()).is_null() {
        setenv_force(GFX_VAR.as_ptr(), GFX_ALIVE.as_ptr());
    }
    *OPENED.get() = 1;
    setenv_force(GFX_VAR.as_ptr(), GFX_ALIVE.as_ptr());
    *OPEN_COUNT.get() += 1;
    0
}

/// 0x8102ff04: close; the last close forgets the opens.
pub fn close_display() -> u32 {
    if *OPEN_COUNT.get() == 1 {
        *OPEN_COUNT.get() = 0;
    }
    0
}

/// 0x8102ff2c: write the request's buffer to the display.
#[cfg(target_arch = "mips")]
pub fn write_display(request: u32) -> u32 {
    if *OPENED.get() == 0 {
        w32(request + REQ_STATUS, STATUS_BAD_UNIT);
        return STATUS_BAD_UNIT;
    }
    crate::arcs_io::device_ioctl(0, IOCTL_CONSOLE_SYNC, 0);
    gfx_crm_driver_fn_02fd64(r32(request + REQ_BUFFER) as usize as *const u8, r32(request + REQ_COUNT));
    0
}

/// 0x8102ff8c: the display's ioctls: the jump buffer and the caption of the console window, and
/// reopening.
#[cfg(target_arch = "mips")]
pub fn ioctl_display(request: u32) -> u32 {
    if *OPENED.get() == 0 {
        w32(request + REQ_STATUS, STATUS_BAD_UNIT);
        return STATUS_BAD_UNIT;
    }
    match r32(request + REQ_BUFFER) {
        IOCTL_SET_JUMP_BUFFER => {
            crate::gfx_terminal::set_jump_buffer(r32(request + REQ_COUNT));
            0
        }
        IOCTL_SET_CAPTION => {
            crate::gfx_terminal::set_caption(r32(request + REQ_COUNT));
            0
        }
        IOCTL_REOPEN => {
            if r32(request + REQ_COUNT) == 0 {
                open_unit(request, 1)
            } else {
                0
            }
        }
        _ => {
            w32(request + REQ_STATUS, STATUS_BUSY);
            STATUS_BUSY
        }
    }
}

/// 0x8103003c: the driver entry the display controller's node carries.
#[cfg(target_arch = "mips")]
pub extern "C" fn crm_driver_dispatch(_component: u32, request: u32) -> u32 {
    match r32(request + REQ_OP) {
        OP_START => crm_empty_stub(),
        OP_OPEN => open_display(request),
        OP_CLOSE => close_display(),
        OP_WRITE => write_display(request),
        OP_IOCTL => ioctl_display(request),
        _ => {
            w32(request + REQ_STATUS, STATUS_BUSY);
            STATUS_BUSY
        }
    }
}

/// The value of a hexadecimal digit: digits and lower-case letters only, else 0.
fn hex_digit(c: u8) -> u32 {
    match c {
        b'0'..=b'9' => u32::from(c - b'0'),
        b'a'..=b'f' => u32::from(c - b'a' + 10),
        _ => 0,
    }
}

/// 0x810300e0: the byte two hexadecimal characters name. A second character that is not a digit
/// leaves the first's nibble alone.
pub fn hex_byte(first: u8, second: u8) -> u32 {
    let high = hex_digit(first) * 16;
    match second {
        b'0'..=b'9' | b'a'..=b'f' => high + hex_digit(second),
        _ => high,
    }
}

/// The page colour in the text of the `pagecolor` variable: red, green and blue as three
/// hexadecimal bytes (`byte(i)` is character `i`, 0 past the end).
pub fn page_color(byte: impl Fn(usize) -> u8) -> [u32; 3] {
    [hex_byte(byte(0), byte(1)), hex_byte(byte(2), byte(3)), hex_byte(byte(4), byte(5))]
}

/// 0x81030170: the page colour from the `pagecolor` variable, or none when it is not set.
#[cfg(target_arch = "mips")]
pub fn page_color_from_env() -> Option<[u32; 3]> {
    let value = crate::env_core::getenv(PAGECOLOR_VAR.as_ptr());
    if value.is_null() {
        return None;
    }
    Some(page_color(|i| unsafe { *value.add(i) }))
}

/// 0x810301e4: the text colour for a page colour: 0 (black) when the colour is nearer white than
/// black, else 7.
pub fn contrast_color(r: u32, g: u32, b: u32) -> u32 {
    let sq = |v: u32| v.wrapping_mul(v) as i32;
    let to_white = sq(255u32.wrapping_sub(r)).wrapping_add(sq(255u32.wrapping_sub(g))).wrapping_add(sq(255u32.wrapping_sub(b)));
    let to_black = sq(r).wrapping_add(sq(g)).wrapping_add(sq(b));
    if to_white < to_black { 0 } else { 7 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = include_str!("../tests/gfx_misc_stock.txt");

    #[test]
    fn the_helpers_match_the_stock_routines() {
        let mut seen = [0; 3];
        for line in STOCK.lines() {
            let f: Vec<&str> = line.split(' ').collect();
            let n = |i: usize| f[i].parse::<u32>().unwrap();
            match f[0] {
                "hex" => {
                    let c = |i: usize| u8::from_str_radix(f[i], 16).unwrap();
                    assert_eq!(hex_byte(c(1), c(2)), n(3), "{line}");
                    seen[0] += 1;
                }
                "contrast" => {
                    assert_eq!(contrast_color(n(1), n(2), n(3)), n(4), "{line}");
                    seen[1] += 1;
                }
                "pagecolor" => {
                    let text = f[1].as_bytes();
                    let at = |i: usize| text.get(i).copied().unwrap_or(0);
                    assert_eq!(page_color(at), [n(3), n(4), n(5)], "{line}");
                    seen[2] += 1;
                }
                _ => {}
            }
        }
        assert_eq!(seen, [196, 12, 9]);
    }
}
