//! The NT 4.0 mixer driver interface for a card whose only control is the wave device's volume: `mxdMessage`'s eight messages
//! over one destination (the speakers) carrying one volume control, backed by `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME`.
//! `winmm` hands a mixer driver the UNICODE forms of the structures; the layouts are `mmsystem.h`'s (one DWORD each field, 2-byte WCHARs).

use crate::sys::{Dir, Sys, GET_CAPABILITIES, GET_VOLUME, SET_VOLUME};

pub const MXDM_INIT: u32 = 100;
pub const MXDM_GETNUMDEVS: u32 = 1;
pub const MXDM_GETDEVCAPS: u32 = 2;
pub const MXDM_OPEN: u32 = 3;
pub const MXDM_CLOSE: u32 = 4;
pub const MXDM_GETLINEINFO: u32 = 5;
pub const MXDM_GETLINECONTROLS: u32 = 6;
pub const MXDM_GETCONTROLDETAILS: u32 = 7;
pub const MXDM_SETCONTROLDETAILS: u32 = 8;

pub const MMSYSERR_NOERROR: u32 = 0;
pub const MMSYSERR_BADDEVICEID: u32 = 2;
pub const MMSYSERR_NOTSUPPORTED: u32 = 8;
pub const MMSYSERR_INVALFLAG: u32 = 10;
pub const MMSYSERR_INVALPARAM: u32 = 11;
pub const MIXERR_INVALLINE: u32 = 1024;
pub const MIXERR_INVALCONTROL: u32 = 1025;

const LINE_QUERY_MASK: u32 = 0xf;
const LINE_DESTINATION: u32 = 0;
const LINE_SOURCE: u32 = 1;
const LINE_LINEID: u32 = 2;
const LINE_COMPONENTTYPE: u32 = 3;
const LINE_TARGETTYPE: u32 = 4;
const CONTROLS_QUERY_MASK: u32 = 0xf;
const CONTROLS_ALL: u32 = 0;
const CONTROLS_ONEBYID: u32 = 1;
const CONTROLS_ONEBYTYPE: u32 = 2;
const DETAILS_QUERY_MASK: u32 = 0xf;
const DETAILS_VALUE: u32 = 0;

pub const COMPONENT_DST_SPEAKERS: u32 = 4;
pub const TARGET_WAVEOUT: u32 = 1;
pub const LINEF_ACTIVE: u32 = 1;
/// `MIXERCONTROL_CT_CLASS_FADER | MIXERCONTROL_CT_UNITS_UNSIGNED | 1`
pub const CONTROL_VOLUME: u32 = 0x5003_0001;
pub const VOLUME_MAX: u32 = 0xffff;

/// The one line is destination 0 and its id is 0; the one control is id 0.
const LINE_ID: u32 = 0;
const CONTROL_ID: u32 = 0;

// field offsets (bytes) in the UNICODE structures
pub const CAPS_LEN: usize = 80;
pub const LINE_LEN: usize = 280;
pub const CONTROL_LEN: usize = 228;
/// the trailing pointer is one word: the structures are 24 bytes on the 32-bit target
pub const LINECONTROLS_LEN: usize = 20 + core::mem::size_of::<usize>();
pub const DETAILS_LEN: usize = 20 + core::mem::size_of::<usize>();
/// `WAVEOUTCAPSW` as the wave device returns it, packed to a byte: name at 8, 32 characters
pub const WAVECAPS_LEN: usize = 82;

/// The wave device's volume, 32 bits a side with the 16-bit value in the high word (`IOCTL_WAVE_SET_VOLUME`).
pub trait Wave {
    /// Whether the wave device is there to be opened.
    fn present(&mut self) -> bool;
    /// The device's `WAVEOUTCAPSW` (`WAVECAPS_LEN` bytes), if it answers.
    fn caps(&mut self, out: &mut [u8; WAVECAPS_LEN]) -> bool;
    fn get_volume(&mut self) -> Option<(u32, u32)>;
    fn set_volume(&mut self, left: u32, right: u32) -> bool;
    /// The short (15 characters at most) and long names of the one destination line.
    fn line_names(&self) -> (&'static str, &'static str) {
        DEFAULT_LINE_NAMES
    }
}

