//! The PS/2 keyboard and mouse driver (SGI's mace_ps2.c): the MACE port protocol with its
//! retries, the keyboard probe, the keyboard's input ring, and the pckbd and pcms nodes of the
//! configuration tree. Scancodes are translated by `keyboard_ps2_decode`.

use crate::config_ip32::config_malloc_failed;
use crate::config_tree_core::ext::{component_template, static_addr};
use crate::config_tree_core::{AddChild, TYPE, set_component_key};
use crate::console_input_ring::{
    InputRing, console_ring_count, console_ring_get, console_ring_put, console_rx_handler,
};
use crate::console_serial::IoRequest;
use crate::hw::{r32, r64, w64};
use crate::hw_primitives::delay_us;
use crate::keyboard_ps2_decode::{Decoder, MAP_SLOTS, OUT_LEN, apply_layout};
use crate::keyboard_ps2_layouts::KEYS;
use crate::keyboard_ps2_regs::*;
use crate::rt::Global;

// Commands and answers.
const CMD_SET_LEDS: u32 = 0xed;
const CMD_SELECT_SCANCODE_SET: u32 = 0xf0;
const CMD_SET_RATE: u32 = 0xf3;
const CMD_ENABLE: u32 = 0xf4;
const CMD_DISABLE: u32 = 0xf5;
const CMD_SET_DEFAULTS: u32 = 0xf6;
const CMD_ALL_KEYS_REPEAT: u32 = 0xfa;
const CMD_KEY_MAKE_BREAK: u32 = 0xfc;
const ACK: u32 = 0xfa;
const RESEND: u32 = 0xfe;
const SELF_TEST_PASSED: u32 = 0xaa;
const SELF_TEST_FAILED: u32 = 0xfc;
/// What `send_wait_ack` returns when the device does not answer at all.
const NO_ANSWER: u32 = u32::MAX;
/// A byte of this value is no answer: the line reads it when idle.
const IDLE_BYTE: u32 = 0xff;
/// Scancode set 3, the one the probe selects, and its two lock keys.
const SCANCODE_SET_3: u32 = 3;
const SET3_CAPS_LOCK: u32 = 0x14;
const SET3_NUM_LOCK: u32 = 0x76;
/// The mouse's sample rate, in samples per second.
const MOUSE_SAMPLE_RATE: u32 = 40;
const LED_MASK: u32 = 7;

// Retry and wait counts.
const SEND_TRIES: u32 = 3;
const ANSWER_POLLS: u32 = 400;
const ANSWER_POLL_US: u32 = 250;
const TX_WAIT_POLLS: u32 = 0x5162;
const DRAIN_POLLS: u32 = 24999;
const SETTLE_US: u32 = 250;
const MOUSE_FLUSH_READS: u32 = 20;
/// Busy-loop counts before and after the reset of a keyboard that reports an error.
const ERROR_SPIN_BEFORE: u32 = 0xf_ffff;
const ERROR_SPIN_AFTER: u32 = 0x4_0000;

// 0x8104ed60 .. 0x8104edf0: identifiers, variable names and failure messages
const KEYBD_VAR: &[u8] = b"keybd\0";
const NOGFXKBD_VAR: &[u8] = b"nogfxkbd\0";
const KEYBOARD_ID: &[u8] = b"pckbd\0\0\0";
const POINTER_ID: &[u8] = b"pcms\0\0\0\0";
const KEYBOARD_CTRL_NAME: &[u8] = b"pckbd ctrl\0";
const KEYBOARD_NAME: &[u8] = b"pckbd\0";
const POINTER_CTRL_NAME: &[u8] = b"pcms ctrl\0";

// Component classes, types and flags of the four nodes.
const CLASS_CONTROLLER: u32 = 5;
const CLASS_PERIPHERAL: u32 = 6;
const TYPE_POINTER_CONTROLLER: u32 = 0x17;
const TYPE_KEYBOARD_CONTROLLER: u32 = 0x18;
const TYPE_POINTER: u32 = 0x21;
const TYPE_KEYBOARD: u32 = 0x22;
const FLAG_READ_ONLY: u32 = 0x02;
const FLAG_CONSOLE_IN: u32 = 0x08;
const FLAG_INPUT: u32 = 0x20;
/// Version 1, revision 10.
const VERSION_REVISION: u32 = 1 << 16 | 10;
const AFFINITY: u32 = 1;

