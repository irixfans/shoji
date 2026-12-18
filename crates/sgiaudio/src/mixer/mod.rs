//! The NT 4.0 mixer driver interface for a card whose only control is the wave device's volume: `mxdMessage`'s eight messages
//! over one destination (the speakers) carrying one volume control, backed by `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME`. A chip may add a
//! second output with its own volume and a recording destination whose source is chosen by a multiplexer ([`Extras`]).
//! `winmm` hands a mixer driver the UNICODE forms of the structures; the layouts are `mmsystem.h`'s (one DWORD each field, 2-byte WCHARs).

use crate::sys::{Dir, Sys, GET_CAPABILITIES, GET_SOURCE, GET_VOLUME, GET_VOLUME2, SET_SOURCE, SET_VOLUME, SET_VOLUME2};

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
const DETAILS_LISTTEXT: u32 = 1;

pub const COMPONENT_DST_LINE: u32 = 2;
pub const COMPONENT_DST_SPEAKERS: u32 = 4;
pub const COMPONENT_DST_WAVEIN: u32 = 7;
pub const COMPONENT_SRC_LINE: u32 = 0x1002;
pub const COMPONENT_SRC_MICROPHONE: u32 = 0x1003;
pub const TARGET_UNDEFINED: u32 = 0;
pub const TARGET_WAVEOUT: u32 = 1;
pub const TARGET_WAVEIN: u32 = 2;
pub const LINEF_ACTIVE: u32 = 1;
pub const LINEF_SOURCE: u32 = 0x8000_0000;
/// `MIXERCONTROL_CT_CLASS_FADER | MIXERCONTROL_CT_UNITS_UNSIGNED | 1`
pub const CONTROL_VOLUME: u32 = 0x5003_0001;
/// `MIXERCONTROL_CONTROLTYPE_MUX`: `CT_CLASS_LIST | CT_SC_LIST_SINGLE | CT_UNITS_BOOLEAN | 1`
pub const CONTROL_MUX: u32 = 0x7001_0001;
pub const CONTROLF_UNIFORM: u32 = 1;
pub const CONTROLF_MULTIPLE: u32 = 2;
pub const VOLUME_MAX: u32 = 0xffff;
/// `MIXERCONTROLDETAILS_LISTTEXTW`: two parameters and a 64-character name
pub const LISTTEXT_LEN: usize = 8 + 128;

/// What a chip's mixer has beyond the speakers' volume: a second output with its own volume (names short and long, at most 15 and 63
/// characters) and the inputs a recording can come from, in the order the driver numbers them.
#[derive(Clone, Copy)]
pub struct Extras {
    pub out2: Option<(&'static str, &'static str)>,
    pub sources: &'static [Source],
}

/// One recording input: its line names (short at most 15 characters) and `MIXERLINE_COMPONENTTYPE_SRC_*`.
#[derive(Clone, Copy)]
pub struct Source {
    pub short: &'static str,
    pub long: &'static str,
    pub component: u32,
}

pub const NO_EXTRAS: Extras = Extras { out2: None, sources: &[] };

/// A mixer line: destinations come first, numbered by their line id, then the source lines of the recording destination.
struct Line {
    dest: u32,
    source: u32,
    component: u32,
    channels: u32,
    connections: u32,
    controls: u32,
    names: (&'static str, &'static str),
    target: u32,
}

/// What a control does. Control ids are in line order: the speakers' volume 0, the second output's volume, the recording source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Volume,
    Volume2,
    Source,
}

struct Control {
    id: u32,
    line: u32,
    kind: Kind,
}

fn dests(ex: &Extras) -> u32 {
    1 + ex.out2.is_some() as u32 + !ex.sources.is_empty() as u32
}

fn line_count(ex: &Extras) -> u32 {
    dests(ex) + ex.sources.len() as u32
}

fn line_at(w: &dyn Wave, id: u32) -> Option<Line> {
    let ex = w.extras();
    let d = dests(&ex);
    let rec = d - 1;
    let out = |dest: u32, component, controls, names, target| Line { dest, source: 0, component, channels: 2, connections: 0, controls, names, target };
    if id == 0 {
        return Some(out(0, COMPONENT_DST_SPEAKERS, 1, w.line_names(), TARGET_WAVEOUT));
    }
    if let (1, Some(names)) = (id, ex.out2) {
        return Some(out(1, COMPONENT_DST_LINE, 1, names, TARGET_UNDEFINED));
    }
    if !ex.sources.is_empty() && id == rec {
        return Some(Line { connections: ex.sources.len() as u32, ..out(rec, COMPONENT_DST_WAVEIN, 1, ("Recording", "Recording"), TARGET_WAVEIN) });
    }
    let n = id.checked_sub(d)?;
    let src = ex.sources.get(n as usize)?;
    Some(Line { dest: rec, source: n, ..out(rec, src.component, 0, (src.short, src.long), TARGET_UNDEFINED) })
}

