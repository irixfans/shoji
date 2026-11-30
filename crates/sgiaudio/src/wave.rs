//! `wodMessage` and `widMessage`: the wave client `winmm` calls, over the kernel device's control codes and its pended writes and reads.
//! The messages and structures are `mmddk.h` and `mmsystem.h` of the NT 4.0 DDK; what the stock client does with the device is in the
//! [sound path research note](../../../docs/research/nt4-mips-sound-path.md). Looped playback and pitch are not offered, as the drivers do not claim them.

use core::ptr::{addr_of, read_unaligned, read_volatile, write_unaligned};

use crate::sys::*;

pub const DRVM_INIT: u32 = 100;
pub const WODM_GETNUMDEVS: u32 = 3;
pub const WODM_GETDEVCAPS: u32 = 4;
pub const WODM_OPEN: u32 = 5;
pub const WODM_CLOSE: u32 = 6;
pub const WODM_PREPARE: u32 = 7;
pub const WODM_UNPREPARE: u32 = 8;
pub const WODM_WRITE: u32 = 9;
pub const WODM_PAUSE: u32 = 10;
pub const WODM_RESTART: u32 = 11;
pub const WODM_RESET: u32 = 12;
pub const WODM_GETPOS: u32 = 13;
pub const WODM_GETVOLUME: u32 = 16;
pub const WODM_SETVOLUME: u32 = 17;
pub const WIDM_GETNUMDEVS: u32 = 50;
pub const WIDM_GETDEVCAPS: u32 = 51;
pub const WIDM_OPEN: u32 = 52;
pub const WIDM_CLOSE: u32 = 53;
pub const WIDM_PREPARE: u32 = 54;
pub const WIDM_UNPREPARE: u32 = 55;
pub const WIDM_ADDBUFFER: u32 = 56;
pub const WIDM_START: u32 = 57;
pub const WIDM_STOP: u32 = 58;
pub const WIDM_RESET: u32 = 59;
pub const WIDM_GETPOS: u32 = 60;

pub const WOM_OPEN: u32 = 0x3bb;
pub const WOM_CLOSE: u32 = 0x3bc;
pub const WOM_DONE: u32 = 0x3bd;
pub const WIM_OPEN: u32 = 0x3be;
pub const WIM_CLOSE: u32 = 0x3bf;
pub const WIM_DATA: u32 = 0x3c0;

pub const MMSYSERR_NOERROR: u32 = 0;
pub const MMSYSERR_ERROR: u32 = 1;
pub const MMSYSERR_BADDEVICEID: u32 = 2;
pub const MMSYSERR_ALLOCATED: u32 = 4;
pub const MMSYSERR_INVALHANDLE: u32 = 5;
pub const MMSYSERR_NOMEM: u32 = 7;
pub const MMSYSERR_NOTSUPPORTED: u32 = 8;
pub const MMSYSERR_INVALPARAM: u32 = 11;
pub const WAVERR_BADFORMAT: u32 = 32;
pub const WAVERR_STILLPLAYING: u32 = 33;
pub const WAVERR_UNPREPARED: u32 = 34;

pub const WAVE_FORMAT_QUERY: u32 = 1;
pub const WHDR_DONE: u32 = 1;
pub const WHDR_PREPARED: u32 = 2;
pub const WHDR_INQUEUE: u32 = 0x10;
pub const TIME_SAMPLES: u32 = 2;
pub const TIME_BYTES: u32 = 4;

/// `WAVEHDR`
#[repr(C)]
pub struct WaveHdr {
    pub data: *mut u8,
    pub length: u32,
    pub recorded: u32,
    pub user: u32,
    pub flags: u32,
    pub loops: u32,
    pub next: *mut WaveHdr,
    pub reserved: u32,
}

/// `WAVEOPENDESC`, packed to 4 so the pointer sits at byte 4 on the 64-bit host too
#[repr(C, packed(4))]
struct OpenDesc {
    hwave: u32,
    format: *const u8,
    callback: u32,
    instance: u32,
    mapped: u32,
}

