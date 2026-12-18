//! The HID class driver for boot keyboards and mice (HID 1.11 appendix B). It puts each boot
//! interface into the boot protocol, opens its interrupt pipe and turns the fixed-format reports
//! into key, button and wheel events. Key events carry scan code set 1, which is what NT's keyboard
//! class driver takes. A USB keyboard does not repeat a held key, so the poll does, from the
//! controller's frame counter; the lock LEDs go out as an output report.
#![no_std]

#[cfg(test)]
extern crate std;

mod keys;

use usb::{mask_has, Bus, Error, HostController, PipeId, Poll, Rescan, Setup, Target};

pub use keys::usage_to_set1;

const CLASS_HID: u8 = 3;
const SUBCLASS_BOOT: u8 = 1;
const PROTO_KEYBOARD: u8 = 1;
const PROTO_MOUSE: u8 = 2;
pub const MAX_PIPES: usize = 4;
/// Events an unbind queues for the next poll: a keyboard holds at most 8 modifiers and 6 keys.
const PENDING_KEYS: usize = MAX_PIPES * 14;

/// NT's `KEYBOARD_*_LOCK_ON` bits, as the keyboard class driver passes them to a port driver.
pub const LED_SCROLL_LOCK: u16 = 1;
pub const LED_NUM_LOCK: u16 = 2;
pub const LED_CAPS_LOCK: u16 = 4;

/// Times an LED report that did not get through is sent again before the keyboard is left as it is.
const LED_TRIES: u8 = 3;

/// The typematic limits and defaults a port driver reports to the class driver: repeats per second
/// and the delay before the first one, in milliseconds.
pub const RATE_MIN: u16 = 2;
pub const RATE_MAX: u16 = 30;
pub const DELAY_MIN_MS: u16 = 250;
pub const DELAY_MAX_MS: u16 = 1000;

/// A boot keyboard's output report is one byte (HID 1.11 appendix B.1): bit 0 Num Lock, bit 1 Caps
/// Lock, bit 2 Scroll Lock. Kana and Compose are not driven.
fn hid_leds(nt: u16) -> u8 {
    let bit = |flag: u16, n: u32| ((nt & flag != 0) as u8) << n;
    bit(LED_NUM_LOCK, 0) | bit(LED_CAPS_LOCK, 1) | bit(LED_SCROLL_LOCK, 2)
}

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
    /// Wheel notches, positive away from the user.
    pub wheel: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Keyboard,
    Mouse,
}

/// The key being repeated and when its next make code is due, in [`Hid`] clock milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Repeat {
    usage: u8,
    due: u32,
}

#[derive(Clone, Copy)]
struct Slot {
    /// The device and interface this pipe reads, so a rescan can tell what is bound and what left.
    addr: u8,
    itf: u8,
    /// Endpoint 0 of the device, for the output report.
    ctl: Target,
    pipe: PipeId,
    kind: Kind,
    mods: u8,
    keys: [u8; 6],
    buttons: u8,
    repeat: Option<Repeat>,
    /// The LED byte last sent; a keyboard starts with its LEDs off.
    leds: u8,
    /// Failed sends of the LED byte now wanted, which end at [`LED_TRIES`].
    led_failures: u8,
}

/// The bound boot interfaces and what is needed to read them.
pub struct Hid {
    slots: [Option<Slot>; MAX_PIPES],
    /// Releases for what a removed device still held down, delivered by the next poll.
    keys: [KeyEvent; PENDING_KEYS],
    n_keys: usize,
    mice: [MouseEvent; MAX_PIPES],
    n_mice: usize,
    delay_ms: u32,
    interval_ms: u32,
    /// Milliseconds the controller's frame counter has run since the first poll, and the counter then.
    clock: u32,
    frame: Option<u16>,
    /// The LED byte every keyboard should show.
    leds: u8,
}

impl Default for Hid {
    fn default() -> Self {
        Self::new()
    }
}

impl Hid {
    pub const fn new() -> Hid {
        Hid {
            slots: [None; MAX_PIPES],
            keys: [KeyEvent { code: 0, extended: false, released: false }; PENDING_KEYS],
            n_keys: 0,
            mice: [MouseEvent { buttons: 0, dx: 0, dy: 0, wheel: 0 }; MAX_PIPES],
            n_mice: 0,
            delay_ms: 250,
            interval_ms: 1000 / 30,
            clock: 0,
            frame: None,
            leds: 0,
        }
    }