fn control_at(w: &dyn Wave, id: u32) -> Option<Control> {
    let ex = w.extras();
    match (id, ex.out2.is_some(), ex.sources.is_empty()) {
        (0, _, _) => Some(Control { id, line: 0, kind: Kind::Volume }),
        (1, true, _) => Some(Control { id, line: 1, kind: Kind::Volume2 }),
        (i, o, false) if i == 1 + o as u32 => Some(Control { id, line: dests(&ex) - 1, kind: Kind::Source }),
        _ => None,
    }
}

fn control_on(w: &dyn Wave, line: u32) -> Option<Control> {
    (0..3).find_map(|id| control_at(w, id).filter(|c| c.line == line))
}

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
    /// The chip's second output and recording inputs, if it has them.
    fn extras(&self) -> Extras {
        NO_EXTRAS
    }
    /// The second output's volume, as [`Wave::get_volume`] gives the first's.
    fn get_volume2(&mut self) -> Option<(u32, u32)> {
        None
    }
    fn set_volume2(&mut self, _left: u32, _right: u32) -> bool {
        false
    }
    /// The recording input in use, as an index into [`Extras::sources`].
    fn get_source(&mut self) -> Option<u32> {
        None
    }
    fn set_source(&mut self, _source: u32) -> bool {
        false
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
    b[76..80].copy_from_slice(&dests(&w.extras()).to_le_bytes());
    core::ptr::copy_nonoverlapping(b.as_ptr(), out, (size as usize).min(CAPS_LEN));
    MMSYSERR_NOERROR
}

unsafe fn fill_line(w: &mut dyn Wave, id: u32, n: &Line, l: *mut u8) {
    let t = target(w);
    put32(l, 0, LINE_LEN as u32);
    put32(l, 4, n.dest);
    put32(l, 8, n.source);
    put32(l, 12, id);
    put32(l, 16, LINEF_ACTIVE | if id >= dests(&w.extras()) { LINEF_SOURCE } else { 0 });
    put32(l, 20, 0); // dwUser
    put32(l, 24, n.component);
    put32(l, 28, n.channels);
    put32(l, 32, n.connections);
    put32(l, 36, n.controls);
    put_name(l, 40, 16, n.names.0);
    put_name(l, 72, 64, n.names.1);
    put32(l, 200, n.target);
    // only a destination that is a wave device names it
    let dev = n.target != TARGET_UNDEFINED;
    put32(l, 204, 0); // device id
    l.add(208).cast::<u16>().write_unaligned(if dev { t.mid } else { 0 });
    l.add(210).cast::<u16>().write_unaligned(if dev { t.pid } else { 0 });
    put32(l, 212, if dev { t.version } else { 0 });
    if dev {
        put_target_name(l, 216, &t);
    } else {
        put_name(l, 216, 32, "");
    }
}

unsafe fn line_info(w: &mut dyn Wave, l: *mut u8, flags: u32) -> u32 {
    if l.is_null() || get32(l, 0) < LINE_LEN as u32 {
        return MMSYSERR_INVALPARAM;
    }
    let count = line_count(&w.extras());
    let id = match flags & LINE_QUERY_MASK {
        LINE_DESTINATION => get32(l, 4),
        LINE_SOURCE => {
            let (dest, src) = (get32(l, 4), get32(l, 8));
            match (0..count).find(|&i| line_at(w, i).is_some_and(|n| n.dest == dest && n.source == src && i >= dests(&w.extras()))) {
                Some(i) => i,
                None => return MIXERR_INVALLINE,
            }
        }
        LINE_LINEID => get32(l, 12),
        LINE_COMPONENTTYPE => {
            let want = get32(l, 24);
            (0..count).find(|&i| line_at(w, i).is_some_and(|n| n.component == want)).unwrap_or(u32::MAX)
        }
        LINE_TARGETTYPE => {
            let want = get32(l, 200);
            (0..count).find(|&i| line_at(w, i).is_some_and(|n| n.target == want && want != TARGET_UNDEFINED)).unwrap_or(u32::MAX)
        }
        _ => return MMSYSERR_INVALFLAG,
    };
    // a destination query names an index, which is the line id of a destination
    let valid = flags & LINE_QUERY_MASK != LINE_DESTINATION || id < dests(&w.extras());
    let Some(n) = line_at(w, id).filter(|_| valid) else { return MIXERR_INVALLINE };
    fill_line(w, id, &n, l);
    MMSYSERR_NOERROR
}

