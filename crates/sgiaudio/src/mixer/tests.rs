extern crate std;
use std::vec;
use std::vec::Vec;

use super::*;
use super::abi::*;

#[test]
fn layouts_are_mmsystem_h() {
    use core::mem::{offset_of, size_of};
    assert_eq!(size_of::<CapsW>(), CAPS_LEN);
    assert_eq!(size_of::<LineW>(), LINE_LEN);
    assert_eq!(offset_of!(LineW, short), 40);
    assert_eq!(offset_of!(LineW, long), 72);
    assert_eq!(offset_of!(LineW, target), 200);
    assert_eq!(offset_of!(Target, name), 16);
    assert_eq!(size_of::<ControlW>(), CONTROL_LEN);
    assert_eq!(offset_of!(ControlW, bounds), 180);
    assert_eq!(offset_of!(ControlW, metrics), 204);
    assert_eq!(size_of::<LineControls>(), LINECONTROLS_LEN);
    assert_eq!(offset_of!(LineControls, controls), 20);
    assert_eq!(size_of::<Details>(), DETAILS_LEN);
    assert_eq!(offset_of!(Details, values), 20);
}

struct Fake {
    here: bool,
    vol: (u32, u32),
    sets: Vec<(u32, u32)>,
}

impl Fake {
    fn new() -> Self {
        Fake { here: true, vol: (u32::MAX, u32::MAX), sets: vec![] }
    }
}

impl Wave for Fake {
    fn present(&mut self) -> bool {
        self.here
    }
    fn caps(&mut self, out: &mut [u8; WAVECAPS_LEN]) -> bool {
        out[0..2].copy_from_slice(&7u16.to_le_bytes());
        out[2..4].copy_from_slice(&9u16.to_le_bytes());
        out[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
        for (i, c) in "Test Wave".encode_utf16().enumerate() {
            out[8 + 2 * i..10 + 2 * i].copy_from_slice(&c.to_le_bytes());
        }
        true
    }
    fn get_volume(&mut self) -> Option<(u32, u32)> {
        Some(self.vol)
    }
    fn set_volume(&mut self, l: u32, r: u32) -> bool {
        self.vol = (l, r);
        self.sets.push((l, r));
        true
    }
}

fn text(w: &[u16]) -> std::string::String {
    std::string::String::from_utf16(&w[..w.iter().position(|&c| c == 0).unwrap()]).unwrap()
}

unsafe fn call(w: &mut Fake, msg: u32, inst: usize, p1: usize, p2: usize) -> u32 {
    message(w, 0, msg, inst, p1, p2)
}

#[test]
fn one_device_while_the_wave_device_is_there() {
    let mut w = Fake::new();
    unsafe {
        assert_eq!(call(&mut w, MXDM_GETNUMDEVS, 0, 0, 0), 1);
        w.here = false;
        assert_eq!(call(&mut w, MXDM_GETNUMDEVS, 0, 0, 0), 0);
        assert_eq!(message(&mut w, 1, MXDM_GETDEVCAPS, 0, 0, 0), MMSYSERR_BADDEVICEID);
        assert_eq!(call(&mut w, MXDM_INIT, 0, 0, 0), 0);
        assert_eq!(call(&mut w, 99, 0, 0, 0), MMSYSERR_NOTSUPPORTED);
    }
}

#[test]
fn caps_carry_the_wave_devices_identity() {
    let mut w = Fake::new();
    let mut c: CapsW = unsafe { core::mem::zeroed() };
    unsafe {
        assert_eq!(call(&mut w, MXDM_GETDEVCAPS, 0, &mut c as *mut _ as usize, core::mem::size_of::<CapsW>()), 0);
    }
    assert_eq!((c.mid, c.pid, c.version, c.dests, c.support), (7, 9, 0x0100, 1, 0));
    assert_eq!(text(&c.name), "Test Wave");
}

#[test]
fn caps_stop_at_the_size_asked() {
    let mut w = Fake::new();
    let mut c = [0xaau8; CAPS_LEN];
    unsafe {
        assert_eq!(call(&mut w, MXDM_GETDEVCAPS, 0, c.as_mut_ptr() as usize, 8), 0);
    }
    assert_eq!(&c[8..], &[0xaa; CAPS_LEN - 8][..]);
    assert_eq!(&c[0..4], &[7, 0, 9, 0]);
}

#[test]
fn open_hands_back_an_instance() {
    let mut w = Fake::new();
    let mut inst = 0u32;
    unsafe {
        assert_eq!(call(&mut w, MXDM_OPEN, &mut inst as *mut u32 as usize, 0, 0), 0);
        assert_eq!(inst, 1);
        assert_eq!(call(&mut w, MXDM_OPEN, 0, 0, 0), MMSYSERR_INVALPARAM);
        assert_eq!(call(&mut w, MXDM_CLOSE, inst as usize, 0, 0), 0);
    }
}

fn line() -> LineW {
    let mut l: LineW = unsafe { core::mem::zeroed() };
    l.size = LINE_LEN as u32;
    l
}

#[test]
fn the_speakers_are_destination_zero() {
    let mut w = Fake::new();
    for q in [0u32, 2, 3, 4] {
        let mut l = line();
        l.component = COMPONENT_DST_SPEAKERS;
        l.target.ty = TARGET_WAVEOUT;
        unsafe {
            assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, q as usize), 0, "query {q}");
        }
        assert_eq!((l.id, l.dest, l.channels, l.connections, l.controls, l.flags), (0, 0, 2, 0, 1, LINEF_ACTIVE));
        assert_eq!(l.component, COMPONENT_DST_SPEAKERS);
        assert_eq!(text(&l.short), "Speakers");
        assert_eq!((l.target.ty, l.target.device, l.target.mid, l.target.pid, l.target.version), (TARGET_WAVEOUT, 0, 7, 9, 0x0100));
        assert_eq!(text(&l.target.name), "Test Wave");
    }
}