// Driver operations, in the request's first word.
const OP_INIT: u32 = 0;
const OP_OPEN: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_READ: u32 = 3;
const OP_READ_STATUS: u32 = 6;
const OP_POLL: u32 = 7;
const OP_IOCTL: u32 = 0x10;

const IOCTL_FLUSH_INPUT: u32 = 0x7402;
const IOCTL_WAIT_OUTPUT: u32 = 0x740d;

// Statuses the driver stores in the request.
const STATUS_NO_DATA: u32 = 3;
const STATUS_BUSY: u32 = 7;
const STATUS_NOT_CONNECTED: u32 = 13;

// `IoRequest::flags` bits.
const FLAG_NONBLOCKING: u32 = 0x4;
const FLAG_OPEN: u32 = 0x8;
/// The opener asks for scancodes untranslated.
const FLAG_UNTRANSLATED: u32 = 0x1000;

/// The ring flag bit the console sets while output is held.
const RING_OUTPUT_HELD: u32 = 2;

const KEYBOARD_PORT: u32 = 0;
const MOUSE_PORT: u32 = 1;

/// The scancode-to-key map in use: all zero (no key) until a keyboard node is installed.
static KEYMAP: Global<[i16; MAP_SLOTS]> = Global::new([0; MAP_SLOTS]);
static DECODER: Global<Decoder> = Global::new(Decoder::new());

/// The mouse packet the pointer routine assembles: the byte index, a skip flag and the bytes.
#[repr(C)]
pub struct MousePacket {
    pub index: u32,
    pub skip: u32,
    pub bytes: [u8; 4],
}

pub static MOUSE_PACKET: Global<MousePacket> = Global::new(MousePacket { index: 0, skip: 0, bytes: [0; 4] });

/// The record hook: clear the mouse packet state and set its first byte to 7.
pub fn driver_record_hook_zero_state() -> u32 {
    *MOUSE_PACKET.get() = MousePacket { index: 0, skip: 0, bytes: [0; 4] };
    MOUSE_PACKET.get().bytes[0] = 7;
    0
}

/// The keyboard and pointer peripherals have been added to the tree.
static KEYBOARD_PRESENT: Global<u32> = Global::new(0);
static POINTER_PRESENT: Global<u32> = Global::new(0);
/// Non-zero: scancodes are translated to characters; zero: they go to the ring as they are.
static TRANSLATE: Global<u32> = Global::new(0);
/// How a received byte is read: 1 one bit low with the parity flag as bit 7, 0 as is, -1 not yet
/// set (once, from a bit of the ISA ring-base register).
static RX_SHIFTED: Global<i32> = Global::new(-1);
/// The keyboard's characters.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static KEYBOARD_RING: Global<InputRing> = Global::new(InputRing::new());

/// Choose the scancode map for the keybd variable: the default, then the named layout's keys.
pub fn keyboard_layout_lookup() -> u32 {
    let name = crate::env_core::getenv(KEYBD_VAR.as_ptr());
    let name = (!name.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(name.cast()) }.to_bytes());
    apply_layout(KEYMAP.get(), name);
    0
}

fn reg(port: u32, offset: u32) -> u32 {
    PS2_BASE + port * PORT_STRIDE + offset
}

fn status(port: u32) -> u32 {
    (r64(reg(port, REG_STATUS)) as u32) & 0xff
}

fn received(port: u32) -> u32 {
    (r64(reg(port, REG_RX)) as u32) & 0xff
}

fn write_reg(port: u32, offset: u32, value: u32) {
    w64(reg(port, offset), u64::from(value));
}

fn spin(count: u32) {
    for i in 0..count {
        core::hint::black_box(i);
    }
}

/// Scancode `code` through the decoder; the characters land in `out`. A lock key sends the new LED
/// state to the keyboard.
fn decode_scancode(code: u32, out: &mut [u8; OUT_LEN]) -> u32 {
    let decoded = DECODER.get().decode(KEYMAP.get(), &KEYS, code, out);
    if let Some(leds) = decoded.leds {
        set_leds(leds);
    }
    decoded.len as u32
}

