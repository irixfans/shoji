//! The HID class driver for boot keyboards and mice (HID 1.11 appendix B). It puts each boot
//! interface into the boot protocol, opens its interrupt pipe and turns the fixed-format reports
//! into key and button events. Key events carry scan code set 1, which is what NT's keyboard
//! class driver takes.
#![no_std]

#[cfg(test)]
extern crate std;

mod keys;

use usb::{Bus, HostController, PipeId, Poll, Setup};

pub use keys::usage_to_set1;

const CLASS_HID: u8 = 3;
const SUBCLASS_BOOT: u8 = 1;
const PROTO_KEYBOARD: u8 = 1;
const PROTO_MOUSE: u8 = 2;
pub const MAX_PIPES: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyEvent {
    /// Scan code set 1 make code, without the 0xe0 prefix.
    pub code: u8,
    pub extended: bool,
    pub released: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MouseEvent {
    /// Bit 0 left, bit 1 right, bit 2 middle.
    pub buttons: u8,
    pub dx: i32,
    /// Positive is down, as NT's mouse class driver has it.
    pub dy: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Keyboard,
    Mouse,
}

#[derive(Clone, Copy)]
struct Slot {
    pipe: PipeId,
    kind: Kind,
    mods: u8,
    keys: [u8; 6],
    buttons: u8,
}

/// The bound boot interfaces and what is needed to read them.
pub struct Hid {
    slots: [Option<Slot>; MAX_PIPES],
}

impl Default for Hid {
    fn default() -> Self {
        Self::new()
    }
}

impl Hid {
    pub const fn new() -> Hid {
        Hid { slots: [None; MAX_PIPES] }
    }

    /// Binds every boot keyboard and mouse interface on the bus. Returns how many it opened.
    pub fn bind<H: HostController>(&mut self, hc: &mut H, bus: &Bus) -> usize {
        for dev in bus.devices() {
            for itf in dev.config.interfaces() {
                if itf.class != CLASS_HID || itf.subclass != SUBCLASS_BOOT {
                    continue;
                }
                let kind = match itf.protocol {
                    PROTO_KEYBOARD => Kind::Keyboard,
                    PROTO_MOUSE => Kind::Mouse,
                    _ => continue,
                };
                let Some(ep) = itf.endpoints().iter().find(|e| e.is_in() && e.is_interrupt()) else {
                    continue;
                };
                let Some(i) = self.slots.iter().position(Option::is_none) else {
                    return self.slots.iter().flatten().count();
                };
                let t = dev.target(0, dev.desc.max_packet0 as u16);
                // A device may STALL SET_IDLE; the boot protocol request is the one that matters.
                let _ = hc.control(t, &Setup::hid_set_protocol(itf.number, 0), &mut []);
                let _ = hc.control(t, &Setup::hid_set_idle(itf.number, 0), &mut []);
                let interval = ep.interval.max(1);
                if let Ok(pipe) = hc.open_interrupt(dev.target(ep.number(), ep.max_packet), interval) {
                    self.slots[i] = Some(Slot { pipe, kind, mods: 0, keys: [0; 6], buttons: 0 });
                }
            }
        }
        self.slots.iter().flatten().count()
    }

    pub fn keyboards(&self) -> usize {
        self.slots.iter().flatten().filter(|s| s.kind == Kind::Keyboard).count()
    }

    pub fn mice(&self) -> usize {
        self.slots.iter().flatten().filter(|s| s.kind == Kind::Mouse).count()
    }

    /// Reads every pipe once and hands the events to the callbacks, oldest first. A pipe that
    /// fails is left alone: the next poll asks again.
    pub fn poll<H: HostController>(&mut self, hc: &mut H, key: &mut dyn FnMut(KeyEvent), mouse: &mut dyn FnMut(MouseEvent)) {
        let mut buf = [0u8; 8];
        for slot in self.slots.iter_mut().flatten() {
            if let Poll::Data(n) = hc.poll_interrupt(slot.pipe, &mut buf) {
                let r = &buf[..n.min(8)];
                match slot.kind {
                    Kind::Keyboard => keyboard_report(slot, r, key),
                    Kind::Mouse => mouse_report(slot, r, mouse),
                }
            }
        }
    }

    pub fn close<H: HostController>(&mut self, hc: &mut H) {
        for s in self.slots.iter_mut() {
            if let Some(slot) = s.take() {
                hc.close_pipe(slot.pipe);
            }
        }
    }
}

const MODIFIER_USAGES: [u8; 8] = [0xe0, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7];

fn emit(usage: u8, released: bool, key: &mut dyn FnMut(KeyEvent)) {
    if let Some((code, extended)) = usage_to_set1(usage) {
        key(KeyEvent { code, extended, released });
    }
}

/// An eight-byte boot report: modifier bits, a reserved byte, six key usages. Releases go
/// out before presses, keys before modifiers on the way up and after them on the way down.
fn keyboard_report(s: &mut Slot, r: &[u8], key: &mut dyn FnMut(KeyEvent)) {
    if r.len() < 8 || r[2] == 1 {
        // short, or ErrorRollOver: the device does not know which keys are down
        return;
    }
    let mods = r[0];
    let mut keys = [0u8; 6];
    keys.copy_from_slice(&r[2..8]);
    for &u in s.keys.iter().filter(|&&u| u > 3 && !keys.contains(&u)) {
        emit(u, true, key);
    }
    for (bit, usage) in MODIFIER_USAGES.iter().enumerate() {
        if (s.mods ^ mods) & (1 << bit) != 0 && s.mods & (1 << bit) != 0 {
            emit(*usage, true, key);
        }
    }
    for (bit, usage) in MODIFIER_USAGES.iter().enumerate() {
        if (s.mods ^ mods) & (1 << bit) != 0 && mods & (1 << bit) != 0 {
            emit(*usage, false, key);
        }
    }
    for &u in keys.iter().filter(|&&u| u > 3 && !s.keys.contains(&u)) {
        emit(u, false, key);
    }
    s.mods = mods;
    s.keys = keys;
}

/// Three bytes of buttons and movement; a boot mouse may add a wheel byte, which is ignored.
fn mouse_report(s: &mut Slot, r: &[u8], mouse: &mut dyn FnMut(MouseEvent)) {
    if r.len() < 3 {
        return;
    }
    let buttons = r[0] & 7;
    let (dx, dy) = (r[1] as i8 as i32, r[2] as i8 as i32);
    if dx != 0 || dy != 0 || buttons != s.buttons {
        mouse(MouseEvent { buttons, dx, dy });
    }
    s.buttons = buttons;
}


#[cfg(test)]
mod tests;
