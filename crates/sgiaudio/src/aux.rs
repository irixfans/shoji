//! `auxMessage`: one auxiliary device, the output's master volume, over the wave device's volume codes. The mixer and `waveOutSetVolume`
//! reach the same two control calls.

use core::ptr::write_unaligned;

use crate::sys::*;
use crate::wave::*;

pub const AUXDM_GETNUMDEVS: u32 = 3;
pub const AUXDM_GETDEVCAPS: u32 = 4;
pub const AUXDM_GETVOLUME: u32 = 5;
pub const AUXDM_SETVOLUME: u32 = 6;

const AUXCAPS_AUXIN: u16 = 2;
const AUXCAPS_VOLUME: u32 = 1;
const AUXCAPS_LRVOLUME: u32 = 2;
/// `AUXCAPSW` as the other `winmm` structures lay out: packed to 2, name at 8, technology at 72, support at 74
pub const AUXCAPS_LEN: usize = 78;

/// `waveOutGetVolume`'s DWORD, left in the low word.
pub unsafe fn get_volume(sys: &mut dyn Sys, dev: u32, out: usize) -> u32 {
    if out == 0 {
        return MMSYSERR_INVALPARAM;
    }
    let mut b = [0u8; 8];
    match sys.ask(Dir::Out, dev, GET_VOLUME, &[], &mut b) {
        Ok(8) => {
            let (l, r) = (u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]]));
            write_unaligned(out as *mut u32, pack_volume(l, r));
            MMSYSERR_NOERROR
        }
        Ok(_) => MMSYSERR_ERROR,
        Err(e) => mm_error(e),
    }
}

pub fn set_volume(sys: &mut dyn Sys, dev: u32, packed: u32) -> u32 {
    let [l, r] = unpack_volume(packed);
    let mut b = [0u8; 8];
    b[..4].copy_from_slice(&l.to_le_bytes());
    b[4..].copy_from_slice(&r.to_le_bytes());
    match sys.ask(Dir::Out, dev, SET_VOLUME, &b, &mut []) {
        Ok(_) => MMSYSERR_NOERROR,
        Err(e) => mm_error(e),
    }
}

/// The wave device's identity and name, so the aux device carries them.
fn identity(sys: &mut dyn Sys, dev: u32) -> [u8; AUXCAPS_LEN] {
    let mut c = [0u8; 96];
    let mut a = [0u8; AUXCAPS_LEN];
    if matches!(sys.ask(Dir::Out, dev, GET_CAPABILITIES, &[], &mut c), Ok(n) if n >= 72) {
        a[..72].copy_from_slice(&c[..72]);
    } else {
        a[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
        for (i, ch) in b"SGI Audio".iter().enumerate() {
            a[8 + 2 * i] = *ch;
        }
    }
    a[72..74].copy_from_slice(&AUXCAPS_AUXIN.to_le_bytes());
    a[74..78].copy_from_slice(&(AUXCAPS_VOLUME | AUXCAPS_LRVOLUME).to_le_bytes());
    a
}

/// `auxMessage(uDeviceId, uMsg, dwUser, dwParam1, dwParam2)`.
///
/// # Safety
/// The pointers `winmm` passes in the parameters must be valid for the message.
pub unsafe fn aux_message(sys: &mut dyn Sys, dev: u32, msg: u32, _user: usize, p1: usize, p2: usize) -> u32 {
    match msg {
        DRVM_INIT => MMSYSERR_NOERROR,
        AUXDM_GETNUMDEVS => sys.probe(Dir::Out, 0) as u32,
        _ if dev != 0 => MMSYSERR_BADDEVICEID,
        AUXDM_GETDEVCAPS if p1 == 0 => MMSYSERR_INVALPARAM,
        AUXDM_GETDEVCAPS => {
            let a = identity(sys, dev);
            core::ptr::copy_nonoverlapping(a.as_ptr(), p1 as *mut u8, p2.min(AUXCAPS_LEN));
            MMSYSERR_NOERROR
        }
        AUXDM_GETVOLUME => get_volume(sys, dev, p1),
        AUXDM_SETVOLUME => set_volume(sys, dev, p1 as u32),
        _ => MMSYSERR_NOTSUPPORTED,
    }
}
