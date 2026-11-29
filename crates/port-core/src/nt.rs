//! The VideoPort glue: the same helpers over `VIDEO_REQUEST_PACKET`, and the mode-table answers a `HwStartIO` gives.
use core::mem::size_of;

use nt_bindings::videoport as vp;

use crate::modes::Mode;
use crate::req;
use crate::shared::SharedBlock;

extern "C" {
    fn HalDisplayString(s: *const u8);
}

/// The request's output buffer as a `T`, if it is big enough and present.
///
/// # Safety
/// The packet's buffers must be the ones the video port handed `HwStartIO`.
pub unsafe fn out_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a mut T> {
    req::out_buf(r.OutputBuffer.cast(), r.OutputBufferLength)
}

/// The request's input buffer as a `T`, if it is big enough and present.
///
/// # Safety
/// As [`out_buf`].
pub unsafe fn in_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a T> {
    req::in_buf(r.InputBuffer.cast(), r.InputBufferLength)
}

/// Fills one `VIDEO_MODE_INFORMATION` from a table entry.
pub fn fill_mode(m: &mut vp::VIDEO_MODE_INFORMATION, mode: &Mode) {
    let i = mode.info();
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = i.mode_index;
    m.VisScreenWidth = i.vis_width;
    m.VisScreenHeight = i.vis_height;
    m.ScreenStride = i.stride;
    m.NumberOfPlanes = i.planes;
    m.BitsPerPlane = i.bits_per_plane;
    m.Frequency = i.frequency;
    m.XMillimeter = i.x_mm;
    m.YMillimeter = i.y_mm;
    m.NumberRedBits = i.red_bits;
    m.NumberGreenBits = i.green_bits;
    m.NumberBlueBits = i.blue_bits;
    m.RedMask = i.red_mask;
    m.GreenMask = i.green_mask;
    m.BlueMask = i.blue_mask;
    m.AttributeFlags = i.attribute_flags;
    m.VideoMemoryBitmapWidth = i.bitmap_width;
    m.VideoMemoryBitmapHeight = i.bitmap_height;
    m.DriverSpecificAttributeFlags = i.driver_flags;
}

fn too_small() -> vp::VP_STATUS {
    vp::ERROR_INSUFFICIENT_BUFFER as i32
}

/// `QUERY_NUM_AVAIL_MODES`.
///
/// # Safety
/// As [`out_buf`]; the packet's status block must be valid.
pub unsafe fn num_modes(r: &vp::VIDEO_REQUEST_PACKET, modes: &[Mode]) -> vp::VP_STATUS {
    match out_buf::<vp::VIDEO_NUM_MODES>(r) {
        Some(n) => {
            n.NumModes = modes.len() as u32;
            n.ModeInformationLength = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
            (*r.StatusBlock).Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
            vp::NO_ERROR as i32
        }
        None => too_small(),
    }
}

/// `QUERY_AVAIL_MODES`: every entry, in table order.
///
/// # Safety
/// As [`num_modes`]; the output buffer must be aligned for `VIDEO_MODE_INFORMATION`.
pub unsafe fn avail_modes(r: &vp::VIDEO_REQUEST_PACKET, modes: &[Mode]) -> vp::VP_STATUS {
    let need = modes.len() * size_of::<vp::VIDEO_MODE_INFORMATION>();
    if (r.OutputBufferLength as usize) < need || r.OutputBuffer.is_null() {
        return too_small();
    }
    let out = r.OutputBuffer as *mut vp::VIDEO_MODE_INFORMATION;
    for (i, m) in modes.iter().enumerate() {
        fill_mode(&mut *out.add(i), m);
    }
    (*r.StatusBlock).Information = need as u32;
    vp::NO_ERROR as i32
}

/// `QUERY_CURRENT_MODE`.
///
/// # Safety
/// As [`num_modes`].
pub unsafe fn current_mode(r: &vp::VIDEO_REQUEST_PACKET, mode: &Mode) -> vp::VP_STATUS {
    match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
        Some(m) => {
            fill_mode(m, mode);
            (*r.StatusBlock).Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
            vp::NO_ERROR as i32
        }
        None => too_small(),
    }
}

/// What `SET_CURRENT_MODE` asked for.
pub struct Requested {
    pub index: u32,
    /// The caller does not want the frame buffer cleared.
    pub keep_memory: bool,
}

/// Reads a `SET_CURRENT_MODE` request against a table of `count` entries.
///
/// # Safety
/// As [`in_buf`].
pub unsafe fn requested_mode(r: &vp::VIDEO_REQUEST_PACKET, count: usize) -> Result<Requested, vp::VP_STATUS> {
    let m = in_buf::<vp::VIDEO_MODE>(r).ok_or_else(too_small)?;
    let index = m.RequestedMode & !(vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR);
    if index as usize >= count {
        return Err(vp::ERROR_INVALID_PARAMETER as i32);
    }
    Ok(Requested { index, keep_memory: m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY != 0 })
}

/// `IOCTL_SAY`: the display driver's line for the serial console; the HAL takes the screen to print it.
///
/// # Safety
/// As [`in_buf`].
pub unsafe fn say(r: &vp::VIDEO_REQUEST_PACKET) -> vp::VP_STATUS {
    let line = req::say_line(r.InputBuffer as *const u8, r.InputBufferLength);
    HalDisplayString(line.as_ptr());
    vp::NO_ERROR as i32
}

/// The private request that hands the display driver the shared block's address.
///
/// # Safety
/// As [`out_buf`].
pub unsafe fn hand_over(r: &vp::VIDEO_REQUEST_PACKET, block: &SharedBlock) -> vp::VP_STATUS {
    match block.hand_over(r.OutputBuffer, r.OutputBufferLength) {
        Some(n) => {
            (*r.StatusBlock).Information = n;
            vp::NO_ERROR as i32
        }
        None => too_small(),
    }
}