#[test]
fn other_lines_are_refused() {
    let mut w = Fake::new();
    let mut l = line();
    unsafe {
        l.dest = 1;
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 0), MIXERR_INVALLINE);
        l.dest = 0;
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 1), MIXERR_INVALLINE);
        l.id = 3;
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 2), MIXERR_INVALLINE);
        l.component = 0x1008;
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 3), MIXERR_INVALLINE);
        l.target.ty = 2;
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 4), MIXERR_INVALLINE);
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 9), MMSYSERR_INVALFLAG);
        l.size = 4;
        assert_eq!(call(&mut w, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 0), MMSYSERR_INVALPARAM);
    }
}

fn one_control(w: &mut Fake, q: u32, id_or_type: u32) -> (u32, ControlW) {
    one_control_on(w, 0, q, id_or_type)
}

fn one_control_on(w: &mut Fake, line: u32, q: u32, id_or_type: u32) -> (u32, ControlW) {
    let mut c: ControlW = unsafe { core::mem::zeroed() };
    let mut lc = LineControls { size: LINECONTROLS_LEN as u32, line, id_or_type, count: 1, each: CONTROL_LEN as u32, controls: &mut c };
    let r = unsafe { call(w, MXDM_GETLINECONTROLS, 0, &mut lc as *mut _ as usize, q as usize) };
    (r, c)
}

#[test]
fn the_one_control_is_a_two_channel_volume() {
    let mut w = Fake::new();
    for (q, key) in [(0u32, 0u32), (1, 0), (2, CONTROL_VOLUME)] {
        let (r, c) = one_control(&mut w, q, key);
        assert_eq!(r, 0, "query {q}");
        assert_eq!((c.size, c.id, c.ty, c.flags, c.multiple), (CONTROL_LEN as u32, 0, CONTROL_VOLUME, 0, 0));
        assert_eq!((c.bounds[0], c.bounds[1], c.metrics[0]), (0, 0xffff, 0xffff));
        assert_eq!(text(&c.long), "Volume");
        assert_eq!(text(&c.short), "Volume");
    }
    assert_eq!(one_control(&mut w, 1, 5).0, MIXERR_INVALCONTROL);
    assert_eq!(one_control(&mut w, 2, 0x2001_0002).0, MIXERR_INVALCONTROL);
    assert_eq!(one_control(&mut w, 7, 0).0, MMSYSERR_INVALFLAG);
}

