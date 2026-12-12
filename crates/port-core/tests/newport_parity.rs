//! The Newport miniport's mode answers and `IOCTL_SAY` line before it moved onto `port-core`, transcribed from the old
//! driver, against the shared code run on the driver's own table. Host layouts, so the pointer-bearing request packet
//! differs from the MIPS one; the answers have no pointers.
use core::mem::size_of;
use core::ptr;
use std::sync::Mutex;

use nt_bindings::videoport as vp;
use port_core::modes::valid;
use port_core::nt;

#[path = "../../../drivers/newport/src/modes.rs"]
mod modes;
use modes::MODES;

static SAID: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

#[no_mangle]
extern "C" fn HalDisplayString(s: *const u8) {
    let mut v = Vec::new();
    unsafe {
        let mut p = s;
        while *p != 0 {
            v.push(*p);
            p = p.add(1);
        }
    }
    SAID.lock().unwrap().push(v);
}

// ---- the old driver, verbatim apart from the helpers' home and the constants spelled out

const MODE_INDEX: u32 = 0;
const REFRESH_HZ: u32 = 60;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 1024;

fn old_mode_info(m: &mut vp::VIDEO_MODE_INFORMATION) {
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = MODE_INDEX;
    m.VisScreenWidth = WIDTH;
    m.VisScreenHeight = HEIGHT;
    m.ScreenStride = WIDTH;
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = 8;
    m.Frequency = REFRESH_HZ;
    m.XMillimeter = 320;
    m.YMillimeter = 256;
    m.NumberRedBits = 8;
    m.NumberGreenBits = 8;
    m.NumberBlueBits = 8;
    m.RedMask = 0;
    m.GreenMask = 0;
    m.BlueMask = 0;
    m.AttributeFlags = vp::VIDEO_MODE_COLOR
        | vp::VIDEO_MODE_GRAPHICS
        | vp::VIDEO_MODE_PALETTE_DRIVEN
        | vp::VIDEO_MODE_MANAGED_PALETTE
        | vp::VIDEO_MODE_NO_OFF_SCREEN;
    m.VideoMemoryBitmapWidth = WIDTH;
    m.VideoMemoryBitmapHeight = HEIGHT;
    m.DriverSpecificAttributeFlags = 0;
}

unsafe fn old_out_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a mut T> {
    if (r.OutputBufferLength as usize) < size_of::<T>() || r.OutputBuffer.is_null() {
        None
    } else {
        Some(&mut *(r.OutputBuffer as *mut T))
    }
}

unsafe fn old_in_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a T> {
    if (r.InputBufferLength as usize) < size_of::<T>() || r.InputBuffer.is_null() {
        None
    } else {
        Some(&*(r.InputBuffer as *const T))
    }
}

/// The old `start_io` arms that moved, returning the status; `Information` goes in the status block.
unsafe fn old_start_io(r: &vp::VIDEO_REQUEST_PACKET, code: u32) -> i32 {
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let invalid = vp::ERROR_INVALID_PARAMETER as i32;
    let ok = vp::NO_ERROR as i32;
    match code {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => match old_out_buf::<vp::VIDEO_NUM_MODES>(r) {
            Some(n) => {
                n.NumModes = 1;
                n.ModeInformationLength = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES | vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => {
            match old_out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
                Some(m) => {
                    old_mode_info(m);
                    sb.Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                    ok
                }
                None => too_small,
            }
        }
        // the old arm's guard and result, with the work after it left to the driver
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match old_in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & !(vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR) == MODE_INDEX => ok,
            Some(_) => invalid,
            None => too_small,
        },
        _ => unreachable!(),
    }
}

/// The new dispatch of the same arms.
unsafe fn new_start_io(r: &vp::VIDEO_REQUEST_PACKET, code: u32) -> i32 {
    (*r.StatusBlock).Information = 0;
    match code {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => nt::num_modes(r, &MODES),
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => nt::avail_modes(r, &MODES),
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => nt::current_mode(r, &MODES[0]),
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match nt::requested_mode(r, MODES.len()) {
            Ok(_) => vp::NO_ERROR as i32,
            Err(st) => st,
        },
        _ => unreachable!(),
    }
}

fn packet(
    status: *mut vp::STATUS_BLOCK,
    input: *mut u8,
    in_len: u32,
    output: *mut u8,
    out_len: u32,
) -> vp::VIDEO_REQUEST_PACKET {
    let mut r: vp::VIDEO_REQUEST_PACKET = unsafe { core::mem::zeroed() };
    r.StatusBlock = status;
    r.InputBuffer = input.cast();
    r.InputBufferLength = in_len;
    r.OutputBuffer = output.cast();
    r.OutputBufferLength = out_len;
    r
}