    /// Binds every boot keyboard and mouse interface on the bus that is not bound yet, so it can be
    /// called again after a rescan. Returns how many interfaces are bound in all.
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
                if self.slots.iter().flatten().any(|s| s.addr == dev.addr && s.itf == itf.number) {
                    continue;
                }
                let Some(i) = self.slots.iter().position(Option::is_none) else {
                    return self.slots.iter().flatten().count();
                };
                let t = dev.target(0, dev.desc.max_packet0 as u16);
                // A device may STALL SET_IDLE; the boot protocol request is the one that matters.
                let _ = hc.control(t, &Setup::hid_set_protocol(itf.number, 0), &mut []);
                let _ = hc.control(t, &Setup::hid_set_idle(itf.number, 0), &mut []);
                let interval = ep.interval.max(1);
                if let Ok(pipe) = hc.open_interrupt(dev.target(ep.number(), ep.max_packet), interval) {
                    self.slots[i] = Some(Slot { addr: dev.addr, itf: itf.number, ctl: t, pipe, kind, mods: 0, keys: [0; 6], buttons: 0, repeat: None, leds: 0, led_failures: 0 });
                }
            }
        }
        // a keyboard that arrives after Caps Lock went on must show it
        self.sync_leds(hc);
        self.slots.iter().flatten().count()
    }

    /// Sets the typematic rate (repeats per second) and delay (milliseconds before the first repeat)
    /// of every keyboard, within the limits above. Returns false and changes nothing outside them.
    pub fn set_typematic(&mut self, rate: u16, delay_ms: u16) -> bool {
        if !(RATE_MIN..=RATE_MAX).contains(&rate) || !(DELAY_MIN_MS..=DELAY_MAX_MS).contains(&delay_ms) {
            return false;
        }
        self.interval_ms = 1000 / rate as u32;
        self.delay_ms = delay_ms as u32;
        true
    }

    /// Records the lock LEDs the keyboards should show (`LED_*` bits). [`Hid::sync_leds`] sends them.
    pub fn set_leds(&mut self, nt: u16) {
        self.leds = hid_leds(nt);
    }

    /// True when a bound keyboard has not been sent the LEDs [`Hid::set_leds`] recorded.
    pub fn leds_pending(&self) -> bool {
        self.slots.iter().flatten().any(|s| s.kind == Kind::Keyboard && s.leds != self.leds)
    }

    /// Sends the recorded LEDs to each keyboard that lacks them, with a control transfer, so it
    /// blocks like [`Hid::rescan`]. A keyboard that STALLs the report has no LEDs and is not asked again; one
    /// that does not answer or garbles it is asked on the next call, up to [`LED_TRIES`] times.
    pub fn sync_leds<H: HostController>(&mut self, hc: &mut H) {
        let want = self.leds;
        for s in self.slots.iter_mut().flatten().filter(|s| s.kind == Kind::Keyboard && s.leds != want) {
            match hc.control(s.ctl, &Setup::hid_set_report(s.itf, 2, 0, 1), &mut [want]) {
                Err(Error::Stall) | Ok(_) => s.leds = want,
                Err(_) => {
                    s.led_failures += 1;
                    if s.led_failures >= LED_TRIES {
                        s.leds = want;
                    }
                }
            }
            if s.leds == want {
                s.led_failures = 0;
            }
        }
    }

    pub fn keyboards(&self) -> usize {
        self.slots.iter().flatten().filter(|s| s.kind == Kind::Keyboard).count()
    }

    pub fn mice(&self) -> usize {
        self.slots.iter().flatten().filter(|s| s.kind == Kind::Mouse).count()
    }

    /// Reads every pipe once and hands the events to the callbacks, oldest first, then repeats the
    /// key a keyboard holds down when its turn has come, at most once per poll. A pipe that fails
    /// is left alone: the next poll asks again.
    pub fn poll<H: HostController>(&mut self, hc: &mut H, key: &mut dyn FnMut(KeyEvent), mouse: &mut dyn FnMut(MouseEvent)) {
        for e in &self.keys[..core::mem::take(&mut self.n_keys)] {
            key(*e);
        }
        for e in &self.mice[..core::mem::take(&mut self.n_mice)] {
            mouse(*e);
        }
        let frame = hc.frame_number();
        self.clock = self.clock.wrapping_add(frame.wrapping_sub(self.frame.unwrap_or(frame)) as u32);
        self.frame = Some(frame);
        let (now, delay, interval) = (self.clock, self.delay_ms, self.interval_ms);
        let mut buf = [0u8; 8];
        for slot in self.slots.iter_mut().flatten() {
            if let Poll::Data(n) = hc.poll_interrupt(slot.pipe, &mut buf) {
                let r = &buf[..n.min(8)];
                match slot.kind {
                    Kind::Keyboard => keyboard_report(slot, r, now, delay, key),
                    Kind::Mouse => mouse_report(slot, r, mouse),
                }
            }
            if slot.kind == Kind::Keyboard {
                repeat_due(slot, now, interval, key);
            }
        }
    }

    /// Closes the pipes of the devices in `removed` (a [`usb::Rescan`] mask). A keyboard or mouse
    /// cannot report that its keys and buttons came up, so their releases are queued for the next
    /// poll; without them a key stays down in the class driver. Returns how many pipes it closed.
    pub fn unbind<H: HostController>(&mut self, hc: &mut H, removed: u32) -> usize {
        let mut closed = 0;
        for i in 0..MAX_PIPES {
            let Some(mut slot) = self.slots[i].filter(|s| mask_has(removed, s.addr)) else { continue };
            self.slots[i] = None;
            hc.close_pipe(slot.pipe);
            closed += 1;
            match slot.kind {
                Kind::Keyboard => keyboard_report(&mut slot, &[0; 8], 0, 0, &mut |e| {
                    if let Some(k) = self.keys.get_mut(self.n_keys) {
                        *k = e;
                        self.n_keys += 1;
                    }
                }),
                Kind::Mouse => mouse_report(&mut slot, &[0; 3], &mut |e| {
                    if let Some(m) = self.mice.get_mut(self.n_mice) {
                        *m = e;
                        self.n_mice += 1;
                    }
                }),
            }
        }
        closed
    }

    /// After a port may have changed: rescans the root hub and every hub's ports, unbinds what left,
    /// then binds what arrived, so a device that took a freed address starts with no key remembered.
    /// Blocking, like [`Bus::rescan_root`].
    pub fn rescan<H: HostController>(&mut self, hc: &mut H, bus: &mut Bus) -> Rescan {
        let mut r = bus.rescan_root(hc);
        let h = bus.rescan_hubs(hc);
        r.removed |= h.removed;
        r.added |= h.added;
        self.unbind(hc, r.removed);
        self.bind(hc, bus);
        r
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
/// out before presses, keys before modifiers on the way up and after them on the way down. The
/// last key newly pressed becomes the one that repeats, after `delay_ms` from `now`.
fn keyboard_report(s: &mut Slot, r: &[u8], now: u32, delay_ms: u32, key: &mut dyn FnMut(KeyEvent)) {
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
    let mut newest = None;
    for &u in keys.iter().filter(|&&u| u > 3 && !s.keys.contains(&u)) {
        emit(u, false, key);
        newest = Some(u);
    }
    s.mods = mods;
    s.keys = keys;
    // modifiers do not repeat, and a key that came up stops the repeat
    match (newest, s.repeat) {
        (Some(usage), _) => s.repeat = Some(Repeat { usage, due: now.wrapping_add(delay_ms) }),
        (None, Some(r)) if !keys.contains(&r.usage) => s.repeat = None,
        _ => {}
    }
}

/// Emits the repeating key's make code once if its time has come. The next one is due an interval
/// after this one was, or after now when the poll fell more than an interval behind.
fn repeat_due(s: &mut Slot, now: u32, interval_ms: u32, key: &mut dyn FnMut(KeyEvent)) {
    let Some(r) = s.repeat.as_mut() else { return };
    let late = now.wrapping_sub(r.due) as i32;
    if late < 0 {
        return;
    }
    emit(r.usage, false, key);
    r.due = if late as u32 >= interval_ms { now.wrapping_add(interval_ms) } else { r.due.wrapping_add(interval_ms) };
}

/// Three bytes of buttons and movement; a mouse with a wheel adds a fourth, a signed count that is positive when the wheel
/// turns away from the user (the layout Linux's `usbmouse` reads; the boot protocol itself fixes only three bytes).
fn mouse_report(s: &mut Slot, r: &[u8], mouse: &mut dyn FnMut(MouseEvent)) {
    if r.len() < 3 {
        return;
    }
    let buttons = r[0] & 7;
    let (dx, dy) = (r[1] as i8 as i32, r[2] as i8 as i32);
    let wheel = r.get(3).map_or(0, |&w| w as i8 as i32);
    if dx != 0 || dy != 0 || wheel != 0 || buttons != s.buttons {
        mouse(MouseEvent { buttons, dx, dy, wheel });
    }
    s.buttons = buttons;
}


#[cfg(test)]
mod tests;