/// Send the LED bits: the set-LEDs command, then the bits when it is acknowledged.
fn set_leds(leds: u32) {
    if send_wait_ack(KEYBOARD_PORT, CMD_SET_LEDS) == ACK {
        send_wait_ack(KEYBOARD_PORT, leds & LED_MASK);
    }
}

/// Wait for the transmit buffer to empty, taking in what the port receives meanwhile.
fn wait_transmit_empty(port: u32) {
    let mut polls = TX_WAIT_POLLS;
    loop {
        delay_us(2);
        let st = status(port);
        if st & ST_RX_FULL != 0 {
            delay_us(4);
            let byte = received(port);
            if port == KEYBOARD_PORT {
                decode_scancode(byte, &mut [0; OUT_LEN]);
            }
            delay_us(4);
        }
        polls -= 1;
        if st & ST_TX_EMPTY != 0 || polls == 0 {
            break;
        }
    }
    delay_us(2);
}

/// Put `byte` in the port's transmit buffer: wait, clear the control register, send, then set
/// control with transmit and the clock enabled.
fn transmit_byte(port: u32, byte: u32, control: u32) {
    wait_transmit_empty(port);
    write_reg(port, REG_CONTROL, 0);
    delay_us(100);
    write_reg(port, REG_TX, byte);
    write_reg(port, REG_CONTROL, control | CTL_TX_ENABLE | CTL_CLOCK_ENABLE);
}

/// The received byte as the controller delivers it: with `RX_SHIFTED` 1 it comes one bit low and
/// the parity-error flag stands for bit 7.
fn received_byte(port: u32, st: u32) -> u32 {
    let mut byte = received(port);
    if *RX_SHIFTED.get() == 1 {
        byte >>= 1;
        if st & ST_PARITY_ERROR != 0 {
            byte |= 0x80;
        }
    }
    byte
}

/// Send `byte` and wait up to 400 polls of 250 us for an answer; silence, a resend or a parity error
/// sends again, three times at most. The answer, or `NO_ANSWER`.
fn send_wait_ack(port: u32, byte: u32) -> u32 {
    let mut tries = SEND_TRIES;
    'send: loop {
        transmit_byte(port, byte, 0);
        let mut polls = ANSWER_POLLS;
        loop {
            let st = status(port);
            if *RX_SHIFTED.get() == 0 && st & ST_PARITY_ERROR != 0 && tries != 0 {
                received(port);
                tries -= 1;
                continue 'send;
            }
            if st & ST_RX_FULL != 0 {
                delay_us(2);
                let answer = received_byte(port, st);
                if answer == RESEND && tries != 0 {
                    tries -= 1;
                    continue 'send;
                }
                if answer != IDLE_BYTE {
                    return answer;
                }
            }
            delay_us(ANSWER_POLL_US);
            polls -= 1;
            if polls == 0 {
                break;
            }
        }
        if tries == 0 {
            return NO_ANSWER;
        }
        tries -= 1;
    }
}

/// Read and drop what the port has pending, at most 24999 bytes. Keyboard bytes are decoded so
/// the modifier state stays right.
fn drain_input(port: u32) {
    delay_us(2);
    let mut polls = DRAIN_POLLS;
    if status(port) & ST_RX_FULL == 0 {
        return;
    }
    loop {
        delay_us(2);
        let byte = received(port);
        if port == KEYBOARD_PORT {
            decode_scancode(byte, &mut [0; OUT_LEN]);
        }
        delay_us(2);
        polls -= 1;
        if status(port) & ST_RX_FULL == 0 || polls == 0 {
            return;
        }
    }
}

/// Reset the mouse: sample rate and streaming on, then flush what it sent.
fn mouse_port_init() {
    delay_us(SETTLE_US);
    drain_input(MOUSE_PORT);
    send_wait_ack(MOUSE_PORT, CMD_SET_RATE);
    send_wait_ack(MOUSE_PORT, MOUSE_SAMPLE_RATE);
    delay_us(SETTLE_US);
    drain_input(MOUSE_PORT);
    send_wait_ack(MOUSE_PORT, CMD_ENABLE);
    for _ in 0..MOUSE_FLUSH_READS {
        delay_us(SETTLE_US);
        received(MOUSE_PORT);
    }
}