/// How many devices of a direction open, counting up from 0 as `mmdrv` does.
pub fn count(sys: &mut dyn Sys, dir: Dir) -> u32 {
    let mut n = 0;
    while n < 16 && sys.probe(dir, n) {
        n += 1;
    }
    n
}

/// What a failed open or control call means to the program.
pub fn mm_error(e: u32) -> u32 {
    match e {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => MMSYSERR_BADDEVICEID,
        ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_BUSY => MMSYSERR_ALLOCATED,
        _ => MMSYSERR_ERROR,
    }
}

/// `mm_error` for a failed open, telling the `Sys` when the answer is 'in use'.
fn open_error(sys: &mut dyn Sys, dir: Dir, dev: u32, e: u32) -> u32 {
    let rc = mm_error(e);
    if rc == MMSYSERR_ALLOCATED {
        sys.refused(dir, dev, e);
    }
    rc
}

fn format_error(sys: &mut dyn Sys, dir: Dir, dev: u32, e: u32) -> u32 {
    if e == ERROR_NOT_SUPPORTED {
        WAVERR_BADFORMAT
    } else {
        open_error(sys, dir, dev, e)
    }
}

/// A `PCMWAVEFORMAT` (16 bytes) or a `WAVEFORMATEX` with its `cbSize` extra bytes.
unsafe fn format<'a>(p: *const u8) -> Option<&'a [u8]> {
    if p.is_null() {
        return None;
    }
    let tag = read_unaligned(p.cast::<u16>());
    let len = if tag == 1 { 16 } else { 18 + read_unaligned(p.add(16).cast::<u16>()) as usize };
    Some(core::slice::from_raw_parts(p, len))
}

/// The two ULONGs of `IOCTL_WAVE_GET_VOLUME` (a 16-bit level in each high word) as the one DWORD the mixer-less volume calls use: left low, right high.
pub fn pack_volume(l: u32, r: u32) -> u32 {
    l >> 16 | r & 0xffff_0000
}

pub fn unpack_volume(v: u32) -> [u32; 2] {
    [(v & 0xffff) << 16, v & 0xffff_0000]
}

/// `WODM_GETDEVCAPS` and `WIDM_GETDEVCAPS`: the kernel device's own structure, as much of it as the program's size holds.
unsafe fn caps(sys: &mut dyn Sys, dir: Dir, dev: u32, out: usize, size: usize) -> u32 {
    if out == 0 {
        return MMSYSERR_INVALPARAM;
    }
    let mut b = [0u8; 96];
    match sys.ask(dir, dev, GET_CAPABILITIES, &[], &mut b) {
        Ok(n) if n > 0 => {
            core::ptr::copy_nonoverlapping(b.as_ptr(), out as *mut u8, size.min(n as usize));
            MMSYSERR_NOERROR
        }
        Ok(_) => MMSYSERR_ERROR,
        Err(e) => mm_error(e),
    }
}

unsafe fn open(sys: &mut dyn Sys, dir: Dir, dev: u32, user: usize, desc: usize, flags: u32) -> u32 {
    if desc == 0 {
        return MMSYSERR_INVALPARAM;
    }
    let d = read_unaligned(desc as *const OpenDesc);
    let Some(fmt) = format(d.format) else { return MMSYSERR_INVALPARAM };
    if flags & WAVE_FORMAT_QUERY != 0 {
        return match sys.ask(dir, dev, QUERY_FORMAT, fmt, &mut []) {
            Ok(_) => MMSYSERR_NOERROR,
            Err(e) => format_error(sys, dir, dev, e),
        };
    }
    if user == 0 {
        return MMSYSERR_INVALPARAM;
    }
    let c = sys.alloc();
    if c.is_null() {
        return MMSYSERR_NOMEM;
    }
    let cb = Cb { callback: d.callback, flags, hwave: d.hwave, instance: d.instance };
    c.write(Client { dir, dev, handle: 0, cb, pending: 0 });
    if let Err(e) = sys.open(&mut *c) {
        sys.free(c);
        return open_error(sys, dir, dev, e);
    }
    // the driver claims the device with the format: a busy or refused one fails here
    if let Err(e) = sys.control(&*c, SET_FORMAT, fmt, &mut []) {
        sys.close(&mut *c);
        sys.free(c);
        return format_error(sys, dir, dev, e);
    }
    write_unaligned(user as *mut usize, c as usize);
    sys.notify(cb, if dir == Dir::Out { WOM_OPEN } else { WIM_OPEN }, 0);
    MMSYSERR_NOERROR
}