unsafe fn fill_control(w: &dyn Wave, c: *mut u8, ctl: &Control) {
    let ex = w.extras();
    put32(c, 0, CONTROL_LEN as u32);
    put32(c, 4, ctl.id);
    for i in 0..6 {
        put32(c, 180 + 4 * i, 0); // Bounds
        put32(c, 204 + 4 * i, 0); // Metrics
    }
    if ctl.kind == Kind::Source {
        put32(c, 8, CONTROL_MUX);
        put32(c, 12, CONTROLF_UNIFORM | CONTROLF_MULTIPLE);
        put32(c, 16, ex.sources.len() as u32);
        put_name(c, 20, 16, "Source");
        put_name(c, 52, 64, "Record source");
        return;
    }
    put32(c, 8, CONTROL_VOLUME);
    put32(c, 12, 0); // two channels, each its own value
    put32(c, 16, 0);
    put_name(c, 20, 16, "Volume");
    put_name(c, 52, 64, "Volume");
    put32(c, 184, VOLUME_MAX); // dwMaximum
    put32(c, 204, VOLUME_MAX); // cSteps
}

unsafe fn line_controls(w: &mut dyn Wave, l: *mut u8, flags: u32) -> u32 {
    if l.is_null() || get32(l, 0) < LINECONTROLS_LEN as u32 {
        return MMSYSERR_INVALPARAM;
    }
    let by_id = flags & CONTROLS_QUERY_MASK == CONTROLS_ONEBYID;
    // a lookup by control id names no line (winmm sends all ones): the answer says which line owns the control
    let line = get32(l, 4);
    if !by_id && line_at(w, line).is_none() {
        return MIXERR_INVALLINE;
    }
    let (count, size, out) = (get32(l, 12), get32(l, 16), get_ptr(l, 20));
    let all = flags & CONTROLS_QUERY_MASK == CONTROLS_ALL;
    let owned = if by_id { 1 } else { line_at(w, line).map_or(0, |n| n.controls) };
    if count != if all { owned } else { 1 } || (size as usize) < CONTROL_LEN || out.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    let ctl = match flags & CONTROLS_QUERY_MASK {
        CONTROLS_ALL => control_on(w, line),
        CONTROLS_ONEBYID => control_at(w, get32(l, 8)),
        CONTROLS_ONEBYTYPE => {
            let ty = get32(l, 8);
            control_on(w, line).filter(|c| if c.kind == Kind::Source { ty == CONTROL_MUX } else { ty == CONTROL_VOLUME })
        }
        _ => return MMSYSERR_INVALFLAG,
    };
    let Some(ctl) = ctl else { return MIXERR_INVALCONTROL };
    if by_id {
        put32(l, 4, ctl.line);
    }
    fill_control(w, out, &ctl);
    MMSYSERR_NOERROR
}

/// `MIXERCONTROLDETAILS` for a volume: one `DWORD` a channel, left then right.
unsafe fn volume_details(w: &mut dyn Wave, d: *mut u8, kind: Kind, set: bool) -> u32 {
    let (chans, size, p) = (get32(d, 8), get32(d, 16), get_ptr(d, 20));
    if chans != 1 && chans != 2 || size != 4 || p.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    if set {
        let l = (get32(p, 0) & VOLUME_MAX) << 16;
        let r = if chans == 2 { (get32(p, 4) & VOLUME_MAX) << 16 } else { l };
        let ok = if kind == Kind::Volume { w.set_volume(l, r) } else { w.set_volume2(l, r) };
        return if ok { MMSYSERR_NOERROR } else { MMSYSERR_BADDEVICEID };
    }
    let v = if kind == Kind::Volume { w.get_volume() } else { w.get_volume2() };
    let Some((l, r)) = v else { return MMSYSERR_BADDEVICEID };
    put32(p, 0, l >> 16);
    if chans == 2 {
        put32(p, 4, r >> 16);
    }
    MMSYSERR_NOERROR
}