unsafe fn put32(p: *mut u8, off: usize, v: u32) {
    p.add(off).cast::<u32>().write_unaligned(v)
}

unsafe fn get32(p: *const u8, off: usize) -> u32 {
    p.add(off).cast::<u32>().read_unaligned()
}

unsafe fn get_ptr(p: *const u8, off: usize) -> *mut u8 {
    p.add(off).cast::<usize>().read_unaligned() as *mut u8
}

/// `s` as UTF-16 into `max` characters at `off`, zero-padded.
unsafe fn put_name(p: *mut u8, off: usize, max: usize, s: &str) {
    let mut i = 0;
    for c in s.bytes().take(max - 1) {
        p.add(off + 2 * i).cast::<u16>().write_unaligned(c as u16);
        i += 1;
    }
    for j in i..max {
        p.add(off + 2 * j).cast::<u16>().write_unaligned(0);
    }
}

/// The wave device's identity for the mixer's target and name: ids, version and the name's 64 bytes.
struct WaveId {
    mid: u16,
    pid: u16,
    version: u32,
    name: [u8; 64],
}

fn target(w: &mut dyn Wave) -> WaveId {
    let mut c = [0u8; WAVECAPS_LEN];
    let mut t = WaveId { mid: 0, pid: 0, version: 0x0100, name: [0; 64] };
    if w.caps(&mut c) {
        t.mid = u16::from_le_bytes([c[0], c[1]]);
        t.pid = u16::from_le_bytes([c[2], c[3]]);
        t.version = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        t.name.copy_from_slice(&c[8..72]);
    } else {
        for (i, b) in b"SGI Audio".iter().enumerate() {
            t.name[2 * i] = *b;
        }
    }
    t
}

unsafe fn put_target_name(p: *mut u8, off: usize, t: &WaveId) {
    core::ptr::copy_nonoverlapping(t.name.as_ptr(), p.add(off), 64);
    p.add(off + 62).cast::<u16>().write_unaligned(0);
}

unsafe fn caps(w: &mut dyn Wave, out: *mut u8, size: u32) -> u32 {
    if out.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    let mut b = [0u8; CAPS_LEN];
    let t = target(w);
    b[0..2].copy_from_slice(&t.mid.to_le_bytes());
    b[2..4].copy_from_slice(&t.pid.to_le_bytes());
    b[4..8].copy_from_slice(&t.version.to_le_bytes());
    b[8..72].copy_from_slice(&t.name);
    b[70] = 0;
    b[71] = 0;
    b[76..80].copy_from_slice(&1u32.to_le_bytes());
    core::ptr::copy_nonoverlapping(b.as_ptr(), out, (size as usize).min(CAPS_LEN));
    MMSYSERR_NOERROR
}

unsafe fn fill_line(w: &mut dyn Wave, l: *mut u8) {
    let t = target(w);
    put32(l, 0, LINE_LEN as u32);
    put32(l, 4, 0); // destination
    put32(l, 8, 0); // source
    put32(l, 12, LINE_ID);
    put32(l, 16, LINEF_ACTIVE);
    put32(l, 20, 0); // dwUser
    put32(l, 24, COMPONENT_DST_SPEAKERS);
    put32(l, 28, 2); // channels
    put32(l, 32, 0); // connections
    put32(l, 36, 1); // controls
    let (short, long) = w.line_names();
    put_name(l, 40, 16, short);
    put_name(l, 72, 64, long);
    put32(l, 200, TARGET_WAVEOUT);
    put32(l, 204, 0); // device id
    l.add(208).cast::<u16>().write_unaligned(t.mid);
    l.add(210).cast::<u16>().write_unaligned(t.pid);
    put32(l, 212, t.version);
    put_target_name(l, 216, &t);
}