unsafe fn close(sys: &mut dyn Sys, c: *mut Client) -> u32 {
    if c.is_null() {
        return MMSYSERR_INVALHANDLE;
    }
    if read_volatile(addr_of!((*c).pending)) != 0 {
        return WAVERR_STILLPLAYING;
    }
    let (cb, dir) = ((*c).cb, (*c).dir);
    sys.close(&mut *c);
    sys.free(c);
    sys.notify(cb, if dir == Dir::Out { WOM_CLOSE } else { WIM_CLOSE }, 0);
    MMSYSERR_NOERROR
}

unsafe fn set_state(sys: &mut dyn Sys, c: *mut Client, state: u32) -> u32 {
    if c.is_null() {
        return MMSYSERR_INVALHANDLE;
    }
    match sys.control(&*c, SET_STATE, &state.to_le_bytes(), &mut []) {
        Ok(_) => MMSYSERR_NOERROR,
        Err(e) => mm_error(e),
    }
}

/// Reset gives every queued buffer back before it returns: the kernel completes them, and the completions arrive on another thread.
unsafe fn reset(sys: &mut dyn Sys, c: *mut Client) -> u32 {
    let rc = set_state(sys, c, WAVE_DD_RESET);
    if rc == MMSYSERR_NOERROR {
        for _ in 0..3000 {
            if read_volatile(addr_of!((*c).pending)) == 0 {
                break;
            }
            sys.sleep(1);
        }
    }
    rc
}

/// `waveOutWrite` and `waveInAddBuffer`: the buffer goes to the device as a pended write or read, which completes when it has played or filled.
unsafe fn transfer(sys: &mut dyn Sys, c: *mut Client, hdr: *mut WaveHdr) -> u32 {
    if c.is_null() || hdr.is_null() {
        return MMSYSERR_INVALHANDLE;
    }
    let f = (*hdr).flags;
    if f & WHDR_PREPARED == 0 {
        return WAVERR_UNPREPARED;
    }
    if f & WHDR_INQUEUE != 0 {
        return WAVERR_STILLPLAYING;
    }
    (*hdr).flags = f & !WHDR_DONE | WHDR_INQUEUE;
    (*hdr).recorded = 0;
    sys.adjust(addr_of!((*c).pending).cast_mut(), 1);
    if sys.transfer(&*c, hdr).is_err() {
        sys.adjust(addr_of!((*c).pending).cast_mut(), -1);
        (*hdr).flags &= !WHDR_INQUEUE;
        return MMSYSERR_ERROR;
    }
    MMSYSERR_NOERROR
}

/// A transfer has completed (on the completion thread): the header comes back done, then the program is told. The count drops before the
/// callback, which may close the device, so everything the callback needs is copied first.
///
/// # Safety
/// `c` and `hdr` are the pointers `Sys::transfer` was given, and the client has not been closed (a close waits for `pending` to reach 0).
pub unsafe fn finish(sys: &mut dyn Sys, c: *mut Client, hdr: *mut WaveHdr, bytes: u32) {
    let (cb, dir) = ((*c).cb, (*c).dir);
    (*hdr).flags = (*hdr).flags & !WHDR_INQUEUE | WHDR_DONE;
    if dir == Dir::In {
        (*hdr).recorded = bytes;
    }
    sys.adjust(addr_of!((*c).pending).cast_mut(), -1);
    sys.notify(cb, if dir == Dir::Out { WOM_DONE } else { WIM_DATA }, hdr as usize);
}