/// Put the keyboard in scancode set 3 with every key repeating and the lock keys make/break.
fn select_scancode_set_3() {
    send_wait_ack(KEYBOARD_PORT, CMD_SELECT_SCANCODE_SET);
    send_wait_ack(KEYBOARD_PORT, SCANCODE_SET_3);
    send_wait_ack(KEYBOARD_PORT, CMD_ALL_KEYS_REPEAT);
    send_wait_ack(KEYBOARD_PORT, CMD_KEY_MAKE_BREAK);
    send_wait_ack(KEYBOARD_PORT, SET3_CAPS_LOCK);
    send_wait_ack(KEYBOARD_PORT, CMD_KEY_MAKE_BREAK);
    send_wait_ack(KEYBOARD_PORT, SET3_NUM_LOCK);
}

/// Reset the keyboard after an error or a self-test answer: set 3 again, then scanning on.
fn keyboard_port_init() {
    delay_us(SETTLE_US);
    drain_input(KEYBOARD_PORT);
    select_scancode_set_3();
    delay_us(SETTLE_US);
    drain_input(KEYBOARD_PORT);
    send_wait_ack(KEYBOARD_PORT, CMD_ENABLE);
}

/// Whether a keyboard answers: disable it (a self-test answer is passed over), then choose set 3.
/// 0, or 13 when it does not answer.
fn probe_keyboard() -> u32 {
    drain_input(KEYBOARD_PORT);
    let mut answer = send_wait_ack(KEYBOARD_PORT, CMD_DISABLE);
    while answer == SELF_TEST_PASSED {
        answer = send_wait_ack(KEYBOARD_PORT, CMD_DISABLE);
    }
    if answer == NO_ANSWER {
        return STATUS_NOT_CONNECTED;
    }
    // Stock calls a crash hook here when a flag word is set; nothing sets it.
    drain_input(KEYBOARD_PORT);
    select_scancode_set_3();
    0
}

/// Whether a mouse answers: set defaults (twice at most, until acknowledged), then the sample
/// rate. 0, or 13.
fn probe_mouse() -> u32 {
    let mut retried = false;
    let answer = loop {
        drain_input(MOUSE_PORT);
        let answer = send_wait_ack(MOUSE_PORT, CMD_SET_DEFAULTS);
        if retried || answer == ACK {
            break answer;
        }
        retried = true;
    };
    if answer != ACK {
        return STATUS_NOT_CONNECTED;
    }
    drain_input(MOUSE_PORT);
    send_wait_ack(MOUSE_PORT, CMD_SET_RATE);
    send_wait_ack(MOUSE_PORT, MOUSE_SAMPLE_RATE);
    0
}

/// Service the ports once. Mouse bytes go to the packet assembler; unless `is_mouse`, a keyboard
/// data byte comes back (0 for none). An error status or a self-test answer resets that port.
fn poll_input(is_mouse: bool) -> u32 {
    let mut st = status(MOUSE_PORT);
    if st & ST_ERRORS != 0 {
        mouse_port_init();
        return 0;
    }
    while st & ST_RX_FULL != 0 {
        delay_us(4);
        let byte = received(MOUSE_PORT);
        if byte == SELF_TEST_PASSED {
            mouse_port_init();
        } else {
            crate::gfx_console_glue::gfx_console_glue_fn_0200f0(byte);
        }
        st = status(MOUSE_PORT);
        if st & ST_ERRORS != 0 {
            mouse_port_init();
            return 0;
        }
    }
    if is_mouse {
        return 0;
    }
    let st = status(KEYBOARD_PORT);
    if st & ST_ERRORS != 0 {
        spin(ERROR_SPIN_BEFORE);
        keyboard_port_init();
        spin(ERROR_SPIN_AFTER);
    }
    if st & ST_RX_FULL == 0 {
        return 0;
    }
    let byte = received(KEYBOARD_PORT);
    if byte == SELF_TEST_PASSED || byte == SELF_TEST_FAILED {
        keyboard_port_init();
        return 0;
    }
    byte
}