unsafe fn line_info(w: &mut dyn Wave, l: *mut u8, flags: u32) -> u32 {
    if l.is_null() || get32(l, 0) < LINE_LEN as u32 {
        return MMSYSERR_INVALPARAM;
    }
    let ok = match flags & LINE_QUERY_MASK {
        LINE_DESTINATION => get32(l, 4) == 0,
        LINE_SOURCE => false,
        LINE_LINEID => get32(l, 12) == LINE_ID,
        LINE_COMPONENTTYPE => get32(l, 24) == COMPONENT_DST_SPEAKERS,
        LINE_TARGETTYPE => get32(l, 200) == TARGET_WAVEOUT,
        _ => return MMSYSERR_INVALFLAG,
    };
    if !ok {
        return MIXERR_INVALLINE;
    }
    fill_line(w, l);
    MMSYSERR_NOERROR
}

unsafe fn fill_control(c: *mut u8) {
    put32(c, 0, CONTROL_LEN as u32);
    put32(c, 4, CONTROL_ID);
    put32(c, 8, CONTROL_VOLUME);
    put32(c, 12, 0); // two channels, each its own value
    put32(c, 16, 0);
    put_name(c, 20, 16, "Volume");
    put_name(c, 52, 64, "Volume");
    put32(c, 180, 0); // dwMinimum
    put32(c, 184, VOLUME_MAX);
    for i in 0..4 {
        put32(c, 188 + 4 * i, 0); // the rest of Bounds
    }
    put32(c, 204, VOLUME_MAX); // cSteps
    for i in 0..5 {
        put32(c, 208 + 4 * i, 0);
    }
}

unsafe fn line_controls(l: *mut u8, flags: u32) -> u32 {
    if l.is_null() || get32(l, 0) < LINECONTROLS_LEN as u32 {
        return MMSYSERR_INVALPARAM;
    }
    let by_id = flags & CONTROLS_QUERY_MASK == CONTROLS_ONEBYID;
    // a lookup by control id names no line (winmm sends all ones): the answer says which line owns the control
    if !by_id && get32(l, 4) != LINE_ID {
        return MIXERR_INVALLINE;
    }
    let (count, size, out) = (get32(l, 12), get32(l, 16), get_ptr(l, 20));
    if count != 1 || (size as usize) < CONTROL_LEN || out.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    match flags & CONTROLS_QUERY_MASK {
        CONTROLS_ALL => {}
        CONTROLS_ONEBYID if get32(l, 8) == CONTROL_ID => put32(l, 4, LINE_ID),
        CONTROLS_ONEBYTYPE if get32(l, 8) == CONTROL_VOLUME => {}
        CONTROLS_ONEBYID | CONTROLS_ONEBYTYPE => return MIXERR_INVALCONTROL,
        _ => return MMSYSERR_INVALFLAG,
    }
    fill_control(out);
    MMSYSERR_NOERROR
}

/// `MIXERCONTROLDETAILS` for the volume: one `DWORD` a channel, left then right.
unsafe fn details(w: &mut dyn Wave, d: *mut u8, flags: u32, set: bool) -> u32 {
    if d.is_null() || get32(d, 0) < DETAILS_LEN as u32 {
        return MMSYSERR_INVALPARAM;
    }
    if get32(d, 4) != CONTROL_ID {
        return MIXERR_INVALCONTROL;
    }
    if flags & DETAILS_QUERY_MASK != DETAILS_VALUE {
        return MMSYSERR_NOTSUPPORTED;
    }
    let (chans, size, p) = (get32(d, 8), get32(d, 16), get_ptr(d, 20));
    if chans != 1 && chans != 2 || size != 4 || p.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    if set {
        let l = (get32(p, 0) & VOLUME_MAX) << 16;
        let r = if chans == 2 { (get32(p, 4) & VOLUME_MAX) << 16 } else { l };
        return if w.set_volume(l, r) { MMSYSERR_NOERROR } else { MMSYSERR_BADDEVICEID };
    }
    let Some((l, r)) = w.get_volume() else { return MMSYSERR_BADDEVICEID };
    put32(p, 0, l >> 16);
    if chans == 2 {
        put32(p, 4, r >> 16);
    }
    MMSYSERR_NOERROR
}