/// Runs one request through both and returns (status, information, output bytes) of each.
fn run(code: u32, input: &mut [u8], out_len: usize, null_out: bool) -> [(i32, u32, Vec<u8>); 2] {
    let mut res = Vec::new();
    for new in [false, true] {
        // 8-byte aligned storage for the structs the answers are cast over
        let mut aligned = vec![0u64; out_len.div_ceil(8).max(1)];
        let mut sb: vp::STATUS_BLOCK = unsafe { core::mem::zeroed() };
        let op = if null_out { ptr::null_mut() } else { aligned.as_mut_ptr().cast::<u8>() };
        unsafe { ptr::write_bytes(aligned.as_mut_ptr().cast::<u8>(), 0xA5, aligned.len() * 8) };
        let r = packet(&mut sb, input.as_mut_ptr(), input.len() as u32, op, out_len as u32);
        let st = unsafe { if new { new_start_io(&r, code) } else { old_start_io(&r, code) } };
        let out = if null_out { Vec::new() } else { unsafe { std::slice::from_raw_parts(op, out_len) }.to_vec() };
        res.push((st, sb.Information as u32, out));
    }
    [res.remove(0), res.remove(0)]
}

#[test]
fn table_is_valid_and_boot_first() {
    assert!(valid(&MODES));
    assert_eq!(MODES[0].index, MODE_INDEX);
}

#[test]
fn query_answers_match_the_old_driver() {
    let n = size_of::<vp::VIDEO_NUM_MODES>();
    let m = size_of::<vp::VIDEO_MODE_INFORMATION>();
    for code in [
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES,
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES,
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE,
    ] {
        for (len, null_out) in [(0, false), (n - 1, false), (m - 1, false), (n, false), (m, false), (m + 40, false), (m, true)] {
            let [old, new] = run(code, &mut [], len, null_out);
            assert_eq!(old, new, "code {code:#x} len {len} null {null_out}");
        }
    }
    // and the answers say what they should
    let [_, new] = run(vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE, &mut [], m, false);
    assert_eq!((new.0, new.1 as usize), (0, m));
}

#[test]
fn set_mode_requests_match_the_old_driver() {
    let flags = vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR;
    for req in [0u32, 1, 2, flags, flags | 1, vp::VIDEO_MODE_NO_ZERO_MEMORY, 0x8000_0000] {
        let mut b = req.to_le_bytes();
        let [old, new] = run(vp::K_IOCTL_VIDEO_SET_CURRENT_MODE, &mut b, 0, true);
        assert_eq!((old.0, old.1), (new.0, new.1), "request {req:#x}");
    }
    for len in [0usize, 3] {
        let mut b = vec![0u8; len];
        let [old, new] = run(vp::K_IOCTL_VIDEO_SET_CURRENT_MODE, &mut b, 0, true);
        assert_eq!((old.0, old.1), (new.0, new.1));
    }
}

/// The old `IOCTL_SAY` arm, with the line length now shared (it was 128).
unsafe fn old_say(r: &vp::VIDEO_REQUEST_PACKET) {
    let mut line = [0u8; port_core::req::SAY_LINE];
    let n = (r.InputBufferLength as usize).min(line.len() - 1);
    ptr::copy_nonoverlapping(r.InputBuffer as *const u8, line.as_mut_ptr(), n);
    HalDisplayString(line.as_ptr());
}

#[test]
fn say_matches_the_old_driver() {
    let src: Vec<u8> = (0..400u32).map(|i| (i % 250) as u8 + 1).collect();
    for len in [1usize, 5, 126, 127, 128, 129, 300, 400] {
        let mut sb: vp::STATUS_BLOCK = unsafe { core::mem::zeroed() };
        let mut input = src.clone();
        let r = packet(&mut sb, input.as_mut_ptr(), len as u32, ptr::null_mut(), 0);
        SAID.lock().unwrap().clear();
        unsafe { old_say(&r) };
        let st = unsafe { nt::say(&r) };
        let said = SAID.lock().unwrap().clone();
        assert_eq!(st, vp::NO_ERROR as i32);
        assert_eq!(said.len(), 2);
        assert_eq!(said[0], said[1], "len {len}");
        assert_eq!(said[1].len(), len.min(port_core::req::SAY_LINE - 1));
    }
}