/// Put one polled keyboard byte in the ring: as it is, or as the characters it decodes to.
fn ring_byte(ring: &mut InputRing, byte: u32) {
    if *TRANSLATE.get() & 1 == 0 {
        console_ring_put(ring, byte as u8);
        return;
    }
    let mut out = [0; OUT_LEN];
    let len = decode_scancode(byte, &mut out);
    for &c in &out[..len as usize] {
        console_rx_handler(ring, c);
    }
}

/// Initialise the pointer node's driver.
fn mouse_init(req: &mut IoRequest) -> u32 {
    if *POINTER_PRESENT.get() == 0 {
        req.status = STATUS_NOT_CONNECTED;
        return NO_ANSWER;
    }
    driver_record_hook_zero_state();
    mouse_port_init();
    if *RX_SHIFTED.get() == -1 {
        // The register is read as two words; only the low one is looked at.
        r32(ISA_RING_HIGH_WORD);
        *RX_SHIFTED.get() = i32::from(r32(ISA_RING_LOW_WORD) & ISA_RING_SHIFT_BIT == 0);
    }
    0
}

/// Initialise the keyboard node's driver: LEDs off, no modifiers held.
fn keyboard_init(req: &mut IoRequest) -> u32 {
    if *KEYBOARD_PRESENT.get() == 0 {
        req.status = STATUS_NOT_CONNECTED;
        return NO_ANSWER;
    }
    DECODER.get().leds = 0;
    set_leds(0);
    DECODER.get().mods = 0;
    0
}

/// Open: enable the device; the keyboard also decides on translation and empties its ring.
fn device_open(req: &mut IoRequest, is_mouse: bool) -> u32 {
    if is_mouse {
        send_wait_ack(MOUSE_PORT, CMD_ENABLE);
    } else {
        send_wait_ack(KEYBOARD_PORT, CMD_ENABLE);
        *TRANSLATE.get() = u32::from(req.flags & FLAG_UNTRANSLATED == 0);
        KEYBOARD_RING.get().reset();
    }
    req.flags |= FLAG_OPEN;
    0
}

/// Read characters from the keyboard ring into the caller's buffer, polling the port for more. A
/// mouse reads nothing; a dry ring returns the bytes read and leaves the count short.
fn device_read(req: &mut IoRequest, is_mouse: bool) -> u32 {
    let wanted = req.count;
    if is_mouse {
        return wanted as u32;
    }
    let mut dst = req.buffer as usize as *mut u8;
    let ring = KEYBOARD_RING.get();
    while req.count > 0 {
        loop {
            let byte = poll_input(false);
            if byte == 0 {
                break;
            }
            ring_byte(ring, byte);
        }
        if req.flags & FLAG_NONBLOCKING == 0 {
            while ring.is_empty() {
                crate::arcs_io::idle_poll();
            }
        }
        if ring.is_empty() {
            return (wanted - req.count) as u32;
        }
        unsafe { *dst = console_ring_get(ring) };
        dst = unsafe { dst.add(1) };
        req.count -= 1;
    }
    req.count = wanted;
    0
}

/// The poll `idle_poll` runs for an open keyboard: take in everything pending.
fn device_poll(req: &mut IoRequest, is_mouse: bool) {
    let ring = KEYBOARD_RING.get();
    loop {
        let byte = poll_input(is_mouse);
        if byte == 0 {
            break;
        }
        if !is_mouse {
            ring_byte(ring, byte);
        }
    }
    req.status = 0;
}

/// Ioctls: empty the ring, wait for held output; anything else, or a mouse, is busy.
fn device_ioctl(req: &mut IoRequest, is_mouse: bool) -> u32 {
    if !is_mouse {
        match req.buffer {
            IOCTL_FLUSH_INPUT => {
                KEYBOARD_RING.get().reset();
                return 0;
            }
            IOCTL_WAIT_OUTPUT => {
                while KEYBOARD_RING.get().flags & RING_OUTPUT_HELD != 0 {
                    crate::arcs_io::idle_poll();
                }
                return 0;
            }
            _ => {}
        }
    }
    req.status = STATUS_BUSY;
    STATUS_BUSY
}