/// The recording source multiplexer: one channel and one item for each source, the chosen one true. `LISTTEXT` names the items by their
/// source lines.
unsafe fn source_details(w: &mut dyn Wave, d: *mut u8, flags: u32, set: bool) -> u32 {
    let ex = w.extras();
    let n = ex.sources.len() as u32;
    let (chans, items, size, p) = (get32(d, 8), get32(d, 12), get32(d, 16), get_ptr(d, 20));
    if chans != 1 || items != n || p.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    match flags & DETAILS_QUERY_MASK {
        DETAILS_LISTTEXT if !set && size as usize == LISTTEXT_LEN => {
            for (i, s) in ex.sources.iter().enumerate() {
                let at = p.add(i * LISTTEXT_LEN);
                put32(at, 0, dests(&ex) + i as u32); // the source's line id
                put32(at, 4, 0);
                put_name(at, 8, 64, s.long);
            }
            MMSYSERR_NOERROR
        }
        DETAILS_VALUE if size == 4 => {
            if set {
                let Some(pick) = (0..n).find(|&i| get32(p, 4 * i as usize) != 0) else { return MMSYSERR_INVALPARAM };
                return if w.set_source(pick) { MMSYSERR_NOERROR } else { MMSYSERR_BADDEVICEID };
            }
            let Some(cur) = w.get_source() else { return MMSYSERR_BADDEVICEID };
            for i in 0..n {
                put32(p, 4 * i as usize, (i == cur) as u32);
            }
            MMSYSERR_NOERROR
        }
        DETAILS_VALUE | DETAILS_LISTTEXT => MMSYSERR_INVALPARAM,
        _ => MMSYSERR_NOTSUPPORTED,
    }
}

unsafe fn details(w: &mut dyn Wave, d: *mut u8, flags: u32, set: bool) -> u32 {
    if d.is_null() || get32(d, 0) < DETAILS_LEN as u32 {
        return MMSYSERR_INVALPARAM;
    }
    let Some(ctl) = control_at(w, get32(d, 4)) else { return MIXERR_INVALCONTROL };
    if ctl.kind == Kind::Source {
        return source_details(w, d, flags, set);
    }
    if flags & DETAILS_QUERY_MASK != DETAILS_VALUE {
        return MMSYSERR_NOTSUPPORTED;
    }
    volume_details(w, d, ctl.kind, set)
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
        MXDM_GETLINECONTROLS => line_controls(w, p1 as *mut u8, p2 as u32),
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
    mxd_message_with(sys, names, NO_EXTRAS, dev, msg, inst, p1, p2)
}

/// [`mxd_message_named`] for a chip with a second output and recording inputs; the driver must answer the codes of `sys.rs` that go with them.
///
/// # Safety
/// As [`message`].
pub unsafe fn mxd_message_with(
    sys: &mut dyn Sys, names: (&'static str, &'static str), extras: Extras, dev: u32, msg: u32, inst: usize, p1: usize, p2: usize,
) -> u32 {
    message(&mut OutDevice(sys, names, extras), dev, msg, inst, p1, p2)
}

/// The output device's volume and name as the mixer's [`Wave`], one control call each (the device is opened and closed for every call).
struct OutDevice<'a>(&'a mut dyn Sys, (&'static str, &'static str), Extras);

impl OutDevice<'_> {
    fn volume(&mut self, code: u32) -> Option<(u32, u32)> {
        let mut b = [0u8; 8];
        self.0.ask(Dir::Out, 0, code, &[], &mut b).ok()?;
        Some((u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]])))
    }

    fn set(&mut self, code: u32, left: u32, right: u32) -> bool {
        let mut b = [0u8; 8];
        b[..4].copy_from_slice(&left.to_le_bytes());
        b[4..].copy_from_slice(&right.to_le_bytes());
        self.0.ask(Dir::Out, 0, code, &b, &mut []).is_ok()
    }
}

impl Wave for OutDevice<'_> {
    fn line_names(&self) -> (&'static str, &'static str) {
        self.1
    }

    fn extras(&self) -> Extras {
        self.2
    }

    fn present(&mut self) -> bool {
        self.0.probe(Dir::Out, 0)
    }

    fn caps(&mut self, out: &mut [u8; WAVECAPS_LEN]) -> bool {
        self.0.ask(Dir::Out, 0, GET_CAPABILITIES, &[], out).is_ok()
    }

    fn get_volume(&mut self) -> Option<(u32, u32)> {
        self.volume(GET_VOLUME)
    }

    fn set_volume(&mut self, left: u32, right: u32) -> bool {
        self.set(SET_VOLUME, left, right)
    }

    fn get_volume2(&mut self) -> Option<(u32, u32)> {
        self.volume(GET_VOLUME2)
    }

    fn set_volume2(&mut self, left: u32, right: u32) -> bool {
        self.set(SET_VOLUME2, left, right)
    }

    fn get_source(&mut self) -> Option<u32> {
        let mut b = [0u8; 4];
        self.0.ask(Dir::In, 0, GET_SOURCE, &[], &mut b).ok()?;
        Some(u32::from_le_bytes(b))
    }

    fn set_source(&mut self, source: u32) -> bool {
        self.0.ask(Dir::In, 0, SET_SOURCE, &source.to_le_bytes(), &mut []).is_ok()
    }
}

pub mod abi;

#[cfg(test)]
mod tests;
