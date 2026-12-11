//! VideoPort miniport for QEMU's `VGA` card (`bochsvga.sys`), under stock `videoprt.sys` and `framebuf.dll`. The card is an
//! emulated device, not an SGI product: this driver is for the bench machines that fit it, and no machine depends on it
//! as its only display. The register sequences and the mode table are in the `bochsvga` crate; this is the VideoPort glue.
//!
//! BAR0 is the frame buffer (16 MiB by default) and BAR2 the registers. The HAL places a frame buffer BAR of 2 to
//! 16 MiB through a Hub big window and wired page and hands back a pointer, as it does for the RAD4, so `framebuf.dll`
//! draws straight into the card whatever its size; a 1 MiB BAR still works with the modes that fit it. Every mode the card
//! and the BAR allow is offered, 8 to 32 bits; no hardware pointer, interrupt or DMA.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr;

use bochsvga::{Bus, Caps, Mode, Table};
use nt_bindings::videoport as vp;

/// BAR2, reached with the VideoPort register accessors.
struct Regs(*mut u8);

impl Bus for Regs {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { vp::VideoPortReadRegisterUchar(self.0.add(off as usize)) }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { vp::VideoPortWriteRegisterUchar(self.0.add(off as usize), v) }
    }
    fn read16(&mut self, off: u32) -> u16 {
        unsafe { vp::VideoPortReadRegisterUshort(self.0.add(off as usize).cast()) }
    }
    fn write16(&mut self, off: u32, v: u16) {
        unsafe { vp::VideoPortWriteRegisterUshort(self.0.add(off as usize).cast(), v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { vp::VideoPortReadRegisterUlong(self.0.add(off as usize).cast()) }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { vp::VideoPortWriteRegisterUlong(self.0.add(off as usize).cast(), v) }
    }
}

#[repr(C)]
pub struct DevExt {
    regs: *mut u8,
    /// Bus address and length of the frame buffer BAR.
    fb: vp::PHYSICAL_ADDRESS,
    fb_len: u32,
    table: Table,
    /// The index of the mode last set, or 0.
    mode: u32,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

/// The device's slot: the first whose vendor and device ids are the card's.
unsafe fn find_slot(e: vp::PVOID) -> Option<u32> {
    (0..32).find(|&slot| {
        let mut id = 0u32;
        let got = vp::VideoPortGetBusData(e, vp::_BUS_DATA_TYPE_PCIConfiguration, slot, (&mut id as *mut u32).cast(), 0, 4);
        got == 4 && id == (bochsvga::DEVICE as u32) << 16 | bochsvga::VENDOR as u32
    })
}

unsafe extern "C" fn find_adapter(
    e: vp::PVOID,
    _context: vp::PVOID,
    _args: vp::PWSTR,
    cfg: vp::PVIDEO_PORT_CONFIG_INFO,
    again: vp::PUCHAR,
) -> vp::VP_STATUS {
    *again = 0;
    let c = &mut *cfg;
    if (c.Length as usize) < size_of::<vp::VIDEO_PORT_CONFIG_INFO>() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let Some(mut slot) = find_slot(e) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    // the frame buffer and the register BAR, in whichever order the HAL lists them
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 2] = core::mem::zeroed();
    let (mut vendor, mut device) = (bochsvga::VENDOR, bochsvga::DEVICE);
    let st = vp::VideoPortGetAccessRanges(
        e, 0, ptr::null_mut(), 2, ranges.as_mut_ptr(),
        (&mut vendor as *mut u16).cast(), (&mut device as *mut u16).cast(), &mut slot,
    );
    if st != vp::NO_ERROR as i32 {
        return st;
    }
    let fb = ranges.iter().find(|r| r.RangeLength >= bochsvga::FB_MIN && r.RangeInIoSpace == 0);
    let regs = ranges.iter().find(|r| r.RangeLength == bochsvga::REGS_LEN && r.RangeInIoSpace == 0);
    let (Some(fb), Some(regs)) = (fb, regs) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    let base = vp::VideoPortGetDeviceBase(e, regs.RangeStart, bochsvga::REGS_LEN, 0);
    if base.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    let d = ext(e);
    d.regs = base.cast();
    d.fb = fb.RangeStart;
    d.fb_len = fb.RangeLength;
    let caps: Caps = match bochsvga::probe(&mut Regs(d.regs)) {
        Ok(c) => c,
        Err(_) => return vp::ERROR_DEV_NOT_EXIST as i32,
    };
    d.table = Table::new(&caps, fb.RangeLength);
    d.mode = 0;
    if d.table.is_empty() {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;
    vp::NO_ERROR as i32
}

unsafe extern "C" fn initialize(_e: vp::PVOID) -> vp::BOOLEAN {
    1
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION, index: u32, mode: Mode) {
    let f = mode.depth.fields();
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = index;
    m.VisScreenWidth = mode.width as u32;
    m.VisScreenHeight = mode.height as u32;
    m.ScreenStride = mode.stride();
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = mode.depth.bits();
    m.Frequency = 60;
    // a 4:3 tube of about 15 inches, as the picture's shape says
    m.XMillimeter = 320;
    m.YMillimeter = (320 * mode.height as u32).checked_div(mode.width as u32).unwrap_or(240);
    m.NumberRedBits = f.bits[0];
    m.NumberGreenBits = f.bits[1];
    m.NumberBlueBits = f.bits[2];
    m.RedMask = f.red;
    m.GreenMask = f.green;
    m.BlueMask = f.blue;
    m.AttributeFlags = vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN;
    if mode.depth == bochsvga::Depth::Bits8 {
        m.AttributeFlags |= vp::VIDEO_MODE_PALETTE_DRIVEN | vp::VIDEO_MODE_MANAGED_PALETTE;
    }
    m.VideoMemoryBitmapWidth = mode.width as u32;
    m.VideoMemoryBitmapHeight = mode.height as u32;
    m.DriverSpecificAttributeFlags = 0;
}

unsafe fn out_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a mut T> {
    if (r.OutputBufferLength as usize) < size_of::<T>() || r.OutputBuffer.is_null() {
        None
    } else {
        Some(&mut *(r.OutputBuffer as *mut T))
    }
}

unsafe fn in_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a T> {
    if (r.InputBufferLength as usize) < size_of::<T>() || r.InputBuffer.is_null() {
        None
    } else {
        Some(&*(r.InputBuffer as *const T))
    }
}

/// A VIDEO_CLUT: two USHORTs (count, first), then four bytes an entry (red, green, blue, unused).
unsafe fn set_colors(d: &mut DevExt, r: &vp::VIDEO_REQUEST_PACKET) -> vp::VP_STATUS {
    let head = 4usize;
    if (r.InputBufferLength as usize) < head || r.InputBuffer.is_null() {
        return vp::ERROR_INSUFFICIENT_BUFFER as i32;
    }
    let base = r.InputBuffer as *const u8;
    let n = u16::from_le_bytes([base.read(), base.add(1).read()]) as usize;
    let first = u16::from_le_bytes([base.add(2).read(), base.add(3).read()]) as usize;
    if (r.InputBufferLength as usize) < head + 4 * n {
        return vp::ERROR_INSUFFICIENT_BUFFER as i32;
    }
    if first + n > 256 {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    // only the 8-bit modes have a palette
    if d.table.get(d.mode as usize).map_or(true, |m| m.depth != bochsvga::Depth::Bits8) {
        return vp::NO_ERROR as i32;
    }
    let entries = (0..n).map(|i| {
        let e = base.add(head + 4 * i);
        [e.read(), e.add(1).read(), e.add(2).read()]
    });
    bochsvga::load_palette(&mut Regs(d.regs), first as u8, entries);
    vp::NO_ERROR as i32
}

unsafe extern "C" fn start_io(e: vp::PVOID, rp: vp::PVIDEO_REQUEST_PACKET) -> vp::BOOLEAN {
    let d = ext(e);
    let r = &*rp;
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let ok = vp::NO_ERROR as i32;
    let n_modes = d.table.len() as u32;

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => match out_buf::<vp::VIDEO_NUM_MODES>(r) {
            Some(n) => {
                n.NumModes = n_modes;
                n.ModeInformationLength = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => {
            let need = n_modes as usize * size_of::<vp::VIDEO_MODE_INFORMATION>();
            if (r.OutputBufferLength as usize) < need || r.OutputBuffer.is_null() {
                too_small
            } else {
                let out = r.OutputBuffer as *mut vp::VIDEO_MODE_INFORMATION;
                for (i, mode) in d.table.iter().enumerate() {
                    mode_info(&mut *out.add(i), i as u32, mode);
                }
                sb.Information = need as u32;
                ok
            }
        }
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => match (out_buf::<vp::VIDEO_MODE_INFORMATION>(r), d.table.get(d.mode as usize)) {
            (Some(m), Some(mode)) => {
                mode_info(m, d.mode, mode);
                sb.Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                ok
            }
            _ => too_small,
        },
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) => {
                let flags = vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR;
                let index = m.RequestedMode & !flags;
                match d.table.get(index as usize) {
                    None => vp::ERROR_INVALID_PARAMETER as i32,
                    Some(mode) => match bochsvga::set_mode(&mut Regs(d.regs), mode, m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY != 0) {
                        Ok(()) => {
                            d.mode = index;
                            ok
                        }
                        Err(_) => vp::ERROR_INVALID_PARAMETER as i32,
                    },
                }
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_SET_COLOR_REGISTERS => set_colors(d, r),
        vp::K_IOCTL_VIDEO_RESET_DEVICE => {
            bochsvga::reset(&mut Regs(d.regs));
            ok
        }
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => match (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r), d.table.get(d.mode as usize)) {
            (Some(req), Some(out), Some(mode)) => {
                let mut len = d.fb_len;
                let mut in_io = 0u32;
                let mut va = req.RequestedVirtualAddress;
                let st = vp::VideoPortMapMemory(e, d.fb, &mut len, &mut in_io, &mut va);
                if st == ok {
                    out.VideoRamBase = va;
                    out.VideoRamLength = len;
                    out.FrameBufferBase = va;
                    out.FrameBufferLength = mode.bytes();
                    sb.Information = size_of::<vp::VIDEO_MEMORY_INFORMATION>() as u32;
                }
                st
            }
            _ => too_small,
        },
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => match in_buf::<vp::VIDEO_MEMORY>(r) {
            Some(m) => vp::VideoPortUnmapMemory(e, m.RequestedVirtualAddress, ptr::null_mut()),
            None => too_small,
        },
        // no hardware pointer: framebuf.dll draws a software one
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        _ => vp::ERROR_INVALID_FUNCTION as i32,
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> u32 {
    let mut hw: vp::VIDEO_HW_INITIALIZATION_DATA = core::mem::zeroed();
    hw.HwInitDataSize = size_of::<vp::VIDEO_HW_INITIALIZATION_DATA>() as u32;
    hw.AdapterInterfaceType = vp::_INTERFACE_TYPE_PCIBus;
    hw.HwFindAdapter = Some(find_adapter);
    hw.HwInitialize = Some(initialize);
    hw.HwInterrupt = None;
    hw.HwStartIO = Some(start_io);
    hw.HwDeviceExtensionSize = size_of::<DevExt>() as u32;
    vp::VideoPortInitialize(driver, registry, &mut hw, ptr::null_mut())
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