/// `mxdMessage`: `p1` and `p2` are `dwParam1` and `dwParam2` and `inst` is the third argument, which `MXDM_OPEN` takes as a place to
/// leave the instance (`winmm` hands every later call the value it gets back).
///
/// # Safety
/// The pointers `winmm` passes in the parameters must be valid for the message.
pub unsafe fn message(w: &mut dyn Wave, dev: u32, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
    match msg {
        MXDM_INIT => MMSYSERR_NOERROR,
        MXDM_GETNUMDEVS => w.present() as u32,
        _ if dev != 0 => MMSYSERR_BADDEVICEID,
        MXDM_GETDEVCAPS => caps(w, p1 as *mut u8, p2 as u32),
        MXDM_OPEN => {
            if inst == 0 {
                return MMSYSERR_INVALPARAM;
            }
            (inst as *mut u32).write_unaligned(1);
            MMSYSERR_NOERROR
        }
        MXDM_CLOSE => MMSYSERR_NOERROR,
        MXDM_GETLINEINFO => line_info(w, p1 as *mut u8, p2 as u32),
        MXDM_GETLINECONTROLS => line_controls(p1 as *mut u8, p2 as u32),
        MXDM_GETCONTROLDETAILS => details(w, p1 as *mut u8, p2 as u32, false),
        MXDM_SETCONTROLDETAILS => details(w, p1 as *mut u8, p2 as u32, true),
        _ => MMSYSERR_NOTSUPPORTED,
    }
}

/// The name the destination line has unless a chip gives its own.
pub const DEFAULT_LINE_NAMES: (&str, &str) = ("Speakers", "Speakers");

/// The mixer over a chip's wave device 0: `mxdMessage` as `winmm` calls it.
///
/// # Safety
/// As [`message`].
pub unsafe fn mxd_message(sys: &mut dyn Sys, dev: u32, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
    mxd_message_named(sys, DEFAULT_LINE_NAMES, dev, msg, inst, p1, p2)
}

/// [`mxd_message`] with the destination line's short (15 characters at most) and long names.
///
/// # Safety
/// As [`message`].
pub unsafe fn mxd_message_named(sys: &mut dyn Sys, names: (&'static str, &'static str), dev: u32, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
    message(&mut OutDevice(sys, names), dev, msg, inst, p1, p2)
}

/// The output device's volume and name as the mixer's [`Wave`], one control call each (the device is opened and closed for every call).
struct OutDevice<'a>(&'a mut dyn Sys, (&'static str, &'static str));

impl Wave for OutDevice<'_> {
    fn line_names(&self) -> (&'static str, &'static str) {
        self.1
    }

    fn present(&mut self) -> bool {
        self.0.probe(Dir::Out, 0)
    }

    fn caps(&mut self, out: &mut [u8; WAVECAPS_LEN]) -> bool {
        self.0.ask(Dir::Out, 0, GET_CAPABILITIES, &[], out).is_ok()
    }

    fn get_volume(&mut self) -> Option<(u32, u32)> {
        let mut b = [0u8; 8];
        self.0.ask(Dir::Out, 0, GET_VOLUME, &[], &mut b).ok()?;
        Some((u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]])))
    }

    fn set_volume(&mut self, left: u32, right: u32) -> bool {
        let mut b = [0u8; 8];
        b[..4].copy_from_slice(&left.to_le_bytes());
        b[4..].copy_from_slice(&right.to_le_bytes());
        self.0.ask(Dir::Out, 0, SET_VOLUME, &b, &mut []).is_ok()
    }
}

pub mod abi;

#[cfg(test)]
mod tests;