/// `MMTIME`: the position in bytes when the program asks for bytes, else in samples.
unsafe fn position(sys: &mut dyn Sys, c: *mut Client, mmt: usize, size: usize) -> u32 {
    if c.is_null() {
        return MMSYSERR_INVALHANDLE;
    }
    if mmt == 0 || size < 8 {
        return MMSYSERR_INVALPARAM;
    }
    let mut b = [0u8; 8];
    if let Err(e) = sys.control(&*c, GET_POSITION, &[], &mut b) {
        return mm_error(e);
    }
    let (samples, bytes) = (u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]]));
    let p = mmt as *mut u32;
    if read_unaligned(p) == TIME_BYTES {
        write_unaligned(p.add(1), bytes);
    } else {
        write_unaligned(p, TIME_SAMPLES);
        write_unaligned(p.add(1), samples);
    }
    MMSYSERR_NOERROR
}

/// `wodMessage(uDeviceId, uMsg, dwUser, dwParam1, dwParam2)`. `user` is the instance an open stored, and for `WODM_OPEN` the place to store it.
///
/// # Safety
/// The pointers `winmm` passes in the parameters must be valid for the message.
pub unsafe fn wod_message(sys: &mut dyn Sys, dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
    let c = user as *mut Client;
    match msg {
        DRVM_INIT => MMSYSERR_NOERROR,
        WODM_GETNUMDEVS => count(sys, Dir::Out),
        WODM_GETDEVCAPS => caps(sys, Dir::Out, dev, p1, p2),
        WODM_OPEN => open(sys, Dir::Out, dev, user, p1, p2 as u32),
        WODM_CLOSE => close(sys, c),
        WODM_PREPARE | WODM_UNPREPARE => prepare(p1, msg == WODM_PREPARE),
        WODM_WRITE => transfer(sys, c, p1 as *mut WaveHdr),
        WODM_PAUSE => set_state(sys, c, WAVE_DD_STOP),
        WODM_RESTART => set_state(sys, c, WAVE_DD_PLAY),
        WODM_RESET => reset(sys, c),
        WODM_GETPOS => position(sys, c, p1, p2),
        WODM_GETVOLUME => crate::aux::get_volume(sys, dev, p1),
        WODM_SETVOLUME => crate::aux::set_volume(sys, dev, p1 as u32),
        _ => MMSYSERR_NOTSUPPORTED,
    }
}

/// `widMessage`, as `wod_message` for the input device.
///
/// # Safety
/// As `wod_message`.
pub unsafe fn wid_message(sys: &mut dyn Sys, dev: u32, msg: u32, user: usize, p1: usize, p2: usize) -> u32 {
    let c = user as *mut Client;
    match msg {
        DRVM_INIT => MMSYSERR_NOERROR,
        WIDM_GETNUMDEVS => count(sys, Dir::In),
        WIDM_GETDEVCAPS => caps(sys, Dir::In, dev, p1, p2),
        WIDM_OPEN => open(sys, Dir::In, dev, user, p1, p2 as u32),
        WIDM_CLOSE => close(sys, c),
        WIDM_PREPARE | WIDM_UNPREPARE => prepare(p1, msg == WIDM_PREPARE),
        WIDM_ADDBUFFER => transfer(sys, c, p1 as *mut WaveHdr),
        WIDM_START => set_state(sys, c, WAVE_DD_RECORD),
        WIDM_STOP => set_state(sys, c, WAVE_DD_STOP),
        WIDM_RESET => reset(sys, c),
        WIDM_GETPOS => position(sys, c, p1, p2),
        _ => MMSYSERR_NOTSUPPORTED,
    }
}

/// The driver has nothing to lock or map for a header, so preparing only sets or clears the flag.
unsafe fn prepare(hdr: usize, on: bool) -> u32 {
    let h = hdr as *mut WaveHdr;
    if h.is_null() {
        return MMSYSERR_INVALPARAM;
    }
    if on {
        (*h).flags |= WHDR_PREPARED;
    } else if (*h).flags & WHDR_INQUEUE != 0 {
        return WAVERR_STILLPLAYING;
    } else {
        (*h).flags &= !WHDR_PREPARED;
    }
    MMSYSERR_NOERROR
}