/// GetReadStatus: the characters waiting; status 3 when there are none, or for a mouse.
fn device_read_status(req: &mut IoRequest, is_mouse: bool) -> u32 {
    if !is_mouse {
        let n = console_ring_count(KEYBOARD_RING.get());
        req.count = n as i32;
        if n != 0 {
            return 0;
        }
    }
    req.status = STATUS_NO_DATA;
    STATUS_NO_DATA
}

/// The driver entry both peripherals are registered with: dispatch on the request's operation.
pub extern "C" fn ps2_driver_dispatch(component: u32, req: *mut IoRequest) -> u32 {
    let is_mouse = r32(component + TYPE) == TYPE_POINTER;
    crate::console_serial::with_request(req, |req| ps2_dispatch(req, is_mouse))
}

fn ps2_dispatch(req: *mut IoRequest, is_mouse: bool) -> u32 {
    let r = unsafe { &mut *req };
    match r.op {
        OP_INIT if is_mouse => mouse_init(r),
        OP_INIT => keyboard_init(r),
        OP_OPEN => device_open(r, is_mouse),
        OP_CLOSE => 0,
        OP_READ => device_read(r, is_mouse),
        OP_READ_STATUS => device_read_status(r, is_mouse),
        OP_IOCTL => device_ioctl(r, is_mouse),
        op => {
            // Stock answers a poll with busy as it does an unknown operation.
            if op == OP_POLL {
                device_poll(r, is_mouse);
            }
            r.status = STATUS_BUSY;
            STATUS_BUSY
        }
    }
}

/// A node under `parent` from the nine words of a component, or 0 after naming what failed.
fn add_node(parent: u32, words: [u32; 9], what: &'static [u8]) -> u32 {
    let node = AddChild(parent, component_template(words), 0);
    if node == 0 {
        config_malloc_failed(static_addr(what));
    }
    node
}

/// Tree installer: the pckbd controller, its keyboard when one answers (or nogfxkbd is 1), the pcms
/// controller and, when a mouse answers, its pointer. Peripherals get the driver entry.
pub extern "C" fn install_ps2_nodes(parent: u32) {
    let controller = |kind: u32, length: u32, id: &'static [u8]| {
        [CLASS_CONTROLLER, kind, 0, VERSION_REVISION, 0, AFFINITY, 0, length, static_addr(id)]
    };
    let peripheral =
        |kind: u32, flags: u32| [CLASS_PERIPHERAL, kind, flags, VERSION_REVISION, 0, AFFINITY, 0, 0, 0];
    let keyboard_ctrl =
        add_node(parent, controller(TYPE_KEYBOARD_CONTROLLER, 7, KEYBOARD_ID), KEYBOARD_CTRL_NAME);
    if keyboard_ctrl == 0 {
        return;
    }
    let nogfxkbd = || {
        let value = crate::env_core::getenv(NOGFXKBD_VAR.as_ptr());
        !value.is_null() && unsafe { *value } == b'1'
    };
    if *KEYBOARD_PRESENT.get() != 0 || probe_keyboard() == 0 || nogfxkbd() {
        let flags = FLAG_INPUT | FLAG_CONSOLE_IN | FLAG_READ_ONLY;
        let keyboard = add_node(keyboard_ctrl, peripheral(TYPE_KEYBOARD, flags), KEYBOARD_NAME);
        if keyboard == 0 {
            return;
        }
        set_component_key(keyboard, ps2_driver_dispatch as *const () as usize as u32);
        keyboard_layout_lookup();
        *KEYBOARD_PRESENT.get() = 1;
    }
    let pointer_ctrl =
        add_node(parent, controller(TYPE_POINTER_CONTROLLER, 4, POINTER_ID), POINTER_CTRL_NAME);
    if pointer_ctrl == 0 {
        return;
    }
    if *POINTER_PRESENT.get() != 0 || probe_mouse() == 0 {
        let words = peripheral(TYPE_POINTER, FLAG_INPUT | FLAG_READ_ONLY);
        let pointer = AddChild(pointer_ctrl, component_template(words), 0);
        set_component_key(pointer, ps2_driver_dispatch as *const () as usize as u32);
        *POINTER_PRESENT.get() = 1;
    }
}