#[test]
fn a_lookup_by_control_id_ignores_the_line_and_says_which_line_owns_the_control() {
    let mut w = Fake::new();
    // sndvol32 asks with the line id all ones
    let mut c: ControlW = unsafe { core::mem::zeroed() };
    let mut lc = LineControls { size: LINECONTROLS_LEN as u32, line: u32::MAX, id_or_type: 0, count: 1, each: CONTROL_LEN as u32, controls: &mut c };
    unsafe {
        assert_eq!(call(&mut w, MXDM_GETLINECONTROLS, 0, &mut lc as *mut _ as usize, 1), 0);
    }
    assert_eq!({ lc.line }, 0);
    assert_eq!(c.ty, CONTROL_VOLUME);
    assert_eq!(one_control_on(&mut w, u32::MAX, 1, 5).0, MIXERR_INVALCONTROL);
    assert_eq!(one_control_on(&mut w, u32::MAX, 0, 0).0, MIXERR_INVALLINE, "the other lookups still need the line");
    assert_eq!(one_control_on(&mut w, u32::MAX, 2, CONTROL_VOLUME).0, MIXERR_INVALLINE);
}

#[test]
fn a_short_control_array_is_refused() {
    let mut w = Fake::new();
    let mut c: ControlW = unsafe { core::mem::zeroed() };
    let mut lc = LineControls { size: LINECONTROLS_LEN as u32, line: 0, id_or_type: 0, count: 2, each: CONTROL_LEN as u32, controls: &mut c };
    unsafe {
        assert_eq!(call(&mut w, MXDM_GETLINECONTROLS, 0, &mut lc as *mut _ as usize, 0), MMSYSERR_INVALPARAM);
        lc.count = 1;
        lc.each = 100;
        assert_eq!(call(&mut w, MXDM_GETLINECONTROLS, 0, &mut lc as *mut _ as usize, 0), MMSYSERR_INVALPARAM);
        lc.each = CONTROL_LEN as u32;
        lc.line = 1;
        assert_eq!(call(&mut w, MXDM_GETLINECONTROLS, 0, &mut lc as *mut _ as usize, 0), MIXERR_INVALLINE);
    }
}

fn details(chans: u32, values: &mut [u32]) -> Details {
    Details { size: DETAILS_LEN as u32, id: 0, channels: chans, items: 0, each: 4, values: values.as_mut_ptr() }
}

#[test]
fn volume_reads_back_the_high_words() {
    let mut w = Fake::new();
    w.vol = (0x8000_0000, 0x4000_ffff);
    let mut v = [0u32; 2];
    let mut d = details(2, &mut v);
    unsafe {
        assert_eq!(call(&mut w, MXDM_GETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 0), 0);
    }
    assert_eq!(v, [0x8000, 0x4000]);
}

#[test]
fn volume_sets_the_high_words_and_leaves_the_low_ones_clear() {
    let mut w = Fake::new();
    let mut v = [0xc000u32, 0x1234];
    let mut d = details(2, &mut v);
    unsafe {
        assert_eq!(call(&mut w, MXDM_SETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 0), 0);
    }
    assert_eq!(w.sets, [(0xc000_0000, 0x1234_0000)]);
}

#[test]
fn a_one_channel_set_drives_both_sides_and_a_value_over_16_bits_is_cut() {
    let mut w = Fake::new();
    let mut v = [0x1_8000u32];
    let mut d = details(1, &mut v);
    unsafe {
        assert_eq!(call(&mut w, MXDM_SETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 0), 0);
    }
    assert_eq!(w.sets, [(0x8000_0000, 0x8000_0000)]);
}

#[test]
fn details_refuse_what_is_not_the_volume_value() {
    let mut w = Fake::new();
    let mut v = [0u32; 2];
    let mut d = details(2, &mut v);
    unsafe {
        d.id = 1;
        assert_eq!(call(&mut w, MXDM_GETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 0), MIXERR_INVALCONTROL);
        d.id = 0;
        assert_eq!(call(&mut w, MXDM_GETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 1), MMSYSERR_NOTSUPPORTED);
        d.each = 8;
        assert_eq!(call(&mut w, MXDM_SETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 0), MMSYSERR_INVALPARAM);
        d.each = 4;
        d.channels = 3;
        assert_eq!(call(&mut w, MXDM_SETCONTROLDETAILS, 0, &mut d as *mut _ as usize, 0), MMSYSERR_INVALPARAM);
    }
    assert!(w.sets.is_empty());
}
